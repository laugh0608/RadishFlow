//! Project-owned steady-state configuration. Identity, history and drafts remain
//! session local; a plan change is independent of the physical edit context.
mod editor;
use crate::{FlowRunQualification, WorkspaceState};
pub use editor::*;
pub use rf_app::FlowPlanGeneration;
pub use rf_solver::flow_plan::FlowPlanConfiguration;
use rf_types::{RfError, RfResult};
use std::collections::BTreeMap;

fn has_composition_scale(scales: &rf_solver::equation_oriented::ExplicitEquationScales) -> bool {
    scales.equations.keys().any(|row| {
        matches!(
            row,
            rf_solver::equation_oriented::EquationBinding::ProductMoleFraction { .. }
        )
    })
}

/// A mixed block accepts only the forward material equation vocabulary.
pub fn validate_workspace_plan(plan: &FlowPlanConfiguration) -> RfResult<()> {
    if let FlowPlanConfiguration::Mixed(o) = plan
        && o.blocks.iter().any(|b| matches!(&b.method, rf_solver::mixed::MixedBlockMethod::EquationOriented { scales: Some(s) } if has_composition_scale(s))) {
        return Err(RfError::invalid_input("mixed blocks cannot use product composition specifications")
            .with_diagnostic_code("workspace.plan.in_memory_only"));
    }
    plan.validate_configuration()
}

#[derive(Debug, Clone)]
pub struct FlowPlanEditContext {
    session: FlowRunQualification,
    generation: FlowPlanGeneration,
}
impl PartialEq for FlowPlanEditContext {
    fn eq(&self, other: &Self) -> bool {
        self.session.same_session(&other.session) && self.generation == other.generation
    }
}
impl Eq for FlowPlanEditContext {}
impl FlowPlanEditContext {
    pub fn capture(workspace: &WorkspaceState) -> Self {
        Self {
            session: workspace.flow_run_qualification(),
            generation: workspace.flow_plan.generation.clone(),
        }
    }
    pub fn is_current(&self, workspace: &WorkspaceState) -> bool {
        self.session
            .same_session(&workspace.flow_run_qualification())
            && self.generation == workspace.flow_plan.generation
    }
    pub fn generation(&self) -> &FlowPlanGeneration {
        &self.generation
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct FlowPlanState {
    current: FlowPlanConfiguration,
    saved: FlowPlanConfiguration,
    saved_capabilities: BTreeMap<String, u32>,
    generation: FlowPlanGeneration,
    draft_generation: FlowPlanGeneration,
    revision: u64,
    undo: Vec<FlowPlanConfiguration>,
    redo: Vec<FlowPlanConfiguration>,
    draft: Option<FlowPlanDraft>,
}
impl Default for FlowPlanState {
    fn default() -> Self {
        Self::from_loaded(FlowPlanConfiguration::Acyclic)
    }
}
impl FlowPlanState {
    pub fn from_loaded(mut plan: FlowPlanConfiguration) -> Self {
        if let FlowPlanConfiguration::Mixed(o) = &mut plan {
            *o = o.canonicalized();
        }
        Self {
            current: plan.clone(),
            saved: plan,
            saved_capabilities: BTreeMap::new(),
            generation: FlowPlanGeneration::fresh(),
            draft_generation: FlowPlanGeneration::fresh(),
            revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            draft: None,
        }
    }
    /// Sequential and fixed-T/P partitioned plans can use the applied configuration
    /// while editing. A pending draft involving any other method blocks run and output.
    pub fn draft_blocks_run_and_output(&self) -> bool {
        self.has_pending_modular_draft()
            || self.has_pending_equation_draft()
            || self.has_pending_mixed_draft()
            || self.has_pending_single_phase_draft()
    }
    pub fn has_pending_mixed_draft(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.is_pending(&self.current)
                && (matches!(self.current, FlowPlanConfiguration::Mixed(_))
                    || matches!(d.candidate(), FlowPlanConfiguration::Mixed(_)))
        })
    }
    pub fn has_pending_equation_draft(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.is_pending(&self.current)
                && (matches!(self.current, FlowPlanConfiguration::EquationOriented(_))
                    || matches!(d.candidate(), FlowPlanConfiguration::EquationOriented(_)))
        })
    }
    pub fn has_pending_modular_draft(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.is_pending(&self.current)
                && (matches!(self.current, FlowPlanConfiguration::Simultaneous(_))
                    || matches!(d.candidate(), FlowPlanConfiguration::Simultaneous(_)))
        })
    }
    pub fn has_pending_single_phase_draft(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.is_pending(&self.current)
                && (self.current.project_model_method().is_some()
                    || d.candidate().project_model_method().is_some())
        })
    }
    pub fn current(&self) -> &FlowPlanConfiguration {
        &self.current
    }
    pub(crate) fn truncate_pr76_redo(&mut self) {
        if matches!(self.current, FlowPlanConfiguration::Pr76 { .. }) {
            self.redo.clear();
        }
    }
    pub(crate) fn history_depths(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn generation(&self) -> &FlowPlanGeneration {
        &self.generation
    }
    pub fn is_dirty(&self) -> bool {
        self.current != self.saved
    }
    pub fn saved(&self) -> &FlowPlanConfiguration {
        &self.saved
    }
    /// Loaded or successfully saved flow capabilities, never the current draft.
    pub fn saved_capabilities(&self) -> &BTreeMap<String, u32> {
        &self.saved_capabilities
    }
    pub fn record_saved_capabilities(&mut self, capabilities: BTreeMap<String, u32>) {
        self.saved_capabilities = capabilities;
    }
    pub fn draft_generation(&self) -> &FlowPlanGeneration {
        &self.draft_generation
    }
    pub fn draft(&self) -> Option<&FlowPlanDraft> {
        self.draft.as_ref()
    }
    pub fn pending_count(&self) -> usize {
        usize::from(
            self.draft
                .as_ref()
                .is_some_and(|d| d.is_pending(&self.current)),
        )
    }
    pub fn set_draft(&mut self, draft: FlowPlanDraft) {
        if self.draft.as_ref() != Some(&draft) {
            self.draft_generation = FlowPlanGeneration::fresh();
        }
        self.draft = Some(draft);
    }
    pub fn discard_draft(&mut self) {
        if self.draft.is_some() {
            self.draft_generation = FlowPlanGeneration::fresh();
        }
        self.draft = None;
    }
    pub fn record_saved(&mut self, captured: FlowPlanConfiguration) {
        self.saved = captured;
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum FlowPlanCommand {
    Apply(FlowPlanConfiguration),
    RestoreSaved,
    Undo,
    Redo,
}
#[derive(Clone, Copy)]
enum PlanHistory {
    New,
    Undo,
    Redo,
}
impl WorkspaceState {
    pub fn apply_flow_plan(
        &mut self,
        expected: &FlowPlanEditContext,
        command: FlowPlanCommand,
    ) -> RfResult<bool> {
        if !expected.is_current(self) {
            return Err(RfError::invalid_input("flow plan edit context changed")
                .with_diagnostic_code("flow.plan.context_changed"));
        }
        let (mut next, history) = match command {
            FlowPlanCommand::Apply(plan) => (plan, PlanHistory::New),
            FlowPlanCommand::RestoreSaved => (self.flow_plan.saved.clone(), PlanHistory::New),
            FlowPlanCommand::Undo => match self.flow_plan.undo.last() {
                Some(p) => (p.clone(), PlanHistory::Undo),
                None => return Ok(false),
            },
            FlowPlanCommand::Redo => match self.flow_plan.redo.last() {
                Some(p) => (p.clone(), PlanHistory::Redo),
                None => return Ok(false),
            },
        };
        if let FlowPlanConfiguration::Mixed(o) = &mut next {
            *o = o.canonicalized();
        }
        validate_workspace_plan(&next)?;
        if next == self.flow_plan.current {
            return Ok(false);
        }
        // PR76 plan changes go through the joint specification history.
        if matches!(self.flow_plan.current, FlowPlanConfiguration::Pr76 { .. })
            || matches!(next, FlowPlanConfiguration::Pr76 { .. })
        {
            return Err(RfError::invalid_input(
                "the legacy flow plan editor cannot change a PR76 plan",
            )
            .with_diagnostic_code("flow.plan.pr76_edit_unsupported"));
        }
        self.publish_plan_edit(next, history)
    }

    pub(crate) fn publish_pr76_edit(
        &mut self,
        next: FlowPlanConfiguration,
        direction: Option<crate::DocumentHistoryDirection>,
    ) -> RfResult<()> {
        use crate::DocumentHistoryDirection::{Redo, Undo};
        let plan = &self.flow_plan;
        if !matches!(plan.current, FlowPlanConfiguration::Pr76 { .. })
            || !matches!(next, FlowPlanConfiguration::Pr76 { .. })
        {
            return Err(RfError::invalid_input("expected an acyclic PR76 plan"));
        }
        let history = match direction {
            None => PlanHistory::New,
            Some(Undo) if plan.undo.last() == Some(&next) => PlanHistory::Undo,
            Some(Redo) if plan.redo.last() == Some(&next) => PlanHistory::Redo,
            _ => {
                return Err(RfError::invalid_input(
                    "PR76 plan history no longer matches the selected edit",
                ));
            }
        };
        next.validate_configuration()?;
        self.publish_plan_edit(next, history)?;
        Ok(())
    }

    fn publish_plan_edit(
        &mut self,
        next: FlowPlanConfiguration,
        history: PlanHistory,
    ) -> RfResult<bool> {
        let revision = self
            .flow_plan
            .revision
            .checked_add(1)
            .ok_or_else(|| RfError::invalid_input("flow plan revision exhausted"))?;
        let previous = std::mem::replace(&mut self.flow_plan.current, next);
        match history {
            PlanHistory::Undo => {
                self.flow_plan.undo.pop();
                self.flow_plan.redo.push(previous);
            }
            PlanHistory::Redo => {
                self.flow_plan.redo.pop();
                self.flow_plan.undo.push(previous);
            }
            PlanHistory::New => {
                self.flow_plan.undo.push(previous);
                self.flow_plan.redo.clear();
            }
        }
        self.flow_plan.revision = revision;
        self.flow_plan.generation = FlowPlanGeneration::fresh();
        self.reserve_flow_plan_identities();
        self.revoke_flow_run_acceptance();
        self.solve_session.mark_plan_changed();
        Ok(true)
    }
}
#[cfg(test)]
mod tests;
