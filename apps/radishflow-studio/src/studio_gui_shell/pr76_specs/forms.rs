//! The inspector and detail editor share this object draft. Only Apply converts
//! the active specification into the document and plan transaction.
use super::*;
use crate::studio_gui_shell::locale::tr;
use rf_types::{
    ComponentId, RfError, UnitId,
    units::{MeasurementUnit, QuantityKind},
};
use rf_ui::{flow_plan::FlowPlanConfiguration, pr76_edit::Specification, pr76_feed::FeedInput};
use std::collections::BTreeMap;

mod field;
use field::Field;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Apply,
    Discard,
    Details,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Temperature,
    Duty,
    Unspecified,
}

#[derive(Clone, Debug, PartialEq)]
enum Fields {
    Feed {
        flow: Field,
        fractions: BTreeMap<ComponentId, Field>,
    },
    Heater {
        mode: Mode,
        original: Mode,
        duty: String,
        original_w: Option<f64>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Form {
    temperature: Field,
    pressure: Field,
    fields: Fields,
}

fn display(app: &ReadyAppState, q: QuantityKind) -> MeasurementUnit {
    app.platform_host
        .modeling_inputs()
        .workspace
        .project_presentation
        .effective_unit(app.current_window_id().map(rf_ui::DisplayUnitViewId), q)
}

impl Form {
    pub(super) fn new(app: &ReadyAppState, id: &UnitId) -> RfResult<Self> {
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            return Err(RfError::invalid_input("Expected a PR76 plan"));
        };
        Self::read(
            &workspace.document.flowsheet,
            id,
            heat_duties_w.get(id).copied(),
            |q| display(app, q),
        )
    }

    fn read(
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
                        duty: duty.map(|w| w.to_string()).unwrap_or_default(),
                        original_w: duty,
                    },
                })
            }
            _ => Err(RfError::invalid_input("Expected Feed or Heater")),
        }
    }

    /// Component selection can follow a partial Feed draft. Add blank rows
    /// by stable ID, but never discard an edited fraction for a removed ID.
    pub(super) fn reconcile_components(&mut self, app: &ReadyAppState) -> bool {
        let Fields::Feed { fractions, .. } = &mut self.fields else {
            return true;
        };
        let components = &app.platform_host.document().flowsheet.components;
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
        let unit = display(app, QuantityKind::MoleFraction);
        for id in components.keys() {
            fractions.entry(id.clone()).or_insert_with(|| {
                Field::new(QuantityKind::MoleFraction, unit, None)
                    .expect("a blank field requires no conversion")
            });
        }
        true
    }

    pub(super) fn refresh_units(&mut self, app: &ReadyAppState) {
        self.temperature
            .refresh(display(app, QuantityKind::AbsoluteTemperature));
        self.pressure
            .refresh(display(app, QuantityKind::AbsolutePressure));
        if let Fields::Feed { flow, fractions } = &mut self.fields {
            flow.refresh(display(app, QuantityKind::MolarFlow));
            let unit = display(app, QuantityKind::MoleFraction);
            for fraction in fractions.values_mut() {
                fraction.refresh(unit);
            }
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.pressure.dirty()
            || match &self.fields {
                Fields::Feed { flow, fractions } => {
                    self.temperature.dirty() || flow.dirty() || fractions.values().any(Field::dirty)
                }
                Fields::Heater {
                    mode,
                    original,
                    duty,
                    original_w,
                } => {
                    mode != original
                        || match mode {
                            Mode::Temperature => self.temperature.dirty(),
                            Mode::Duty => watts(duty).ok() != *original_w,
                            Mode::Unspecified => false,
                        }
                }
            }
    }

    pub(super) fn input(&self) -> RfResult<Specification> {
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
                    Mode::Duty => (None, Some(watts(duty)?)),
                    Mode::Unspecified => (None, None),
                };
                Ok(Specification::Heater {
                    outlet_temperature_k,
                    heat_duty_w,
                    outlet_pressure_pa: self.pressure.optional()?,
                })
            }
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: StudioShellLocale,
        detail: bool,
        current: bool,
    ) -> Option<Action> {
        match &mut self.fields {
            Fields::Feed { flow, fractions } => {
                ui.push_id("temperature", |ui| {
                    self.temperature
                        .render(ui, l, tr(l, "温度", "Temperature"), false)
                });
                ui.push_id("pressure", |ui| {
                    self.pressure
                        .render(ui, l, tr(l, "压力", "Pressure"), false)
                });
                ui.push_id("flow", |ui| {
                    flow.render(ui, l, tr(l, "摩尔流量", "Molar flow"), false)
                });
                render_composition(ui, l, fractions);
            }
            Fields::Heater { mode, duty, .. } => {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(
                        mode,
                        Mode::Temperature,
                        tr(l, "定温", "Fixed temperature"),
                    );
                    ui.selectable_value(mode, Mode::Duty, tr(l, "定负荷", "Fixed duty"));
                    ui.selectable_value(mode, Mode::Unspecified, tr(l, "未指定", "Unspecified"));
                });
                match mode {
                    Mode::Temperature => {
                        ui.push_id("temperature", |ui| {
                            self.temperature.render(
                                ui,
                                l,
                                tr(l, "出口温度", "Outlet temperature"),
                                false,
                            )
                        });
                    }
                    Mode::Duty => {
                        ui.push_id("duty", |ui| render_duty(ui, l, duty));
                    }
                    Mode::Unspecified => {
                        ui.small(tr(
                            l,
                            "待补全。应用将清除出口温度和热负荷。",
                            "Incomplete. Apply clears outlet temperature and duty.",
                        ));
                    }
                }
                ui.push_id("pressure", |ui| {
                    self.pressure
                        .render(ui, l, tr(l, "出口压力", "Outlet pressure"), true)
                });
            }
        }
        let mut action = None;
        let dirty = self.dirty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    current && dirty && self.input().is_ok(),
                    egui::Button::new(tr(l, "应用", "Apply")),
                )
                .clicked()
            {
                action = Some(Action::Apply);
            }
            // Discard also resets transient input units and inactive fields
            // whose values do not count as a physical change.
            if ui.button(tr(l, "放弃更改", "Discard changes")).clicked() {
                action = Some(Action::Discard);
            }
            if !detail && ui.button(tr(l, "详细编辑", "Edit details")).clicked() {
                action = Some(Action::Details);
            }
        });
        action
    }
}

fn composition(fields: &BTreeMap<ComponentId, Field>) -> RfResult<rf_model::Composition> {
    fields
        .iter()
        .map(|(key, field)| Ok((key.clone(), field.required()?)))
        .collect()
}

fn render_composition(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    fields: &mut BTreeMap<ComponentId, Field>,
) {
    ui.separator();
    ui.strong(tr(l, "摩尔分率", "Mole fractions"));
    if fields.is_empty() {
        ui.label(tr(
            l,
            "请先在物性页选择组分。",
            "Select components in Properties first.",
        ));
        return;
    }
    for (key, field) in fields.iter_mut() {
        ui.push_id(("fraction", key), |ui| {
            field.render(ui, l, key.as_str(), false)
        });
    }
    if let Ok(values) = composition(fields) {
        let sum = values.values().sum::<f64>();
        if rf_ui::pr76_feed::normalized(&values) {
            ui.label(format!("{} {sum} mol/mol", tr(l, "合计", "Total")));
        } else {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!(
                    "{} {sum} mol/mol",
                    tr(
                        l,
                        "分率之和应为 1，当前为",
                        "Mole fractions must sum to 1. Total is"
                    )
                ),
            );
        }
    } else {
        ui.small(tr(
            l,
            "请逐项填写，零分率也需填写 0。",
            "Enter each fraction, including zeroes.",
        ));
    }
}

fn watts(text: &str) -> RfResult<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|w| w.is_finite())
        .ok_or_else(|| RfError::invalid_input("Heat duty must be finite in W"))
}

fn render_duty(ui: &mut egui::Ui, l: StudioShellLocale, text: &mut String) {
    let label = ui.label(tr(l, "热负荷", "Heat duty"));
    ui.horizontal_wrapped(|ui| {
        let width = (ui.available_width() - 36.0).clamp(72.0, 220.0);
        ui.add(
            egui::TextEdit::singleline(text)
                .desired_width(width)
                .hint_text(tr(l, "必填", "Required")),
        )
        .labelled_by(label.id);
        ui.label("W");
    });
    match watts(text) {
        Ok(value) => {
            ui.small(format!("{} kW", value / 1000.0));
        }
        Err(_) if !text.is_empty() => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(l, "请输入有限数值，单位 W。", "Enter a finite value in W."),
            );
        }
        _ => {}
    }
}
