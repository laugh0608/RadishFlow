//! Session-local QS3 task and isolated trials. Only explicit adoption can write
//! a single input. No trial publishes a workspace result or changes the plan.
mod basis;
pub mod desktop;
pub mod forward;
mod model;
mod task;
#[cfg(test)]
mod tests;
pub mod trial;

pub use basis::DesignBasis;
pub use task::{
    AddedScales, CompositionInput, DesignTask, ProductReference, Settings, Strategy, alpha,
};

use crate::{
    FlowResultReview, flow_actions::FlowEditAccess, workspace_run_owner::RunAuthorization,
};
use rf_model::Flowsheet;
use rf_solver::equation_oriented::{EquationFailureKind, EquationOptions};
use rf_types::RfError;
use rf_ui::{
    AppState, FlowExecutionQualification,
    flow_plan::{FlowPlanConfiguration, FlowPlanGeneration},
};
use std::{sync::Arc, time::SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Workspace,
    Plan,
    Model,
    Topology,
    Package,
    Authorization,
    ForwardResult,
    Product,
    Component,
    TargetValue,
    Release,
    Lower,
    Upper,
    Iterations,
    Scales,
    Strategy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    ReadOnly,
    Busy,
    PendingInputs,
    PendingPlan,
    PendingCanvas,
    Changed,
    UnsupportedModel,
    UnsupportedTopology,
    IncompleteInputs,
    InvalidPlan,
    ConflictingSpecification,
    MissingPackage,
    IncompatiblePackage,
    Expired,
    AccessDenied,
    NoCurrentForwardResult,
    InvalidProducer,
    UnsupportedComponent,
    MissingTarget,
    InvalidNumber,
    WrongUnit,
    OutsideFraction,
    UnorderedInterval,
    InvalidIterationLimit,
    InvalidRelease,
    NoCompositionEffect,
    UndefinedComposition,
    IncompatibleModularScales,
    RequireAddedScales,
    UnexpectedScales,
    InvalidScales,
    Assembly(EquationFailureKind),
    MissingOuterSearch,
    RequiresFixedSplit,
    MissingMixedAssembly,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub field: Field,
    pub reason: Reason,
    /// Preserve native object identities and diagnostics for drill-down.
    pub detail: Option<Box<Detail>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Detail {
    Modeling(crate::StudioModelingRunBlocker),
    Core(RfError),
}

impl Issue {
    fn new(field: Field, reason: Reason) -> Self {
        Self {
            field,
            reason,
            detail: None,
        }
    }

    fn caused_by(mut self, error: RfError) -> Self {
        self.detail = Some(Box::new(Detail::Core(error)));
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPlan {
    ForwardModular,
    ForwardEquation,
    AppliedComposition,
}

#[derive(Debug)]
pub struct CheckedDesign {
    qualification: FlowExecutionQualification,
    draft_generation: FlowPlanGeneration,
    task: Arc<()>,
    package: Arc<()>,
    authorization: RunAuthorization,
    result: FlowResultReview,
    flow: Flowsheet,
    original: FlowPlanConfiguration,
    trial: model::Trial,
}

enum AuthorizationStage {
    BeforeStart,
    Started,
}

impl CheckedDesign {
    pub fn original(&self) -> &FlowPlanConfiguration {
        &self.original
    }
    pub fn start_plan(&self) -> StartPlan {
        self.trial.start
    }
    pub fn options(&self) -> &EquationOptions {
        &self.trial.options
    }
    pub fn original_alpha(&self) -> f64 {
        self.trial.alpha
    }
    pub fn fixed_beta(&self) -> f64 {
        self.trial.beta
    }
    pub fn dimensions(&self) -> (usize, usize) {
        self.trial.dimensions
    }
    pub fn fresh_total_mol_s(&self) -> f64 {
        self.trial.fresh_total_mol_s
    }
    pub fn expected_backend(&self) -> &'static str {
        rf_solver::equation_oriented::INVERSE_BACKEND
    }
    pub fn tolerance_mol_mol(&self) -> f64 {
        rf_solver::equation_oriented::COMPOSITION_TOLERANCE_MOL_MOL
    }

    /// Recheck against live host facts, including rebinds with identical content.
    pub fn recheck(&self, task: &DesignTask, host: Host<'_>) -> Result<(), Issue> {
        self.checked_basis(task, host, AuthorizationStage::BeforeStart)
            .map(|_| ())
    }

    fn checked_basis<'a>(
        &self,
        task: &DesignTask,
        host: Host<'a>,
        stage: AuthorizationStage,
    ) -> Result<&'a DesignBasis, Issue> {
        let w = &host.app.workspace;
        let basis = host.eligible(task)?;
        if !Arc::ptr_eq(&self.task, &task.generation)
            || self.qualification != w.flow_execution_qualification()
            || &self.draft_generation != w.flow_plan.draft_generation()
            || &self.original != w.flow_plan.current()
            || self.flow != w.document.flowsheet
            || self.result != FlowResultReview::capture(w)
        {
            return Err(Issue::new(Field::Workspace, Reason::Changed));
        }
        if !Arc::ptr_eq(&self.package, &basis.generation) {
            return Err(Issue::new(Field::Package, Reason::Changed));
        }
        match stage {
            AuthorizationStage::BeforeStart => self.authorization.allow_start(host.app, host.now),
            AuthorizationStage::Started => self.authorization.check_revocation(host.app),
        }
        .map_err(basis::authorization_issue)?;
        Ok(basis)
    }
}

/// Live facts supplied by the owning client on every check, including cancelling
/// workers and completions that are still waiting to be handled.
#[derive(Clone, Copy)]
pub struct Host<'a, App = &'a AppState> {
    pub app: App,
    pub access: FlowEditAccess,
    /// Other activity sharing the host's numerical slot. The trial session
    /// tracks its own pending worker, including uncollected completions.
    pub worker_busy: bool,
    pub basis: Option<&'a DesignBasis>,
    pub now: SystemTime,
}

impl Host<'_, &mut AppState> {
    fn read(&self) -> Host<'_> {
        Host {
            app: self.app,
            access: self.access,
            worker_busy: self.worker_busy,
            basis: self.basis,
            now: self.now,
        }
    }
}

impl<'a> Host<'a> {
    fn available(self, own_run: Option<&rf_ui::FlowRunId>) -> Result<(), Issue> {
        let w = &self.app.workspace;
        if self.access != FlowEditAccess::Editable {
            return Err(Issue::new(Field::Workspace, Reason::ReadOnly));
        }
        if self.worker_busy || w.pending_flow_run().is_some_and(|id| Some(id) != own_run) {
            return Err(Issue::new(Field::Workspace, Reason::Busy));
        }
        if w.drafts.pending_count() != 0 {
            return Err(Issue::new(Field::Workspace, Reason::PendingInputs));
        }
        if w.flow_plan.pending_count() != 0 {
            return Err(Issue::new(Field::Plan, Reason::PendingPlan));
        }
        if w.canvas_interaction.pending_edit.is_some() {
            return Err(Issue::new(Field::Workspace, Reason::PendingCanvas));
        }
        Ok(())
    }

    fn eligible(self, task: &DesignTask) -> Result<&'a DesignBasis, Issue> {
        self.available(None)?;
        let w = &self.app.workspace;
        if !task.start.input.same_session(&w.flow_run_qualification())
            || &task.start.plan != w.flow_plan.generation()
        {
            return Err(Issue::new(Field::Plan, Reason::Changed));
        }
        let basis = self.live_basis()?;
        if task.forward.is_some() {
            task.forward_reading(self.app, basis)?;
        }
        Ok(basis)
    }

    fn live_basis(self) -> Result<&'a DesignBasis, Issue> {
        let w = &self.app.workspace;
        if !matches!(
            w.flow_plan.current(),
            FlowPlanConfiguration::Simultaneous(_) | FlowPlanConfiguration::EquationOriented(_)
        ) {
            return Err(Issue::new(Field::Model, Reason::UnsupportedModel));
        }
        let basis = self
            .basis
            .ok_or_else(|| Issue::new(Field::Package, Reason::MissingPackage))?;
        basis.validate(self.app, self.now)?;
        if let Some(blocker) =
            crate::studio_modeling_readiness::studio_workspace_modeling_run_blocker(w)
        {
            return Err(Issue {
                field: Field::Model,
                reason: Reason::IncompleteInputs,
                detail: Some(Box::new(Detail::Modeling(blocker))),
            });
        }
        Ok(basis)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Capability {
    Available,
    MissingRequirements(Issue),
    Unsupported(Issue),
}

#[derive(Debug)]
pub struct Preflight {
    selected: Strategy,
    equation: Result<CheckedDesign, Issue>,
}

impl Preflight {
    pub fn capability(&self, strategy: Strategy) -> Capability {
        let unsupported = match strategy {
            Strategy::SequentialModular => Reason::MissingOuterSearch,
            Strategy::SimultaneousModular => Reason::RequiresFixedSplit,
            Strategy::Mixed => Reason::MissingMixedAssembly,
            Strategy::EquationOriented => {
                return match &self.equation {
                    Ok(_) => Capability::Available,
                    Err(i)
                        if matches!(
                            i.reason,
                            Reason::UnsupportedModel
                                | Reason::UnsupportedTopology
                                | Reason::UnsupportedComponent
                        ) =>
                    {
                        Capability::Unsupported(i.clone())
                    }
                    Err(i) => Capability::MissingRequirements(i.clone()),
                };
            }
        };
        Capability::Unsupported(Issue::new(Field::Strategy, unsupported))
    }

    /// Only the explicitly selected strategy can yield a checked task.
    pub fn into_checked(self) -> Result<CheckedDesign, Issue> {
        match self.capability(self.selected) {
            Capability::Available => self.equation,
            Capability::Unsupported(i) | Capability::MissingRequirements(i) => Err(i),
        }
    }
}

impl DesignTask {
    pub fn preflight(&self, host: Host<'_>) -> Preflight {
        Preflight {
            selected: self.settings().strategy,
            equation: self.check_equation(host),
        }
    }

    fn check_equation(&self, host: Host<'_>) -> Result<CheckedDesign, Issue> {
        let w = &host.app.workspace;
        let basis = host.eligible(self)?;
        let authorization = basis.authorize(host.app, host.now)?;
        let original = w.flow_plan.current();
        let flow = &w.document.flowsheet;
        let trial = model::assemble(flow, original, self.settings())?;
        Ok(CheckedDesign {
            qualification: w.flow_execution_qualification(),
            draft_generation: w.flow_plan.draft_generation().clone(),
            task: self.generation.clone(),
            package: basis.generation.clone(),
            authorization,
            result: FlowResultReview::capture(w),
            flow: flow.clone(),
            original: original.clone(),
            trial,
        })
    }
}
