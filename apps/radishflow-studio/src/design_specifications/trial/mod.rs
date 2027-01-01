//! DS1-B/C. One owner per calculation slot. Start explicitly, execute each job
//! once and return its completion only after that worker has ended. Reconcile
//! live edits with sync(), including while a completion is queued.
mod adoption;
mod evidence;
mod job;

use super::{AuthorizationStage, CheckedDesign, DesignTask, Field, Host, Issue, Reason};
use job::{Reply, SolveInput, Work};
use rf_app::{FlowRunAcceptance, FlowRunDisposition, FlowRunId, FlowRunTicket};
use rf_property_package::PackageLoadError;
use rf_solver::equation_oriented::{EquationFailure, EquationResult};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub use adoption::{
    AdoptionCompletion, AdoptionDiff, AdoptionError, AdoptionOutcome, AdoptionPreview,
    AdoptionReceipt, AdoptionWorker,
};
pub use evidence::{EvidenceError, TrialCandidate};
pub use job::{TrialCompletion, TrialJob, TrialPhase, TrialStep, TrialWorker};

impl TrialStep {
    fn authorization(&self) -> AuthorizationStage {
        match self.phase {
            TrialPhase::Load | TrialPhase::Preview | TrialPhase::Confirm => {
                AuthorizationStage::BeforeStart
            }
            TrialPhase::Solve | TrialPhase::VerifyPackage => AuthorizationStage::Started,
        }
    }
}

type Computation = Result<Box<EquationResult>, Box<EquationFailure>>;

#[derive(Debug)]
pub enum TrialFailure {
    Package(Box<PackageLoadError>),
    PackageChanged,
    Worker(String),
    Equation(Box<EquationFailure>),
    Evidence(EvidenceError),
}

/// The session owns the only qualified report. No cloned report or projection
/// can confer a right to adopt a value.
#[derive(Debug)]
pub struct TrialReport {
    step: TrialStep,
    checked: CheckedDesign,
    outcome: Result<TrialCandidate, TrialFailure>,
    open_preview: Option<FlowRunId>,
}

impl TrialReport {
    pub fn step(&self) -> &TrialStep {
        &self.step
    }
    pub fn checked(&self) -> &CheckedDesign {
        &self.checked
    }
    pub fn outcome(&self) -> Result<&TrialCandidate, &TrialFailure> {
        self.outcome.as_ref()
    }
}

struct Active {
    ticket: FlowRunTicket,
    step: TrialStep,
    stop: Arc<AtomicBool>,
    checked: CheckedDesign,
    computed: Option<Computation>,
}

impl Active {
    fn job(&mut self, phase: TrialPhase, work: Work) -> TrialJob {
        self.step.phase = phase;
        TrialJob {
            step: self.step.clone(),
            stop: self.stop.clone(),
            work,
        }
    }

    fn load(&mut self, phase: TrialPhase, id: &str) -> TrialJob {
        self.job(phase, Work::Load(id.into()))
    }
}

#[must_use = "execute the next job or read the settled report"]
pub enum Collection {
    Next(TrialJob),
    Settled,
    Discarded,
}

pub struct TrialSession {
    acceptance: FlowRunAcceptance,
    active: Option<Active>,
    adoption: Option<adoption::Pending>,
    report: Option<TrialReport>,
}

impl Default for TrialSession {
    fn default() -> Self {
        Self {
            acceptance: FlowRunAcceptance::new_session(),
            active: None,
            adoption: None,
            report: None,
        }
    }
}

impl Drop for TrialSession {
    fn drop(&mut self) {
        self.invalidate();
    }
}

impl TrialSession {
    pub(super) fn settled(&self) -> Option<&TrialReport> {
        self.report.as_ref()
    }

    pub fn pending(&self) -> Option<&TrialStep> {
        self.active
            .as_ref()
            .map(|a| &a.step)
            .or_else(|| self.adoption.as_ref().map(|a| &a.step))
    }

    pub fn cancelling(&self) -> bool {
        self.pending().is_some() && self.acceptance.pending().is_none()
    }

    pub fn start(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
        checked: CheckedDesign,
    ) -> Result<TrialJob, Issue> {
        if self.pending().is_some() {
            return Err(Issue::new(Field::Workspace, Reason::Busy));
        }
        self.report = None;
        let basis = checked.checked_basis(task, host, AuthorizationStage::BeforeStart)?;
        let w = &host.app.workspace;
        let ticket = self
            .acceptance
            .prepare(&w.document, w.flow_plan.generation());
        let step = TrialStep {
            run: ticket.run_id().clone(),
            phase: TrialPhase::Load,
        };
        let active = self.active.insert(Active {
            ticket,
            step,
            stop: Arc::new(AtomicBool::new(false)),
            checked,
            computed: None,
        });
        Ok(active.load(TrialPhase::Load, &basis.descriptor().manifest.package_id))
    }

    pub fn cancel(&mut self, id: &FlowRunId) -> bool {
        if !self.acceptance.revoke_run(id) {
            return false;
        }
        if let Some(active) = &self.active {
            active.stop.store(true, Ordering::Release);
        }
        if let Some(check) = &self.adoption {
            check.stop.store(true, Ordering::Release);
        }
        true
    }

    /// Detach on close or rebind. Keep the slot reserved until the host joins
    /// the worker and collects its completion, even after cancellation.
    pub fn invalidate(&mut self) {
        self.report = None;
        if let Some(id) = self.acceptance.pending().cloned() {
            self.cancel(&id);
        }
    }

    /// Changes observed during a run are terminal even if later reverted.
    pub fn sync(&mut self, task: &DesignTask, host: Host<'_>) -> Result<(), Issue> {
        let checked = self
            .active
            .as_ref()
            .map(|a| (&a.checked, &a.step))
            .or_else(|| self.report.as_ref().map(|r| (&r.checked, &r.step)));
        if let Some((checked, step)) = checked
            && let Err(issue) = checked.checked_basis(task, host, step.authorization())
        {
            self.invalidate();
            return Err(issue);
        }
        Ok(())
    }

    pub fn review(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
    ) -> Result<Option<&TrialReport>, Issue> {
        self.sync(task, host)?;
        Ok(self.report.as_ref())
    }

    pub fn collect(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
        completion: TrialCompletion,
    ) -> Result<Collection, Issue> {
        if self.active.as_ref().map(|active| &active.step) != Some(&completion.step) {
            return Ok(Collection::Discarded);
        }
        let mut active = self.active.take().expect("matching pending step");
        let id = active.step.run_id();
        if self.acceptance.pending() != Some(id) {
            return Ok(Collection::Discarded);
        }
        let basis = active
            .checked
            .checked_basis(task, host, active.step.authorization())
            .inspect_err(|_| {
                self.acceptance.revoke_run(id);
            })?;
        let outcome = match completion.reply {
            Reply::Cancelled => {
                self.acceptance.revoke_run(id);
                return Ok(Collection::Discarded);
            }
            Reply::Failure(reason) => Err(reason),
            Reply::Loaded(context)
                if context.descriptor() != basis.descriptor()
                    || context.provenance() != basis.provenance() =>
            {
                Err(TrialFailure::PackageChanged)
            }
            Reply::Loaded(context) if active.step.phase == TrialPhase::Load => {
                // Only authorize the numerical phase after the actual package
                // is known and the owning host has supplied fresh live facts.
                let work = Work::Solve(Box::new(SolveInput {
                    flow: active.checked.inputs.flow.clone(),
                    options: active.checked.options().clone(),
                    context: *context,
                }));
                let job = active.job(TrialPhase::Solve, work);
                self.active = Some(active);
                return Ok(Collection::Next(job));
            }
            Reply::Computed(result) => {
                // Never expose even a numerical failure before the second load.
                active.computed = Some(result);
                let job = active.load(
                    TrialPhase::VerifyPackage,
                    &basis.descriptor().manifest.package_id,
                );
                self.active = Some(active);
                return Ok(Collection::Next(job));
            }
            Reply::Loaded(context) => {
                match active
                    .computed
                    .take()
                    .expect("verification follows a solve")
                {
                    Err(failure) => Err(TrialFailure::Equation(failure)),
                    Ok(result) => evidence::validate(&active.checked, result, &context)
                        .map_err(TrialFailure::Evidence),
                }
            }
        };
        let w = &host.app.workspace;
        if self
            .acceptance
            .accept(&mut active.ticket, &w.document, w.flow_plan.generation())
            != FlowRunDisposition::Applied
        {
            self.acceptance.revoke();
            return Ok(Collection::Discarded);
        }
        self.report = Some(TrialReport {
            step: active.step,
            checked: active.checked,
            outcome,
            open_preview: None,
        });
        Ok(Collection::Settled)
    }
}

#[cfg(test)]
mod tests;
