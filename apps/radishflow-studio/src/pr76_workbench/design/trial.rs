//! Blocking, headless entry point. The exclusive borrow spans load through
//! acceptance. There is no second host scheduler or shared formal run ticket.
use super::*;
use crate::{
    WorkspaceSolveProgress,
    design_specifications::heater::{
        CheckedHeater, HeaterTask,
        trial::{HeaterCandidate, TrialError, TrialPhase},
    },
    pr76_edit_session::binding::LoadFailure,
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
        if let Some(p) = &mut self.project {
            p.heater_candidate = None;
        }
        checked
            .recheck(task, self)
            .map_err(TrialError::Ineligible)?;
        let host = self.heater_context().map_err(TrialError::Ineligible)?;
        let stale = || TrialError::Ineligible(HeaterIssue::Changed);
        let bundle = self
            .project
            .as_ref()
            .and_then(|p| p.basis.bundle.as_ref())
            .ok_or_else(stale)?;
        let mut acceptance = FlowRunAcceptance::new_session();
        let mut ticket = acceptance.prepare(
            &host.workspace.document,
            host.workspace.flow_plan.generation(),
        );
        let run = ticket.run_id().clone();
        let load = || {
            if bundle.check_package_files()? != *host.binding.package().files() {
                return Err(files::load_error(LoadFailure::Changed));
            }
            host.binding.load().map_err(files::load_error)
        };
        let candidate = checked.compute(run.clone(), load, progress)?;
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
        p.heater_candidate = Some(Box::new(candidate));
        Ok(run)
    }

    /// Reading a candidate checks live in-memory authority without touching
    /// files. Future preview and adoption must independently reopen both files.
    pub fn heater_candidate(&self, task: &HeaterTask, id: &FlowRunId) -> Option<&HeaterCandidate> {
        let candidate = self.project.as_ref()?.heater_candidate.as_deref()?;
        if candidate.run_id() != id || candidate.checked().recheck(task, self).is_err() {
            return None;
        }
        Some(candidate)
    }
}
