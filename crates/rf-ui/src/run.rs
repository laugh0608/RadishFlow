use rf_types::{PhaseEquilibriumRegion, StreamId, UnitId};

use crate::diagnostics::{DiagnosticSnapshot, DiagnosticSummary};
use crate::ids::SolveSnapshotId;

pub use rf_app::{RunStatus, SimulationMode, SolvePendingReason};

pub type SolveSessionState = rf_app::SolveSessionState<crate::FlowSnapshotHeader>;

impl rf_app::SolveSnapshotMetadata for crate::FlowSnapshotHeader {
    type Id = SolveSnapshotId;
    type Diagnostic = DiagnosticSummary;

    fn id(&self) -> &Self::Id {
        &self.id
    }
    fn document_revision(&self) -> u64 {
        self.document_revision
    }
    fn status(&self) -> RunStatus {
        self.status
    }
    fn summary(&self) -> &Self::Diagnostic {
        &self.summary
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhaseStateSnapshot {
    pub label: String,
    pub phase_fraction: f64,
    pub composition: Vec<(String, f64)>,
    pub molar_enthalpy_j_per_mol: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BubbleDewWindowSnapshot {
    pub phase_region: PhaseEquilibriumRegion,
    pub bubble_pressure_pa: f64,
    pub dew_pressure_pa: f64,
    pub bubble_temperature_k: f64,
    pub dew_temperature_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamStateSnapshot {
    pub stream_id: StreamId,
    pub label: String,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: Vec<(String, f64)>,
    pub phases: Vec<PhaseStateSnapshot>,
    pub bubble_dew_window: Option<BubbleDewWindowSnapshot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitExecutionSnapshot {
    pub unit_id: UnitId,
    pub status: RunStatus,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepSnapshot {
    pub index: usize,
    pub unit_id: UnitId,
    pub summary: String,
    pub execution: UnitExecutionSnapshot,
    pub consumed_streams: Vec<StreamStateSnapshot>,
    pub streams: Vec<StreamStateSnapshot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolveSnapshot {
    pub common: crate::flow_results::FlowSnapshotHeader,
    pub steps: Vec<StepSnapshot>,
    pub energy_balances: std::collections::BTreeMap<UnitId, rf_solver::UnitEnergyBalance>,
}

impl std::ops::Deref for SolveSnapshot {
    type Target = crate::flow_results::FlowSnapshotHeader;
    fn deref(&self) -> &Self::Target {
        &self.common
    }
}
impl std::ops::DerefMut for SolveSnapshot {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.common
    }
}

impl SolveSnapshot {
    pub fn new(
        id: impl Into<SolveSnapshotId>,
        document_revision: u64,
        sequence: u64,
        status: RunStatus,
        summary: DiagnosticSummary,
    ) -> Self {
        Self {
            common: crate::flow_results::FlowSnapshotHeader {
                origin: None,
                id: id.into(),
                document_revision,
                sequence,
                status,
                summary,
                diagnostics: Vec::new(),
                streams: Vec::new(),
            },
            steps: Vec::new(),
            energy_balances: Default::default(),
        }
    }

    pub fn from_solver_snapshot(
        id: impl Into<SolveSnapshotId>,
        document_revision: u64,
        sequence: u64,
        snapshot: &rf_solver::SolveSnapshot,
    ) -> Self {
        Self {
            common: crate::flow_results::FlowSnapshotHeader {
                origin: None,
                id: id.into(),
                document_revision,
                sequence,
                status: map_solver_status(snapshot.status),
                summary: DiagnosticSummary {
                    document_revision,
                    highest_severity: map_solver_severity(snapshot.summary.highest_severity),
                    primary_code: snapshot
                        .diagnostics
                        .first()
                        .map(|diagnostic| diagnostic.code.clone()),
                    primary_message: snapshot.summary.primary_message.clone(),
                    diagnostic_count: snapshot.summary.diagnostic_count,
                    related_unit_ids: snapshot.summary.related_unit_ids.clone(),
                    related_stream_ids: snapshot.summary.related_stream_ids.clone(),
                    related_port_targets: Vec::new(),
                },
                diagnostics: snapshot
                    .diagnostics
                    .iter()
                    .map(|diagnostic| DiagnosticSnapshot {
                        severity: map_solver_severity(diagnostic.severity),
                        code: diagnostic.code.clone(),
                        message: diagnostic.message.clone(),
                        related_unit_ids: diagnostic.related_unit_ids.clone(),
                        related_stream_ids: diagnostic.related_stream_ids.clone(),
                        related_port_targets: Vec::new(),
                    })
                    .collect(),
                streams: snapshot
                    .streams
                    .values()
                    .map(stream_state_snapshot_from_model)
                    .collect(),
            },
            steps: snapshot
                .steps
                .iter()
                .map(|step| StepSnapshot {
                    index: step.index,
                    unit_id: step.unit_id.clone(),
                    summary: step.summary.clone(),
                    execution: UnitExecutionSnapshot {
                        unit_id: step.unit_id.clone(),
                        status: RunStatus::Converged,
                        summary: step.summary.clone(),
                    },
                    consumed_streams: step
                        .consumed_streams
                        .iter()
                        .map(stream_state_snapshot_from_model)
                        .collect(),
                    streams: step
                        .produced_streams
                        .iter()
                        .map(stream_state_snapshot_from_model)
                        .collect(),
                })
                .collect(),
            energy_balances: snapshot
                .steps
                .iter()
                .filter_map(|step| {
                    step.energy_balance
                        .map(|balance| (step.unit_id.clone(), balance))
                })
                .collect(),
        }
    }
}

pub(crate) fn stream_state_snapshot_from_model(
    stream: &rf_model::MaterialStreamState,
) -> StreamStateSnapshot {
    StreamStateSnapshot {
        stream_id: stream.id.clone(),
        label: stream.name.clone(),
        temperature_k: stream.temperature_k,
        pressure_pa: stream.pressure_pa,
        total_molar_flow_mol_s: stream.total_molar_flow_mol_s,
        overall_mole_fractions: stream
            .overall_mole_fractions
            .iter()
            .map(|(component_id, fraction)| (component_id.as_str().to_string(), *fraction))
            .collect(),
        phases: stream
            .phases
            .iter()
            .map(|phase| PhaseStateSnapshot {
                label: phase.label.as_str().to_string(),
                phase_fraction: phase.phase_fraction,
                composition: phase
                    .mole_fractions
                    .iter()
                    .map(|(component_id, fraction)| (component_id.as_str().to_string(), *fraction))
                    .collect(),
                molar_enthalpy_j_per_mol: phase.molar_enthalpy_j_per_mol,
            })
            .collect(),
        bubble_dew_window: stream.bubble_dew_window.as_ref().map(|window| {
            BubbleDewWindowSnapshot {
                phase_region: window.phase_region,
                bubble_pressure_pa: window.bubble_pressure_pa,
                dew_pressure_pa: window.dew_pressure_pa,
                bubble_temperature_k: window.bubble_temperature_k,
                dew_temperature_k: window.dew_temperature_k,
            }
        }),
    }
}

fn map_solver_status(status: rf_solver::SolveStatus) -> RunStatus {
    match status {
        rf_solver::SolveStatus::Converged => RunStatus::Converged,
    }
}

fn map_solver_severity(severity: rf_solver::SolveDiagnosticSeverity) -> crate::DiagnosticSeverity {
    match severity {
        rf_solver::SolveDiagnosticSeverity::Info => crate::DiagnosticSeverity::Info,
        rf_solver::SolveDiagnosticSeverity::Warning => crate::DiagnosticSeverity::Warning,
        rf_solver::SolveDiagnosticSeverity::Error => crate::DiagnosticSeverity::Error,
    }
}
