//! Shared draft lifetime and strategy selection. A model owns its numerical
//! inputs, evidence and errors. Checked inputs are neither serializable nor a run.
use super::{CheckedDesign, Issue, Strategy};
use rf_model::Flowsheet;
use rf_ui::{
    FlowExecutionQualification, WorkspaceState,
    flow_plan::{FlowPlanConfiguration, FlowPlanGeneration},
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignModel {
    Qs3Composition,
    Pr76Heater,
    Pr76FlashVapor,
}

impl DesignModel {
    pub fn strategy(self) -> Strategy {
        match self {
            Self::Qs3Composition => Strategy::EquationOriented,
            Self::Pr76Heater | Self::Pr76FlashVapor => Strategy::SequentialModular,
        }
    }
}

#[derive(Debug)]
pub struct TaskDraft<S, F> {
    pub(super) start: FlowExecutionQualification,
    pub(super) generation: Arc<()>,
    pub(super) forward: Option<F>,
    settings: S,
}

impl<S: Clone, F> TaskDraft<S, F> {
    pub(super) fn begin(w: &WorkspaceState, settings: S, forward: Option<F>) -> Self {
        Self {
            start: w.flow_execution_qualification(),
            generation: Arc::new(()),
            forward,
            settings,
        }
    }

    pub fn settings(&self) -> &S {
        &self.settings
    }

    pub(super) fn revise(&mut self, edit: impl FnOnce(&mut S), same: impl FnOnce(&S, &S) -> bool) {
        let mut next = self.settings.clone();
        edit(&mut next);
        if !same(&self.settings, &next) {
            self.generation = Arc::new(());
        }
        self.settings = next;
    }
}

#[derive(Debug)]
pub(super) struct CheckedInputs {
    qualification: FlowExecutionQualification,
    draft_generation: FlowPlanGeneration,
    // A queued result must not extend the lifetime of the draft that issued it.
    pub task: std::sync::Weak<()>,
    pub flow: Flowsheet,
    pub original: FlowPlanConfiguration,
}

impl CheckedInputs {
    pub fn capture<S, F>(w: &WorkspaceState, task: &TaskDraft<S, F>) -> Self {
        Self {
            qualification: w.flow_execution_qualification(),
            draft_generation: w.flow_plan.draft_generation().clone(),
            task: Arc::downgrade(&task.generation),
            flow: w.document.flowsheet.clone(),
            original: w.flow_plan.current().clone(),
        }
    }

    pub fn matches<S, F>(&self, w: &WorkspaceState, task: &TaskDraft<S, F>) -> bool {
        self.same_task(task) && self.matches_workspace(w)
    }

    pub fn same_task<S, F>(&self, task: &TaskDraft<S, F>) -> bool {
        self.task.ptr_eq(&Arc::downgrade(&task.generation))
    }

    pub fn matches_workspace(&self, w: &WorkspaceState) -> bool {
        self.task.upgrade().is_some()
            && self.qualification == w.flow_execution_qualification()
            && &self.draft_generation == w.flow_plan.draft_generation()
            && &self.original == w.flow_plan.current()
            && self.flow == w.document.flowsheet
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Capability<I = Issue> {
    Available,
    MissingRequirements(I),
    Unsupported(I),
}

pub trait StrategyIssue: Clone {
    const MODEL: DesignModel;
    fn unavailable(strategy: Strategy) -> Self;
    fn unsupported(&self) -> bool;
}

#[derive(Debug)]
pub struct Preflight<C = CheckedDesign, I = Issue> {
    selected: Strategy,
    check: Result<C, I>,
}

impl<C, I: StrategyIssue> Preflight<C, I> {
    pub(super) fn new(selected: Strategy, check: Result<C, I>) -> Self {
        Self { selected, check }
    }

    pub fn model(&self) -> DesignModel {
        I::MODEL
    }

    pub fn capability(&self, strategy: Strategy) -> Capability<I> {
        if strategy != self.model().strategy() {
            return Capability::Unsupported(I::unavailable(strategy));
        }
        match &self.check {
            Ok(_) => Capability::Available,
            Err(i) if i.unsupported() => Capability::Unsupported(i.clone()),
            Err(i) => Capability::MissingRequirements(i.clone()),
        }
    }

    /// Never silently switch from the user's selection to an available method.
    pub fn into_checked(self) -> Result<C, I> {
        if self.selected != self.model().strategy() {
            return Err(I::unavailable(self.selected));
        }
        self.check
    }
}
