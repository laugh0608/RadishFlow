//! Interactive shell for the same session used by the Studio action bridge.
//! Workers and qualifications survive redraws, never project replacement.
use super::{ReadyAppState, StudioShellLocale, StudioShellScreen, egui, locale::tr};
use radishflow_studio::{
    StudioBackgroundRunAction,
    design_specifications::{
        DesignTask, Field,
        desktop::{Command, Problem, Request, Session, SharedSession},
    },
    flow_actions::FlowEditAccess,
    modeling_specifications::SpecificationTarget,
};

mod editor;
mod page;
mod report;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    session: Option<SharedSession>,
    editor: Option<editor::Editor>,
    importing: bool,
    draining: bool,
    focus_cancel: bool,
    reveal_status: bool,
}

impl Panel {
    pub(super) fn busy(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.borrow().busy())
    }

    pub(super) fn confirming(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.borrow().preview().is_some())
    }

    fn reset(&mut self, app: &rf_ui::AppState) {
        let session = Session::new(app);
        let editor = editor::Editor::new(session.borrow().task());
        *self = Self {
            open: true,
            session: Some(session),
            editor: Some(editor),
            ..Self::default()
        };
    }
}

impl ReadyAppState {
    fn design_action(&mut self, command: Command) {
        self.enable_background_runs();
        let Some(session) = self.design_spec.session.as_ref() else {
            return;
        };
        let access = if self.read_only_project.is_some() {
            FlowEditAccess::ReadOnly
        } else {
            FlowEditAccess::Editable
        };
        let other_busy =
            self.pr76_auto.busy() || self.pr76_run.is_some() || !self.h3_flow_run.is_idle();
        let request = Request::new(session, command, access, other_busy);
        self.background_action(StudioBackgroundRunAction::Design(request));
        if command == Command::FromResult {
            self.design_spec.importing = self.design_spec.busy();
        }
    }

    pub(super) fn detach_design(&mut self) {
        if self.design_spec.busy() || self.design_spec.confirming() {
            self.design_action(Command::Cancel);
        }
        // The ordinary owner drains detached official forward runs. Isolated
        // workers still need the original session to join and release its lease.
        if self.design_spec.session.as_ref().is_some_and(|s| {
            let s = s.borrow();
            s.busy() && !s.forward_pending()
        }) {
            self.design_spec.open = false;
            self.design_spec.draining = true;
        } else {
            self.design_spec = Panel::default();
        }
    }

    pub(super) fn poll_design(&mut self, ctx: &egui::Context) {
        let Some(session) = self.design_spec.session.clone() else {
            return;
        };
        if !session.borrow().needs_poll() {
            return;
        }
        let state = || {
            let s = session.borrow();
            (
                s.busy(),
                s.phase(),
                s.preview().is_some(),
                s.problem().is_some(),
                s.report().is_some(),
            )
        };
        let before = state();
        // Don't open a review over another dialog or after leaving the task.
        if !before.2
            && before.1
                == Some(radishflow_studio::design_specifications::trial::TrialPhase::Preview)
            && (self.has_modal_dialog() || !self.design_visible() || self.command_palette.open)
        {
            self.design_action(Command::Cancel);
        }
        self.design_action(Command::Poll);
        let after = state();
        if before != after {
            if !after.0 && !after.2 {
                self.design_spec.reveal_status = true;
            }
            ctx.request_repaint();
        }
        if after.0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(25));
        } else if self.design_spec.draining {
            self.design_spec = Panel::default();
        } else if std::mem::take(&mut self.design_spec.importing)
            && session.borrow().observed().is_some()
            && !session.borrow().cancelled()
        {
            let mut editor = editor::Editor::new(session.borrow().task());
            editor.focus(Field::TargetValue);
            self.design_spec.editor = Some(editor);
        }
        if after.2 && !before.2 {
            ctx.memory_mut(|m| m.stop_text_input());
            self.design_spec.focus_cancel = true;
        }
    }

    fn design_visible(&self) -> bool {
        self.screen == StudioShellScreen::Run
            && self.design_spec.open
            && !self.browser_expanded()
            && self.read_only_project.is_none()
            && !self.is_pr76_authoring()
    }

    pub(super) fn design_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if !self.design_visible() || self.variable_browser.owns_shortcuts(ctx) {
            return false;
        }
        if self.design_spec.busy()
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.design_action(Command::Cancel);
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
            // F5 can check or start the isolated trial, never write or switch plans.
            if !self.background_busy()
                && let Some(s) = self.design_spec.session.clone()
            {
                let command = {
                    let s = s.borrow();
                    if s.forward().is_some() || s.report().is_some() {
                        return true;
                    }
                    if s.checked().is_some() {
                        Command::Start
                    } else {
                        Command::Check
                    }
                };
                self.design_action(command);
            }
            return true;
        }
        false
    }

    pub(super) fn render_design_confirmation(&mut self, ctx: &egui::Context) -> bool {
        if !self.design_spec.confirming() {
            return false;
        }
        let l = self.locale;
        let first = std::mem::take(&mut self.design_spec.focus_cancel);
        let close = ctx.input(|i| i.viewport().close_requested());
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let mut cancel = close
            || ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q)
            });
        let mut confirm = false;
        // Render only this review. No hidden workspace action may receive the
        // same key, pointer click or accessibility request.
        let session = self.design_spec.session.as_ref().unwrap().borrow();
        let preview = session.preview().unwrap();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(tr(
                l,
                "通用反算 · 采纳预览",
                "Design specification · review",
            ));
        });
        let modal = egui::Modal::new(egui::Id::new("design-review")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 56.).clamp(160., 510.));
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.heading(tr(l, "采纳这次试算的 α？", "Adopt α from this trial?"));
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 192.).max(64.))
                .show(ui, |ui| {
                    report::diff(ui, l, preview.diff());
                });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let dismiss = ui.button(tr(l, "取消", "Cancel"));
                if first {
                    dismiss.request_focus();
                }
                cancel |= dismiss.clicked();
                if session.busy() {
                    ui.spinner();
                    ui.label(tr(
                        l,
                        "正在复核，仍可取消",
                        "Verifying · you can still cancel",
                    ));
                } else {
                    confirm = ui
                        .add_enabled(
                            !first,
                            egui::Button::new(tr(l, "确认采纳", "Confirm adoption")),
                        )
                        .clicked();
                }
            });
        });
        drop(session);
        if cancel || modal.should_close() {
            self.design_action(Command::Cancel);
        } else if confirm {
            self.design_action(Command::Confirm);
        }
        if first || cancel || confirm || !self.design_spec.confirming() {
            ctx.request_repaint();
        }
        true
    }
}
