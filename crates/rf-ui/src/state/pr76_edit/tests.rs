use super::*;
use crate::{DocumentMetadata, flow_plan::FlowPlanState};
use rf_unitops::{build_feed_node, build_flash_drum_node, build_heater_node, build_valve_node};
use std::time::UNIX_EPOCH;

fn fixture() -> AppState {
    let mut flow = Flowsheet::new("Equipment");
    for stream in ["feed", "heated", "throttled", "liquid", "vapor"] {
        flow.insert_stream(MaterialStreamState::new(stream, stream))
            .unwrap();
    }
    for unit in [
        build_feed_node("F", "Feed", "feed"),
        build_heater_node("H", "Heater", "feed", "heated"),
        build_valve_node("V", "Valve", "heated", "throttled"),
        build_flash_drum_node("D", "Flash", "throttled", "liquid", "vapor"),
    ] {
        flow.insert_unit(unit).unwrap();
    }
    let mut app = AppState::new(FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("equipment", "Equipment", UNIX_EPOCH),
    ));
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: BTreeMap::new(),
    });
    app
}

fn apply(app: &mut AppState, id: &str, spec: Specification) -> RfResult<bool> {
    app.apply_pr76_specification(
        &app.workspace.project_departure_checkpoint(),
        &UnitId::from(id),
        spec,
        UNIX_EPOCH,
    )
}

fn valve(pressure: Option<f64>) -> Specification {
    Specification::Valve {
        outlet_pressure_pa: pressure,
    }
}

fn flash(temperature: Option<f64>, pressure: Option<f64>) -> Specification {
    Specification::Flash {
        outlet_temperature_k: temperature,
        outlet_pressure_pa: pressure,
    }
}

fn heater(pressure: Option<f64>) -> Specification {
    Specification::Heater {
        heat_duty_w: Some(-2_500.0),
        outlet_pressure_pa: pressure,
        outlet_temperature_k: None,
    }
}

#[test]
fn unconfigured_feed_and_inherited_pressure_are_distinct_from_outlet_templates() {
    let mut app = fixture();
    let flow = &mut app.workspace.document.flowsheet;
    let valve_id = UnitId::new("V");
    let heater_id = UnitId::new("H");
    let feed_id = UnitId::new("F");
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), None);
    assert_eq!(pr76_inlet_pressure(flow, &heater_id), None);
    assert!(apply(&mut app, "H", heater(Some(500_000.0))).unwrap());
    assert!(apply(&mut app, "V", valve(Some(500_000.0))).unwrap());
    assert!(apply(&mut app, "H", heater(None)).unwrap());
    let flow = &mut app.workspace.document.flowsheet;
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), None);
    let stream = flow.streams.get_mut(&StreamId::new("feed")).unwrap();
    stream.pressure_pa = 800_000.0;
    stream.overall_mole_fractions.insert("a".into(), 1.0);
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), Some(800_000.0));
    flow.units
        .get_mut(&feed_id)
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(400_000.0);
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), Some(400_000.0));
    let before = app.clone();
    assert!(apply(&mut app, "V", valve(Some(500_000.0))).is_err());
    assert!(apply(&mut app, "H", heater(Some(400_001.0))).is_err());
    assert_eq!(app, before);
    assert!(apply(&mut app, "V", valve(Some(400_000.0))).unwrap());
    assert!(apply(&mut app, "V", valve(None)).unwrap());
    let flow = &app.workspace.document.flowsheet;
    assert_eq!(flow.units[&valve_id].parameters.outlet_pressure_pa, None);
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), Some(400_000.0));
}

#[test]
fn partial_ambiguous_and_cyclic_inheritance_has_no_known_limit() {
    let mut app = fixture();
    let flow = &mut app.workspace.document.flowsheet;
    let valve_id = UnitId::new("V");
    let heater_id = UnitId::new("H");
    let feed_id = UnitId::new("F");
    flow.units
        .get_mut(&feed_id)
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(400_000.0);
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), Some(400_000.0));
    flow.insert_unit(build_feed_node("F2", "Another", "feed"))
        .unwrap();
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), None);
    flow.units.get_mut(&heater_id).unwrap().ports[0].stream_id = None;
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), None);
    flow.units.get_mut(&heater_id).unwrap().ports[0].stream_id = Some("throttled".into());
    assert_eq!(pr76_inlet_pressure(flow, &valve_id), None);
}

#[test]
fn flash_pair_and_adiabatic_pressure_replay_with_heater_plan_and_valve() {
    let mut app = fixture();
    let initial = app.workspace.document.flowsheet.clone();
    let steps = [
        ("H", heater(Some(900_000.0))),
        ("V", valve(Some(500_000.0))),
        ("D", flash(Some(320.0), Some(550_000.0))),
        ("D", flash(None, Some(400_000.0))),
        ("D", flash(None, None)),
        ("V", valve(None)),
    ];
    let mut snapshots = vec![initial];
    for (id, spec) in steps {
        assert!(apply(&mut app, id, spec.clone()).unwrap());
        let before = app.clone();
        assert!(!apply(&mut app, id, spec).unwrap());
        assert_eq!(app, before);
        snapshots.push(app.workspace.document.flowsheet.clone());
    }
    let flash_id = UnitId::new("D");
    let tp = &snapshots[3];
    assert_eq!(
        tp.units[&flash_id].parameters.outlet_temperature_k,
        Some(320.0)
    );
    for stream in ["liquid", "vapor"] {
        let output = &tp.streams[&StreamId::new(stream)];
        assert_eq!(output.temperature_k, 320.0);
        assert_eq!(output.pressure_pa, 550_000.0);
    }
    assert_eq!(
        snapshots[4].units[&flash_id]
            .parameters
            .outlet_temperature_k,
        None
    );
    assert_eq!(
        snapshots[4].units[&flash_id].parameters.outlet_pressure_pa,
        Some(400_000.0)
    );
    assert_eq!(
        snapshots[5].units[&flash_id].parameters.outlet_pressure_pa,
        None
    );
    for snapshot in snapshots.iter().rev().skip(1) {
        assert!(app.undo_document_command(UNIX_EPOCH).unwrap().is_some());
        assert_eq!(&app.workspace.document.flowsheet, snapshot);
    }
    assert!(
        duties(app.workspace.flow_plan.current())
            .unwrap()
            .is_empty()
    );
    for snapshot in snapshots.iter().skip(1) {
        assert!(app.redo_document_command(UNIX_EPOCH).unwrap().is_some());
        assert_eq!(&app.workspace.document.flowsheet, snapshot);
    }
    assert_eq!(
        duties(app.workspace.flow_plan.current()).unwrap()[&UnitId::new("H")],
        -2_500.0
    );
}

#[test]
fn equipment_changes_preserve_reconnected_feed_inputs_beside_empty_templates() {
    let mut app = fixture();
    let retained = ["heated", "throttled", "vapor"].map(StreamId::new);
    let flow = &mut app.workspace.document.flowsheet;
    for id in &retained {
        let stream = flow.streams.get_mut(id).unwrap();
        stream.temperature_k = 304.0;
        stream.pressure_pa = 950_000.0;
        stream.total_molar_flow_mol_s = 2.0;
        stream.overall_mole_fractions.insert("a".into(), 1.0);
    }
    let originals = flow.streams.clone();
    assert!(apply(&mut app, "H", heater(Some(400_000.0))).unwrap());
    assert!(apply(&mut app, "V", valve(Some(300_000.0))).unwrap());
    assert!(apply(&mut app, "D", flash(Some(301.5), Some(280_000.0))).unwrap());
    let flow = &app.workspace.document.flowsheet;
    for id in &retained {
        assert_eq!(flow.streams[id], originals[id]);
    }
    let outlet = flow.stream(&StreamId::new("liquid")).unwrap();
    assert_eq!(outlet.temperature_k, 301.5);
    assert_eq!(outlet.pressure_pa, 280_000.0);
    assert_eq!(
        pr76_inlet_pressure(flow, &UnitId::new("V")),
        Some(400_000.0)
    );
}

#[test]
fn invalid_or_mistargeted_equipment_edits_never_publish_partial_changes() {
    let mut app = fixture();
    let before = app.clone();
    for (id, spec) in [
        ("V", heater(None)),
        ("H", valve(Some(400_000.0))),
        ("V", valve(Some(f64::INFINITY))),
        ("V", valve(Some(0.0))),
        ("V", flash(Some(300.0), Some(100_000.0))),
        ("D", flash(Some(325.0), None)),
        ("D", flash(Some(325.0), Some(-10.0))),
        ("D", flash(Some(f64::NAN), Some(100_000.0))),
        ("D", flash(None, Some(0.0))),
    ] {
        assert!(apply(&mut app, id, spec).is_err());
        assert_eq!(app, before);
    }
}
