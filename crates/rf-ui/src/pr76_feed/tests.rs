use super::*;
use rf_model::{BubbleDewWindow, Component, PhaseState, UnitOperationParameters, UnitPort};
use rf_types::{ComponentId, PhaseEquilibriumRegion, PhaseLabel, StreamId};

fn fixture() -> (Flowsheet, UnitId, StreamId, FeedInput) {
    let mut flow = Flowsheet::new("test");
    for id in ["b", "a"] {
        flow.insert_component(Component::new(id, "same label"))
            .unwrap();
    }
    let unit = UnitId::new("feed");
    let stream = StreamId::new("s");
    flow.insert_stream(MaterialStreamState::new(stream.clone(), "Source"))
        .unwrap();
    flow.insert_unit(UnitNode::new(
        unit.clone(),
        "Feed",
        "feed",
        vec![UnitPort::new(
            "outlet",
            PortDirection::Outlet,
            PortKind::Material,
            Some(stream.clone()),
        )],
    ))
    .unwrap();
    let input = FeedInput {
        temperature_k: 330.0,
        pressure_pa: 5_000_000.0,
        molar_flow_mol_s: 10.0,
        fractions: Composition::from([(ComponentId::new("b"), 0.0), (ComponentId::new("a"), 1.0)]),
    };
    (flow, unit, stream, input)
}

#[test]
fn first_apply_installs_explicit_tp_and_full_id_keyed_composition_without_mutating_source() {
    let (flow, unit, stream, input) = fixture();
    let initial = FeedInput::read(&flow, &unit).unwrap();
    assert_eq!(initial.molar_flow_mol_s, 0.0);
    assert!(initial.fractions.is_empty());
    assert!(initial.applied(&flow, &unit).is_err());
    let next = input.applied(&flow, &unit).unwrap();
    assert_eq!(FeedInput::read(&flow, &unit).unwrap(), initial);
    assert_eq!(FeedInput::read(&next, &unit).unwrap(), input);
    let params = &next.units[&unit].parameters;
    assert_eq!(params.outlet_temperature_k, Some(330.0));
    assert_eq!(params.outlet_pressure_pa, Some(5_000_000.0));
    assert_eq!(
        next.streams[&stream].overall_mole_fractions[&ComponentId::new("b")],
        0.0
    );
    assert_eq!(input.applied(&next, &unit).unwrap(), next);
}

#[test]
fn effective_overrides_win_and_repeated_apply_keeps_even_derived_fields() {
    let (mut flow, unit, stream, mut input) = fixture();
    let outlet = flow.streams.get_mut(&stream).unwrap();
    outlet.pressure_pa = input.pressure_pa;
    outlet.total_molar_flow_mol_s = input.molar_flow_mol_s;
    outlet.overall_mole_fractions = input.fractions.clone();
    outlet.phases.push(PhaseState::new(
        PhaseLabel::Vapor,
        1.0,
        input.fractions.clone(),
    ));
    outlet.bubble_dew_window = Some(BubbleDewWindow::new(
        PhaseEquilibriumRegion::VaporOnly,
        1.0,
        1.0,
        2.0,
        2.0,
    ));
    flow.units.get_mut(&unit).unwrap().parameters = UnitOperationParameters {
        outlet_temperature_k: Some(input.temperature_k),
        ..Default::default()
    };
    assert_eq!(FeedInput::read(&flow, &unit).unwrap(), input);
    assert_eq!(input.applied(&flow, &unit).unwrap(), flow);
    input.temperature_k = 331.0;
    let changed = input.applied(&flow, &unit).unwrap();
    assert_eq!(
        changed.units[&unit].parameters.outlet_temperature_k,
        Some(331.0)
    );
    assert_eq!(changed.units[&unit].parameters.outlet_pressure_pa, None);
    assert_eq!(changed.streams[&stream].temperature_k, 331.0);
    assert!(changed.streams[&stream].phases.is_empty());
    assert!(changed.streams[&stream].bubble_dew_window.is_none());
    flow.units
        .get_mut(&unit)
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(-5.0);
    let bad = FeedInput::read(&flow, &unit).unwrap();
    assert_eq!(bad.pressure_pa, -5.0);
    assert!(bad.applied(&flow, &unit).is_err());
    assert_eq!(
        input.applied(&flow, &unit).unwrap().units[&unit]
            .parameters
            .outlet_pressure_pa,
        Some(5_000_000.0)
    );
}

#[test]
fn invalid_fields_including_unbalanced_or_incomplete_recipes_cannot_commit() {
    let (flow, unit, stream, input) = fixture();
    let a = ComponentId::new("a");
    let b = ComponentId::new("b");
    let reject = |input: FeedInput| {
        let error = input.applied(&flow, &unit).unwrap_err();
        assert_eq!(
            error.context().related_unit_ids(),
            std::slice::from_ref(&unit)
        );
        assert_eq!(
            error.context().related_stream_ids(),
            std::slice::from_ref(&stream)
        );
        error
    };
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        reject(FeedInput {
            temperature_k: bad,
            ..input.clone()
        });
        reject(FeedInput {
            pressure_pa: bad,
            ..input.clone()
        });
        reject(FeedInput {
            molar_flow_mol_s: bad,
            ..input.clone()
        });
    }
    for bad in [-1.0, 0.0, 0.9, 1.1, f64::NAN, f64::INFINITY] {
        let mut invalid = input.clone();
        invalid.fractions.insert(a.clone(), bad);
        let error = reject(invalid);
        assert_eq!(
            error.context().related_composition_stream_ids(),
            std::slice::from_ref(&stream)
        );
    }
    let mut invalid = input.clone();
    invalid.fractions.remove(&b);
    let error = reject(invalid.clone());
    assert_eq!(
        error.context().related_component_ids(),
        std::slice::from_ref(&b)
    );
    invalid.fractions.insert("absent".into(), 0.0);
    assert_eq!(reject(invalid).context().related_component_ids().len(), 2);
    assert!(flow.streams[&stream].overall_mole_fractions.is_empty());
    assert!(flow.units[&unit].parameters.is_empty());
}

#[test]
fn incomplete_graph_is_allowed_but_a_missing_or_ambiguous_outlet_is_not() {
    let (flow, unit, stream, input) = fixture();
    let reject = |invalid: Flowsheet| {
        assert!(FeedInput::read(&invalid, &unit).is_err());
        assert!(input.applied(&invalid, &unit).is_err());
    };
    let mut invalid = flow.clone();
    invalid.streams.remove(&stream);
    reject(invalid);
    for change in [
        |n: &mut UnitNode| n.kind = "heater".into(),
        |n: &mut UnitNode| n.ports[0].direction = PortDirection::Inlet,
        |n: &mut UnitNode| n.ports[0].kind = PortKind::Energy,
        |n: &mut UnitNode| n.ports[0].name = "wrong".into(),
        |n: &mut UnitNode| n.ports[0].stream_id = None,
        |n: &mut UnitNode| n.ports.push(n.ports[0].clone()),
    ] {
        let mut invalid = flow.clone();
        change(invalid.units.get_mut(&unit).unwrap());
        reject(invalid);
    }
    let mut graph = flow;
    let mut copy = graph.units[&unit].clone();
    copy.id = "duplicate".into();
    graph.insert_unit(copy).unwrap();
    reject(graph.clone());
    let other = graph.units.get_mut(&UnitId::new("duplicate")).unwrap();
    other.kind = "heater".into();
    other.ports[0].direction = PortDirection::Inlet;
    other.ports[0].name = "inlet".into();
    assert!(input.applied(&graph, &unit).is_ok());
}
