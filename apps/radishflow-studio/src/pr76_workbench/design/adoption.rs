//! Review the exact SI change twice. Only the project can publish it.
use super::*;
use crate::design_specifications::heater::{HeaterOutlet, HeaterTask, trial::HeaterCandidate};
use rf_app::FlowRunId;
use rf_ui::{flow_plan::FlowPlanConfiguration, pr76_edit::Specification};

#[derive(Debug)]
pub enum HeaterActionError {
    Stale,
    Ineligible(HeaterIssue),
    Package(Box<Diagnostic>),
    Write(Box<Diagnostic>),
    Worker(Box<Diagnostic>),
}

use HeaterActionError::{Ineligible, Stale};

/// Readouts are not write arguments. Only an opaque, current review is accepted.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaterDifference {
    pub trial: FlowRunId,
    pub product: HeaterOutlet,
    pub before_w: f64,
    pub after_w: f64,
    pub bounds_w: (f64, f64),
    pub target_k: f64,
    pub actual_k: f64,
    pub residual_k: f64,
    pub outlet_pressure_pa: Option<f64>,
}

pub(super) struct DutyEdit<'a> {
    pub trial: &'a FlowRunId,
    pub product: &'a HeaterOutlet,
    pub before_w: f64,
    pub after_w: f64,
    pub outlet_pressure_pa: Option<f64>,
    pub goal: forward::Goal,
}

impl HeaterDifference {
    fn edit(&self) -> DutyEdit<'_> {
        DutyEdit {
            trial: &self.trial,
            product: &self.product,
            before_w: self.before_w,
            after_w: self.after_w,
            outlet_pressure_pa: self.outlet_pressure_pa,
            goal: forward::Goal::Temperature(self.target_k),
        }
    }

    pub fn delta_w(&self) -> f64 {
        self.after_w - self.before_w
    }

    pub fn margins_w(&self) -> (f64, f64) {
        (
            self.after_w - self.bounds_w.0,
            self.bounds_w.1 - self.after_w,
        )
    }

    pub fn changes_plan(&self) -> bool {
        self.before_w != self.after_w
    }
}

#[derive(Debug)]
pub struct HeaterPreview {
    id: String,
    difference: HeaterDifference,
    checkpoint: ProjectDepartureCheckpoint,
}

impl HeaterPreview {
    pub fn difference(&self) -> &HeaterDifference {
        &self.difference
    }
}

impl Project {
    pub(super) fn stage_duty(
        &self,
        diff: &DutyEdit<'_>,
        checkpoint: &ProjectDepartureCheckpoint,
    ) -> Result<AppState, HeaterActionError> {
        let mut next = self.app.clone();
        let unit = &diff.product.unit;
        let changed = next
            .apply_pr76_specification(
                checkpoint,
                unit,
                Specification::Heater {
                    outlet_temperature_k: None,
                    heat_duty_w: Some(diff.after_w),
                    outlet_pressure_pa: diff.outlet_pressure_pa,
                },
                SystemTime::now(),
            )
            .map_err(|e| HeaterActionError::Write(Box::new(Diagnostic::input(e))))?;
        let w = &self.app.workspace;
        let mut expected = w.flow_plan.current().clone();
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = &mut expected else {
            return Err(Stale);
        };
        if heat_duties_w.insert(unit.clone(), diff.after_w) != Some(diff.before_w)
            || changed != (diff.before_w != diff.after_w)
            || next.workspace.document.flowsheet != w.document.flowsheet
            || next.workspace.document.revision != w.document.revision
            || next.workspace.flow_plan.current() != &expected
            || next.workspace.command_history.cursor
                != w.command_history.cursor + usize::from(changed)
        {
            return Err(Stale);
        }
        self.check_model(&next)
            .map_err(|e| HeaterActionError::Write(Box::new(e)))?;
        Ok(next)
    }
}

impl Workbench {
    fn checked_difference(
        &self,
        task: &HeaterTask,
        trial: &FlowRunId,
    ) -> Result<HeaterDifference, HeaterActionError> {
        let p = self.project.as_ref().ok_or(Stale)?;
        let candidate: &HeaterCandidate = p
            .heater
            .candidate
            .as_deref()
            .filter(|c| c.run_id() == trial)
            .ok_or(Stale)?;
        let checked = candidate.checked();
        checked.recheck(task, self).map_err(Ineligible)?;
        let loaded = Source::capture(self)
            .map_err(Ineligible)?
            .load()
            .map_err(|e| HeaterActionError::Package(Box::new(e)))?;
        if loaded.provenance() != candidate.provenance() {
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
            .ok_or(Stale)?;
        if heater.parameters.outlet_temperature_k.is_some() {
            return Err(Stale);
        }
        Ok(HeaterDifference {
            trial: trial.clone(),
            product: product.clone(),
            before_w: checked.original_duty_w(),
            after_w: candidate.duty_w(),
            bounds_w: checked.bounds_w(),
            target_k: checked.target_k(),
            actual_k: candidate.by_duty().temperature_k,
            residual_k: candidate.residual_k(),
            outlet_pressure_pa: heater.parameters.outlet_pressure_pa,
        })
    }

    pub fn preview_heater(
        &mut self,
        task: &HeaterTask,
        trial: &FlowRunId,
    ) -> Result<HeaterPreview, HeaterActionError> {
        self.sync();
        let difference = self.checked_difference(task, trial).inspect_err(|_| {
            self.revoke_heater_candidate(trial);
        })?;
        let p = self.project.as_mut().ok_or(Stale)?;
        let checkpoint = p.app.workspace.project_departure_checkpoint();
        p.stage_duty(&difference.edit(), &checkpoint)?;
        let id = token();
        p.heater.preview = Some(id.clone());
        Ok(HeaterPreview {
            id,
            difference,
            checkpoint,
        })
    }

    fn revoke_heater_candidate(&mut self, id: &FlowRunId) {
        if let Some(p) = &mut self.project
            && p.heater
                .candidate
                .as_ref()
                .is_some_and(|c| c.run_id() == id)
        {
            p.clear_heater_review();
        }
    }

    pub fn dismiss_heater_preview(&mut self, preview: &HeaterPreview) -> bool {
        let Some(p) = &mut self.project else {
            return false;
        };
        p.heater.preview.take_if(|id| *id == preview.id).is_some()
    }

    pub fn adopt_heater(
        &mut self,
        task: &HeaterTask,
        preview: &HeaterPreview,
    ) -> Result<HeaterDifference, HeaterActionError> {
        self.sync();
        if !self.dismiss_heater_preview(preview) {
            return Err(Stale);
        }
        let trial = &preview.difference.trial;
        let difference = self.checked_difference(task, trial).inspect_err(|_| {
            self.revoke_heater_candidate(trial);
        })?;
        if difference != preview.difference {
            return Err(Stale);
        }
        self.apply_duty(difference.edit(), &preview.checkpoint)?;
        Ok(difference)
    }

    pub(super) fn apply_duty(
        &mut self,
        edit: DutyEdit<'_>,
        checkpoint: &ProjectDepartureCheckpoint,
    ) -> Result<(), HeaterActionError> {
        let p = self.project.as_mut().ok_or(Stale)?;
        let next = p.stage_duty(&edit, checkpoint)?;
        if edit.before_w != edit.after_w {
            p.truncate_positions(p.app.workspace.command_history.cursor);
            p.app = next;
            p.changed();
            self.session.drafts = Default::default();
            self.editing = Editing::default();
        } else {
            p.clear_heater_review();
        }
        self.session.pause();
        self.sync();
        let p = self.project.as_mut().expect("applied project");
        p.heater.forward = Some(forward::Forward::adopted(p, edit));
        Ok(())
    }
}
