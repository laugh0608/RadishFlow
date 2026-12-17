//! Evidence captured for an attempt. Never reconstruct it from a later package selection.
use std::sync::Arc;

use crate::input_version::Identity;
use crate::{DocumentId, FlowExecutionQualification, FlowPlanGeneration, FlowRunId, FlowRunTicket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultStatus {
    Current,
    Stale,
    Missing,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultDataOrigin {
    InMemory,
    Cache,
    LocalFiles,
    Bundled,
}

/// Application evidence, independent of resource IO and public transport DTOs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutedPropertyPackage {
    pub package_id: String,
    pub version: String,
    pub origin: ResultDataOrigin,
    pub manifest_schema_version: u32,
    pub payload_schema_version: u32,
    pub payload_fingerprint: String,
    pub canonical_payload_size_bytes: u64,
    pub liquid_model: &'static str,
    pub vapor_model: &'static str,
    pub thermo_implementation: &'static str,
    pub flash_implementation: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutedFlowPlan {
    pub method: &'static str,
    pub acceptance_contract_version: u32,
    pub configuration_sha256: String,
    pub modular: Option<ModularExecutionEvidence>,
    pub equation_oriented: Option<EquationExecutionEvidence>,
    pub mixed: Option<MixedExecutionEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixedExecutionEvidence {
    pub capability: &'static str,
    pub capability_version: u32,
    pub core_method: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquationExecutionEvidence {
    pub capability: &'static str,
    pub capability_version: u32,
    pub equation_contract_version: u32,
    pub core_backend: Option<&'static str>,
}

/// Requested contracts and actually invoked core method are separate facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModularExecutionEvidence {
    pub capability: &'static str,
    pub capability_version: u32,
    pub response_contract_version: u32,
    pub core_method: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowExecutionEvidence {
    pub plan: Option<ExecutedFlowPlan>,
    pub run_id: FlowRunId,
    pub solver_implementation: &'static str,
    /// Present only when this attempt supplied trustworthy evidence of a loaded package.
    pub package: Option<ExecutedPropertyPackage>,
}

impl FlowExecutionEvidence {
    /// The attempt is known, but its terminal payload is missing or inconsistent.
    pub const UNRECORDED_IMPLEMENTATION: &'static str = "unrecorded";
}

/// A repeated local publication must invalidate actions even when its snapshot
/// number or failure summary is reused. Only executed runs have a FlowRunId.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FlowResultSource {
    Local(Identity),
    Executed(Arc<FlowExecutionEvidence>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowResultOrigin {
    qualification: FlowExecutionQualification,
    source: FlowResultSource,
    used_project_heat_capacities: bool,
}

impl FlowResultOrigin {
    pub fn document_id(&self) -> &DocumentId {
        self.qualification.input.document_id()
    }
    pub fn revision(&self) -> u64 {
        self.qualification.input.revision()
    }
    pub fn with_plan_evidence(mut self, plan: ExecutedFlowPlan) -> Self {
        if let FlowResultSource::Executed(evidence) = &mut self.source {
            Arc::make_mut(evidence).plan = Some(plan);
        }
        self
    }
    pub fn execution(&self) -> Option<&FlowExecutionEvidence> {
        match &self.source {
            FlowResultSource::Local(_) => None,
            FlowResultSource::Executed(evidence) => Some(evidence),
        }
    }
    pub fn used_project_heat_capacities(&self) -> bool {
        self.used_project_heat_capacities
    }

    /// Local/manual snapshots have input identity, but no recorded execution.
    pub fn local(qualification: FlowExecutionQualification) -> Self {
        Self {
            qualification,
            source: FlowResultSource::Local(Identity::fresh()),
            used_project_heat_capacities: false,
        }
    }

    pub fn current_for(&self, current: &FlowExecutionQualification) -> bool {
        self.qualification.same_input(current)
    }

    pub(crate) fn same_session(&self, current: &FlowExecutionQualification) -> bool {
        self.qualification.input.same_session(&current.input)
    }

    pub(crate) fn same_plan(&self, plan: &FlowPlanGeneration) -> bool {
        &self.qualification.plan == plan
    }
}

impl FlowRunTicket {
    pub fn project_heat_capacity_origin(
        &self,
        solver_implementation: &'static str,
    ) -> FlowResultOrigin {
        FlowResultOrigin {
            used_project_heat_capacities: true,
            ..self.result_origin(solver_implementation, None)
        }
    }

    pub fn result_origin(
        &self,
        solver_implementation: &'static str,
        package: Option<ExecutedPropertyPackage>,
    ) -> FlowResultOrigin {
        FlowResultOrigin {
            qualification: self.execution_qualification().clone(),
            source: FlowResultSource::Executed(Arc::new(FlowExecutionEvidence {
                plan: None,
                run_id: self.run_id().clone(),
                solver_implementation,
                package,
            })),
            used_project_heat_capacities: false,
        }
    }
}
