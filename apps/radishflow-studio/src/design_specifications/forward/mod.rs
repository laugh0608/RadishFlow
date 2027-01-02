//! DS1-D. Adoption, return to the forward plan and manual execution are
//! distinct actions. Only a successful adoption can create this continuation.
mod evidence;
mod execution;
mod plan;

use super::{
    CheckedDesign, DesignBasis, Field, Host, Issue, Reason, StartPlan, basis, trial::AdoptionDiff,
};
use crate::{
    FlowResultReview, StudioRunSubmission, WorkspaceRunSummary,
    workspace_run_owner::RunAuthorization,
};
use rf_model::Flowsheet;
use rf_solver::equation_oriented::{EquationBinding, ProductMoleFractionTarget};
use rf_types::RfError;
use rf_ui::{
    AppState, FlowExecutionQualification, FlowRunId, SimulationMode,
    flow_plan::{FlowPlanConfiguration, FlowPlanGeneration},
};
use std::sync::Arc;

pub use evidence::{ForwardReview, ProductBalance, TargetComparison};
pub use plan::Restoration;

#[derive(Debug)]
pub enum ForwardError {
    WrongStage,
    WrongRun,
    Ineligible(Issue),
    Plan(Box<RfError>),
    Execution(Box<RfError>),
    Submission(Box<StudioRunSubmission>),
}

#[derive(Debug)]
enum Stage {
    Adopted(std::sync::Weak<()>),
    Ready,
    Running(FlowRunId),
    Settled(Box<WorkspaceRunSummary>),
}

#[derive(Debug)]
struct Binding {
    qualification: FlowExecutionQualification,
    draft: FlowPlanGeneration,
    plan: FlowPlanConfiguration,
    flow: Flowsheet,
    result: FlowResultReview,
}

impl Binding {
    fn capture(app: &AppState) -> Self {
        let w = &app.workspace;
        Self {
            qualification: w.flow_execution_qualification(),
            draft: w.flow_plan.draft_generation().clone(),
            plan: w.flow_plan.current().clone(),
            flow: w.document.flowsheet.clone(),
            result: FlowResultReview::capture(w),
        }
    }
}

/// Session only. No trial readings are carried into the forward comparison.
#[derive(Debug)]
pub struct ForwardCheck {
    stage: Stage,
    binding: Binding,
    package: Arc<()>,
    authorization: RunAuthorization,
    invalid: Option<Issue>,
    start: StartPlan,
    trial_id: FlowRunId,
    alpha: f64,
    target: ProductMoleFractionTarget,
    scale_mol_s: f64,
}

fn composition_row(target: &ProductMoleFractionTarget) -> EquationBinding {
    EquationBinding::ProductMoleFraction {
        source: target.source.clone(),
        component: target.component.clone(),
    }
}

impl ForwardCheck {
    pub(super) fn after_adoption(
        app: &AppState,
        checked: CheckedDesign,
        diff: &AdoptionDiff,
    ) -> Self {
        let target = diff.target.target.clone();
        // The trial's validated composition row disappears from a forward plan.
        // Preserve its scale so the two residuals use the original tolerances.
        let scale_mol_s = checked.options().scales.as_ref().map_or_else(
            || checked.fresh_total_mol_s(),
            |s| s.equations[&composition_row(&target)],
        );
        Self {
            stage: Stage::Adopted(checked.inputs.task),
            binding: Binding::capture(app),
            package: checked.package,
            authorization: checked.authorization,
            invalid: None,
            start: diff.start_plan,
            trial_id: diff.trial_id.clone(),
            alpha: diff.proposed,
            target,
            scale_mol_s,
        }
    }

    pub fn target(&self) -> &ProductMoleFractionTarget {
        &self.target
    }

    pub fn trial_id(&self) -> &FlowRunId {
        &self.trial_id
    }

    pub fn adopted_alpha(&self) -> f64 {
        self.alpha
    }

    pub fn pending(&self) -> Option<&FlowRunId> {
        match &self.stage {
            Stage::Running(id) => Some(id),
            _ => None,
        }
    }

    fn live<'a>(&self, host: Host<'a>) -> Result<&'a DesignBasis, Issue> {
        if let Some(issue) = &self.invalid {
            return Err(issue.clone());
        }
        host.available(self.pending())?;
        let w = &host.app.workspace;
        let b = &self.binding;
        let current = w.flow_execution_qualification();
        // Revoking a pending ticket rotates its acceptance epoch. Preserve
        // the exact pre-cancel qualification for matching the terminal receipt.
        let revoked = self.pending().is_some()
            && w.pending_flow_run().is_none()
            && b.qualification.same_input(&current);
        if (!revoked && b.qualification != current)
            || &b.draft != w.flow_plan.draft_generation()
            || &b.plan != w.flow_plan.current()
            || b.flow != w.document.flowsheet
            || b.result != FlowResultReview::capture(w)
            || w.solve_session.mode != SimulationMode::Hold
        {
            return Err(Issue::new(Field::Workspace, Reason::Changed));
        }
        let basis = host.live_basis()?;
        if !Arc::ptr_eq(&self.package, &basis.generation) {
            return Err(Issue::new(Field::Package, Reason::Changed));
        }
        self.authorization
            .check_revocation(host.app)
            .map_err(basis::authorization_issue)?;
        Ok(basis)
    }

    /// Reconcile edits while idle. During an active run use poll so that a
    /// revoked worker is drained even if its final reply was already queued.
    pub fn sync(&mut self, host: Host<'_>) -> Result<(), Issue> {
        self.live(host)
            .map(|_| ())
            .inspect_err(|issue| self.invalid = Some(issue.clone()))
    }

    fn before_action<'a>(&mut self, host: Host<'a>) -> Result<&'a DesignBasis, ForwardError> {
        let basis = self.live(host).map_err(|issue| {
            self.invalid = Some(issue.clone());
            ForwardError::Ineligible(issue)
        })?;
        self.authorization
            .allow_start(host.app, host.now)
            .map_err(basis::authorization_issue)
            .map_err(ForwardError::Ineligible)?;
        Ok(basis)
    }
}
