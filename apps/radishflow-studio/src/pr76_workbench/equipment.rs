//! A model's unit editor owns the whole specification. Only the active mode
//! contributes inputs. Inherited pressure is a readout, never a field default.
use super::{Diagnostic, FeedCell, FeedEdit, check_numeric_length, feed};
use crate::pr76_edit_session::specs::{Fields, FlashMode, Form, Mode};
use rf_model::Flowsheet;
use rf_types::UnitId;
use rf_ui::pr76_edit::pr76_inlet_pressure;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentMode {
    Unspecified,
    Duty,
    Temperature,
    Pressure,
    Adiabatic,
}

impl From<Mode> for EquipmentMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Unspecified => Self::Unspecified,
            Mode::Duty => Self::Duty,
            Mode::Temperature => Self::Temperature,
        }
    }
}

impl From<FlashMode> for EquipmentMode {
    fn from(mode: FlashMode) -> Self {
        match mode {
            FlashMode::Unspecified => Self::Unspecified,
            FlashMode::Adiabatic => Self::Adiabatic,
            FlashMode::Temperature => Self::Temperature,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentTarget {
    Temperature,
    Duty,
    Pressure,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum EquipmentEdit {
    Mode {
        mode: EquipmentMode,
    },
    Cell {
        target: EquipmentTarget,
        edit: FeedEdit,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EquipmentDraftView {
    pub unit_id: String,
    pub kind: String,
    pub mode: EquipmentMode,
    pub applied_mode: EquipmentMode,
    pub pressure: FeedCell,
    pub temperature: Option<FeedCell>,
    pub duty: Option<FeedCell>,
    pub inlet_pressure_pa: Option<f64>,
    pub effective_pressure_pa: Option<f64>,
}

fn invalid() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.equipment_target",
        "规格与设备或当前模式不匹配，请重新查看设备。",
    )
}

impl EquipmentDraftView {
    pub(super) fn capture(
        flow: &Flowsheet,
        owner: &UnitId,
        form: &Form,
    ) -> Result<Box<Self>, Diagnostic> {
        use EquipmentMode::*;
        let (mode, applied_mode, mut duty) = match &form.fields {
            Fields::Heater {
                mode,
                original,
                duty,
            } => (
                EquipmentMode::from(*mode),
                EquipmentMode::from(*original),
                Some(FeedCell::read(duty)?),
            ),
            Fields::Flash { mode, original } => ((*mode).into(), (*original).into(), None),
            Fields::Valve => (Pressure, Pressure, None),
            Fields::Feed { .. } => return Err(invalid()),
        };
        let mut temperature = (!matches!(form.fields, Fields::Valve))
            .then(|| FeedCell::read(&form.temperature))
            .transpose()?;
        if let Some(cell) = &mut temperature
            && mode != Temperature
        {
            cell.error = None;
        }
        if let Some(cell) = &mut duty
            && mode != Duty
        {
            cell.error = None;
        }

        let mut pressure = FeedCell::read(&form.pressure)?;
        let flash = matches!(form.fields, Fields::Flash { .. });
        let inlet_pressure_pa = pr76_inlet_pressure(flow, owner);
        let effective_pressure_pa = if flash && mode == Unspecified {
            pressure.error = None;
            None
        } else if !flash && pressure.text.is_empty() {
            pressure.error = None;
            inlet_pressure_pa
        } else {
            form.pressure.candidate().ok().filter(|&value| {
                if inlet_pressure_pa.is_some_and(|limit| value > limit) {
                    pressure.error = Some("出口压力不能超过入口压力".into());
                    false
                } else {
                    true
                }
            })
        };
        Ok(Box::new(Self {
            unit_id: owner.to_string(),
            kind: flow.unit(owner).map_err(Diagnostic::input)?.kind.clone(),
            mode,
            applied_mode,
            pressure,
            temperature,
            duty,
            inlet_pressure_pa,
            effective_pressure_pa,
        }))
    }

    pub(super) fn diagnostic(&self) -> Option<Diagnostic> {
        let error = [
            self.temperature.as_ref(),
            self.duty.as_ref(),
            Some(&self.pressure),
        ]
        .into_iter()
        .flatten()
        .find_map(|cell| cell.error.as_deref())?;
        let mut diagnostic = Diagnostic::new("studio.pr76.equipment_input", error);
        diagnostic.unit_ids.push(self.unit_id.clone());
        Some(diagnostic)
    }
}

impl EquipmentEdit {
    pub(super) fn apply(self, form: &mut Form) -> Result<(), Diagnostic> {
        match self {
            Self::Mode { mode: next } => {
                use EquipmentMode::*;
                match &mut form.fields {
                    Fields::Heater { mode, .. } => {
                        *mode = match next {
                            Unspecified => Mode::Unspecified,
                            Temperature => Mode::Temperature,
                            Duty => Mode::Duty,
                            _ => return Err(invalid()),
                        }
                    }
                    Fields::Flash { mode, .. } => {
                        *mode = match next {
                            Unspecified => FlashMode::Unspecified,
                            Temperature => FlashMode::Temperature,
                            Adiabatic => FlashMode::Adiabatic,
                            _ => return Err(invalid()),
                        }
                    }
                    _ => return Err(invalid()),
                }
                Ok(())
            }
            Self::Cell { target, edit } => {
                if let FeedEdit::Replace { text } = &edit {
                    check_numeric_length(text)?;
                }
                use EquipmentTarget::*;
                let field = match (target, &mut form.fields) {
                    (
                        Temperature,
                        Fields::Heater {
                            mode: Mode::Temperature,
                            ..
                        }
                        | Fields::Flash {
                            mode: FlashMode::Temperature,
                            ..
                        },
                    ) => &mut form.temperature,
                    (
                        Duty,
                        Fields::Heater {
                            mode: Mode::Duty,
                            duty,
                            ..
                        },
                    ) => duty,
                    (Pressure, Fields::Heater { .. } | Fields::Valve) => {
                        return feed::edit_cell(&mut form.pressure, edit, true);
                    }
                    (
                        Pressure,
                        Fields::Flash {
                            mode: FlashMode::Temperature | FlashMode::Adiabatic,
                            ..
                        },
                    ) => &mut form.pressure,
                    _ => return Err(invalid()),
                };
                feed::edit_cell(field, edit, false)
            }
        }
    }
}
