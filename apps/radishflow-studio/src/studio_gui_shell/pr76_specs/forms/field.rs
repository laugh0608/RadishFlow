//! egui rendering and localized feedback for a shared PR76 numeric draft.
use super::*;
use crate::studio_gui_shell::choice_selector::choice_selector;
use rf_ui::NumericEditError;

pub(super) trait FieldView {
    fn summary_value(&self, l: StudioShellLocale, original: bool) -> String;
    fn render_applied(&self, ui: &mut egui::Ui, l: StudioShellLocale);
    fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: StudioShellLocale,
        label: &str,
        optional: bool,
        keys: &mut FieldKeys,
    );
}

impl FieldView for Field {
    fn summary_value(&self, l: StudioShellLocale, original: bool) -> String {
        let value = if original {
            self.original()
        } else if self.text().is_empty() {
            None
        } else {
            let Ok(value) = self.required() else {
                return tr(l, "输入无效", "Invalid input").into();
            };
            Some(value)
        };
        let Some(value) = value else {
            return match self.quantity() {
                QuantityKind::AbsolutePressure => tr(l, "沿用入口", "Inherit inlet"),
                _ if original => tr(l, "未指定", "Unspecified"),
                _ => tr(l, "待填写", "Required"),
            }
            .into();
        };
        // Compare both sides in the same unit without rounding away small edits.
        match self.format_for_display(value) {
            Ok(text) => format!("{text} {}", self.display_unit().definition().symbol),
            Err(error) => l.numeric_error(&error).to_string(),
        }
    }

    fn render_applied(&self, ui: &mut egui::Ui, l: StudioShellLocale) {
        let Some(value) = self.original() else {
            return;
        };
        match rf_ui::format_quantity(value, self.quantity(), self.display_unit()) {
            Ok(text) => {
                ui.small(format!("{} {text}", tr(l, "已应用", "Applied")));
            }
            Err(error) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    l.numeric_error(&NumericEditError::Conversion(error)),
                );
            }
        }
    }

    fn render(
        &mut self,
        ui: &mut egui::Ui,
        l: StudioShellLocale,
        label: &str,
        optional: bool,
        keys: &mut FieldKeys,
    ) {
        let hint = if optional {
            tr(l, "沿用入口", "Inherit inlet")
        } else {
            tr(l, "必填", "Required")
        };
        let label_id = ui.label(label).id;
        let mut failure = None;
        let mut edited = false;
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 105.0).clamp(72.0, 220.0);
            let popup = ui.memory(|m| m.any_popup_open());
            let id = ui.make_persistent_id(("value", self.explicit_unit()));
            let duty = self.quantity() == QuantityKind::Power;
            let (response, changed) = self.edit_text(|buffer| {
                keys.edit(ui, id, duty, buffer, |ui, text| {
                    let edit = egui::TextEdit::singleline(text)
                        .id(id)
                        .desired_width(width)
                        .hint_text(hint);
                    ui.add(edit).labelled_by(label_id)
                })
            });
            edited = changed;
            let focus = match keys.focus {
                Some(Focus::Edited) => self.dirty(),
                Some(Focus::Duty) => self.quantity() == QuantityKind::Power,
                Some(Focus::Pressure) => self.quantity() == QuantityKind::AbsolutePressure,
                Some(Focus::Temperature) => self.quantity() == QuantityKind::AbsoluteTemperature,
                Some(Focus::Missing) => !optional && self.required().is_err(),
                None => false,
            };
            if focus {
                response.request_focus();
                if keys.focus == Some(Focus::Duty) {
                    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(self.text().chars().count()),
                        )));
                    state.store(ui.ctx(), id);
                }
                response.scroll_to_me(Some(egui::Align::Center));
                keys.focus = None;
            }
            let cancel_text = keys.cancel(ui, &response, popup);
            let choices = self
                .quantity()
                .definition()
                .units
                .iter()
                .map(|u| (*u, u.definition().symbol))
                .collect::<Vec<_>>();
            let choice = choice_selector(
                ui,
                "input-unit",
                &format!("{} {}", label, tr(l, "输入单位", "input unit")),
                self.input_unit(),
                &choices,
            );
            if cancel_text || keys.cancel(ui, &choice.response, popup) {
                failure = self.restore().err();
                edited |= failure.is_none();
                egui::text_edit::TextEditState::default().store(ui.ctx(), id);
            } else if let Some(selected) = choice.inner {
                failure = self.select(selected).err();
                edited |= failure.is_none();
            }
        });
        match self.candidate() {
            Err(NumericEditError::Rejected(_)) => {
                let msg = match self.quantity() {
                    QuantityKind::MoleFraction => tr(
                        l,
                        "摩尔分率应在 0 到 1 之间。",
                        "Mole fraction must be between 0 and 1.",
                    ),
                    QuantityKind::Power => tr(l, "请输入有限数值。", "Enter a finite value."),
                    _ => tr(
                        l,
                        "换算到 SI 后必须大于零。",
                        "Value in SI must be positive.",
                    ),
                };
                ui.colored_label(ui.visuals().error_fg_color, msg);
                failure = None;
            }
            Err(e) if !self.text().is_empty() || (!optional && self.original().is_some()) => {
                failure = Some(e)
            }
            _ => {}
        }
        if let Some(error) = failure {
            ui.colored_label(ui.visuals().error_fg_color, l.numeric_error(&error));
        }
        if self.input_unit() != self.display_unit() {
            if let Ok(si) = self.candidate()
                && let Err(error) = self.format_for_display(si)
            {
                ui.colored_label(ui.visuals().error_fg_color, l.numeric_error(&error));
            } else {
                ui.small(format!(
                    "{} {}",
                    tr(l, "应用后显示", "Display after apply"),
                    self.display_unit().definition().symbol
                ));
            }
        }
        keys.edited |= edited;
    }
}
