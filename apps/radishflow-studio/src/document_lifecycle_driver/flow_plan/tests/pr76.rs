use super::*;
use crate::flow_plan_actions::runtime_configuration_sha256;
use rf_model::{Flowsheet, MaterialStreamState};
use rf_ui::{
    BuiltinUnitKind, CanvasSuggestedMaterialConnection, CanvasSuggestedStreamBinding,
    SimulationMode, result_query::FlowResultView,
};
use std::time::UNIX_EPOCH;

const ACYCLIC: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"
));
const RECYCLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/automation/pr76-v17-synthetic/recycle.rfproj.json"
));

fn blank() -> AppState {
    let mut app = AppState::new(FlowsheetDocument::new(
        Flowsheet::new("Empty"),
        DocumentMetadata::new("pr76-edit", "Empty", UNIX_EPOCH),
    ));
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: Default::default(),
    });
    app
}

fn reopen(path: &Path) -> AppState {
    let StudioProjectOpen::Editable(app) = read_studio_project_for_editing(path).unwrap() else {
        panic!("expected editable PR76");
    };
    assert_eq!(project_save_version(&app), 4);
    assert!(!project_save_requires_upgrade(&app));
    assert!(app.workspace.command_history.is_empty());
    assert!(!app.workspace.project_save_state().has_unsaved_changes());
    assert_eq!(app.workspace.solve_session.mode, SimulationMode::Hold);
    assert!(matches!(
        app.workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    *app
}

#[test]
fn empty_plan_then_unfinished_graph_roundtrip_without_package_or_execution() {
    let dir = Directory::new();
    let path = dir.0.join("unconfigured.json");
    let mut app = blank();
    assert_eq!(project_save_version(&app), 4);
    assert!(project_save_requires_upgrade(&app));
    let pending = prepare_studio_flow_plan_save(&app, &path).unwrap().unwrap();
    assert_eq!(pending.support(), FlowPlanSupport::Pr76);
    assert_eq!(
        pending.compatibility(),
        project_save_compatibility(&app, &path).unwrap().as_ref()
    );
    assert!(pending.clone().commit(&mut app, false).is_err());
    assert!(!path.exists());
    pending.commit(&mut app, true).unwrap();

    let mut loaded = reopen(&path);
    assert_eq!(loaded.workspace.document, app.workspace.document);
    assert_eq!(
        loaded.workspace.flow_plan.current(),
        app.workspace.flow_plan.current()
    );
    let feed = loaded
        .create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
        .unwrap();
    let heater = loaded
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    loaded
        .create_builtin_unit(BuiltinUnitKind::Valve, UNIX_EPOCH)
        .unwrap();
    loaded
        .create_builtin_unit(BuiltinUnitKind::FlashDrum, UNIX_EPOCH)
        .unwrap();
    let connection = CanvasSuggestedMaterialConnection {
        stream: CanvasSuggestedStreamBinding::Create {
            stream: MaterialStreamState::new("s1", "Feed"),
        },
        source_unit_id: feed.unit_id,
        source_port: "outlet".into(),
        sink_unit_id: Some(heater.unit_id),
        sink_port: Some("inlet".into()),
    };
    loaded
        .validate_explicit_material_connection(&connection)
        .unwrap();
    loaded
        .commit_material_connection(&connection, UNIX_EPOCH)
        .unwrap();
    assert!(loaded.workspace.project_save_state().has_unsaved_changes());
    dispatch_document_lifecycle(&mut loaded, StudioDocumentLifecycleCommand::Save).unwrap();
    let restored = reopen(&path);
    assert_eq!(restored.workspace.document, loaded.workspace.document);
    let graph = &restored.workspace.document.flowsheet;
    assert!(graph.components.is_empty());
    assert_eq!(graph.property_package_id(), None);
    assert_eq!(graph.units.len(), 4);
    assert_eq!(graph.streams.len(), 1);
    assert!(
        graph
            .units
            .values()
            .any(|unit| unit.ports.iter().any(|port| port.stream_id.is_none()))
    );
    assert!(matches!(
        read_studio_project_for_review(&path).unwrap(),
        StudioProjectOpen::ReadOnly(_)
    ));
}

#[test]
fn opt_in_save_as_preserves_sample_inputs_heat_duty_identities_and_old_reader() {
    use rf_ui::variable_browser::{
        ObjectId, VariableField, VariableId, VariableSection, VariableWatchCommand,
        VariableWatchOutcome,
    };
    let dir = Directory::new();
    let source = dir.0.join("original.json");
    let target = dir.0.join("copy.json");
    fs::write(&source, ACYCLIC).unwrap();
    let mut app = reopen(&source);
    let before = runtime_configuration_sha256(app.workspace.flow_plan.current());
    assert_ne!(
        before,
        runtime_configuration_sha256(blank().workspace.flow_plan.current())
    );
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = app.workspace.flow_plan.current() else {
        panic!("wrong plan");
    };
    assert_eq!(heat_duties_w[&rf_types::UnitId::from("u-heater")], 35_000.0);
    dispatch_document_lifecycle(
        &mut app,
        StudioDocumentLifecycleCommand::SaveAs {
            path: target.clone(),
        },
    )
    .unwrap();
    let stored = |p: &Path| project_v4::read_with_support(p, FlowPlanSupport::Pr76).unwrap();
    assert_eq!(stored(&source), stored(&target));
    let init = prepare_object_identity_initialization(&app, &target).unwrap();
    dispatch_document_lifecycle(
        &mut app,
        StudioDocumentLifecycleCommand::InitializeObjectIdentities(Box::new(init)),
    )
    .unwrap();
    let mut loaded = reopen(&target);
    assert!(loaded.workspace.object_identities_enabled());
    assert_eq!(
        runtime_configuration_sha256(loaded.workspace.flow_plan.current()),
        before
    );
    let with_ids = stored(&target);
    dispatch_document_lifecycle(&mut loaded, StudioDocumentLifecycleCommand::Save).unwrap();
    assert_eq!(with_ids, stored(&target));
    let variable = VariableId {
        document: loaded.workspace.document.metadata.document_id.clone(),
        object: ObjectId::Unit("u-valve".into()),
        section: VariableSection::Inputs,
        field: VariableField::OutletPressure,
    };
    assert_eq!(
        loaded
            .workspace
            .edit_variable_watch_list(&VariableWatchCommand::Add(variable))
            .unwrap(),
        VariableWatchOutcome::Added
    );
    assert!(project_save_requires_upgrade(&loaded));
    assert!(
        dispatch_document_lifecycle(&mut loaded, StudioDocumentLifecycleCommand::Save).is_err()
    );
    assert_eq!(with_ids, stored(&target));
    dispatch_document_lifecycle(
        &mut loaded,
        StudioDocumentLifecycleCommand::SaveUpgraded {
            path: target.clone(),
        },
    )
    .unwrap();
    let reloaded = reopen(&target);
    assert_eq!(
        reloaded.workspace.variable_watch_list.entries(),
        loaded.workspace.variable_watch_list.entries()
    );
    assert_eq!(fs::read_to_string(source).unwrap(), ACYCLIC);
}

#[test]
fn external_changes_before_preparation_block_save_and_identity_initialization() {
    let dir = Directory::new();
    let path = dir.0.join("original.json");
    fs::write(&path, ACYCLIC).unwrap();
    let mut app = reopen(&path);
    let before = app.clone();
    let external = ACYCLIC.replace("35000.0", "39000.0");
    assert_ne!(external, ACYCLIC);
    fs::write(&path, &external).unwrap();
    let alias_dir = dir.0.join("sub");
    fs::create_dir(&alias_dir).unwrap();
    let alias = alias_dir.join("..").join("original.json");
    for target in [&path, &alias] {
        for error in [
            prepare_studio_flow_plan_save(&app, target).unwrap_err(),
            prepare_object_identity_initialization(&app, target).unwrap_err(),
        ] {
            assert_eq!(
                error.context().diagnostic_code(),
                Some("store.project.save_target_changed")
            );
        }
    }
    assert!(dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    fs::remove_file(&path).unwrap();
    assert!(dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).is_err());
    assert!(prepare_studio_flow_plan_save(&app, &alias).is_err());
    assert!(!path.exists());
    assert_eq!(app, before);

    fs::write(&path, ACYCLIC).unwrap();
    let init = prepare_object_identity_initialization(&app, &path).unwrap();
    init.commit(&mut app).unwrap();
    dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).unwrap();
    assert!(reopen(&path).workspace.object_identities_enabled());
}

#[test]
fn save_rechecks_source_and_target_without_publishing_on_failure() {
    let dir = Directory::new();
    let path = dir.0.join("target.json");
    let mut app = blank();
    let pending = prepare_studio_flow_plan_save(&app, &path).unwrap().unwrap();
    app.create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
        .unwrap();
    let baseline = app.clone();
    assert_eq!(
        pending
            .commit(&mut app, true)
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("workspace.project.save_source_changed")
    );
    assert_eq!(app, baseline);
    assert!(!path.exists());
    fs::write(&path, ACYCLIC).unwrap();
    let pending = prepare_studio_flow_plan_save(&app, &path).unwrap().unwrap();
    fs::write(&path, RECYCLE).unwrap();
    assert_eq!(
        pending
            .commit(&mut app, true)
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("store.project.save_target_changed")
    );
    assert_eq!(app, baseline);
    assert_eq!(fs::read_to_string(path).unwrap(), RECYCLE);
}

#[test]
fn recycle_unsupported_units_and_unknown_capabilities_are_never_edit_or_overwrite_targets() {
    let dir = Directory::new();
    let path = dir.0.join("preserve.json");
    let unknown = ACYCLIC.replace("radishflow.pr76-steady-state", "future.pr76");
    let cooler = ACYCLIC.replace("\"kind\": \"heater\"", "\"kind\": \"cooler\"");
    let mut app = blank();
    for raw in [RECYCLE, &unknown, &cooler] {
        fs::write(&path, raw).unwrap();
        let StudioProjectOpen::ReadOnly(original) = read_studio_project_for_editing(&path).unwrap()
        else {
            panic!("unexpected editable target");
        };
        assert_eq!(original.original_json(), raw);
        let baseline = app.clone();
        assert!(prepare_studio_flow_plan_save(&app, &path).is_err());
        assert!(prepare_object_identity_initialization(&app, &path).is_err());
        assert!(
            dispatch_document_lifecycle(
                &mut app,
                StudioDocumentLifecycleCommand::SaveUpgraded { path: path.clone() }
            )
            .is_err()
        );
        assert_eq!(app, baseline);
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    }
}

#[test]
fn missing_stream_and_component_references_are_not_unfinished_inputs() {
    let dir = Directory::new();
    let path = dir.0.join("damaged.json");
    let mut app = blank();
    let mut source: serde_json::Value = serde_json::from_str(ACYCLIC).unwrap();
    for (group, id) in [("streams", "s-feed"), ("components", "comp-d")] {
        let values = source["document"]["flowsheet"][group]
            .as_object_mut()
            .unwrap();
        let item = values.remove(id).unwrap();
        let original = source.to_string();
        fs::write(&path, &original).unwrap();
        assert!(read_studio_project_for_editing(&path).is_err());
        assert!(
            dispatch_document_lifecycle(
                &mut app,
                StudioDocumentLifecycleCommand::SaveUpgraded { path: path.clone() },
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        source["document"]["flowsheet"][group][id] = item;
    }
}
