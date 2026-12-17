//! Business rules for one material-stream input. Units and text parsing belong
//! to the caller. Multi-field commands apply each edit to a private candidate.

use rf_model::{Composition, MaterialStreamState};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StreamInput<'a> {
    Name(&'a str),
    TemperatureK(f64),
    PressurePa(f64),
    TotalMolarFlowMolS(f64),
    OverallMoleFraction { component_id: &'a str, value: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamInputError {
    EmptyName,
    EmptyComponentId,
    InvalidScalar,
    Composition(CompositionError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositionError {
    Empty,
    InvalidFraction,
    ZeroTotal,
}

impl StreamInput<'_> {
    /// Local draft validation. A fraction may be zero in a nonzero mixture.
    pub fn validate_value(self) -> Result<(), StreamInputError> {
        let valid = match self {
            Self::Name(name) if name.trim().is_empty() => return Err(StreamInputError::EmptyName),
            Self::Name(_) => true,
            Self::OverallMoleFraction {
                component_id: "", ..
            } => return Err(StreamInputError::EmptyComponentId),
            Self::TemperatureK(value) | Self::PressurePa(value) => value.is_finite() && value > 0.0,
            Self::TotalMolarFlowMolS(value) => value.is_finite() && value >= 0.0,
            Self::OverallMoleFraction { value, .. } => valid_fraction(value),
        };
        valid.then_some(()).ok_or(StreamInputError::InvalidScalar)
    }

    /// Validate the resulting composition before modifying any part of the stream.
    pub fn validate_for(self, stream: &MaterialStreamState) -> Result<(), StreamInputError> {
        self.validate_value()?;
        if let Self::OverallMoleFraction {
            component_id,
            value,
        } = self
        {
            let retained = stream
                .overall_mole_fractions
                .iter()
                .filter(|(id, _)| id.as_str() != component_id)
                .map(|(_, fraction)| *fraction);
            validate_fractions(retained.chain([value])).map_err(StreamInputError::Composition)?;
        }
        Ok(())
    }

    pub fn apply(self, stream: &mut MaterialStreamState) -> Result<(), StreamInputError> {
        self.validate_for(stream)?;
        match self {
            Self::Name(name) => name.clone_into(&mut stream.name),
            Self::TemperatureK(value) => stream.temperature_k = value,
            Self::PressurePa(value) => stream.pressure_pa = value,
            Self::TotalMolarFlowMolS(value) => stream.total_molar_flow_mol_s = value,
            Self::OverallMoleFraction {
                component_id,
                value,
            } => {
                stream
                    .overall_mole_fractions
                    .insert(component_id.into(), value);
            }
        }
        Ok(())
    }
}

fn valid_fraction(value: f64) -> bool {
    (0.0..=1.0).contains(&value)
}

/// Editing permits an unnormalised composition, but at least one fraction must be positive.
pub fn validate_stream_composition(composition: &Composition) -> Result<(), CompositionError> {
    validate_fractions(composition.values().copied())
}

fn validate_fractions(values: impl Iterator<Item = f64>) -> Result<(), CompositionError> {
    let mut values = values.peekable();
    if values.peek().is_none() {
        return Err(CompositionError::Empty);
    }
    let mut positive = false;
    for value in values {
        if !valid_fraction(value) {
            return Err(CompositionError::InvalidFraction);
        }
        positive |= value > 0.0;
    }
    if !positive {
        return Err(CompositionError::ZeroTotal);
    }
    Ok(())
}
