use super::*;
use rf_model::{Component, Flowsheet, MaterialStreamState, UnitNode, UnitPort};
use rf_types::{PortDirection, PortKind, StreamId, units::DisplayUnitSet};

fn engineering(q: QuantityKind) -> MeasurementUnit {
    DisplayUnitSet::engineering().unit_for(q)
}

#[test]
fn new_feed_starts_blank_and_existing_values_round_trip_by_id() {
    let mut model = Flowsheet::new("Test");
    let id = UnitId::new("F1");
    let stream = StreamId::new("feed");
    model
        .insert_stream(MaterialStreamState::new(stream.clone(), "feed"))
        .unwrap();
    let outlet = UnitPort::new(
        "outlet",
        PortDirection::Outlet,
        PortKind::Material,
        Some(stream),
    );
    model
        .insert_unit(UnitNode::new(id.clone(), "Source", "feed", vec![outlet]))
        .unwrap();
    for key in ["b", "a"] {
        model
            .insert_component(Component::new(key, "Same name"))
            .unwrap();
    }
    let blank = Form::read(&model, &id, None, engineering).unwrap();
    assert!(!blank.dirty());
    assert!(blank.input().is_err());
    assert_eq!(blank.temperature.optional().unwrap(), None);
    assert_eq!(blank.pressure.optional().unwrap(), None);
    let Fields::Feed { flow, fractions } = &blank.fields else {
        panic!("expected Feed")
    };
    assert_eq!(flow.optional().unwrap(), None);
    assert!(
        fractions
            .values()
            .all(|field| field.optional().unwrap().is_none())
    );
    let input = FeedInput {
        temperature_k: 298.15,
        pressure_pa: 101325.0,
        molar_flow_mol_s: 2.524,
        fractions: BTreeMap::from([(ComponentId::new("a"), 1.0), (ComponentId::new("b"), 0.0)]),
    };
    let applied = input.applied(&model, &id).unwrap();
    let mut form = Form::read(&applied, &id, None, engineering).unwrap();
    assert!(!form.dirty());
    assert_eq!(form.input().unwrap(), Specification::Feed(input));
    let Fields::Feed { fractions, .. } = &mut form.fields else {
        panic!("expected Feed")
    };
    fractions.insert(
        ComponentId::new("a"),
        Field::new(
            QuantityKind::MoleFraction,
            MeasurementUnit::MolePerMole,
            Some(0.75),
        )
        .unwrap(),
    );
    assert!(form.input().is_err());
}

fn select(form: &mut Form, next: Mode, text: Option<&str>) {
    let Fields::Heater { mode, duty, .. } = &mut form.fields else {
        panic!("expected Heater")
    };
    *mode = next;
    if let Some(raw) = text {
        duty.replace(raw);
    }
}

#[test]
fn toggling_back_restores_the_original_specification_and_keeps_unsubmitted_text() {
    let mut model = Flowsheet::new("Test");
    let id = UnitId::new("H1");
    let mut heater = UnitNode::new(id.clone(), "Heater", "heater", vec![]);
    heater.parameters.outlet_temperature_k = Some(320.0);
    model.insert_unit(heater).unwrap();
    let mut form = Form::read(&model, &id, None, engineering).unwrap();
    let original = form.input().unwrap();
    for raw in ["", "1e-", "NaN", "inf"] {
        select(&mut form, Mode::Duty, Some(raw));
        assert!(form.dirty());
        assert!(form.input().is_err());
    }
    select(&mut form, Mode::Duty, Some("0"));
    let zero = Specification::Heater {
        outlet_temperature_k: None,
        heat_duty_w: Some(0.0),
        outlet_pressure_pa: None,
    };
    assert_eq!(form.input().unwrap(), zero);
    select(&mut form, Mode::Temperature, None);
    assert!(!form.dirty());
    assert_eq!(form.input().unwrap(), original);
    select(&mut form, Mode::Duty, None);
    assert_eq!(form.input().unwrap(), zero);
    select(&mut form, Mode::Unspecified, None);
    assert!(form.dirty());
    assert_eq!(
        form.input().unwrap(),
        Specification::Heater {
            outlet_temperature_k: None,
            heat_duty_w: None,
            outlet_pressure_pa: None
        }
    );
}

#[test]
fn duty_accepts_free_input_and_keeps_equivalent_values_out_of_history() {
    let mut model = Flowsheet::new("Test");
    let id = UnitId::new("E-101");
    model
        .insert_unit(UnitNode::new(id.clone(), "Heater", "heater", vec![]))
        .unwrap();
    let mut form = Form::read(&model, &id, Some(35_000.0), engineering).unwrap();
    for (text, expected_w) in [
        ("35 kW", 35_000.0),
        ("36.5 kW", 36_500.0),
        ("38 kW", 38_000.0),
        ("0 kW", 0.0),
        ("-2.5 kW", -2_500.0),
        ("35000 W", 35_000.0),
    ] {
        select(&mut form, Mode::Duty, Some(text));
        assert_eq!(form.dirty(), expected_w != 35_000.0);
        assert_eq!(
            form.input().unwrap(),
            Specification::Heater {
                outlet_temperature_k: None,
                heat_duty_w: Some(expected_w),
                outlet_pressure_pa: None,
            }
        );
    }
}

#[test]
fn original_zero_duty_is_configured_and_is_distinct_from_an_absent_duty() {
    let mut model = Flowsheet::new("Test");
    let id = UnitId::new("H1");
    model
        .insert_unit(UnitNode::new(id.clone(), "Heater", "heater", vec![]))
        .unwrap();
    let mut form = Form::read(&model, &id, Some(0.0), engineering).unwrap();
    assert!(!form.dirty());
    assert!(matches!(
        form.input().unwrap(),
        Specification::Heater {
            heat_duty_w: Some(0.0),
            ..
        }
    ));
    select(&mut form, Mode::Temperature, None);
    assert!(form.input().is_err());
    select(&mut form, Mode::Duty, Some("-2500"));
    assert!(form.dirty());
    assert!(matches!(
        form.input().unwrap(),
        Specification::Heater {
            heat_duty_w: Some(-2500.0),
            ..
        }
    ));
}
