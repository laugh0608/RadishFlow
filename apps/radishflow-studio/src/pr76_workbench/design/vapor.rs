//! Blocking trial and shared reviews. Only the owning project can turn a replayed
//! solution into a one-shot plan edit. No trial results enter the session.
use super::*;
use crate::{
    WorkspaceSolveProgress,
    design_specifications::heater::{
        HeaterOutlet,
        trial::TrialPhase,
        vapor::{CheckedVapor, VaporCandidate, VaporError, VaporGoal, VaporTask},
    },
};
use HeaterActionError::{Ineligible, Stale};
use rf_app::{FlowRunAcceptance, FlowRunDisposition, FlowRunId};
use std::ops::ControlFlow;

#[derive(Debug, Clone, PartialEq)]
pub struct VaporDifference {
    pub trial: FlowRunId,
    pub product: HeaterOutlet,
    pub goal: VaporGoal,
    pub actual_mol_s: f64,
    pub before_w: f64,
    pub after_w: f64,
    pub bounds_w: (f64, f64),
    pub outlet_pressure_pa: Option<f64>,
}

impl VaporDifference {
    fn edit(&self) -> adoption::DutyEdit<'_> {
        adoption::DutyEdit {
            trial: &self.trial,
            product: &self.product,
            before_w: self.before_w,
            after_w: self.after_w,
            outlet_pressure_pa: self.outlet_pressure_pa,
            goal: forward::Goal::Vapor(self.goal.clone()),
        }
    }
}

#[derive(Debug)]
pub struct VaporPreview {
    id: String,
    difference: VaporDifference,
    checkpoint: ProjectDepartureCheckpoint,
}

impl VaporPreview {
    pub fn difference(&self) -> &VaporDifference {
        &self.difference
    }
}

impl Workbench {
    /// A temperature dialog owns its existing draft, candidate and preview.
    pub(crate) fn vapor_context(&self) -> Result<HeaterContext<'_>, HeaterIssue> {
        if self.heater_dialog.is_some() {
            return Err(HeaterIssue::PendingReview);
        }
        self.heater_context()
    }

    /// Each probe starts with a Duty checkpoint, including the fresh replay.
    pub fn run_vapor_trial(
        &mut self,
        task: &VaporTask,
        checked: CheckedVapor,
        progress: impl FnMut(TrialPhase, Option<WorkspaceSolveProgress>) -> ControlFlow<()>,
    ) -> Result<FlowRunId, VaporError> {
        let invalid = VaporError::Ineligible;
        if self.worker.is_some() {
            return Err(invalid(HeaterIssue::Busy));
        }
        checked.recheck(task, self).map_err(invalid)?;
        if let Some(p) = &mut self.project {
            p.clear_heater_review();
        }
        let source = Source::capture(self).map_err(invalid)?;
        let w = self.design_workspace().map_err(invalid)?;
        let mut acceptance = FlowRunAcceptance::new_session();
        let mut ticket = acceptance.prepare(&w.document, w.flow_plan.generation());
        let run = ticket.run_id().clone();
        let candidate = std::sync::Arc::new(checked).compute(
            run.clone(),
            || source.load(),
            progress,
            |_| {},
        )?;
        candidate.checked().recheck(task, self).map_err(invalid)?;
        let stale = || invalid(HeaterIssue::Changed);
        let p = self.project.as_mut().ok_or_else(stale)?;
        let w = &p.app.workspace;
        if acceptance.accept(&mut ticket, &w.document, w.flow_plan.generation())
            != FlowRunDisposition::Applied
        {
            return Err(stale());
        }
        p.heater.vapor = Some(Box::new(candidate));
        Ok(run)
    }

    pub fn vapor_candidate(&self, task: &VaporTask, trial: &FlowRunId) -> Option<&VaporCandidate> {
        let candidate = self.project.as_ref()?.heater.vapor.as_deref()?;
        (candidate.run_id() == trial && candidate.checked().recheck(task, self).is_ok())
            .then_some(candidate)
    }

    fn vapor_difference(
        &mut self,
        task: &VaporTask,
        trial: &FlowRunId,
    ) -> Result<VaporDifference, HeaterActionError> {
        let p = self.project.as_ref().ok_or(Stale)?;
        let candidate = p
            .heater
            .vapor
            .as_deref()
            .filter(|v| v.run_id() == trial)
            .ok_or(Stale)?;
        let checked = candidate.checked();
        let difference = || {
            checked.recheck(task, self).map_err(Ineligible)?;
            let fresh = Source::capture(self)
                .map_err(Ineligible)?
                .load()
                .map_err(|e| HeaterActionError::Package(Box::new(e)))?;
            if fresh.provenance() != candidate.provenance() {
                return Err(Stale);
            }
            checked.recheck(task, self).map_err(Ineligible)?;
            let product = checked.product();
            let heater = p
                .app
                .workspace
                .document
                .flowsheet
                .units
                .get(&product.unit)
                .filter(|u| u.parameters.outlet_temperature_k.is_none())
                .ok_or(Stale)?;
            Ok(VaporDifference {
                trial: trial.clone(),
                product: product.clone(),
                goal: checked.goal().clone(),
                actual_mol_s: candidate.actual_mol_s,
                before_w: checked.original_duty_w(),
                after_w: candidate.duty_w(),
                bounds_w: checked.bounds_w(),
                outlet_pressure_pa: heater.parameters.outlet_pressure_pa,
            })
        };
        difference().inspect_err(|_| {
            if let Some(p) = self.project.as_mut() {
                p.clear_heater_review();
            }
        })
    }

    pub fn preview_vapor(
        &mut self,
        task: &VaporTask,
        trial: &FlowRunId,
    ) -> Result<VaporPreview, HeaterActionError> {
        self.sync();
        let difference = self.vapor_difference(task, trial)?;
        let p = self.project.as_mut().ok_or(Stale)?;
        let checkpoint = p.app.workspace.project_departure_checkpoint();
        p.stage_duty(&difference.edit(), &checkpoint)?;
        let id = token();
        p.heater.preview = Some(id.clone());
        Ok(VaporPreview {
            id,
            difference,
            checkpoint,
        })
    }

    pub fn dismiss_vapor_preview(&mut self, preview: &VaporPreview) -> bool {
        self.project
            .as_mut()
            .and_then(|p| p.heater.preview.take_if(|id| *id == preview.id))
            .is_some()
    }

    pub fn adopt_vapor(
        &mut self,
        task: &VaporTask,
        preview: &VaporPreview,
    ) -> Result<VaporDifference, HeaterActionError> {
        self.sync();
        if !self.dismiss_vapor_preview(preview) {
            return Err(Stale);
        }
        let difference = self.vapor_difference(task, &preview.difference.trial)?;
        if difference != preview.difference {
            return Err(Stale);
        }
        self.apply_duty(difference.edit(), &preview.checkpoint)?;
        Ok(difference)
    }
}
