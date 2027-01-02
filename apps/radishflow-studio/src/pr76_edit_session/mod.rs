//! Acyclic PR76 editor. The workspace is the only writable document and plan.
//! Hosts execute each returned job once off the UI thread, then collect it (or
//! report a worker failure). Revocation never frees a still-running slot.
pub mod binding;
pub mod preflight;
pub mod specs;

use crate::WorkspaceSolveProgress;
use crate::pr76_review::{Pr76RunFailure, execute_snapshot};
use binding::{Binding, LoadFailure};
use rf_app::{
    FlowExecutionQualification, FlowRunAcceptance, FlowRunDisposition, FlowRunId, FlowRunTicket,
};
use rf_solver::pr76_execution::{Pr76FlowExecutionOutcome as Outcome, Pr76FlowPlan};
use rf_ui::{WorkspaceState, flow_plan::FlowPlanConfiguration};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Review,
    Auto,
    Paused,
}

#[derive(Debug)]
pub enum Failure {
    Run(Pr76RunFailure),
    Worker(String),
}

/// Ephemeral navigation identity. Never a run ticket or a persisted project ID.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct ResultId(u64);

impl ResultId {
    fn fresh() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("PR76 result ID space exhausted"),
        )
    }
}

#[derive(Default)]
pub struct State {
    pub mode: Mode,
    pub issue: Option<preflight::Issue>,
    pub result: Option<Outcome>,
    pub result_id: Option<ResultId>,
    pub failure: Option<Failure>,
}

/// Draft previews and automatic scheduling invalidate on the same changes.
#[derive(Clone)]
pub struct Inputs {
    flow: FlowExecutionQualification,
    binding: Option<Binding>,
}

impl Inputs {
    pub fn capture(workspace: &WorkspaceState, binding: Option<Binding>) -> Self {
        Self {
            flow: workspace.flow_execution_qualification(),
            binding,
        }
    }

    pub fn matches(&self, other: &Self) -> bool {
        self.flow.same_input(&other.flow) && self.binding == other.binding
    }

    pub fn binding(&self) -> Option<&Binding> {
        self.binding.as_ref()
    }
}

/// Read-only handle shared by the solve and the subsequent package check.
#[derive(Clone)]
pub struct Attempt {
    id: FlowRunId,
    stopped: Arc<AtomicBool>,
}

impl Attempt {
    pub fn run_id(&self) -> &FlowRunId {
        &self.id
    }

    pub fn is_cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

type Computed = Result<Outcome, Pr76RunFailure>;

enum Work {
    Solve(Box<rf_model::Flowsheet>, Pr76FlowPlan),
    Verify(Computed),
}

#[must_use = "execute and collect this job or report its worker failure"]
pub struct Job {
    attempt: Attempt,
    binding: Binding,
    work: Work,
}

#[must_use = "collect this completion to release the editor's worker slot"]
pub struct Completion {
    id: FlowRunId,
    verified: bool,
    reply: Result<Computed, LoadFailure>,
}

impl Job {
    pub fn attempt(&self) -> &Attempt {
        &self.attempt
    }

    pub fn run_id(&self) -> &FlowRunId {
        self.attempt.run_id()
    }

    pub fn verifying(&self) -> bool {
        matches!(self.work, Work::Verify(_))
    }

    pub fn execute(self, on_progress: impl FnMut(WorkspaceSolveProgress)) -> Completion {
        let verified = self.verifying();
        let reply = self.binding.load().map(|loaded| match self.work {
            Work::Solve(sheet, plan) => {
                execute_snapshot(&sheet, &plan, loaded, self.attempt.stopped, on_progress)
            }
            Work::Verify(computed) => computed,
        });
        Completion {
            id: self.attempt.id,
            verified,
            reply,
        }
    }
}

struct Active {
    ticket: FlowRunTicket,
    attempt: Attempt,
}

pub struct EditSession {
    pub drafts: specs::Drafts,
    inputs: Option<Inputs>,
    state: State,
    acceptance: FlowRunAcceptance,
    active: Option<Active>,
    rejected: Option<Binding>,
}

impl Default for EditSession {
    fn default() -> Self {
        Self {
            drafts: specs::Drafts::default(),
            inputs: None,
            state: State::default(),
            acceptance: FlowRunAcceptance::new_session(),
            active: None,
            rejected: None,
        }
    }
}

impl Drop for EditSession {
    fn drop(&mut self) {
        self.revoke();
    }
}

impl EditSession {
    pub(crate) fn matches_inputs(&self, w: &WorkspaceState, binding: &Binding) -> bool {
        self.inputs.as_ref().is_some_and(|current| {
            current.binding() == Some(binding)
                && current.flow.same_input(&w.flow_execution_qualification())
                && self.rejected.as_ref() != Some(binding)
        })
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn pending(&self) -> Option<&FlowRunId> {
        self.acceptance.pending()
    }

    fn revoke(&mut self) {
        if let Some(active) = &self.active {
            self.acceptance.revoke_run(active.ticket.run_id());
            active.attempt.stopped.store(true, Ordering::Release);
        }
    }

    /// Invalidate even a reply already queued for delivery. Preserve the worker
    /// slot until the host joins the old thread, including on same-path reopen.
    pub fn detach(&mut self) {
        self.revoke();
        let active = self.active.take();
        *self = Self::default();
        self.active = active;
    }

    /// A new project or first apply leaves review even while a detached worker
    /// drains. Only an explicit resume can lift a pause.
    pub fn applied(&mut self) {
        if self.state.mode == Mode::Review {
            self.state.mode = Mode::Auto;
        }
    }

    pub fn pause(&mut self) {
        self.state.mode = Mode::Paused;
        self.revoke();
    }

    pub fn cancel(&mut self, target: &FlowRunId) -> bool {
        if self.pending() != Some(target) {
            return false;
        }
        self.pause();
        true
    }

    pub fn can_resume(&self) -> bool {
        self.state.mode != Mode::Auto
            && !self.busy()
            && self.drafts.pending_count() == 0
            && self.rejected.is_none()
            && self.state.issue.is_none()
            && !matches!(self.state.failure, Some(Failure::Run(_)))
    }

    pub fn resume(&mut self) {
        if !self.can_resume() {
            return;
        }
        self.state.mode = Mode::Auto;
        self.state.failure = None;
    }

    fn fail(&mut self, failure: Failure) {
        self.state.failure = Some(failure);
        self.pause();
    }

    /// Synchronize before reading results or starting a job. True tells a view
    /// to forget selection and visits scoped to the previous result.
    pub fn sync(&mut self, workspace: &WorkspaceState, binding: Option<&Binding>) -> bool {
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            let changed = self.inputs.is_some() || self.drafts.pending_count() != 0;
            if changed {
                self.detach();
            }
            return changed;
        };
        // Expiry can change with no workspace or confirmation generation change.
        let binding = if binding.is_some_and(Binding::expired) {
            self.pause();
            None
        } else {
            binding
        };
        if !self.drafts.belongs_to(workspace) {
            self.detach();
        }
        let current = Inputs::capture(workspace, binding.cloned());
        if self
            .inputs
            .as_ref()
            .is_some_and(|old| old.matches(&current))
        {
            return false;
        }
        if self
            .inputs
            .as_ref()
            .is_some_and(|old| !old.flow.input.same_session(&current.flow.input))
        {
            self.detach();
        }
        self.revoke();
        self.acceptance.input_changed();
        self.state.result = None;
        self.state.result_id = None;
        self.state.failure = None;
        let flow = &workspace.document.flowsheet;
        let bound =
            binding.is_some_and(|b| b.matches_flow(flow) && self.rejected.as_ref() != Some(b));
        if bound {
            self.rejected = None;
        }
        self.state.issue = preflight::check(flow, heat_duties_w, bound).err();
        self.inputs = Some(current);
        if self.state.issue.as_ref().is_some_and(|i| i.blocking) {
            self.pause();
        }
        true
    }

    pub fn workspace_pending(w: &WorkspaceState) -> bool {
        w.drafts.pending_count() != 0
            || w.flow_plan.pending_count() != 0
            || w.canvas_interaction.pending_edit.is_some()
    }

    /// File dialogs and package selection belong to the caller. Pending object
    /// drafts block scheduling, but never enter the committed model or plan.
    pub fn prepare(&mut self, w: &WorkspaceState, binding: Option<&Binding>) -> Option<Job> {
        self.sync(w, binding);
        if self.state.mode != Mode::Auto || self.state.result.is_some() {
            return None;
        }
        self.prepare_run(w, binding)
    }

    /// Run the committed plan once without enabling automatic scheduling.
    /// An unchanged adopted input may still have an older formal result.
    pub(crate) fn prepare_explicit(
        &mut self,
        w: &WorkspaceState,
        binding: &Binding,
    ) -> Option<Job> {
        self.sync(w, Some(binding));
        if self.state.mode != Mode::Paused || !self.can_resume() {
            return None;
        }
        let job = self.prepare_run(w, Some(binding))?;
        self.state.result = None;
        self.state.result_id = None;
        self.state.failure = None;
        Some(job)
    }

    fn prepare_run(&mut self, w: &WorkspaceState, binding: Option<&Binding>) -> Option<Job> {
        if self.busy()
            || self.state.issue.is_some()
            || self.rejected.is_some()
            || self.drafts.pending_count() != 0
            || Self::workspace_pending(w)
        {
            return None;
        }
        let binding = binding?.clone();
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            return None;
        };
        let ticket = self
            .acceptance
            .prepare(&w.document, w.flow_plan.generation());
        let attempt = Attempt {
            id: ticket.run_id().clone(),
            stopped: Arc::new(AtomicBool::new(false)),
        };
        self.active = Some(Active {
            ticket,
            attempt: attempt.clone(),
        });
        Some(Job {
            attempt,
            binding,
            work: Work::Solve(
                Box::new(w.document.flowsheet.clone()),
                Pr76FlowPlan::acyclic(heat_duties_w.clone()),
            ),
        })
    }

    /// Only the owning host can report that its spawn failed or the worker panicked.
    /// A detached failure cannot change the new document.
    pub fn worker_failed(&mut self, id: &FlowRunId, message: String) {
        if self
            .active
            .as_ref()
            .is_some_and(|a| a.ticket.run_id() == id)
        {
            self.active = None;
            if self.acceptance.revoke_run(id) {
                self.fail(Failure::Worker(message));
            }
        }
    }

    /// A completed solve still needs an independent read of the *current*
    /// binding. Both phases can be cancelled. Only a current load error is
    /// returned to the host, which owns the selection and its diagnostic.
    pub fn collect(
        &mut self,
        w: &WorkspaceState,
        binding: Option<&Binding>,
        completion: Completion,
    ) -> Result<Option<Job>, LoadFailure> {
        if self
            .active
            .as_ref()
            .is_none_or(|a| a.ticket.run_id() != &completion.id)
        {
            return Ok(None);
        }
        // A detached host may still pass the old document with its completion.
        // Draining that slot must not even re-synchronize the replacement.
        if self.pending() != Some(&completion.id) {
            self.active = None;
            return Ok(None);
        }
        self.sync(w, binding);
        let mut active = self.active.take().expect("matching editor job");
        if self.pending() != Some(&completion.id) {
            return Ok(None);
        }
        let Some(binding) = binding else {
            self.acceptance.revoke_run(&completion.id);
            return Ok(None);
        };
        if !completion.verified
            && let Ok(computed) = completion.reply
        {
            let job = Job {
                attempt: active.attempt.clone(),
                binding: binding.clone(),
                work: Work::Verify(computed),
            };
            self.active = Some(active);
            return Ok(Some(job));
        }
        if self
            .acceptance
            .accept(&mut active.ticket, &w.document, w.flow_plan.generation())
            != FlowRunDisposition::Applied
        {
            return Ok(None);
        }
        match completion.reply {
            Ok(Ok(outcome @ Outcome::Acyclic(_))) => {
                self.state.result = Some(outcome);
                self.state.result_id = Some(ResultId::fresh());
            }
            Ok(Ok(Outcome::Cancelled)) => self.pause(),
            Ok(Ok(Outcome::Recycle(_))) => {
                self.fail(Failure::Worker("studio.pr76.unexpected_recycle".into()))
            }
            Ok(Err(error)) => self.fail(Failure::Run(error)),
            Err(reason) => {
                self.rejected = Some(binding.clone());
                self.pause();
                return Err(reason);
            }
        }
        Ok(None)
    }
}
