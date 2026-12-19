//! Numeric unit inputs for one document. The host supplies the existing unit
//! specification and pressure rules, without pulling a solver into rf-app.

use rf_model::{
    Flowsheet, MaterialStreamState, StreamId, UnitId, UnitNode, UnitOperationParameters,
};

/// The source is part of the edit baseline even when the SI number is unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum NumericInputBaseline {
    Specified(f64),
    Inherited { stream_id: StreamId, value: f64 },
    Default(f64),
    Missing,
}

impl NumericInputBaseline {
    pub fn value(&self) -> Option<f64> {
        match self {
            Self::Specified(value) | Self::Inherited { value, .. } | Self::Default(value) => {
                Some(*value)
            }
            Self::Missing => None,
        }
    }

    pub fn is_specified(&self) -> bool {
        matches!(self, Self::Specified(_))
    }

    pub fn changes_specification(&self, candidate: f64) -> bool {
        self != &Self::Specified(candidate)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitInputField {
    OutletTemperatureK,
    OutletPressurePa,
    OutletASplitFraction,
}

/// Formal values in SI. Invalid entries remain visible to editors, while
/// consumers that require valid numbers must explicitly handle rejection.
#[derive(Debug, Clone, PartialEq)]
pub enum UnitInputValue<E> {
    Unspecified,
    Valid(f64),
    Invalid { value: f64, violation: E },
}

/// Read only the declared parameters, in specification order. The host can
/// bind a single inlet pressure limit for both validation and display.
pub fn unit_variables<'a, E>(
    unit: &'a UnitNode,
    fields: impl Iterator<Item = UnitInputField> + 'a,
    mut check: impl FnMut(UnitInputField, f64) -> Result<(), E> + 'a,
) -> impl Iterator<Item = (UnitInputField, UnitInputValue<E>)> + 'a {
    fields.map(move |field| {
        let value = match field.specified(&unit.parameters) {
            None => UnitInputValue::Unspecified,
            Some(value) => match check(field, value) {
                Ok(()) => UnitInputValue::Valid(value),
                Err(violation) => UnitInputValue::Invalid { value, violation },
            },
        };
        (field, value)
    })
}

/// Editing defaults are hints only. Validation uses the live, unmodified
/// flowsheet, including upstream specifications rather than result snapshots.
pub trait UnitInputRules {
    type Violation;

    fn default_value(&self, unit: &UnitNode, field: UnitInputField) -> Option<f64>;

    fn check(
        &self,
        flow: &Flowsheet,
        unit: &UnitNode,
        field: UnitInputField,
        value: f64,
    ) -> Result<(), Self::Violation>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitInputError<E> {
    MissingUnit,
    Rejected(E),
}

impl UnitInputField {
    pub fn specified(self, parameters: &UnitOperationParameters) -> Option<f64> {
        match self {
            Self::OutletTemperatureK => parameters.outlet_temperature_k,
            Self::OutletPressurePa => parameters.outlet_pressure_pa,
            Self::OutletASplitFraction => parameters.outlet_a_split_fraction,
        }
    }

    pub fn baseline(
        self,
        flow: &Flowsheet,
        unit: &UnitNode,
        rules: &impl UnitInputRules,
    ) -> NumericInputBaseline {
        if let Some(value) = self.specified(&unit.parameters) {
            return NumericInputBaseline::Specified(value);
        }
        let read = match self {
            Self::OutletTemperatureK => |s: &MaterialStreamState| s.temperature_k,
            Self::OutletPressurePa => |s: &MaterialStreamState| s.pressure_pa,
            Self::OutletASplitFraction => return NumericInputBaseline::Missing,
        };
        // Only the first material port can supply a hint, even if it is unbound.
        if let Some(id) = unit
            .material_outlets()
            .next()
            .and_then(|p| p.stream_id.as_ref())
            && let Some(stream) = flow.streams.get(id)
        {
            return NumericInputBaseline::Inherited {
                stream_id: id.clone(),
                value: read(stream),
            };
        }
        rules
            .default_value(unit, self)
            .map_or(NumericInputBaseline::Missing, NumericInputBaseline::Default)
    }

    /// Only a valid inherited value or editing default can be adopted without typing.
    pub fn adoptable_value<R: UnitInputRules>(
        self,
        flow: &Flowsheet,
        unit: &UnitNode,
        rules: &R,
    ) -> Result<Option<f64>, R::Violation> {
        match self.baseline(flow, unit, rules) {
            NumericInputBaseline::Inherited { value, .. }
            | NumericInputBaseline::Default(value) => {
                rules.check(flow, unit, self, value)?;
                Ok(Some(value))
            }
            NumericInputBaseline::Specified(_) | NumericInputBaseline::Missing => Ok(None),
        }
    }

    pub fn validate<R: UnitInputRules>(
        self,
        flow: &Flowsheet,
        id: &UnitId,
        value: f64,
        rules: &R,
    ) -> Result<(), UnitInputError<R::Violation>> {
        let unit = flow.units.get(id).ok_or(UnitInputError::MissingUnit)?;
        rules
            .check(flow, unit, self, value)
            .map_err(UnitInputError::Rejected)
    }

    /// Check before writing. Only temperature and pressure propagate to templates.
    pub fn apply<R: UnitInputRules>(
        self,
        flow: &mut Flowsheet,
        id: &UnitId,
        value: f64,
        rules: &R,
    ) -> Result<(), UnitInputError<R::Violation>> {
        self.validate(flow, id, value, rules)?;
        let unit = flow.units.get_mut(id).ok_or(UnitInputError::MissingUnit)?;
        let write = match self {
            Self::OutletTemperatureK => {
                unit.parameters.outlet_temperature_k = Some(value);
                |s: &mut MaterialStreamState, v| s.temperature_k = v
            }
            Self::OutletPressurePa => {
                unit.parameters.outlet_pressure_pa = Some(value);
                |s: &mut MaterialStreamState, v| s.pressure_pa = v
            }
            Self::OutletASplitFraction => {
                unit.parameters.outlet_a_split_fraction = Some(value);
                return Ok(());
            }
        };
        for id in unit.material_outlets().filter_map(|p| p.stream_id.as_ref()) {
            if let Some(stream) = flow.streams.get_mut(id) {
                write(stream, value);
            }
        }
        Ok(())
    }
}
