use rf_app::{NumericInputBaseline, UnitInputError, UnitInputField, UnitInputRules};
use rf_model::{Flowsheet, UnitId, UnitNode};

use UnitInputField::{OutletASplitFraction, OutletPressurePa, OutletTemperatureK};

// The application must ask the host again when its constraints change.
struct Rules {
    pressure_limit: f64,
}

#[derive(Debug, PartialEq)]
struct AboveLimit;

impl UnitInputRules for Rules {
    type Violation = AboveLimit;

    fn default_value(&self, _: &UnitNode, field: UnitInputField) -> Option<f64> {
        match field {
            OutletTemperatureK => Some(300.0),
            OutletPressurePa => Some(100_000.0),
            OutletASplitFraction => panic!("a split fraction has no inherited or default input"),
        }
    }

    fn check(
        &self,
        _: &Flowsheet,
        _: &UnitNode,
        field: UnitInputField,
        value: f64,
    ) -> Result<(), AboveLimit> {
        if field == OutletPressurePa && value > self.pressure_limit {
            return Err(AboveLimit);
        }
        Ok(())
    }
}

#[test]
fn unit_variables_preserve_declared_order_and_rejected_values_without_edit_hints() {
    use rf_app::{UnitInputValue, unit_variables};

    let mut unit = UnitNode::new("u", "Unit", "test", vec![]);
    unit.parameters.outlet_pressure_pa = Some(110_000.);
    unit.parameters.outlet_a_split_fraction = Some(0.);
    let read = |pressure_limit| {
        let rules = Rules { pressure_limit };
        let flow = Flowsheet::new("query");
        let fields = [OutletASplitFraction, OutletPressurePa, OutletTemperatureK];
        unit_variables(&unit, fields.into_iter(), |field, value| {
            assert_ne!(
                field, OutletTemperatureK,
                "defaults are not committed values"
            );
            rules.check(&flow, &unit, field, value)
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(
        read(100_000.),
        [
            (OutletASplitFraction, UnitInputValue::Valid(0.)),
            (
                OutletPressurePa,
                UnitInputValue::Invalid {
                    value: 110_000.,
                    violation: AboveLimit
                }
            ),
            (OutletTemperatureK, UnitInputValue::Unspecified),
        ]
    );
    assert_eq!(read(110_000.)[1].1, UnitInputValue::Valid(110_000.));
    let only_split = unit_variables(&unit, std::iter::once(OutletASplitFraction), |_, _| {
        Ok::<_, AboveLimit>(())
    });
    assert_eq!(
        only_split.collect::<Vec<_>>(),
        [(OutletASplitFraction, UnitInputValue::Valid(0.))]
    );
}

#[test]
fn defaults_are_only_hints_and_equal_numbers_keep_their_source() {
    let rules = Rules {
        pressure_limit: 120_000.0,
    };
    let mut flow = Flowsheet::new("partial");
    let id = UnitId::new("u");
    flow.insert_unit(UnitNode::new(id.clone(), "Unit", "test", vec![]))
        .unwrap();
    let unit = &flow.units[&id];
    let baseline = OutletTemperatureK.baseline(&flow, unit, &rules);
    assert_eq!(baseline, NumericInputBaseline::Default(300.0));
    assert!(baseline.changes_specification(300.0));
    assert_eq!(
        OutletTemperatureK.adoptable_value(&flow, unit, &rules),
        Ok(Some(300.0))
    );
    assert_eq!(
        OutletASplitFraction.baseline(&flow, unit, &rules),
        NumericInputBaseline::Missing
    );
    assert_eq!(
        OutletASplitFraction.adoptable_value(&flow, unit, &rules),
        Ok(None)
    );
    assert!(unit.parameters.is_empty());

    OutletTemperatureK
        .apply(&mut flow, &id, 300.0, &rules)
        .unwrap();
    let unit = &flow.units[&id];
    let specified = OutletTemperatureK.baseline(&flow, unit, &rules);
    assert_ne!(specified, baseline);
    assert!(!specified.changes_specification(300.0));
    assert_eq!(
        OutletTemperatureK.adoptable_value(&flow, unit, &rules),
        Ok(None)
    );
    assert_eq!(unit.parameters.outlet_pressure_pa, None);
}

#[test]
fn preview_adoption_and_commit_recheck_the_same_live_rule_before_writing() {
    let mut rules = Rules {
        pressure_limit: 100_000.0,
    };
    let mut flow = Flowsheet::new("unit");
    let id = UnitId::new("u");
    flow.insert_unit(UnitNode::new(id.clone(), "Unit", "test", vec![]))
        .unwrap();
    let before = flow.clone();
    let pressure = OutletPressurePa
        .adoptable_value(&flow, &flow.units[&id], &rules)
        .unwrap()
        .unwrap();
    OutletPressurePa
        .validate(&flow, &id, pressure, &rules)
        .unwrap();
    rules.pressure_limit = 90_000.0;
    assert_eq!(
        OutletPressurePa.adoptable_value(&flow, &flow.units[&id], &rules),
        Err(AboveLimit)
    );
    let rejected = Err(UnitInputError::Rejected(AboveLimit));
    assert_eq!(
        OutletPressurePa.validate(&flow, &id, pressure, &rules),
        rejected
    );
    assert_eq!(
        OutletPressurePa.apply(&mut flow, &id, pressure, &rules),
        rejected
    );
    assert_eq!(
        OutletPressurePa.apply(&mut flow, &UnitId::new("absent"), pressure, &rules),
        Err(UnitInputError::MissingUnit)
    );
    assert_eq!(flow, before);
}
