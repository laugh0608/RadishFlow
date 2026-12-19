use super::*;
use crate::variable_browser::{
    ValueSource, ValueState, VariableDescriptor, VariableField, VariableSection, VariableValue,
};
use crate::{
    DiagnosticSeverity, DiagnosticSummary, PhaseStateSnapshot, RunStatus, SolveSnapshot,
    StreamStateSnapshot,
};
use rf_model::{Component, StreamId};

const TEMPERATURE: ProjectField = ProjectField::Flow {
    section: VariableSection::Results,
    field: VariableField::Temperature,
};

fn id(index: usize) -> StreamId {
    StreamId::new(format!("s-{index:05}"))
}

fn flow(count: usize) -> AppState {
    let mut flow = Flowsheet::new("stream-lookup");
    flow.insert_component(Component::new("a", "A")).unwrap();
    for i in 0..count {
        flow.insert_stream(MaterialStreamState::new(id(i), "Stream"))
            .unwrap();
    }
    AppState::new(FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("stream-lookup", "Lookup", UNIX_EPOCH),
    ))
}

// Distinct values and phase keys expose stale positions and duplicate-ID changes.
fn publish(app: &mut AppState, sequence: u64, ids: impl IntoIterator<Item = usize>) {
    let revision = app.workspace.document.revision;
    let mut snapshot = SolveSnapshot::new(
        format!("snapshot-{sequence}"),
        revision,
        sequence,
        RunStatus::Converged,
        DiagnosticSummary::new(revision, DiagnosticSeverity::Info, "test result"),
    );
    snapshot.streams = ids
        .into_iter()
        .enumerate()
        .map(|(position, i)| StreamStateSnapshot {
            stream_id: id(i),
            label: "Stream".into(),
            temperature_k: 300. + sequence as f64 + position as f64 * 0.01,
            pressure_pa: 100_000.,
            total_molar_flow_mol_s: 2.,
            overall_mole_fractions: vec![("a".into(), 1.)],
            phases: vec![PhaseStateSnapshot {
                label: format!("phase-{sequence}-{position}"),
                phase_fraction: 1.,
                composition: vec![("a".into(), 1.)],
                molar_enthalpy_j_per_mol: Some(1200.),
            }],
            bubble_dew_window: None,
        })
        .collect();
    app.store_snapshot(snapshot);
}

fn assert_catalog_matches_direct_reads(app: &AppState) {
    let query = ProjectQuery::new(&app.workspace);
    let mut objects = query.objects().into_iter();
    for (object, fields) in query.field_catalog() {
        assert_eq!(objects.next(), Some(object.clone()));
        let direct = query.fields(&object.reference).unwrap();
        assert_eq!(fields.len(), direct.len());
        for (metadata, row) in fields.iter().zip(direct) {
            assert_eq!(metadata.field, row.field);
        }
    }
    assert_eq!(objects.next(), None);

    let expected = query
        .flow_variables()
        .search("")
        .into_iter()
        .filter(|row| row.id.section == VariableSection::Results)
        .collect::<Vec<_>>();
    let mut actual = Vec::new();
    query.flow_variables().visit_results(|row| actual.push(row));
    assert_eq!(actual, expected);
}

fn temperature(app: &AppState, index: usize) -> VariableDescriptor {
    let query = ProjectQuery::new(&app.workspace);
    let reference = query.reference(ProjectObjectId::Flow(ObjectId::Stream(id(index))));
    let row = query.read_field(&reference, &TEMPERATURE).unwrap();
    let ProjectFieldValue::Flow(value) = row.value else {
        panic!("stream result")
    };
    value
}

fn phase(app: &AppState, index: usize) -> Option<String> {
    let target = ProjectObjectId::Flow(ObjectId::Stream(id(index)));
    ProjectQuery::new(&app.workspace)
        .field_catalog()
        .find(|(object, _)| object.reference.object == target)
        .unwrap()
        .1
        .into_iter()
        .find_map(|entry| match entry.field {
            ProjectField::Flow {
                section: VariableSection::Results,
                field: VariableField::PhaseFraction(label),
            } => Some(label),
            _ => None,
        })
}

#[test]
fn catalog_and_direct_values_share_first_match_and_snapshot_qualification() {
    use crate::result_query::ResultStatus;
    for n in [8, 512] {
        let mut app = flow(n);
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Missing);
        assert_catalog_matches_direct_reads(&app);
        assert_eq!(phase(&app, 2), None);

        // Stream 2 occurs twice and the final document stream has no result.
        publish(&mut app, 1, std::iter::once(2).chain((0..n - 1).rev()));
        let before = app.workspace.clone();
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Current);
        assert_catalog_matches_direct_reads(&app);
        assert_eq!(phase(&app, 2).as_deref(), Some("phase-1-0"));
        assert_eq!(
            temperature(&app, 2).value,
            Some(VariableValue::Number(301.))
        );
        assert_eq!(phase(&app, n - 1), None);
        assert_eq!(temperature(&app, n - 1).state, ValueState::Missing);
        assert_eq!(app.workspace, before);

        app.set_flowsheet_property_package_id(Some("changed".into()), UNIX_EPOCH)
            .unwrap();
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Stale);
        assert_catalog_matches_direct_reads(&app);
        let stale = temperature(&app, 2);
        assert_eq!(stale.state, ValueState::Stale);
        assert_eq!(stale.value, None);
        assert!(matches!(
            stale.source,
            ValueSource::SolveResult { sequence: 1, .. }
        ));
        assert_eq!(phase(&app, 2).as_deref(), Some("phase-1-0"));
        assert_eq!(temperature(&app, n - 1).state, ValueState::Missing);

        publish(&mut app, 2, 0..n);
        assert_catalog_matches_direct_reads(&app);
        assert_eq!(phase(&app, 2).as_deref(), Some("phase-2-2"));
        assert_eq!(
            temperature(&app, 2).value,
            Some(VariableValue::Number(302.02))
        );
        assert_eq!(temperature(&app, n - 1).state, ValueState::Valid);

        // Same inputs and row count, different order and phase keys.
        publish(&mut app, 3, (0..n).rev());
        assert_catalog_matches_direct_reads(&app);
        assert_eq!(phase(&app, n - 1).as_deref(), Some("phase-3-0"));
        assert_eq!(
            temperature(&app, n - 1).value,
            Some(VariableValue::Number(303.))
        );
        let revision = app.workspace.document.revision;
        app.record_failure(
            revision,
            RunStatus::Error,
            DiagnosticSummary::new(revision, DiagnosticSeverity::Error, "failed"),
        );
        assert_catalog_matches_direct_reads(&app);
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Failed);
        assert_eq!(phase(&app, 2), None);
        assert_eq!(temperature(&app, 2).source, ValueSource::NoResult);
    }
}

#[test]
fn bulk_index_requires_enough_lookups_and_rows_and_preserves_the_first_position() {
    use rf_app::stream_query::StreamSnapshot;
    let mut app = flow(512);
    publish(&mut app, 1, 0..8);
    let small: &crate::FlowSnapshotHeader = crate::latest_snapshot(&app.workspace).unwrap();
    assert!(small.stream_positions(512).is_none());

    publish(&mut app, 2, std::iter::once(7).chain((0..511).rev()));
    let large: &crate::FlowSnapshotHeader = crate::latest_snapshot(&app.workspace).unwrap();
    assert!(large.stream_positions(8).is_none());
    let positions = large.stream_positions(512).unwrap();
    assert_eq!(positions.len(), 511);
    assert_eq!(positions[&id(7)], 0);
    assert!(!positions.contains_key(&id(511)));
    assert!(large.stream_at(&id(7), 1).is_none());
    assert!(large.stream_at(&id(7), 512).is_none());
}
