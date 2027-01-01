//! Transient input values for an acyclic PR76 unit and its active specifications.
//! The active mode alone determines what is applied in the joint transaction.
use super::Field;
use rf_types::{
    ComponentId, RfError, RfResult, UnitId,
    units::{MeasurementUnit, QuantityKind},
};
use rf_ui::{NumericEditError, pr76_edit::Specification, pr76_feed::FeedInput};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Temperature,
    Duty,
    Unspecified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashMode {
    Unspecified,
    Adiabatic,
    Temperature,
}

pub enum Change<'a> {
    Mode(Mode, Mode),
    Duty(&'a Field),
    Temperature(&'a Field),
    Pressure(&'a Field),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fields {
    Feed {
        flow: Field,
        fractions: BTreeMap<ComponentId, Field>,
    },
    Heater {
        mode: Mode,
        original: Mode,
        duty: Field,
    },
    Valve,
    Flash {
        mode: FlashMode,
        original: FlashMode,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub temperature: Field,
    pub pressure: Field,
    pub fields: Fields,
}

impl Form {
    pub(super) fn read(
        flow: &rf_model::Flowsheet,
        id: &UnitId,
        duty: Option<f64>,
        unit: impl Fn(QuantityKind) -> MeasurementUnit,
    ) -> RfResult<Self> {
        use QuantityKind::*;
        let node = flow.unit(id)?;
        let p = &node.parameters;
        let field = |q, value| Field::new(q, unit(q), value);
        match node.kind.as_str() {
            "feed" => {
                let input = FeedInput::read(flow, id)?;
                // A new outlet has numerical defaults but no recipe. Only
                // independently specified unit parameters are meaningful then.
                let configured = !input.fractions.is_empty();
                let fractions = flow
                    .components
                    .keys()
                    .map(|key| {
                        Ok((
                            key.clone(),
                            field(MoleFraction, input.fractions.get(key).copied())?,
                        ))
                    })
                    .collect::<RfResult<_>>()?;
                Ok(Self {
                    temperature: field(
                        AbsoluteTemperature,
                        configured
                            .then_some(input.temperature_k)
                            .or(p.outlet_temperature_k),
                    )?,
                    pressure: field(
                        AbsolutePressure,
                        configured
                            .then_some(input.pressure_pa)
                            .or(p.outlet_pressure_pa),
                    )?,
                    fields: Fields::Feed {
                        flow: field(MolarFlow, configured.then_some(input.molar_flow_mol_s))?,
                        fractions,
                    },
                })
            }
            "heater" => {
                let mode = match (p.outlet_temperature_k, duty) {
                    (Some(_), None) => Mode::Temperature,
                    (None, Some(_)) => Mode::Duty,
                    (None, None) => Mode::Unspecified,
                    (Some(_), Some(_)) => {
                        return Err(RfError::invalid_input("Conflicting Heater specifications")
                            .with_diagnostic_code("solver.pr76.conflicting_heat_specifications"));
                    }
                };
                Ok(Self {
                    temperature: field(AbsoluteTemperature, p.outlet_temperature_k)?,
                    pressure: field(AbsolutePressure, p.outlet_pressure_pa)?,
                    fields: Fields::Heater {
                        mode,
                        original: mode,
                        duty: field(Power, duty)?,
                    },
                })
            }
            "valve" | "flash_drum" => {
                let fields = if node.kind == "valve" {
                    Fields::Valve
                } else {
                    let mode = match (p.outlet_temperature_k, p.outlet_pressure_pa) {
                        (Some(_), _) => FlashMode::Temperature,
                        (None, Some(_)) => FlashMode::Adiabatic,
                        (None, None) => FlashMode::Unspecified,
                    };
                    Fields::Flash {
                        mode,
                        original: mode,
                    }
                };
                Ok(Self {
                    temperature: field(AbsoluteTemperature, p.outlet_temperature_k)?,
                    pressure: field(AbsolutePressure, p.outlet_pressure_pa)?,
                    fields,
                })
            }
            _ => Err(RfError::invalid_input(
                "Unsupported PR76 specification editor",
            )),
        }
    }

    /// Component selection can follow a partial Feed draft. Add blank rows
    /// by stable ID, but never discard an edited fraction for a removed ID.
    pub(super) fn reconcile_components(
        &mut self,
        flow: &rf_model::Flowsheet,
        unit: MeasurementUnit,
    ) -> bool {
        let Fields::Feed { fractions, .. } = &mut self.fields else {
            return true;
        };
        let components = &flow.components;
        if fractions.keys().eq(components.keys()) {
            return true;
        }
        if fractions
            .iter()
            .any(|(id, field)| !components.contains_key(id) && field.dirty())
        {
            return false;
        }
        fractions.retain(|id, _| components.contains_key(id));
        for id in components.keys() {
            fractions.entry(id.clone()).or_insert_with(|| {
                Field::new(QuantityKind::MoleFraction, unit, None)
                    .expect("a verified mole fraction display unit")
            });
        }
        true
    }

    pub(super) fn refresh_units(
        &mut self,
        display: impl Fn(QuantityKind) -> MeasurementUnit,
    ) -> Result<bool, NumericEditError> {
        let mut changed = false;
        let mut refresh = |field: &mut Field| {
            let unit = display(field.quantity());
            changed |= unit != field.display_unit();
            field.refresh(unit)
        };
        refresh(&mut self.temperature)?;
        refresh(&mut self.pressure)?;
        match &mut self.fields {
            Fields::Feed { flow, fractions } => {
                refresh(flow)?;
                for field in fractions.values_mut() {
                    refresh(field)?;
                }
            }
            Fields::Heater { duty, .. } => refresh(duty)?,
            Fields::Valve | Fields::Flash { .. } => {}
        }
        Ok(changed)
    }

    pub fn duty_enter_allowed(&self) -> bool {
        let mut changes = self.heater_changes();
        matches!(changes.next(), Some(Change::Duty(_))) && changes.next().is_none()
    }

    // A mode change clears the previous specification in the same operation.
    // Only the active value can be written. Preserve inactive text for toggling back.
    pub fn heater_changes(&self) -> impl Iterator<Item = Change<'_>> {
        let (mode_change, value_change) = match &self.fields {
            Fields::Heater {
                mode,
                original,
                duty,
            } => (
                (mode != original).then_some(Change::Mode(*original, *mode)),
                match mode {
                    Mode::Temperature if self.temperature.dirty() => {
                        Some(Change::Temperature(&self.temperature))
                    }
                    Mode::Duty if duty.dirty() => Some(Change::Duty(duty)),
                    _ => None,
                },
            ),
            _ => return [None, None, None].into_iter().flatten(),
        };
        [
            mode_change,
            value_change,
            self.pressure
                .dirty()
                .then_some(Change::Pressure(&self.pressure)),
        ]
        .into_iter()
        .flatten()
    }

    pub fn dirty(&self) -> bool {
        match &self.fields {
            Fields::Feed { flow, fractions } => {
                self.pressure.dirty()
                    || self.temperature.dirty()
                    || flow.dirty()
                    || fractions.values().any(Field::dirty)
            }
            Fields::Heater { .. } => self.heater_changes().next().is_some(),
            Fields::Valve => self.pressure.dirty(),
            Fields::Flash { mode, original } => {
                mode != original
                    || match mode {
                        FlashMode::Unspecified => false,
                        FlashMode::Adiabatic => self.pressure.dirty(),
                        FlashMode::Temperature => self.pressure.dirty() || self.temperature.dirty(),
                    }
            }
        }
    }

    pub fn input(&self) -> RfResult<Specification> {
        use QuantityKind::*;
        let matching = match &self.fields {
            Fields::Heater { duty, .. } => duty.quantity() == Power,
            Fields::Valve | Fields::Flash { .. } => true,
            Fields::Feed { flow, fractions } => {
                flow.quantity() == MolarFlow
                    && fractions
                        .values()
                        .all(|field| field.quantity() == MoleFraction)
            }
        };
        if !matching
            || self.temperature.quantity() != AbsoluteTemperature
            || self.pressure.quantity() != AbsolutePressure
        {
            return Err(
                RfError::invalid_input("Wrong physical quantity for PR76 field")
                    .with_diagnostic_code("studio.pr76.field_quantity"),
            );
        }
        match &self.fields {
            Fields::Feed { flow, fractions } => {
                let values = composition(fractions)?;
                if !rf_ui::pr76_feed::normalized(&values) {
                    return Err(RfError::invalid_input("Mole fractions must sum to 1")
                        .with_diagnostic_code("studio.pr76.feed_total"));
                }
                Ok(Specification::Feed(FeedInput {
                    temperature_k: self.temperature.required()?,
                    pressure_pa: self.pressure.required()?,
                    molar_flow_mol_s: flow.required()?,
                    fractions: values,
                }))
            }
            Fields::Heater { mode, duty, .. } => {
                let (outlet_temperature_k, heat_duty_w) = match mode {
                    Mode::Temperature => (Some(self.temperature.required()?), None),
                    Mode::Duty => (None, Some(duty.required()?)),
                    Mode::Unspecified => (None, None),
                };
                Ok(Specification::Heater {
                    outlet_temperature_k,
                    heat_duty_w,
                    outlet_pressure_pa: self.pressure.optional()?,
                })
            }
            Fields::Valve => Ok(Specification::Valve {
                outlet_pressure_pa: self.pressure.optional()?,
            }),
            Fields::Flash { mode, .. } => {
                // Never interpret a half-entered TP pair as adiabatic.
                let (outlet_temperature_k, outlet_pressure_pa) = match mode {
                    FlashMode::Unspecified => (None, None),
                    FlashMode::Adiabatic => (None, Some(self.pressure.required()?)),
                    FlashMode::Temperature => (
                        Some(self.temperature.required()?),
                        Some(self.pressure.required()?),
                    ),
                };
                Ok(Specification::Flash {
                    outlet_temperature_k,
                    outlet_pressure_pa,
                })
            }
        }
    }
}

pub fn composition(fields: &BTreeMap<ComponentId, Field>) -> RfResult<rf_model::Composition> {
    fields
        .iter()
        .map(|(key, field)| Ok((key.clone(), field.required()?)))
        .collect()
}
