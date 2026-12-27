//! Desktop hosting for the shared acyclic PR76 editor. Keep window policy,
//! view state, thread ownership and repaint requests out of the session.
use super::*;
use radishflow_studio::pr76_edit_session::{
    Attempt, Completion, EditSession, Failure, Job, Mode, ResultId,
};
use radishflow_studio::pr76_review::Pr76RunFailure;
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome as Outcome;
use rf_types::StreamId;
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::thread::{self, JoinHandle};

mod locate;
mod panel;
mod preview;
mod primary;
mod readings;
mod table;
pub(super) use preview::hint as apply_hint;
#[cfg(test)]
mod tests;

struct Worker {
    attempt: Attempt,
    // Only an egui button key. Keep it across both phases of this attempt.
    cancel_scope: thread::ThreadId,
    handle: JoinHandle<Completion>,
    verifying: bool,
}

#[derive(Default)]
pub(super) struct Controller {
    pub(super) session: EditSession,
    task: Option<Worker>,
    selected: Option<StreamId>,
    table: table::Navigation,
    #[cfg(test)]
    starts: usize,
}

impl Controller {
    pub(super) fn busy(&self) -> bool {
        self.session.busy()
    }

    pub(super) fn detach(&mut self) {
        self.session.detach();
        self.table = self.table.after_replacement();
        self.selected = None;
        #[cfg(test)]
        {
            self.starts = 0;
        }
    }

    pub(super) fn applied(&mut self) {
        self.session.applied();
    }

    pub(super) fn pause(&mut self) {
        self.session.pause();
    }

    pub(super) fn resume(&mut self) {
        self.session.resume();
    }

    fn spawn(
        &mut self,
        job: Job,
        cancel_scope: Option<thread::ThreadId>,
        on_progress: impl FnMut(radishflow_studio::WorkspaceSolveProgress) + Send + 'static,
    ) {
        let attempt = job.attempt().clone();
        let verifying = job.verifying();
        let name = if verifying {
            "pr76-verify"
        } else {
            "pr76-authoring"
        };
        match thread::Builder::new()
            .name(name.into())
            .spawn(move || job.execute(on_progress))
        {
            Ok(handle) => {
                self.task = Some(Worker {
                    attempt,
                    cancel_scope: cancel_scope.unwrap_or_else(|| handle.thread().id()),
                    handle,
                    verifying,
                });
                #[cfg(test)]
                if !verifying {
                    self.starts += 1;
                }
            }
            Err(error) => self
                .session
                .worker_failed(attempt.run_id(), error.to_string()),
        }
    }
}

#[cfg(test)]
use radishflow_studio::pr76_edit_session::Inputs;

#[cfg(test)]
fn current_inputs(app: &ReadyAppState) -> Inputs {
    Inputs::capture(
        &app.platform_host.modeling_inputs().workspace,
        app.pr76_basis.binding(),
    )
}

impl ReadyAppState {
    pub(super) fn sync_pr76_inputs(&mut self) {
        let w = &self.platform_host.modeling_inputs().workspace;
        let auto = &mut self.pr76_auto;
        if self.pr76_basis.applied() {
            auto.applied();
        }
        if auto.session.sync(w, self.pr76_basis.binding().as_ref()) {
            auto.table.inputs_changed(&w.document.flowsheet);
            auto.selected = None;
        }
        if self.pr76_basis.binding_failure().is_some() {
            auto.pause();
        }
    }

    fn pr76_workspace_pending(&self) -> bool {
        EditSession::workspace_pending(&self.platform_host.modeling_inputs().workspace)
    }

    fn pr76_inputs_pending(&self) -> bool {
        self.pr76_workspace_pending() || self.pr76_drafts().pending_count() != 0
    }

    pub(super) fn finish_pr76_frame(&mut self, ctx: &egui::Context) {
        self.finish_pr76_frame_with_progress(ctx, |_| {});
    }

    fn finish_pr76_frame_with_progress(
        &mut self,
        ctx: &egui::Context,
        on_progress: impl FnMut(radishflow_studio::WorkspaceSolveProgress) + Send + 'static,
    ) {
        let editing = self.is_pr76_authoring();
        if editing {
            self.check_pr76_declaration();
        }
        if !editing && !self.pr76_auto.busy() {
            return;
        }
        self.sync_pr76_inputs();
        self.poll_editor_task(ctx);
        if self.pr76_auto.busy() {
            ctx.request_repaint_after(Duration::from_millis(20));
            return;
        }
        if !editing
            || self.read_only_project.is_some()
            || self.pending_run_exit.is_some()
            || self.pr76_basis.validating()
            || self.background_busy()
        {
            return;
        }
        if let Some(job) = self.pr76_auto.session.prepare(
            &self.platform_host.modeling_inputs().workspace,
            self.pr76_basis.binding().as_ref(),
        ) {
            self.pr76_auto.spawn(job, None, on_progress);
            ctx.request_repaint();
        }
    }

    fn poll_editor_task(&mut self, ctx: &egui::Context) {
        let auto = &mut self.pr76_auto;
        let Some(worker) = auto.task.as_ref() else {
            return;
        };
        if !worker.handle.is_finished()
            || (self.pr76_basis.validating() && auto.session.pending().is_some())
        {
            return;
        }
        let worker = auto.task.take().expect("finished worker");
        ctx.request_repaint();
        let Ok(completion) = worker.handle.join() else {
            if auto.session.pending() != Some(worker.attempt.run_id()) {
                eprintln!("[radishflow-studio] detached PR76 task panicked");
            }
            auto.session.worker_failed(
                worker.attempt.run_id(),
                "studio.pr76.worker_panicked".into(),
            );
            return;
        };
        match auto.session.collect(
            &self.platform_host.modeling_inputs().workspace,
            self.pr76_basis.binding().as_ref(),
            completion,
        ) {
            Ok(Some(job)) => auto.spawn(job, Some(worker.cancel_scope), |_| {}),
            Ok(None) => {}
            Err(reason) => self
                .pr76_basis
                .reject_binding(pr76_basis::load_failure_message(reason, self.locale)),
        }
    }
}
