//! Compare the same stored SI inputs across the inspector, browser and a fresh CLI.
use super::*;
use rf_ui::variable_browser::{
    ObjectId, ValueSource, ValueState, VariableBrowser, VariableField, VariableValue,
};
use rf_ui::{
    AppState, InspectorTarget, UnitInspectorDraftField, unit_inspector_parameter_is_explicit,
    unit_inspector_parameter_value,
};

const DUAL: &[u8] = include_bytes!(
    "../../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json"
);
const RECYCLE: &[u8] = include_bytes!(
    "../../../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
);

fn read_project(project: &Value, id: &str) -> (rf_types::RfResult<AppState>, i32, Value) {
    let f = Fixture::empty();
    let path = f.root.join("unit.json");
    fs::write(&path, serde_json::to_vec(project).unwrap()).unwrap();
    let app = load_project_app_state(&path);
    let (code, reply) = f.v3(
        "query",
        &json!({
            "schema_version":4, "project":"unit.json",
            "queries":[{"id":"fields","query":{"kind":"fields","target":{"unit":{"id":id}}}}]
        }),
    );
    (app, code, reply)
}

fn query(project: &Value, id: &str) -> (AppState, Value) {
    let (app, code, reply) = read_project(project, id);
    assert_eq!(code, 0, "{reply}");
    (app.unwrap(), reply["queries"][0]["value"].clone())
}

fn check_inputs(app: &AppState, id: &str, fields: &Value) {
    let before = app.clone();
    let flow = &app.workspace.document.flowsheet;
    let unit = &flow.units[&id.into()];
    let rows = VariableBrowser::from_workspace(&app.workspace)
        .variables(&ObjectId::Unit(unit.id.clone()))
        .unwrap();
    let wire = fields.as_array().unwrap();
    assert_eq!(rows.len(), wire.len());
    assert_eq!(wire[0]["variable"]["value"], unit.name);
    for (row, item) in rows.iter().zip(wire).skip(1) {
        use UnitInspectorDraftField::*;
        let (draft, key) = match row.id.field {
            VariableField::OutletTemperature => (OutletTemperatureK, "outlet_temperature"),
            VariableField::OutletPressure => (OutletPressurePa, "outlet_pressure"),
            VariableField::OutletASplitFraction => {
                (OutletASplitFraction, "outlet_a_split_fraction")
            }
            _ => panic!("unexpected unit input"),
        };
        let explicit = unit_inspector_parameter_is_explicit(unit, &draft);
        let baseline = unit_inspector_parameter_value(flow, &unit.id, &draft);
        assert_eq!(
            row.value,
            baseline.filter(|_| explicit).map(VariableValue::Number)
        );
        assert_eq!(row.source, ValueSource::DocumentInput);
        let var = &item["variable"];
        assert_eq!(
            var["target"],
            json!({"object":{"unit":id},"section":"inputs","field":key})
        );
        assert_eq!(var["source"]["kind"], "document_input");
        assert_eq!(var["unit"], row.unit_symbol());
        assert_eq!(var["writable"], true);
        let state = match row.state {
            ValueState::Valid => "valid",
            ValueState::Unspecified => "unspecified",
            ValueState::Invalid => "invalid",
            other => panic!("unexpected unit state {other:?}"),
        };
        assert_eq!(var["state"], state);
        // CLI suppresses invalid reads. The inspector keeps the value for correction.
        assert_eq!(
            var["value"],
            json!(baseline.filter(|_| row.state == ValueState::Valid))
        );
        let bounds = row.constraint.unwrap();
        assert_eq!(
            item["constraint"],
            json!({
                "minimum":bounds.minimum,"minimum_inclusive":bounds.minimum_inclusive,"maximum":bounds.maximum
            })
        );
    }
    assert_eq!(app, &before);
}

#[test]
fn mixer_uses_both_committed_feed_pressures_and_ignores_a_pending_draft() {
    let mut project: Value = serde_json::from_slice(DUAL).unwrap();
    project["document"]["flowsheet"]["units"]["feed-b"]["parameters"] =
        json!({"outlet_pressure_pa": 510_000.0});
    let (mut app, feed) = query(&project, "feed-a");
    assert_eq!(feed[2]["variable"]["state"], "unspecified");
    let id = "feed-a".into();
    let pressure = UnitInspectorDraftField::OutletPressurePa;
    assert_eq!(
        unit_inspector_parameter_value(&app.workspace.document.flowsheet, &id, &pressure),
        Some(650_000.0)
    );
    app.focus_inspector_target(InspectorTarget::Unit(id.clone()))
        .unwrap();
    assert!(
        app.update_unit_inspector_draft(&id, pressure, "400000")
            .unwrap()
            .is_dirty
    );
    check_inputs(&app, "feed-a", &feed);
    let (_, mixer) = query(&project, "mixer-1");
    assert_eq!(mixer[1]["constraint"]["maximum"], 510_000.0);
    assert_eq!(mixer[1]["variable"]["state"], "invalid");
    check_inputs(&app, "mixer-1", &mixer);

    let ports = &mut project["document"]["flowsheet"]["units"]["mixer-1"]["ports"];
    ports[0]["stream_id"] = Value::Null;
    let (app, partial) = query(&project, "mixer-1");
    assert_eq!(partial[1]["constraint"]["maximum"], Value::Null);
    assert_eq!(partial[1]["variable"]["state"], "valid");
    check_inputs(&app, "mixer-1", &partial);
}

#[test]
fn editing_defaults_are_not_values_and_only_restricted_units_publish_a_limit() {
    let mut project: Value = serde_json::from_slice(DUAL).unwrap();
    project["document"]["flowsheet"]["units"]["feed-a"]["ports"][0]["stream_id"] = Value::Null;
    let (app, fields) = query(&project, "feed-a");
    let flow = &app.workspace.document.flowsheet;
    assert_eq!(
        unit_inspector_parameter_value(
            flow,
            &"feed-a".into(),
            &UnitInspectorDraftField::OutletTemperatureK
        ),
        Some(298.15)
    );
    assert_eq!(fields[1]["variable"]["state"], "unspecified");
    check_inputs(&app, "feed-a", &fields);

    // Check each intact example at the same boundary as the dual-feed case.
    for (id, bytes, maximum) in [
        (
            "heater-1",
            &include_bytes!(
                "../../../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json"
            )[..],
            Some(120_000.),
        ),
        (
            "cooler-1",
            &include_bytes!(
                "../../../../examples/flowsheets/feed-cooler-flash-binary-hydrocarbon.rfproj.json"
            )[..],
            Some(700_000.),
        ),
        (
            "valve-1",
            &include_bytes!(
                "../../../../examples/flowsheets/feed-valve-flash-binary-hydrocarbon.rfproj.json"
            )[..],
            Some(700_000.),
        ),
        ("flash-1", DUAL, None),
    ] {
        let (app, fields) = query(&serde_json::from_slice(bytes).unwrap(), id);
        let pressure = fields.as_array().unwrap().last().unwrap();
        assert_eq!(pressure["variable"]["target"]["field"], "outlet_pressure");
        assert_eq!(pressure["constraint"]["maximum"], json!(maximum));
        check_inputs(&app, id, &fields);
    }
}

#[test]
fn split_fraction_is_explicit_only_and_includes_both_endpoints() {
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    for (ratio, state) in [
        (None, "unspecified"),
        (Some(0.), "valid"),
        (Some(1.), "valid"),
    ] {
        project["document"]["flowsheet"]["units"]["splitter-1"]["parameters"] =
            json!({"outlet_a_split_fraction":ratio});
        let (app, fields) = query(&project, "splitter-1");
        assert_eq!(fields.as_array().unwrap().len(), 2);
        assert_eq!(fields[1]["variable"]["state"], state);
        assert_eq!(
            fields[1]["constraint"],
            json!({"minimum":0.0,"minimum_inclusive":true,"maximum":1.0})
        );
        check_inputs(&app, "splitter-1", &fields);
    }

    // V4 rejects out-of-range ratios at decode time, before any field reads.
    project["document"]["flowsheet"]["units"]["splitter-1"]["parameters"]["outlet_a_split_fraction"] =
        json!(1.1);
    let (loaded, code, reply) = read_project(&project, "splitter-1");
    assert_eq!(
        loaded.unwrap_err().code(),
        rf_types::ErrorCode::InvalidInput
    );
    assert_eq!(code, 2, "{reply}");
    assert_eq!(reply["error"]["stage"], "project", "{reply}");
    assert_eq!(reply["queries"], json!([]), "{reply}");
}
