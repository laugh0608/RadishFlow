//! Numeric stream variables in SI. Only qualified results expose numbers.
//! Hosts keep the solver payloads, display units and edit controls.

use std::ops::Deref;

use crate::result_query::FlowResultView;
use crate::{FlowsheetDocument, SolveSnapshotMetadata};
use rf_model::StreamId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueSource<I> {
    DocumentInput,
    StreamTemplate,
    SolveResult {
        snapshot: I,
        revision: u64,
        sequence: u64,
    },
    NoResult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamField<'a> {
    Temperature,
    Pressure,
    MolarFlow,
    MoleFraction(&'a str),
    PhaseFraction(&'a str),
    PhaseMolarEnthalpy(&'a str),
    PhaseMoleFraction { phase: &'a str, component: &'a str },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StreamValue {
    Number(f64),
    Unspecified,
    Missing,
    Stale,
}

/// Borrow the common stream fields without converting a solver-specific record.
pub struct StreamResultRef<'a, Phases> {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: &'a [(String, f64)],
    pub phases: Phases,
}

pub struct PhaseResultRef<'a> {
    pub label: &'a str,
    pub phase_fraction: f64,
    pub composition: &'a [(String, f64)],
    pub molar_enthalpy_j_per_mol: Option<f64>,
}

pub trait StreamSnapshot: SolveSnapshotMetadata {
    fn sequence(&self) -> u64;
    fn stream(
        &self,
        id: &StreamId,
    ) -> Option<StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>>>;
}

impl FlowsheetDocument {
    /// Emit inputs before results. An absent source stream emits nothing.
    pub fn visit_stream_variables<S: StreamSnapshot>(
        &self,
        id: &StreamId,
        results: &StreamResults<'_, S>,
        mut emit: impl FnMut(StreamField<'_>, StreamValue, ValueSource<S::Id>),
    ) {
        let flow = &self.flowsheet;
        let Some(stream) = flow.streams.get(id) else {
            return;
        };
        let source = if flow.units.values().any(|unit| {
            unit.kind != "feed" && unit.outlets().any(|p| p.stream_id.as_ref() == Some(id))
        }) {
            ValueSource::StreamTemplate
        } else {
            ValueSource::DocumentInput
        };
        for (field, value) in [
            (StreamField::Temperature, stream.temperature_k),
            (StreamField::Pressure, stream.pressure_pa),
            (StreamField::MolarFlow, stream.total_molar_flow_mol_s),
        ] {
            emit(field, StreamValue::Number(value), source.clone());
        }
        // Project components first, then any extra committed components exactly once.
        let composition = &stream.overall_mole_fractions;
        for component in flow.components.keys().chain(
            composition
                .keys()
                .filter(|id| !flow.components.contains_key(*id)),
        ) {
            emit(
                StreamField::MoleFraction(component.as_str()),
                composition
                    .get(component)
                    .copied()
                    .map_or(StreamValue::Unspecified, StreamValue::Number),
                source.clone(),
            );
        }
        results.visit(self, id, emit);
    }
}

/// Only the query can inspect a stale snapshot, to retain field names and provenance.
pub struct StreamResults<'a, S>(ResultSelection<'a, S>);

enum ResultSelection<'a, S> {
    Current(&'a S),
    Stale(&'a S),
    Missing,
}

impl<'a, S: StreamSnapshot> StreamResults<'a, S> {
    pub fn from_view<R: Deref<Target = S>, D>(
        view: FlowResultView<'a, R, D>,
        stale: impl FnOnce() -> Option<&'a R>,
    ) -> Self {
        Self(match view {
            FlowResultView::Current { snapshot, .. } => ResultSelection::Current(snapshot),
            FlowResultView::Stale { .. } => {
                stale().map_or(ResultSelection::Missing, |s| ResultSelection::Stale(s))
            }
            FlowResultView::Failed { .. } | FlowResultView::Missing { .. } => {
                ResultSelection::Missing
            }
        })
    }

    /// Legacy snapshots have no workspace guard. Callers must supply records
    /// from the same session as the document.
    pub fn from_snapshots(revision: u64, current: Option<&'a S>, stale: Option<&'a S>) -> Self {
        if let Some(s) = current.filter(|s| s.document_revision() == revision) {
            return Self(ResultSelection::Current(s));
        }
        Self(
            stale
                .filter(|s| s.document_revision() != revision)
                .or(current)
                .map_or(ResultSelection::Missing, ResultSelection::Stale),
        )
    }

    fn visit(
        &self,
        document: &FlowsheetDocument,
        id: &StreamId,
        mut emit: impl FnMut(StreamField<'_>, StreamValue, ValueSource<S::Id>),
    ) {
        let snapshot = match self.0 {
            ResultSelection::Current(s) | ResultSelection::Stale(s) => Some(s),
            ResultSelection::Missing => None,
        };
        let stream = snapshot.and_then(|s| s.stream(id));
        let source = snapshot.map_or(ValueSource::NoResult, |s| ValueSource::SolveResult {
            snapshot: s.id().clone(),
            revision: s.document_revision(),
            sequence: s.sequence(),
        });
        let mut result = |field: StreamField<'_>, number: Option<f64>| {
            let value = match number {
                None => StreamValue::Missing,
                Some(n) if matches!(self.0, ResultSelection::Current(_)) => StreamValue::Number(n),
                Some(_) => StreamValue::Stale,
            };
            emit(field, value, source.clone());
        };
        let values = stream.as_ref();
        result(StreamField::Temperature, values.map(|s| s.temperature_k));
        result(StreamField::Pressure, values.map(|s| s.pressure_pa));
        result(
            StreamField::MolarFlow,
            values.map(|s| s.total_molar_flow_mol_s),
        );
        for component in document.flowsheet.components.keys() {
            let value = values.and_then(|s| {
                s.overall_mole_fractions
                    .iter()
                    .find(|(c, _)| c == component.as_str())
                    .map(|(_, v)| *v)
            });
            result(StreamField::MoleFraction(component.as_str()), value);
        }
        if let Some(stream) = stream {
            for phase in stream.phases {
                result(
                    StreamField::PhaseFraction(phase.label),
                    Some(phase.phase_fraction),
                );
                result(
                    StreamField::PhaseMolarEnthalpy(phase.label),
                    phase.molar_enthalpy_j_per_mol,
                );
                for (component, value) in phase.composition {
                    result(
                        StreamField::PhaseMoleFraction {
                            phase: phase.label,
                            component,
                        },
                        Some(*value),
                    );
                }
            }
        }
    }
}
