use super::{ForwardCheck, ForwardError, Host, Stage, StartPlan, composition_row};
use crate::{
    design_specifications::{AddedScales, DesignTask, Field, Issue, Reason, alpha},
    flow_plan_actions::{FlowPlanActionReceipt, execute_flow_plan_action},
};
use rf_solver::equation_oriented::{ProductTarget, VariableBinding};
use rf_ui::{
    AppState,
    flow_plan::{FlowPlanCommand, FlowPlanConfiguration, FlowPlanEditContext},
};
use std::sync::Arc;

#[derive(Debug)]
pub enum Restoration {
    Retained(StartPlan),
    RemovedComposition {
        write: FlowPlanActionReceipt,
        removed_scales: Option<AddedScales>,
    },
}

fn invalid_plan() -> ForwardError {
    ForwardError::Ineligible(Issue::new(Field::Plan, Reason::InvalidPlan))
}

impl ForwardCheck {
    /// Explicitly finish the inverse draft. The caller can retire the draft
    /// after success. Neither path starts a solve or touches the saved plan.
    pub fn restore(
        &mut self,
        task: &DesignTask,
        host: Host<'_, &mut AppState>,
    ) -> Result<Restoration, ForwardError> {
        let Stage::Adopted(generation) = &self.stage else {
            return Err(ForwardError::WrongStage);
        };
        if !generation.ptr_eq(&Arc::downgrade(&task.generation)) {
            return Err(ForwardError::Ineligible(Issue::new(
                Field::Workspace,
                Reason::Changed,
            )));
        }
        self.before_action(host.read())?;
        let restoration = match self.start {
            StartPlan::ForwardModular | StartPlan::ForwardEquation => {
                self.binding
                    .plan
                    .validate_for(&self.binding.flow)
                    .map_err(|e| ForwardError::Plan(Box::new(e)))?;
                Restoration::Retained(self.start)
            }
            StartPlan::AppliedComposition => self.remove_composition(host)?,
        };
        self.stage = Stage::Ready;
        Ok(restoration)
    }

    fn remove_composition(
        &mut self,
        host: Host<'_, &mut AppState>,
    ) -> Result<Restoration, ForwardError> {
        // Clone the actual applied settings. Both its target value and release
        // interval may differ from the settings used for the accepted trial.
        let FlowPlanConfiguration::EquationOriented(mut options) = self.binding.plan.clone() else {
            return Err(invalid_plan());
        };
        let (Some(ProductTarget::MoleFraction(target)), Some(release)) =
            (options.target.take(), options.released.take())
        else {
            return Err(invalid_plan());
        };
        if target.source != self.target.source
            || target.component != self.target.component
            || release.binding != alpha()
        {
            return Err(invalid_plan());
        }
        let removed_scales = if let Some(scales) = &mut options.scales {
            Some(AddedScales {
                parameter: scales
                    .variables
                    .remove(&VariableBinding::Parameter(release.binding))
                    .ok_or_else(invalid_plan)?,
                composition_row_mol_s: scales
                    .equations
                    .remove(&composition_row(&target))
                    .ok_or_else(invalid_plan)?,
            })
        } else {
            None
        };
        if options.requires_product_composition() {
            return Err(invalid_plan());
        }
        let next = FlowPlanConfiguration::EquationOriented(options);
        next.validate_for(&self.binding.flow)
            .map_err(|e| ForwardError::Plan(Box::new(e)))?;
        let expected = FlowPlanEditContext::capture(&host.app.workspace);
        let write = execute_flow_plan_action(
            host.app,
            host.access,
            &expected,
            FlowPlanCommand::Apply(next),
        )
        .map_err(|e| ForwardError::Plan(Box::new(e)))?;
        // Pending edits were rejected above. A clean editor for the old plan
        // would otherwise become an unintended draft against the new plan.
        host.app.workspace.flow_plan.discard_draft();
        self.binding = super::Binding::capture(host.app);
        Ok(Restoration::RemovedComposition {
            write,
            removed_scales,
        })
    }
}
