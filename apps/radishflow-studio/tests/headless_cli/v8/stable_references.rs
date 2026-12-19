use super::*;
use rf_ui::{
    InspectorTarget, StreamInspectorDraftField,
    project_query::{ProjectField, ProjectFieldValue, ProjectObjectId, ProjectQuery},
    variable_browser::{VariableDescriptor, VariableReferenceError},
};

pub(super) fn watch(app: &mut AppState, variable: VariableId) -> StableVariableReference {
    let workspace = &mut app.workspace;
    assert_eq!(
        workspace
            .edit_variable_watch_list(&VariableWatchCommand::Add(variable.clone()))
            .unwrap(),
        VariableWatchOutcome::Added
    );
    let text = workspace.variable_watch_list.entries().last().unwrap();
    let watched: StableVariableReference = text.parse().unwrap();
    assert_eq!(watched.variable(), &variable);
    watched
}

pub(super) fn compare_watched(
    app: &AppState,
    reference: &StableVariableReference,
) -> VariableDescriptor {
    let workspace = &app.workspace;
    let before = workspace.clone();
    assert!(
        workspace
            .variable_watch_list
            .entries()
            .contains(&reference.to_string())
    );
    let field = reference.read(workspace).unwrap();
    assert_eq!(reference.resolve(workspace).unwrap(), field.id);
    let id = reference.variable();
    let project = ProjectQuery::new(workspace);
    let object = project.reference(ProjectObjectId::Flow(id.object.clone()));
    let key = ProjectField::Flow {
        section: id.section,
        field: id.field.clone(),
    };
    let row = project
        .fields(&object)
        .unwrap()
        .into_iter()
        .find(|r| r.field == key)
        .unwrap();
    let ProjectFieldValue::Flow(batch) = row.value else {
        panic!("expected a flow field")
    };
    assert_eq!(field.id, *id);
    assert_eq!(field, batch);
    assert_eq!(workspace, &before);
    field
}

#[test]
fn watched_creation_survives_history_but_does_not_follow_reused_ids() {
    use VariableReferenceError::*;
    let f = Fixture::empty();
    let mut app = saved_project(&f);
    let feed = feed_reference(&app);
    let heater = app
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap()
        .unit_id;
    let id = VariableId {
        document: app.workspace.document.metadata.document_id.clone(),
        object: ObjectId::Unit(heater.clone()),
        section: VariableSection::Inputs,
        field: VariableField::Name,
    };
    let watched = watch(&mut app, id.clone());
    assert_eq!(
        StableVariableReference::for_saved_variable(&app.workspace, id.clone()),
        Err(ObjectNotSaved)
    );
    dispatch_document_lifecycle(&mut app, Lifecycle::Save).unwrap();
    assert_eq!(saved_reference(&app, id.clone()), watched);
    let name = VariableValue::Text("Renamed heater".into());
    write_variable(&mut app, id.clone(), name.clone());
    assert_eq!(compare_watched(&app, &watched).value, Some(name));
    let absent = watched
        .to_string()
        .replace("/inputs/name", "/inputs/outlet_a_split_fraction")
        .parse::<StableVariableReference>()
        .unwrap();
    assert_eq!(absent.read(&app.workspace), Err(FieldMissing));
    app.delete_unit(&heater, UNIX_EPOCH).unwrap();
    assert_eq!(watched.read(&app.workspace), Err(ObjectMissing));
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(saved_reference(&app, id.clone()), watched);
    app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(absent.read(&app.workspace), Err(ObjectMissing));
    dispatch_document_lifecycle(&mut app, Lifecycle::Save).unwrap();
    let mut reopened = load_project_app_state(&f.root.join(PROJECT)).unwrap();
    assert!(
        reopened
            .workspace
            .variable_watch_list
            .entries()
            .contains(&watched.to_string())
    );
    assert_eq!(watched.read(&reopened.workspace), Err(ObjectMissing));
    let replacement = reopened
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    assert_eq!(replacement.unit_id, heater);
    assert_eq!(absent.read(&reopened.workspace), Err(ObjectRecreated));
    dispatch_document_lifecycle(&mut reopened, Lifecycle::Save).unwrap();
    let current = saved_reference(&reopened, id);
    assert_ne!(watched, current);
    assert_eq!(watched.read(&reopened.workspace), Err(ObjectRecreated));

    let queries = json!([
        query("input", &feed),
        query("old", &absent),
        query("new", &current),
        query("bad", "rfvar:1/broken"),
        query("last", &feed)
    ]);
    let (code, reply) = f.v3("query", &request(PROJECT, queries));
    assert_eq!(code, 2, "{reply}");
    let rows = &reply["queries"];
    assert_query_error(&rows[1], "old", "object_recreated");
    assert_eq!(reply["error"], rows[1]["error"]);
    assert_eq!(rows[2]["value"]["reference"], current.to_string());
    assert_query_error(&rows[3], "bad", "invalid_variable_reference");
    assert_eq!(rows[0]["value"]["variable"]["value"], 10.0);
    assert_eq!(rows[4]["id"], "last");
    assert_eq!(rows[4]["value"], rows[0]["value"]);
}

fn open_recycle(path: &Path) -> AppState {
    let radishflow_studio::StudioProjectOpen::Editable(app) =
        radishflow_studio::read_studio_project_with_support(
            path,
            rf_store::project_v4::FlowPlanSupport::SinglePhaseRecycle,
        )
        .unwrap()
    else {
        panic!("expected an editable single-phase recycle project")
    };
    *app
}

fn save_recycle(app: &mut AppState, path: &Path) {
    let host = radishflow_studio::StudioGuiPlatformHost::from_project_app(
        &radishflow_studio::StudioRuntimeConfig::default(),
        app.clone(),
    )
    .unwrap();
    let prepared = host.prepare_flow_plan_save(path).unwrap().unwrap();
    assert_eq!(
        prepared.support(),
        rf_store::project_v4::FlowPlanSupport::SinglePhaseRecycle
    );
    dispatch_document_lifecycle(
        app,
        Lifecycle::SavePreparedFlowPlan {
            prepared: Box::new(prepared),
            capability_confirmed: true,
        },
    )
    .unwrap();
}

#[test]
fn recycle_watches_read_only_committed_values_and_qualified_results() {
    let f = Fixture::empty();
    let path = f.root.join(PROJECT);
    fs::write(
        &path,
        include_bytes!(
            "../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
        ),
    )
    .unwrap();
    let mut app = open_recycle(&path);
    initialize_identities(&mut app, &path);
    let input = stream_flow(&app, "a-out", VariableSection::Inputs);
    let result = stream_flow(&app, "product", VariableSection::Results);
    let feed = watch(&mut app, input);
    let product = watch(&mut app, result);
    save_recycle(&mut app, &path);
    let index = StoredAuthCacheIndex::new(
        "https://example.invalid",
        "test",
        StoredCredentialReference::new("test", "test"),
    );
    radishflow_studio::WorkspaceSolveService::new()
        .run_from_auth_cache(&mut app, f.root.join("cache"), &index, "unused")
        .unwrap();
    let accepted = compare_watched(&app, &product);
    assert_eq!(accepted.state, ValueState::Valid);
    assert!(matches!(accepted.source, ValueSource::SolveResult { .. }));
    assert!(matches!(accepted.value, Some(VariableValue::Number(n)) if (n - 5.0).abs() < 1e-9));
    let stream = rf_types::StreamId::new("a-out");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
        .unwrap();
    let formal = compare_watched(&app, &feed);
    assert_eq!(formal.value, Some(VariableValue::Number(2.0)));
    assert_eq!(formal.unit_symbol(), "mol/s");
    assert_eq!(formal.source, ValueSource::DocumentInput);
    assert_eq!(compare_watched(&app, &product), accepted);
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(
        compare_watched(&app, &feed).value,
        Some(VariableValue::Number(4.0))
    );
    let stale = compare_watched(&app, &product);
    assert_eq!(stale.source, accepted.source);
    assert_eq!(stale.state, ValueState::Stale);
    assert_eq!(stale.value, None);
    save_recycle(&mut app, &path);
    let reopened = open_recycle(&path);
    let missing = compare_watched(&reopened, &product);
    assert_eq!(missing.state, ValueState::Missing);
    assert_eq!(missing.source, ValueSource::NoResult);
    assert_eq!(missing.value, None);
    assert_eq!(
        compare_watched(&reopened, &feed).value,
        Some(VariableValue::Number(4.0))
    );

    // v8 predates this plan. Whole-project protection precedes individual reference checks.
    let queries = json!([
        query("feed", &feed),
        query("result", &product),
        query("bad", "broken")
    ]);
    let (code, reply) = f.v3("query", &request(PROJECT, queries));
    assert_eq!(code, 2, "{reply}");
    assert_eq!(reply["project"]["read_only"], true);
    for (row, id) in ["feed", "result", "bad"].into_iter().enumerate() {
        assert_query_error(&reply["queries"][row], id, "unsupported_capability");
    }
    assert!(!f.root.join("cache").exists());
}
