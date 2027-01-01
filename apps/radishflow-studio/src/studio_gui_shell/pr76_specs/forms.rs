//! Render the shared draft. Focus, IME state and labels are local to egui.
use super::keys::FieldKeys;
use super::*;
use radishflow_studio::pr76_edit_session::specs::{
    Change, Draft, Field, Fields, Intent, Mode, composition,
};
use rf_types::{
    ComponentId,
    units::{MeasurementUnit, QuantityKind},
};
use std::collections::BTreeMap;

mod field;
use field::FieldView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Apply(Intent),
    Discard,
    Details,
}

trait ModeLabel {
    fn label(self, l: StudioShellLocale) -> &'static str;
}
impl ModeLabel for Mode {
    fn label(self, l: StudioShellLocale) -> &'static str {
        match self {
            Self::Temperature => tr(l, "定温", "Fixed temperature"),
            Self::Duty => tr(l, "定负荷", "Fixed duty"),
            Self::Unspecified => tr(l, "未指定", "Unspecified"),
        }
    }
}

trait ChangeLabel {
    fn summary(&self, l: StudioShellLocale) -> String;
}

impl ChangeLabel for Change<'_> {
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

pub(super) fn display(app: &ReadyAppState, q: QuantityKind) -> MeasurementUnit {
    app.platform_host
        .modeling_inputs()
        .workspace
        .project_presentation
        .effective_unit(app.current_window_id().map(rf_ui::DisplayUnitViewId), q)
}

pub(super) struct FormView<'a> {
    pub app: &'a rf_ui::AppState,
    pub locale: StudioShellLocale,
    pub detail: bool,
    pub return_focus: bool,
    pub focus: Option<Focus>,
    pub other_drafts: bool,
    pub paused: bool,
    pub validating: bool,
}

pub(super) fn render(draft: &mut Draft, ui: &mut egui::Ui, view: FormView<'_>) -> Option<Action> {
    let l = view.locale;
    let detail = view.detail;
    let return_focus = view.return_focus;
    let current = !draft.stale();
    let mut keys = FieldKeys {
        focus: view.focus,
        ..Default::default()
    };
    draft.interact(|form| {
        match &mut form.fields {
            Fields::Valve | Fields::Flash { .. } => {
                unreachable!("egui edits Valve and Flash in the unit inspector")
            }
            Fields::Feed { flow, fractions } => {
                ui.push_id("temperature", |ui| {
                    form.temperature
                        .render(ui, l, tr(l, "温度", "Temperature"), false, &mut keys)
                });
                ui.push_id("pressure", |ui| {
                    form.pressure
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
                        keys.edited |= response.changed();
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
                            form.temperature.render(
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
                    form.pressure.render(
                        ui,
                        l,
                        tr(l, "出口压力", "Outlet pressure"),
                        true,
                        &mut keys,
                    )
                });
            }
        }
        keys.edited
    });
    let hint = (current && !keys.composing && draft.form().dirty())
        .then(|| draft.preview(view.app).ok())
        .flatten()
        .map(|verdict| {
            pr76_auto::apply_hint(l, verdict, view.paused, view.other_drafts, view.validating)
        });
    let changes = draft.form().heater_changes().collect::<Vec<_>>();
    let enabled = hint.as_ref().is_some_and(|hint| hint.enabled);
    if let Some(hint) = &hint
        && !hint.enabled
        && !hint.summary.is_empty()
    {
        ui.colored_label(ui.visuals().error_fg_color, &hint.summary);
    }
    let submit = keys.submit_duty && draft.form().duty_enter_allowed();
    let mut action = (enabled && submit).then_some(Action::Apply(Intent::DutyEnter));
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
        ui.push_id(("pr76-actions", draft.id()), |ui| {
            if ui.add_enabled(enabled, egui::Button::new(apply)).clicked() {
                action = Some(Action::Apply(Intent::Apply));
            }
            // Discard also resets transient input units and inactive fields
            // whose values do not count as a physical change.
            if ui.button(tr(l, "还原", "Revert")).clicked() {
                action = Some(Action::Discard);
            }
        });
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
