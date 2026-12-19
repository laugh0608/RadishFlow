//! Numeric stream variables in SI. Only qualified results expose numbers.
//! Hosts keep the solver payloads, display units and edit controls.

use std::collections::HashMap;
use std::ops::Deref;

use crate::result_query::FlowResultView;
use crate::variable_reference::VariableSection;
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

    /// Bulk traversal may index positions within this immutable snapshot.
    /// An index must select the same first match as stream(), including duplicates.
    fn stream_positions(&self, _expected_lookups: usize) -> Option<HashMap<&StreamId, usize>> {
        None
    }

    /// Resolve a position from stream_positions() on the same snapshot.
    fn stream_at(
        &self,
        id: &StreamId,
        _position: usize,
    ) -> Option<StreamResultRef<'_, impl Iterator<Item = PhaseResultRef<'_>>>> {
        self.stream(id)
    }
}

impl FlowsheetDocument {
    /// Non-feed outlets mark stream specifications as templates. Bulk queries
    /// can collect the bindings once. A single read may stop at the first match.
    pub fn stream_template_ids(&self) -> impl Iterator<Item = &StreamId> {
        self.flowsheet
            .units
            .values()
            .filter(|unit| unit.kind != "feed")
            .flat_map(|unit| unit.outlets())
            .filter_map(|port| port.stream_id.as_ref())
    }

    /// Emit inputs before results. An absent source stream emits nothing.
    pub fn visit_stream_variables<S: StreamSnapshot>(
        &self,
        id: &StreamId,
        results: &StreamResults<'_, S>,
        mut emit: impl FnMut(StreamField<'_>, StreamValue, ValueSource<S::Id>),
    ) {
        let Some(stream) = self.flowsheet.streams.get(id) else {
            return;
        };
        let source = if self.stream_template_ids().any(|bound| bound == id) {
            ValueSource::StreamTemplate
        } else {
            ValueSource::DocumentInput
        };
        self.visit_inputs(stream, |field, value| emit(field, value(), source.clone()));
        results.visit_variables(self, id, emit);
    }

    /// Visit only result fields in document order. Snapshot order and extra
    /// snapshot records never determine which streams belong to this document.
    pub fn visit_stream_results<S: StreamSnapshot>(
        &self,
        results: &StreamResults<'_, S>,
        mut emit: impl FnMut(&StreamId, StreamField<'_>, StreamValue, ValueSource<S::Id>),
    ) {
        for id in self.flowsheet.streams.keys() {
            results.visit_variables(self, id, |field, value, source| {
                emit(id, field, value, source)
            });
        }
    }

    /// Follow the same ordered keys and snapshot selection as a value read,
    /// without resolving compositions or exposing numbers from a stale result.
    pub fn visit_stream_field_keys<S: StreamSnapshot>(
        &self,
        id: &StreamId,
        results: &StreamResults<'_, S>,
        mut emit: impl FnMut(VariableSection, StreamField<'_>),
    ) {
        let Some(stream) = self.flowsheet.streams.get(id) else {
            return;
        };
        self.visit_inputs(stream, |field, _| emit(VariableSection::Inputs, field));
        results.visit_fields(self, id, |field, _| emit(VariableSection::Results, field));
    }

    fn visit_inputs(
        &self,
        stream: &rf_model::MaterialStreamState,
        mut emit: impl FnMut(StreamField<'_>, &dyn Fn() -> StreamValue),
    ) {
        emit(StreamField::Temperature, &|| {
            StreamValue::Number(stream.temperature_k)
        });
        emit(StreamField::Pressure, &|| {
            StreamValue::Number(stream.pressure_pa)
        });
        emit(StreamField::MolarFlow, &|| {
            StreamValue::Number(stream.total_molar_flow_mol_s)
        });
        // Project components first, then any extra committed components exactly once.
        let components = &self.flowsheet.components;
        let composition = &stream.overall_mole_fractions;
        for component in components.keys().chain(
            composition
                .keys()
                .filter(|id| !components.contains_key(*id)),
        ) {
            emit(StreamField::MoleFraction(component.as_str()), &|| {
                composition
                    .get(component)
                    .copied()
                    .map_or(StreamValue::Unspecified, StreamValue::Number)
            });
        }
    }
}

/// Only the query can inspect a stale snapshot, to retain field names and provenance.
pub struct StreamResults<'a, S> {
    selection: ResultSelection<'a, S>,
    positions: Option<HashMap<&'a StreamId, usize>>,
}

enum ResultSelection<'a, S> {
    Current(&'a S),
    Stale(&'a S),
    Missing,
}

impl<'a, S: StreamSnapshot> StreamResults<'a, S> {
    fn new(selection: ResultSelection<'a, S>) -> Self {
        Self {
            selection,
            positions: None,
        }
    }

    /// Prepare repeated reads only after qualifying the active or stale snapshot.
    pub fn for_catalog(mut self, expected_lookups: usize) -> Self {
        self.positions = self
            .snapshot()
            .and_then(|snapshot| snapshot.stream_positions(expected_lookups));
        self
    }

    pub fn from_view<R: Deref<Target = S>, D>(
        view: FlowResultView<'a, R, D>,
        stale: impl FnOnce() -> Option<&'a R>,
    ) -> Self {
        Self::new(match view {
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
            return Self::new(ResultSelection::Current(s));
        }
        Self::new(
            stale
                .filter(|s| s.document_revision() != revision)
                .or(current)
                .map_or(ResultSelection::Missing, ResultSelection::Stale),
        )
    }

    fn snapshot(&self) -> Option<&'a S> {
        match self.selection {
            ResultSelection::Current(s) | ResultSelection::Stale(s) => Some(s),
            ResultSelection::Missing => None,
        }
    }

    fn visit_variables(
        &self,
        document: &FlowsheetDocument,
        id: &StreamId,
        mut emit: impl FnMut(StreamField<'_>, StreamValue, ValueSource<S::Id>),
    ) {
        let source = self
            .snapshot()
            .map_or(ValueSource::NoResult, |s| ValueSource::SolveResult {
                snapshot: s.id().clone(),
                revision: s.document_revision(),
                sequence: s.sequence(),
            });
        self.visit_fields(document, id, |field, number| {
            let value = match number() {
                None => StreamValue::Missing,
                Some(n) if matches!(self.selection, ResultSelection::Current(_)) => {
                    StreamValue::Number(n)
                }
                Some(_) => StreamValue::Stale,
            };
            emit(field, value, source.clone());
        });
    }

    // Keep number lookup private and lazy. Metadata visitors never invoke it.
    fn visit_fields(
        &self,
        document: &FlowsheetDocument,
        id: &StreamId,
        emit: impl FnMut(StreamField<'_>, &dyn Fn() -> Option<f64>),
    ) {
        if let Some(index) = &self.positions {
            let stream = self
                .snapshot()
                .and_then(|s| s.stream_at(id, *index.get(id)?));
            emit_result_fields(document, stream, emit);
        } else {
            let stream = self.snapshot().and_then(|s| s.stream(id));
            emit_result_fields(document, stream, emit);
        }
    }
}

fn emit_result_fields<'a>(
    document: &FlowsheetDocument,
    stream: Option<StreamResultRef<'a, impl Iterator<Item = PhaseResultRef<'a>>>>,
    mut emit: impl FnMut(StreamField<'_>, &dyn Fn() -> Option<f64>),
) {
    let values = stream.as_ref();
    emit(StreamField::Temperature, &|| {
        values.map(|s| s.temperature_k)
    });
    emit(StreamField::Pressure, &|| values.map(|s| s.pressure_pa));
    emit(StreamField::MolarFlow, &|| {
        values.map(|s| s.total_molar_flow_mol_s)
    });
    for component in document.flowsheet.components.keys() {
        emit(StreamField::MoleFraction(component.as_str()), &|| {
            values?
                .overall_mole_fractions
                .iter()
                .find(|(c, _)| c == component.as_str())
                .map(|(_, v)| *v)
        });
    }
    if let Some(stream) = stream {
        for phase in stream.phases {
            emit(StreamField::PhaseFraction(phase.label), &|| {
                Some(phase.phase_fraction)
            });
            emit(StreamField::PhaseMolarEnthalpy(phase.label), &|| {
                phase.molar_enthalpy_j_per_mol
            });
            for (component, value) in phase.composition {
                emit(
                    StreamField::PhaseMoleFraction {
                        phase: phase.label,
                        component,
                    },
                    &|| Some(*value),
                );
            }
        }
    }
}
