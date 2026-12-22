use super::*;
use rf_types::{StreamId, UnitId};
use rf_ui::project_query::{ProjectField, ProjectObjectId, ProjectQuery};
use rf_ui::variable_browser::{
    ObjectId, ValueState, VariableField, VariableId, VariableSection, VariableValue,
};
use rf_ui::variable_commands::VariableWriteRequest;

pub(in crate::workspace_run_owner) fn independent_feeds(count: usize) -> rf_model::Flowsheet {
    let source = rf_store::parse_project_file_json(include_str!(
        "../../../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json"
    ))
    .unwrap()
    .document
    .flowsheet;
    let feed = &source.units[&UnitId::new("feed-a")];
    let feed_stream = &source.streams[&StreamId::new("stream-feed-a")];
    let mut flow = source.clone();
    flow.units.clear();
    flow.streams.clear();
    for index in 1..=count {
        let mut unit = feed.clone();
        let mut stream = feed_stream.clone();
        unit.id = format!("feed-{index:04}").into();
        stream.id = format!("stream-{index:04}").into();
        unit.ports[0].stream_id = Some(stream.id.clone());
        flow.units.insert(unit.id.clone(), unit);
        flow.streams.insert(stream.id.clone(), stream);
    }
    flow
}

#[test]
fn solved_stream_catalog_tracks_input_changes_and_published_results() {
    const COUNT: usize = 128;
    let mut app = AppState::new(FlowsheetDocument::new(
        independent_feeds(COUNT),
        DocumentMetadata::new("many-feeds", "Independent feeds", UNIX_EPOCH),
    ));
    let mut owner = WorkspaceRunOwner::new();
    let mut run = |app: &mut AppState| {
        spawn(&mut owner, app, load(), &ThreadSpawner);
        let result = drain(&mut owner, app);
        assert_eq!(result.outcome, WorkspaceExecutionOutcome::Succeeded);
        assert_eq!(result.disposition, FlowRunDisposition::Applied);
    };
    let variable = VariableId {
        document: app.workspace.document.metadata.document_id.clone(),
        object: ObjectId::Stream(format!("stream-{COUNT:04}").into()),
        section: VariableSection::Results,
        field: VariableField::MolarFlow,
    };
    let check = |app: &AppState, state, expected: Option<f64>| {
        let query = ProjectQuery::new(&app.workspace);
        let mut streams = 0;
        for (object, fields) in query.field_catalog() {
            let ProjectObjectId::Flow(ObjectId::Stream(_)) = object.reference.object else {
                continue;
            };
            streams += 1;
            assert!(fields.iter().any(|row| matches!(
                row.field,
                ProjectField::Flow {
                    section: VariableSection::Results,
                    field: VariableField::PhaseMoleFraction { .. }
                }
            )));
        }
        assert_eq!(streams, COUNT);
        let row = query.flow_variables().read(&variable).unwrap();
        assert_eq!(row.state, state);
        assert_eq!(row.value, expected.map(VariableValue::Number));
        row.source
    };

    run(&mut app);
    let original = check(&app, ValueState::Valid, Some(2.0));
    app.write_variable(
        VariableWriteRequest {
            variable: VariableId {
                section: VariableSection::Inputs,
                ..variable.clone()
            },
            expected_revision: app.workspace.document.revision,
            value: VariableValue::Number(4.0),
        },
        now(),
    )
    .unwrap();
    assert_eq!(check(&app, ValueState::Stale, None), original);
    run(&mut app);
    assert_ne!(check(&app, ValueState::Valid, Some(4.0)), original);
}
