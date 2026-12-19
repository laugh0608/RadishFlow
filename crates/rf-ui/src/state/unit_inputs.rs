//! Bind application inputs to the existing built-in specifications.
use super::*;
use rf_app::{UnitInputError, UnitInputField, UnitInputRules, UnitInputValue};
use rf_unitops::specifications::{
    InletPressureLimit, OutletPressureRule, ParameterViolation, UnitParameter,
    check_parameter_value, input_specification,
};

pub(crate) fn unit_input_fields(unit: &UnitNode) -> impl Iterator<Item = UnitInputField> {
    BuiltinUnitKind::parse(&unit.kind)
        .into_iter()
        .flat_map(fields)
}

fn fields(kind: BuiltinUnitKind) -> impl Iterator<Item = UnitInputField> {
    input_specification(kind)
        .parameters
        .iter()
        .map(|parameter| match parameter {
            UnitParameter::OutletTemperature => UnitInputField::OutletTemperatureK,
            UnitParameter::OutletPressure => UnitInputField::OutletPressurePa,
            UnitParameter::OutletASplitFraction => UnitInputField::OutletASplitFraction,
        })
}

fn check_input(
    kind: BuiltinUnitKind,
    field: UnitInputField,
    value: f64,
    limit: Option<&InletPressureLimit>,
) -> Result<(), ParameterViolation> {
    let parameter = match field {
        UnitInputField::OutletTemperatureK => UnitParameter::OutletTemperature,
        UnitInputField::OutletPressurePa => UnitParameter::OutletPressure,
        UnitInputField::OutletASplitFraction => UnitParameter::OutletASplitFraction,
    };
    check_parameter_value(kind, parameter, value, limit)
}

pub(crate) struct UnitVariable {
    pub field: UnitInputField,
    pub value: UnitInputValue<ParameterViolation>,
    pub max_pressure_pa: Option<f64>,
}

pub(crate) fn unit_variables<'a>(
    flow: &'a Flowsheet,
    unit: &'a UnitNode,
) -> impl Iterator<Item = UnitVariable> + 'a {
    BuiltinUnitKind::parse(&unit.kind)
        .into_iter()
        .flat_map(move |kind| {
            let limit =
                rf_flowsheet::pressure_context::document_pressure_context(flow, unit, kind).limit();
            let maximum = limit.as_ref().map(|l| l.pressure_pa);
            rf_app::unit_variables(unit, fields(kind), move |field, value| {
                check_input(kind, field, value, limit.as_ref())
            })
            .map(move |(field, value)| UnitVariable {
                field,
                value,
                max_pressure_pa: if field == UnitInputField::OutletPressurePa {
                    maximum
                } else {
                    None
                },
            })
        })
}

/// Adapt the built-in contracts without introducing unit-operation or solver
/// dependencies in the document application layer.
pub(crate) struct BuiltinInputRules;

impl UnitInputRules for BuiltinInputRules {
    type Violation = ParameterViolation;

    fn default_value(&self, unit: &UnitNode, field: UnitInputField) -> Option<f64> {
        use BuiltinUnitKind::*;
        use UnitInputField::*;
        match (BuiltinUnitKind::parse(&unit.kind)?, field) {
            (Feed | FlashDrum, OutletTemperatureK) => Some(298.15),
            (Heater, OutletTemperatureK) => Some(345.0),
            (Cooler, OutletTemperatureK) => Some(285.0),
            (Feed | Heater | Cooler | Mixer | FlashDrum, OutletPressurePa) => Some(101_325.0),
            (Valve, OutletPressurePa) => Some(90_000.0),
            _ => None,
        }
    }

    fn check(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
        field: UnitInputField,
        value: f64,
    ) -> Result<(), ParameterViolation> {
        let kind = BuiltinUnitKind::parse(&unit.kind).ok_or(ParameterViolation::Unsupported)?;
        let limit = if field == UnitInputField::OutletPressurePa {
            rf_flowsheet::pressure_context::document_pressure_context(flow, unit, kind).limit()
        } else {
            None
        };
        check_input(kind, field, value, limit.as_ref())
    }
}

pub fn unit_outlet_pressure_cannot_exceed_inlet(unit: &UnitNode) -> bool {
    BuiltinUnitKind::parse(&unit.kind).is_some_and(|kind| {
        input_specification(kind).outlet_pressure_rule != OutletPressureRule::Unrestricted
    })
}

pub fn inlet_pressure_limit(flowsheet: &Flowsheet, unit: &UnitNode) -> Option<f64> {
    let kind = BuiltinUnitKind::parse(&unit.kind)?;
    rf_flowsheet::pressure_context::document_pressure_context(flowsheet, unit, kind)
        .limit()
        .map(|limit| limit.pressure_pa)
}

pub(super) fn unit_input_error(
    flow: &Flowsheet,
    id: &UnitId,
    parameter: &str,
    error: UnitInputError<ParameterViolation>,
) -> RfError {
    match error {
        UnitInputError::MissingUnit => RfError::missing_entity("unit", id),
        UnitInputError::Rejected(ParameterViolation::Unsupported) => {
            RfError::invalid_input(format!(
                "unit `{id}` of kind `{}` does not support parameter `{parameter}`",
                flow.units[id].kind,
            ))
        }
        UnitInputError::Rejected(_) => RfError::invalid_input(format!(
            "unit parameter `{parameter}` is outside the supported SI constraint"
        )),
    }
}
