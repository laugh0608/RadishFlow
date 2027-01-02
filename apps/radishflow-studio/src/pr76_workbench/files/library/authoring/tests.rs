use super::*;
use rf_model::{Component, MaterialStreamState};
use rf_ui::{BuiltinUnitKind, CanvasSuggestedMaterialConnection, CanvasSuggestedStreamBinding};
use serde_json::{Value, json};

const DOC: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210";

#[test]
fn only_a_fresh_empty_project_is_a_modeling_v0() {
    assert!(blank("doc-pr76-acyclic", "原模板").is_err());
    assert!(blank(DOC, "  ").is_err());
    let bytes = blank(DOC, "新建模型").unwrap();
    check(&bytes, DOC, true).unwrap();
    check(&bytes, DOC, false).unwrap();
    assert!(check(&bytes, OTHER, false).is_err());
    let mut body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["schemaVersion"], 4);
    assert_eq!(body["document"]["metadata"]["title"], "新建模型");
    assert_eq!(body["document"]["flowsheet"]["units"], json!({}));
    assert_eq!(body["document"]["flowsheet"]["streams"], json!({}));
    body["document"]["revision"] = json!(1);
    let revised = serde_json::to_vec(&body).unwrap();
    check(&revised, DOC, false).unwrap();
    assert!(check(&revised, DOC, true).is_err());
}

#[test]
fn strict_v4_reader_rejects_ambiguous_or_unsupported_project_bytes() {
    let bytes = blank(DOC, "能力").unwrap();
    let duplicate = std::str::from_utf8(&bytes)
        .unwrap()
        .replacen('{', r#"{"schemaVersion":4,"#, 1);
    assert!(check(duplicate.as_bytes(), DOC, false).is_err());
    let mut body: Value = serde_json::from_slice(&bytes).unwrap();
    body["requiredCapabilities"][0]["version"] = json!(999);
    assert!(check(&serde_json::to_vec(&body).unwrap(), DOC, false).is_err());
    let mut body: Value = serde_json::from_slice(&bytes).unwrap();
    body["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"] = json!({"missing": 1.0});
    assert!(check(&serde_json::to_vec(&body).unwrap(), DOC, false).is_err());
    let mut old: Value = serde_json::from_slice(saved::INITIAL).unwrap();
    old["document"]["metadata"]["documentId"] = json!(DOC);
    old["document"]["metadata"]["title"] = old["document"]["flowsheet"]["name"].clone();
    assert!(check(&serde_json::to_vec(&old).unwrap(), DOC, false).is_err());
}

#[test]
fn additional_project_capabilities_and_lossy_display_units_cannot_be_saved() {
    use rf_types::units::{MeasurementUnit, QuantityKind};
    let mut app = blank_pr76_app(DOC, "能力", SystemTime::now());
    assert!(supports(&app, DOC));
    let mut units = app.workspace.project_presentation.display_units().clone();
    units
        .set_unit(QuantityKind::Power, MeasurementUnit::Kilowatt)
        .unwrap();
    app.workspace.project_presentation = rf_ui::ProjectPresentationState::for_new_project(units);
    assert!(!supports(&app, DOC));
    app.workspace.project_presentation = Default::default();
    app.workspace
        .install_saved_object_identities(Default::default());
    assert!(!supports(&app, DOC));

    let bytes = blank(DOC, "能力").unwrap();
    let mut body =
        project_v4::parse_with_support(std::str::from_utf8(&bytes).unwrap(), FlowPlanSupport::Pr76)
            .unwrap();
    let ProjectV4Read::Editable(project) = &mut body else {
        panic!("editable blank")
    };
    project.object_identities = Some(Default::default());
    let text = project_v4::to_pretty_json_with_support(&body, FlowPlanSupport::Pr76).unwrap();
    assert!(check(text.as_bytes(), DOC, false).is_err());
}

fn unfinished() -> AppState {
    let mut app = blank_pr76_app(DOC, "未完成", SystemTime::now());
    let mut create = |kind| {
        app.create_builtin_unit(kind, SystemTime::now())
            .unwrap()
            .unit_id
    };
    let feed = create(BuiltinUnitKind::Feed);
    let heater = create(BuiltinUnitKind::Heater);
    create(BuiltinUnitKind::Valve);
    create(BuiltinUnitKind::FlashDrum);
    create(BuiltinUnitKind::Heater);
    let connection = CanvasSuggestedMaterialConnection {
        stream: CanvasSuggestedStreamBinding::Create {
            stream: MaterialStreamState::new("s1", "进料"),
        },
        source_unit_id: feed,
        source_port: "outlet".into(),
        sink_unit_id: Some(heater),
        sink_port: Some("inlet".into()),
    };
    app.commit_material_connection(&connection, SystemTime::now())
        .unwrap();
    app
}

// Exercise the same decision on the live workspace and its persisted v4 body.
fn assert_allowed(app: &AppState, allowed: bool) {
    assert_eq!(supports(app, DOC), allowed);
    let mut body: Value = serde_json::from_slice(&blank(DOC, "未完成").unwrap()).unwrap();
    body["document"]["flowsheet"] = json!(app.workspace.document.flowsheet);
    let bytes = serde_json::to_vec(&body).unwrap();
    assert_eq!(check(&bytes, DOC, false).is_ok(), allowed);
    assert!(check(&bytes, DOC, true).is_err());
}

#[test]
fn partial_graph_requires_valid_references_ports_and_unconfigured_thermo() {
    let app = unfinished();
    assert_allowed(&app, true);
    assert!(!supports(&app, OTHER));
    let rejected = |edit: fn(&mut Flowsheet)| {
        let mut candidate = unfinished();
        edit(&mut candidate.workspace.document.flowsheet);
        assert_allowed(&candidate, false);
    };
    rejected(|f| {
        f.set_property_package_id(Some("undeclared".into()))
            .unwrap()
    });
    rejected(|f| f.insert_component(Component::new("comp", "占位")).unwrap());
    rejected(|f| {
        let unit = f.units.values_mut().find(|u| u.kind == "valve").unwrap();
        unit.ports[0].name = "bad".into();
    });
    rejected(|f| {
        let unit = f.units.values_mut().find(|u| u.kind == "valve").unwrap();
        unit.ports[0].stream_id = Some("missing".into());
    });
    rejected(|f| {
        let unit = f.units.values_mut().find(|u| u.kind == "valve").unwrap();
        unit.ports[1].stream_id = Some("s1".into());
    });
    rejected(|f| {
        let unit = f.units.values_mut().find(|u| u.kind == "heater").unwrap();
        unit.kind = "cooler".into();
    });
}

#[test]
fn unfinished_neighbors_do_not_mask_a_disconnected_cycle() {
    let mut app = unfinished();
    let flow = &mut app.workspace.document.flowsheet;
    for id in ["a", "b"] {
        flow.insert_stream(MaterialStreamState::new(id, id))
            .unwrap();
    }
    let valve = flow.units.values_mut().find(|u| u.kind == "valve").unwrap();
    valve.ports[0].stream_id = Some("b".into());
    valve.ports[1].stream_id = Some("a".into());
    let heater = flow
        .units
        .values_mut()
        .find(|u| u.kind == "heater" && u.ports.iter().all(|p| p.stream_id.is_none()))
        .unwrap();
    heater.ports[0].stream_id = Some("a".into());
    let heater_id = heater.id.clone();
    assert_allowed(&app, true);
    app.workspace
        .document
        .flowsheet
        .units
        .get_mut(&heater_id)
        .unwrap()
        .ports[1]
        .stream_id = Some("b".into());
    assert_allowed(&app, false);
}

#[test]
fn model_basis_preserves_incomplete_recipes_but_rejects_corrupt_values_and_unknown_ids() {
    let mut model = unfinished();
    let flow = &mut model.workspace.document.flowsheet;
    flow.set_property_package_id(Some(PACKAGE_ID.to_owned()))
        .unwrap();
    for id in ["comp-a", "comp-b", "comp-d"] {
        flow.insert_component(Component::new(id, id)).unwrap();
    }
    let outlet = flow.streams.values_mut().next().unwrap();
    outlet.total_molar_flow_mol_s = 1.;
    outlet.overall_mole_fractions = [("comp-a".into(), 1.), ("comp-b".into(), 0.)].into();
    // comp-d was added later. No entry for it may be invented on reload.
    assert_allowed(&model, true);
    let mut invalid = model.clone();
    let stream = invalid
        .workspace
        .document
        .flowsheet
        .streams
        .values_mut()
        .next()
        .unwrap();
    stream.overall_mole_fractions.insert("comp-b".into(), 0.1);
    assert_allowed(&invalid, false);
    let flow = &mut model.workspace.document.flowsheet;
    flow.insert_component(Component::new("other", "other"))
        .unwrap();
    assert_allowed(&model, false);
}
