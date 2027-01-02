//! Blocking, headless entry point. The exclusive borrow spans load through
//! acceptance. There is no second host scheduler or shared formal run ticket.
use super::*;
use crate::{
    WorkspaceSolveProgress,
    design_specifications::heater::{
        CheckedHeater, HeaterTask,
        trial::{HeaterCandidate, TrialError, TrialPhase},
    },
};
use rf_app::{FlowRunAcceptance, FlowRunDisposition, FlowRunId};
use std::ops::ControlFlow;

impl Workbench {
    /// Consumes a successful preflight. Each phase begins with a None
    /// checkpoint; returning Break also cancels at solver checkpoints.
    pub fn run_heater_trial(
        &mut self,
        task: &HeaterTask,
        checked: CheckedHeater,
        progress: impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
    ) -> Result<FlowRunId, TrialError> {
        if self.worker.is_some() {
            return Err(TrialError::Ineligible(HeaterIssue::Busy));
        }
        if let Some(p) = &mut self.project {
            p.clear_heater_review();
        }
        checked
            .recheck(task, self)
            .map_err(TrialError::Ineligible)?;
        let host = self.heater_context().map_err(TrialError::Ineligible)?;
        let stale = || TrialError::Ineligible(HeaterIssue::Changed);
        let source = Source::capture(self).map_err(TrialError::Ineligible)?;
        let mut acceptance = FlowRunAcceptance::new_session();
        let mut ticket = acceptance.prepare(
            &host.workspace.document,
            host.workspace.flow_plan.generation(),
        );
        let run = ticket.run_id().clone();
        let candidate =
            std::sync::Arc::new(checked).compute(run.clone(), || source.load(), progress)?;
        candidate
            .checked()
            .recheck(task, self)
            .map_err(TrialError::Ineligible)?;
        let p = self.project.as_mut().ok_or_else(stale)?;
        let w = &p.app.workspace;
        if acceptance.accept(&mut ticket, &w.document, w.flow_plan.generation())
            != FlowRunDisposition::Applied
        {
            return Err(stale());
        }
        p.heater.candidate = Some(Box::new(candidate));
        Ok(run)
    }

    /// Reading a candidate checks live in-memory authority without touching
    /// files. Preview and adoption independently reopen both files.
    pub fn heater_candidate(&self, task: &HeaterTask, id: &FlowRunId) -> Option<&HeaterCandidate> {
        let candidate = self.project.as_ref()?.heater.candidate.as_deref()?;
        if candidate.run_id() != id || candidate.checked().recheck(task, self).is_err() {
            return None;
        }
        Some(candidate)
    }
}
