//! Bind the headless result query to the solver payloads owned by this workspace.
use crate::{DiagnosticSummary, StreamStateSnapshot, WorkspaceState};
use rf_app::result_query::{FlowFailureRef, FlowResultMetadata};
use rf_app::stream_query::{PhaseResultRef, StreamResultRef, StreamSnapshot};
use rf_types::StreamId;
use std::collections::HashMap;

pub use rf_app::result_query::{
    EquationExecutionEvidence, ExecutedFlowPlan, ExecutedPropertyPackage, FlowExecutionEvidence,
    FlowResultOrigin, FlowResultUnavailable, MixedExecutionEvidence, ModularExecutionEvidence,
    ResultDataOrigin, ResultStatus,
};

pub type FlowResultView<'a> =
    rf_app::result_query::FlowResultView<'a, crate::FlowResultRecord, DiagnosticSummary>;

impl FlowResultMetadata for crate::FlowSnapshotHeader {
    fn origin(&self) -> Option<&FlowResultOrigin> {
        self.origin.as_ref()
    }
}

impl StreamSnapshot for crate::FlowSnapshotHeader {
    fn sequence(&self) -> u64 {
        self.sequence
    }

    fn stream(
        &self,
        id: &StreamId,
    ) -> Option<StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>>> {
        self.streams
            .iter()
            .find(|s| &s.stream_id == id)
            .map(stream_ref)
    }

    fn stream_positions(&self, expected_lookups: usize) -> Option<HashMap<&StreamId, usize>> {
        // The map costs more than scanning a small snapshot. Use the conservative
        // crossover measured for a full catalog, including the cost of building it.
        const MIN_INDEXED_STREAMS: usize = 128;
        if expected_lookups.min(self.streams.len()) < MIN_INDEXED_STREAMS {
            return None;
        }
        let mut positions = HashMap::with_capacity(self.streams.len());
        for (position, stream) in self.streams.iter().enumerate() {
            // Match the first occurrence selected by the single-stream read.
            positions.entry(&stream.stream_id).or_insert(position);
        }
        Some(positions)
    }

    fn stream_at(
        &self,
        id: &StreamId,
        position: usize,
    ) -> Option<StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>>> {
        self.streams
            .get(position)
            .filter(|s| &s.stream_id == id)
            .map(stream_ref)
    }
}

fn stream_ref(
    stream: &StreamStateSnapshot,
) -> StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>> {
    StreamResultRef {
        temperature_k: stream.temperature_k,
        pressure_pa: stream.pressure_pa,
        total_molar_flow_mol_s: stream.total_molar_flow_mol_s,
        overall_mole_fractions: &stream.overall_mole_fractions,
        phases: stream.phases.iter().map(|phase| PhaseResultRef {
            label: &phase.label,
            phase_fraction: phase.phase_fraction,
            composition: &phase.composition,
            molar_enthalpy_j_per_mol: phase.molar_enthalpy_j_per_mol,
        }),
    }
}

impl rf_app::result_query::FlowActionSnapshot for crate::FlowResultRecord {
    type Kind = std::mem::Discriminant<Self>;

    fn sequence(&self) -> u64 {
        self.sequence
    }

    fn payload_kind(&self) -> Self::Kind {
        std::mem::discriminant(self)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FlowFailureEvidence {
    SinglePhaseRecycle(std::sync::Arc<rf_solver::single_phase_recycle::SinglePhaseRecycleFailure>),
    Partitioned(std::sync::Arc<rf_solver::partitioned::PartitionedSolveFailure>),
    Simultaneous(std::sync::Arc<rf_solver::simultaneous::ModularFailure>),
    EquationOriented(std::sync::Arc<rf_solver::equation_oriented::EquationFailure>),
    Mixed(std::sync::Arc<rf_solver::mixed::MixedFailure>),
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlowFailureRecord {
    pub evidence: Option<FlowFailureEvidence>,
    pub composition_stream: Option<rf_types::StreamId>,
    pub origin: FlowResultOrigin,
    pub diagnostic: DiagnosticSummary,
}

impl WorkspaceState {
    pub fn flow_result(&self) -> FlowResultView<'_> {
        let failure = self.flow_failure.as_ref().map(|failure| FlowFailureRef {
            origin: &failure.origin,
            diagnostic: &failure.diagnostic,
            document_revision: failure.diagnostic.document_revision,
        });
        self.solve_session.flow_result(
            &self.flow_execution_qualification(),
            &self.snapshot_history,
            failure,
            |snapshot| snapshot.matches_plan(self.flow_plan.current()),
        )
    }
}

impl crate::AppState {
    /// Called by the completion publisher only after AF3 accepted its receipt.
    pub fn attach_flow_failure_origin(&mut self, origin: FlowResultOrigin) {
        if origin.current_for(&self.workspace.flow_execution_qualification())
            && let Some(failure) = &mut self.workspace.flow_failure
        {
            failure.origin = origin;
        }
    }
}

impl WorkspaceState {
    fn current_failure_evidence(&self) -> Option<&FlowFailureEvidence> {
        if !matches!(self.flow_result(), FlowResultView::Failed { .. }) {
            return None;
        }
        self.flow_failure.as_ref()?.evidence.as_ref()
    }

    pub fn single_phase_recycle_failure_evidence(
        &self,
    ) -> Option<&rf_solver::single_phase_recycle::SinglePhaseRecycleFailure> {
        match self.current_failure_evidence()? {
            FlowFailureEvidence::SinglePhaseRecycle(failure) => Some(failure),
            _ => None,
        }
    }

    pub fn attach_single_phase_recycle_failure(
        &mut self,
        failure: rf_solver::single_phase_recycle::SinglePhaseRecycleFailure,
    ) {
        if let Some(record) = &mut self.flow_failure {
            record.evidence = Some(FlowFailureEvidence::SinglePhaseRecycle(
                std::sync::Arc::new(failure),
            ));
        }
    }

    pub fn partitioned_failure_evidence(
        &self,
    ) -> Option<&rf_solver::partitioned::PartitionedSolveFailure> {
        match self.current_failure_evidence()? {
            FlowFailureEvidence::Partitioned(f) => Some(f),
            _ => None,
        }
    }
    pub fn attach_partitioned_failure(
        &mut self,
        failure: rf_solver::partitioned::PartitionedSolveFailure,
    ) {
        if let Some(record) = &mut self.flow_failure {
            record.evidence = Some(FlowFailureEvidence::Partitioned(std::sync::Arc::new(
                failure,
            )));
        }
    }
    pub fn simultaneous_failure_evidence(
        &self,
    ) -> Option<&rf_solver::simultaneous::ModularFailure> {
        match self.current_failure_evidence()? {
            FlowFailureEvidence::Simultaneous(f) => Some(f),
            _ => None,
        }
    }
    pub fn attach_simultaneous_failure(
        &mut self,
        failure: rf_solver::simultaneous::ModularFailure,
    ) {
        if let Some(record) = &mut self.flow_failure {
            record.evidence = Some(FlowFailureEvidence::Simultaneous(std::sync::Arc::new(
                failure,
            )));
        }
    }
}

impl WorkspaceState {
    pub fn equation_failure_evidence(
        &self,
    ) -> Option<&rf_solver::equation_oriented::EquationFailure> {
        match self.current_failure_evidence()? {
            FlowFailureEvidence::EquationOriented(f) => Some(f.as_ref()),
            _ => None,
        }
    }
    pub fn attach_equation_failure(
        &mut self,
        failure: rf_solver::equation_oriented::EquationFailure,
    ) {
        if let Some(record) = &mut self.flow_failure {
            record.evidence = Some(FlowFailureEvidence::EquationOriented(std::sync::Arc::new(
                failure,
            )));
        }
    }
}

impl WorkspaceState {
    pub fn mixed_failure_evidence(&self) -> Option<&rf_solver::mixed::MixedFailure> {
        match self.current_failure_evidence()? {
            FlowFailureEvidence::Mixed(f) => Some(f),
            _ => None,
        }
    }
    pub fn attach_mixed_failure(&mut self, failure: rf_solver::mixed::MixedFailure) {
        if let Some(record) = &mut self.flow_failure {
            record.evidence = Some(FlowFailureEvidence::Mixed(std::sync::Arc::new(failure)));
        }
    }
}
