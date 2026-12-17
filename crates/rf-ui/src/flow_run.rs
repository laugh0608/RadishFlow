//! Bind flowsheet run acceptance to workspace transactions and frozen solver inputs.

use crate::result_query::{ExecutedPropertyPackage, FlowResultOrigin};
use rf_app::{FlowPlanGeneration, FlowRunAcceptance, FlowRunTicket};
use rf_model::Flowsheet;

use crate::{
    AppState, FlowExecutionQualification, FlowRunDisposition, FlowRunId, FlowRunQualification,
    WorkspaceState,
};

/// Owns a single application ticket and supplies result provenance to the UI.
#[derive(Debug)]
pub struct FlowRunReceipt {
    ticket: FlowRunTicket,
}

impl FlowRunReceipt {
    pub fn execution_qualification(&self) -> FlowExecutionQualification {
        self.ticket.execution_qualification().clone()
    }

    pub fn plan_generation(&self) -> &FlowPlanGeneration {
        &self.ticket.execution_qualification().plan
    }

    pub fn qualification(&self) -> &FlowRunQualification {
        &self.ticket.execution_qualification().input
    }

    pub fn run_id(&self) -> &FlowRunId {
        self.ticket.run_id()
    }

    pub fn project_heat_capacity_origin(
        &self,
        solver_implementation: &'static str,
    ) -> FlowResultOrigin {
        self.ticket
            .project_heat_capacity_origin(solver_implementation)
    }

    pub fn result_origin(
        &self,
        solver_implementation: &'static str,
        package: Option<ExecutedPropertyPackage>,
    ) -> FlowResultOrigin {
        self.ticket.result_origin(solver_implementation, package)
    }

    pub fn revision(&self) -> u64 {
        self.qualification().revision()
    }
}

/// Frozen formal input. Presentation, drafts, and equipment calculations are
/// intentionally absent. Execute against this copy, never against live state.
#[derive(Debug)]
pub struct FrozenFlowRun {
    flowsheet: Flowsheet,
    plan: crate::flow_plan::FlowPlanConfiguration,
    receipt: FlowRunReceipt,
}

impl FrozenFlowRun {
    pub fn plan(&self) -> &crate::flow_plan::FlowPlanConfiguration {
        &self.plan
    }

    pub fn flowsheet(&self) -> &Flowsheet {
        &self.flowsheet
    }

    pub fn receipt(&self) -> &FlowRunReceipt {
        &self.receipt
    }

    pub fn into_planned_parts(
        self,
    ) -> (
        Flowsheet,
        crate::flow_plan::FlowPlanConfiguration,
        FlowRunReceipt,
    ) {
        (self.flowsheet, self.plan, self.receipt)
    }
    pub fn into_parts(self) -> (Flowsheet, FlowRunReceipt) {
        (self.flowsheet, self.receipt)
    }

    pub fn into_receipt(self) -> FlowRunReceipt {
        self.receipt
    }
}

impl WorkspaceState {
    /// Clone preserves a transaction's session. An independent flowsheet owner
    /// must call this on its clone (or construct a new WorkspaceState).
    pub fn reset_flow_run_session(&mut self) {
        self.flow_run_acceptance = FlowRunAcceptance::new_session();
        self.clear_results();
    }

    /// Revoke unreceived completions without erasing already accepted results.
    pub fn revoke_flow_run_acceptance(&mut self) {
        self.flow_run_acceptance.revoke();
    }

    /// Revoke exactly this attempt; an old task cannot revoke a newer pending run.
    pub fn revoke_flow_run(&mut self, id: &FlowRunId) -> bool {
        self.flow_run_acceptance.revoke_run(id)
    }

    pub fn pending_flow_run(&self) -> Option<&FlowRunId> {
        self.flow_run_acceptance.pending()
    }

    pub fn flow_execution_qualification(&self) -> FlowExecutionQualification {
        self.flow_run_acceptance
            .execution_qualification(&self.document, self.flow_plan.generation())
    }

    pub fn flow_run_qualification(&self) -> FlowRunQualification {
        self.flow_run_acceptance.qualification(&self.document)
    }
}

impl AppState {
    pub fn flow_run_qualification(&self) -> FlowRunQualification {
        self.workspace.flow_run_qualification()
    }

    /// Called only after the owning application's preflight succeeds. The
    /// synchronous adapter submits one attempt at a time; scheduling and Busy
    /// belong to the application owner, not to this result qualification layer.
    pub fn prepare_flow_run(&mut self) -> FrozenFlowRun {
        let workspace = &mut self.workspace;
        let ticket = workspace
            .flow_run_acceptance
            .prepare(&workspace.document, workspace.flow_plan.generation());
        FrozenFlowRun {
            flowsheet: workspace.document.flowsheet.clone(),
            plan: workspace.flow_plan.current().clone(),
            receipt: FlowRunReceipt { ticket },
        }
    }

    /// Keep the exclusive application borrow through acceptance and publication.
    pub fn accept_flow_run(&mut self, receipt: &mut FlowRunReceipt) -> FlowRunDisposition {
        let workspace = &mut self.workspace;
        workspace.flow_run_acceptance.accept(
            &mut receipt.ticket,
            &workspace.document,
            workspace.flow_plan.generation(),
        )
    }
}
