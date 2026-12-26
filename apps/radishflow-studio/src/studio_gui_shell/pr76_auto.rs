//! Local, acyclic PR76 runs. Only an applied workspace input can be scheduled.
//! One worker slot survives a host replacement until the detached task exits.
use super::*;
use pr76_basis::Binding;
use radishflow_studio::pr76_review::{Pr76RunFailure, execute_snapshot};
use rf_app::{FlowExecutionQualification, FlowRunAcceptance, FlowRunDisposition, FlowRunTicket};
use rf_solver::pr76_execution::{Pr76FlowExecutionOutcome as Outcome, Pr76FlowPlan};
use rf_types::StreamId;
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

mod locate;
mod panel;
mod preflight;
mod preview;
mod primary;
mod readings;
mod table;
pub(super) use preview::SpecPreview;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mode {
    #[default]
    Review,
    Auto,
    Paused,
}

// The workspace owns the authoritative document/session and plan generations.
// A package can change without any change to either.
#[derive(Clone)]
struct Inputs {
    flow: FlowExecutionQualification,
    binding: Option<Binding>,
}

impl Inputs {
    fn current(app: &ReadyAppState) -> Self {
        Self {
            flow: app
                .platform_host
                .modeling_inputs()
                .workspace
                .flow_execution_qualification(),
            binding: app.pr76_basis.binding(),
        }
    }
    fn matches(&self, other: &Self) -> bool {
        self.flow.same_input(&other.flow) && self.binding == other.binding
    }
}

#[derive(Debug)]
enum Failure {
    Run(Pr76RunFailure),
    Worker(String),
}

type Computed = Result<Outcome, Pr76RunFailure>;
type Reply = Result<Computed, pr76_basis::LoadFailure>;

struct Worker {
    ticket: FlowRunTicket,
    // Widget identity only. Keep it across verification, never across attempts.
    cancel_scope: thread::ThreadId,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Reply>,
    verifying: bool,
}

impl Worker {
    fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub(super) struct Controller {
    mode: Mode,
    inputs: Option<Inputs>,
    issue: Option<preflight::Issue>,
    acceptance: FlowRunAcceptance,
    task: Option<Worker>,
    result: Option<Outcome>,
    // Scope egui links to the pass that accepted this result, including on reopen.
    accepted_pass: u64,
    failure: Option<Failure>,
    selected: Option<StreamId>,
    table: table::Navigation,
    #[cfg(test)]
    starts: usize,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            mode: Mode::Review,
            inputs: None,
            issue: None,
            acceptance: FlowRunAcceptance::new_session(),
            task: None,
            result: None,
            accepted_pass: 0,
            failure: None,
            selected: None,
            table: table::Navigation::default(),
            #[cfg(test)]
            starts: 0,
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Controller {
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }

    fn cancel(&mut self) {
        if let Some(worker) = &self.task {
            self.acceptance.revoke_run(worker.ticket.run_id());
            worker.stop();
        }
    }

    pub(super) fn detach(&mut self) {
        self.cancel();
        let task = self.task.take();
        let table = self.table.after_replacement();
        *self = Self::default();
        self.task = task;
        self.table = table;
    }

    pub(super) fn applied(&mut self) {
        if self.mode == Mode::Review {
            self.mode = Mode::Auto;
        }
    }

    pub(super) fn pause(&mut self) {
        self.mode = Mode::Paused;
        self.cancel();
    }

    pub(super) fn resume(&mut self) {
        self.mode = Mode::Auto;
        self.failure = None;
    }

    fn fail(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.pause();
    }
}

impl ReadyAppState {
    // Reconcile before painting and after all user commands. Never treat a
    // different plan with the same document revision as the same calculation.
    pub(super) fn sync_pr76_inputs(&mut self) {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            return;
        };
        let current = Inputs::current(self);
        let auto = &mut self.pr76_auto;
        if self.pr76_basis.applied() {
            auto.applied();
        }
        if !auto
            .inputs
            .as_ref()
            .is_some_and(|old| old.matches(&current))
        {
            auto.cancel();
            auto.acceptance.input_changed();
            auto.table.inputs_changed(&workspace.document.flowsheet);
            auto.result = None;
            auto.selected = None;
            auto.failure = None;
            auto.issue = preflight::check(
                &workspace.document.flowsheet,
                heat_duties_w,
                current.binding.is_some(),
            )
            .err();
            auto.inputs = Some(current);
        }
        if auto.issue.as_ref().is_some_and(|i| i.blocking)
            || self.pr76_basis.binding_failure().is_some()
        {
            auto.pause();
        }
    }

    fn pr76_workspace_pending(&self) -> bool {
        let w = &self.platform_host.modeling_inputs().workspace;
        w.drafts.pending_count() != 0
            || w.flow_plan.pending_count() != 0
            || w.canvas_interaction.pending_edit.is_some()
    }

    fn pr76_inputs_pending(&self) -> bool {
        self.pr76_workspace_pending() || self.pr76_specs.pending_count() != 0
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
            || self.pr76_auto.mode != Mode::Auto
            || self.pr76_auto.result.is_some()
            || self.pr76_auto.issue.is_some()
            || self.pr76_basis.validating()
            || self.background_busy()
            || self.pr76_inputs_pending()
        {
            return;
        }
        let Some(binding) = self.pr76_basis.binding() else {
            return;
        };
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            return;
        };
        let auto = &mut self.pr76_auto;
        let ticket = auto
            .acceptance
            .prepare(&workspace.document, workspace.flow_plan.generation());
        let plan = Pr76FlowPlan::acyclic(heat_duties_w.clone());
        let sheet = workspace.document.flowsheet.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let handle = thread::Builder::new()
            .name("pr76-authoring".into())
            .spawn(move || {
                let loaded = binding.load()?;
                Ok(execute_snapshot(&sheet, &plan, loaded, flag, on_progress))
            });
        match handle {
            Ok(handle) => {
                auto.task = Some(Worker {
                    ticket,
                    cancel_scope: handle.thread().id(),
                    cancel,
                    handle,
                    verifying: false,
                });
                #[cfg(test)]
                {
                    auto.starts += 1;
                }
            }
            Err(e) => {
                auto.acceptance.revoke_run(ticket.run_id());
                auto.fail(Failure::Worker(e.to_string()));
            }
        }
        ctx.request_repaint();
    }

    fn poll_editor_task(&mut self, ctx: &egui::Context) {
        let auto = &mut self.pr76_auto;
        let Some(worker) = auto.task.as_ref() else {
            return;
        };
        if !worker.handle.is_finished()
            || (self.pr76_basis.validating() && auto.acceptance.pending().is_some())
        {
            return;
        }
        let Worker {
            mut ticket,
            cancel_scope,
            cancel,
            handle,
            verifying,
        } = auto.task.take().expect("finished worker");
        let reply = handle.join();
        ctx.request_repaint();
        // A cancelled worker still owns the slot until joined. Do not read
        // files selected in a different session or publish its panic there.
        if auto.acceptance.pending() != Some(ticket.run_id()) {
            if reply.is_err() {
                eprintln!("[radishflow-studio] detached PR76 task panicked");
            }
            return;
        }
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let Some(binding) = self.pr76_basis.binding() else {
            auto.acceptance.revoke_run(ticket.run_id());
            return;
        };
        let reply = match reply {
            Ok(r) => r,
            Err(_) => {
                auto.acceptance.revoke_run(ticket.run_id());
                auto.fail(Failure::Worker("studio.pr76.worker_panicked".into()));
                return;
            }
        };
        // Re-read the files *after* collecting the solver reply, off the
        // painting thread. Pause and edits can also revoke this second step.
        if !verifying && let Ok(computed) = reply {
            match thread::Builder::new()
                .name("pr76-verify".into())
                .spawn(move || {
                    binding.load()?;
                    Ok(computed)
                }) {
                Ok(handle) => {
                    auto.task = Some(Worker {
                        ticket,
                        cancel_scope,
                        cancel,
                        handle,
                        verifying: true,
                    })
                }
                Err(error) => {
                    auto.acceptance.revoke_run(ticket.run_id());
                    auto.fail(Failure::Worker(error.to_string()));
                }
            }
            return;
        }
        if auto.acceptance.accept(
            &mut ticket,
            &workspace.document,
            workspace.flow_plan.generation(),
        ) != FlowRunDisposition::Applied
        {
            return;
        }
        match reply {
            Ok(Ok(outcome @ Outcome::Acyclic(_))) => {
                auto.result = Some(outcome);
                auto.accepted_pass = ctx.cumulative_pass_nr();
            }
            Ok(Ok(Outcome::Cancelled)) => auto.pause(),
            Ok(Ok(Outcome::Recycle(_))) => {
                auto.fail(Failure::Worker("studio.pr76.unexpected_recycle".into()))
            }
            Ok(Err(error)) => auto.fail(Failure::Run(error)),
            Err(reason) => {
                self.pr76_basis.reject_binding(reason.message(self.locale));
                auto.pause();
            }
        }
    }
}
