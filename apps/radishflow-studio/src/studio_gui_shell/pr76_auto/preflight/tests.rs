use super::*;
use rf_store::project_v4::{FlowPlanSupport, ProjectV4Read, StoredFlowPlan, parse_with_support};
use rf_types::{ComponentId, StreamId};

fn example() -> (Flowsheet, BTreeMap<UnitId, f64>) {
    let file = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"
    ));
    let ProjectV4Read::Editable(project) = parse_with_support(file, FlowPlanSupport::Pr76).unwrap()
    else {
        panic!("expected an editable PR76 example")
    };
    let StoredFlowPlan::Pr76(plan) = project.steady_state_plan else {
        panic!("expected an acyclic plan")
    };
    let mut flow = project.document.flowsheet;
    // The example normally takes the package from the CLI request.
    flow.set_property_package_id(Some("synthetic-quaternary-v17".into()))
        .unwrap();
    (flow, plan.heat_duties_w)
}

#[test]
fn missing_package_components_or_equipment_is_not_a_failure() {
    let (mut flow, duties) = example();
    let unbound = check(&flow, &duties, false).unwrap_err();
    assert!(unbound.basis && !unbound.blocking);
    let components = std::mem::take(&mut flow.components);
    let empty = check(&flow, &duties, true).unwrap_err();
    assert!(empty.basis && !empty.blocking);
    flow.components = components;
    flow.units.clear();
    flow.streams.clear();
    let empty = check(&flow, &BTreeMap::new(), true).unwrap_err();
    assert!(!empty.basis && !empty.blocking && empty.unit.is_none());
    flow.set_property_package_id(None).unwrap();
    let undeclared = check(&flow, &BTreeMap::new(), true).unwrap_err();
    assert!(undeclared.basis && !undeclared.blocking);
}

#[test]
fn invalid_pressure_and_stale_heat_duty_block_before_scheduling() {
    let (mut flow, mut duties) = example();
    let heater = UnitId::from("u-heater");
    flow.units
        .get_mut(&heater)
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(5_000_001.0);
    let pressure = check(&flow, &duties, true).unwrap_err();
    assert_eq!(pressure.unit.as_ref(), Some(&heater));
    assert!(pressure.blocking && pressure.pressure);
    flow.units
        .get_mut(&heater)
        .unwrap()
        .parameters
        .outlet_pressure_pa = None;
    duties.insert(UnitId::from("removed"), 1.0);
    let stale = check(&flow, &duties, true).unwrap_err();
    assert!(stale.blocking && stale.en.contains("solver.pr76.unknown_heat_duty_target"));
}

#[test]
fn flash_requires_explicit_pressure_even_when_temperature_is_specified() {
    let (mut flow, duties) = example();
    let id = UnitId::from("u-flash");
    for temperature in [None, Some(320.0)] {
        let params = &mut flow.units.get_mut(&id).unwrap().parameters;
        params.outlet_temperature_k = temperature;
        params.outlet_pressure_pa = None;
        let before = flow.clone();
        let issue = check(&flow, &duties, true).unwrap_err();
        assert_eq!(issue.unit.as_ref(), Some(&id));
        assert!(issue.pressure && !issue.basis && !issue.blocking);
        assert_eq!(flow, before);
        flow.units
            .get_mut(&id)
            .unwrap()
            .parameters
            .outlet_pressure_pa = Some(2_000_000.0);
        check(&flow, &duties, true).unwrap();
    }
}

#[test]
fn absent_duty_differs_from_zero_and_valve_pressure_can_be_inherited() {
    let (mut flow, mut duties) = example();
    let id = UnitId::from("u-heater");
    flow.units
        .get_mut(&UnitId::from("u-valve"))
        .unwrap()
        .parameters
        .outlet_pressure_pa = None;
    duties.clear();
    let issue = check(&flow, &duties, true).unwrap_err();
    assert_eq!(issue.unit.as_ref(), Some(&id));
    assert!(!issue.blocking);
    duties.insert(id.clone(), 0.0);
    check(&flow, &duties, true).unwrap();
    flow.units
        .get_mut(&id)
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(370.0);
    let conflict = check(&flow, &duties, true).unwrap_err();
    assert!(
        conflict.blocking
            && conflict
                .en
                .contains("solver.pr76.conflicting_heat_specifications")
    );
    duties.clear();
    check(&flow, &duties, true).unwrap();
}

#[test]
fn missing_feed_recipe_is_incomplete_but_an_invalid_applied_recipe_blocks() {
    let (mut flow, duties) = example();
    let outlet = StreamId::from("s-feed");
    let feed = UnitId::from("u-feed");
    let comp = ComponentId::from("comp-a");
    flow.streams
        .get_mut(&outlet)
        .unwrap()
        .overall_mole_fractions
        .remove(&comp);
    let partial = check(&flow, &duties, true).unwrap_err();
    assert_eq!(partial.unit.as_ref(), Some(&feed));
    assert!(!partial.blocking);
    flow.streams
        .get_mut(&outlet)
        .unwrap()
        .overall_mole_fractions
        .insert(comp, 0.8);
    let invalid = check(&flow, &duties, true).unwrap_err();
    assert!(invalid.blocking && invalid.en.contains("studio.pr76.feed_total"));
    let stream = flow.streams.get_mut(&outlet).unwrap();
    stream.overall_mole_fractions.clear();
    stream.total_molar_flow_mol_s = 0.0;
    let initial = check(&flow, &duties, true).unwrap_err();
    assert_eq!(initial.unit.as_ref(), Some(&feed));
    assert!(!initial.blocking);
}

#[test]
fn missing_port_is_incomplete_but_dangling_or_duplicate_bindings_block() {
    let (mut flow, duties) = example();
    let valve = UnitId::from("u-valve");
    flow.units.get_mut(&valve).unwrap().ports[0].stream_id = None;
    let incomplete = check(&flow, &duties, true).unwrap_err();
    assert_eq!(incomplete.unit.as_ref(), Some(&valve));
    assert!(!incomplete.blocking && incomplete.en.contains("inlet"));
    assert!(matches!(incomplete.connection.as_deref(),
        Some(SpecificationTarget::Port(port)) if port.unit_id == valve && port.port_name == "inlet"));
    for (stream, code) in [
        ("missing", "missing_stream_reference"),
        ("s-feed", "duplicate_downstream_sink"),
    ] {
        flow.units.get_mut(&valve).unwrap().ports[0].stream_id = Some(stream.into());
        let issue = check(&flow, &duties, true).unwrap_err();
        assert!(issue.blocking && issue.en.contains(code));
    }
}

#[test]
fn loop_is_a_blocking_topology_conflict_even_if_all_ports_are_connected() {
    let (mut flow, duties) = example();
    let valve = UnitId::from("u-valve");
    flow.units.get_mut(&valve).unwrap().ports[0].stream_id = Some("s-throttled".into());
    flow.units.get_mut(&UnitId::from("u-flash")).unwrap().ports[0].stream_id =
        Some("s-heated".into());
    let issue = check(&flow, &duties, true).unwrap_err();
    assert_eq!(issue.unit.as_ref(), Some(&valve));
    assert!(issue.blocking && issue.en.contains("self_loop_cycle"));
}
