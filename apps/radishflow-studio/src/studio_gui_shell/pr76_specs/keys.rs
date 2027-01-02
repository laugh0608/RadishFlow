//! Only the focused editor owns a field shortcut. Menu selection and IME
//! confirmation must never double as a request to apply the specification.
use super::*;

fn owner() -> egui::Id {
    egui::Id::new("pr76-spec-field-focus")
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn pr76_escape(
        &mut self,
        ctx: &egui::Context,
        focus: StudioGuiFocusContext,
    ) -> bool {
        if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return false;
        }
        let field = ctx
            .data_mut(|d| d.get_temp::<egui::Id>(owner()))
            .is_some_and(|id| ctx.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id)));
        let detail = self.screen == StudioShellScreen::Workbench
            && self.pr76_specs.card.is_some()
            && !self.browser_expanded()
            && focus != StudioGuiFocusContext::TextInput;
        if !field && !detail {
            return false;
        }
        if ctx.memory(|m| m.any_popup_open()) {
            return true;
        }
        // Leave the first press for the field. Ignore OS repeats even if the
        // first press has already moved focus to a different layer.
        if !plain_press(ctx, egui::Key::Escape) {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        } else if !field {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            self.return_from_pr76_detail(ctx);
        }
        true
    }
}

pub(in crate::studio_gui_shell) fn plain_press(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key { key: pressed, pressed: true, repeat: false, modifiers, .. }
                    if *pressed == key && modifiers.is_none()
            )
        })
    })
}

#[derive(Default)]
pub(super) struct FieldKeys {
    pub(super) focus: Option<Focus>,
    pub(super) submit_duty: bool,
    pub(super) composing: bool,
    pub(super) edited: bool,
}

// egui writes Preedit directly into the supplied buffer. Keep it out of
// validation, departure checks and the application command until Commit.
#[derive(Clone, Default)]
struct Preedit {
    text: String,
    next_pass: u64,
}

impl FieldKeys {
    pub(super) fn edit(
        &mut self,
        ui: &mut egui::Ui,
        id: egui::Id,
        duty: bool,
        text: &mut String,
        render: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response,
    ) -> (egui::Response, bool) {
        let key = id.with("composition");
        let pass = ui.ctx().cumulative_pass_nr();
        let focused = ui.is_enabled() && ui.memory(|m| m.has_focus(id) && !m.any_popup_open());
        let mut preview = ui.data_mut(|d| d.remove_temp::<Preedit>(key));
        if preview
            .as_ref()
            .is_some_and(|p| p.next_pass != pass || !focused)
        {
            self.composing |= preview.as_ref().is_some_and(|p| p.next_pass == pass)
                && ui.memory(|m| m.had_focus_last_frame(id));
            egui::text_edit::TextEditState::default().store(ui.ctx(), id);
            preview = None;
        }
        let mut active = preview.is_some();
        let mut committed = false;
        let mut guarded = active;
        if focused {
            ui.input(|input| {
                for event in &input.events {
                    if let egui::Event::Ime(ime) = event {
                        guarded = true;
                        active =
                            matches!(ime, egui::ImeEvent::Enabled | egui::ImeEvent::Preedit(_));
                        committed |= matches!(ime, egui::ImeEvent::Commit(s)
                            if !s.is_empty() && s != "\r" && s != "\n");
                    }
                }
            });
            if duty || guarded {
                self.submit_duty = duty && !guarded && plain_press(ui.ctx(), egui::Key::Enter);
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            }
        }
        if !guarded {
            let response = render(ui, text);
            let changed = response.changed();
            return (response, changed);
        }
        self.composing = true;
        let mut buffer = preview.map_or_else(|| text.clone(), |p| p.text);
        let response = render(ui, &mut buffer);
        let changed = committed && !active && response.changed() && *text != buffer;
        if active && response.has_focus() {
            ui.data_mut(|d| {
                d.insert_temp(
                    key,
                    Preedit {
                        text: buffer,
                        next_pass: pass + 1,
                    },
                )
            });
        } else if changed {
            *text = buffer;
        } else {
            egui::text_edit::TextEditState::default().store(ui.ctx(), id);
        }
        (response, changed)
    }

    pub(super) fn cancel(&self, ui: &egui::Ui, response: &egui::Response, popup: bool) -> bool {
        if !ui.is_enabled() {
            return false;
        }
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(owner(), response.id));
        }
        if popup || !super::super::utils::escape_on(ui, response) {
            return false;
        }
        if self.composing {
            ui.data_mut(|d| d.remove::<Preedit>(response.id.with("composition")));
            response.request_focus();
            return false;
        }
        response.surrender_focus();
        true
    }
}
