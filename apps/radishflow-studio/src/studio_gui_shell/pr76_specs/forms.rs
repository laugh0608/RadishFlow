//! The inspector and detail editor share this object draft. Only Apply converts
//! the active specification into the document and plan transaction.
use super::keys::FieldKeys;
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

impl Mode {
    fn label(self, l: StudioShellLocale) -> &'static str {
        match self {
            Self::Temperature => tr(l, "定温", "Fixed temperature"),
            Self::Duty => tr(l, "定负荷", "Fixed duty"),
            Self::Unspecified => tr(l, "未指定", "Unspecified"),
        }
    }
}

enum Change<'a> {
    Mode(Mode, Mode),
    Duty(&'a Field),
    Temperature(&'a Field),
    Pressure(&'a Field),
}

impl Change<'_> {
    fn summary(&self, l: StudioShellLocale) -> String {
        let (label, field) = match self {
            Self::Mode(before, after) => {
                return format!(
                    "{}  {} → {}",
                    tr(l, "规格模式", "Specification mode"),
                    before.label(l),
                    after.label(l)
                );
            }
            Self::Duty(field) => (tr(l, "热负荷", "Heat duty"), field),
            Self::Temperature(field) => (tr(l, "出口温度", "Outlet temperature"), field),
            Self::Pressure(field) => (tr(l, "出口压力", "Outlet pressure"), field),
        };
        format!(
            "{label}  {} → {}",
            field.summary_value(l, true),
            field.summary_value(l, false)
        )
    }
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
        duty: Field,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Form {
    temperature: Field,
    pressure: Field,
    fields: Fields,
}

pub(super) fn display(app: &ReadyAppState, q: QuantityKind) -> MeasurementUnit {
    app.platform_host
        .modeling_inputs()
        .workspace
        .project_presentation
        .effective_unit(app.current_window_id().map(rf_ui::DisplayUnitViewId), q)
}

pub(super) struct FormView<'a> {
    pub app: &'a ReadyAppState,
    pub id: &'a UnitId,
    pub detail: bool,
    pub current: bool,
    pub return_focus: bool,
    pub focus: Option<Focus>,
    pub preview: &'a mut pr76_auto::SpecPreview,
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
                        duty: field(Power, duty)?,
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
        match &mut self.fields {
            Fields::Feed { flow, fractions } => {
                flow.refresh(display(app, QuantityKind::MolarFlow));
                let unit = display(app, QuantityKind::MoleFraction);
                for fraction in fractions.values_mut() {
                    fraction.refresh(unit);
                }
            }
            Fields::Heater { duty, .. } => duty.refresh(display(app, QuantityKind::Power)),
        }
    }

    // A mode change clears the previous specification in the same operation.
    // Only the active value can be written. Preserve inactive text for toggling back.
    fn heater_changes(&self) -> impl Iterator<Item = Change<'_>> {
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
            Fields::Feed { .. } => return [None, None, None].into_iter().flatten(),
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

    pub(super) fn dirty(&self) -> bool {
        match &self.fields {
            Fields::Feed { flow, fractions } => {
                self.pressure.dirty()
                    || self.temperature.dirty()
                    || flow.dirty()
                    || fractions.values().any(Field::dirty)
            }
            Fields::Heater { .. } => self.heater_changes().next().is_some(),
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
                    Mode::Duty => (None, Some(duty.required()?)),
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

    pub(super) fn render(&mut self, ui: &mut egui::Ui, view: FormView<'_>) -> Option<Action> {
        let FormView {
            app,
            id,
            detail,
            current,
            return_focus,
            focus,
            preview,
        } = view;
        let l = app.locale;
        let mut keys = FieldKeys {
            focus,
            ..Default::default()
        };
        match &mut self.fields {
            Fields::Feed { flow, fractions } => {
                ui.push_id("temperature", |ui| {
                    self.temperature
                        .render(ui, l, tr(l, "温度", "Temperature"), false, &mut keys)
                });
                ui.push_id("pressure", |ui| {
                    self.pressure
                        .render(ui, l, tr(l, "压力", "Pressure"), false, &mut keys)
                });
                ui.push_id("flow", |ui| {
                    flow.render(ui, l, tr(l, "摩尔流量", "Molar flow"), false, &mut keys)
                });
                render_composition(ui, l, fractions, &mut keys);
            }
            Fields::Heater {
                mode,
                original,
                duty,
            } => {
                ui.horizontal_wrapped(|ui| {
                    for option in [Mode::Temperature, Mode::Duty, Mode::Unspecified] {
                        let response = ui.selectable_value(mode, option, option.label(l));
                        if *mode == option
                            && (keys.focus == Some(Focus::Duty) && *mode != Mode::Duty
                                || keys.focus == Some(Focus::Missing) && *mode == Mode::Unspecified
                                || keys.focus == Some(Focus::Edited) && mode != original)
                        {
                            response.request_focus();
                            response.scroll_to_me(Some(egui::Align::Center));
                            keys.focus = None;
                        }
                    }
                });
                match mode {
                    Mode::Temperature => {
                        ui.push_id("temperature", |ui| {
                            self.temperature.render(
                                ui,
                                l,
                                tr(l, "出口温度", "Outlet temperature"),
                                false,
                                &mut keys,
                            )
                        });
                    }
                    Mode::Duty => {
                        ui.push_id("duty", |ui| {
                            duty.render(ui, l, tr(l, "热负荷", "Heat duty"), false, &mut keys);
                            if current {
                                duty.render_applied(ui, l);
                            }
                        });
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
                    self.pressure.render(
                        ui,
                        l,
                        tr(l, "出口压力", "Outlet pressure"),
                        true,
                        &mut keys,
                    )
                });
            }
        }
        let changes = self.heater_changes().collect::<Vec<_>>();
        let hint = (current && !keys.composing && self.dirty())
            .then(|| self.input().ok())
            .flatten()
            .map(|spec| preview.hint(app, id, spec));
        let enabled = hint.as_ref().is_some_and(|hint| hint.enabled);
        if let Some(hint) = &hint
            && !hint.enabled
            && !hint.summary.is_empty()
        {
            ui.colored_label(ui.visuals().error_fg_color, &hint.summary);
        }
        let submit = keys.submit_duty && matches!(changes.as_slice(), [Change::Duty(_)]);
        let mut action = (enabled && submit).then_some(Action::Apply);
        let apply = if changes.len() > 1 {
            ui.small(tr(l, "本次将一起应用", "Apply together"));
            for change in &changes {
                ui.label(change.summary(l));
            }
            if let Some(hint) = &hint
                && hint.enabled
            {
                ui.small(&hint.summary);
            }
            if matches!(l, StudioShellLocale::ZhCn) {
                format!("应用 {} 项修改", changes.len())
            } else {
                format!("Apply {} changes", changes.len())
            }
        } else {
            hint.as_ref()
                .map_or(tr(l, "应用", "Apply"), |hint| hint.label)
                .into()
        };
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(enabled, egui::Button::new(apply)).clicked() {
                action = Some(Action::Apply);
            }
            // Discard also resets transient input units and inactive fields
            // whose values do not count as a physical change.
            if ui.button(tr(l, "还原", "Revert")).clicked() {
                action = Some(Action::Discard);
            }
            if !detail {
                let button = ui.button(tr(l, "详细设置", "Edit details"));
                if return_focus {
                    button.request_focus();
                    button.scroll_to_me(None);
                }
                if button.clicked() {
                    action = Some(Action::Details);
                }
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
    keys: &mut FieldKeys,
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
            field.render(ui, l, key.as_str(), false, keys)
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
