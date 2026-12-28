//! The title bar and the secondary controls share the editor's one worker.
//! A changed action gets a new widget ID so a release cannot activate its successor.
use super::*;
use locale::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Primary {
    Cancel,
    Cancelling,
    Draft,
    Problems,
    Check,
    Results,
    Resume,
    Waiting,
}

impl Primary {
    fn label(self, l: StudioShellLocale) -> &'static str {
        match self {
            Self::Cancel => tr(l, "取消", "Cancel"),
            Self::Cancelling => tr(l, "取消中…", "Cancelling…"),
            Self::Draft => tr(l, "查看草稿", "View drafts"),
            Self::Problems => tr(l, "查看问题", "View issues"),
            Self::Check => tr(l, "检查", "Check"),
            Self::Results => tr(l, "查看结果", "View results"),
            Self::Resume => tr(l, "恢复自动", "Resume automatic runs"),
            Self::Waiting => tr(l, "等待计算…", "Waiting to run…"),
        }
    }
}

impl ReadyAppState {
    fn pr76_primary(&self) -> Primary {
        let auto = &self.pr76_auto;
        // Even with pending text, the user must be able to revoke a reply
        // right up to the frame in which verification finishes.
        if auto.busy() {
            return if auto.session.pending().is_some() {
                Primary::Cancel
            } else {
                Primary::Cancelling
            };
        }
        if self.pr76_inputs_pending() {
            Primary::Draft
        } else if auto.has_blocker(self.pr76_basis.binding_failure().is_some()) {
            Primary::Problems
        } else if auto.session.state().issue.is_some() {
            Primary::Check
        } else if auto.session.state().result.is_some() {
            Primary::Results
        } else if auto.session.state().mode != Mode::Auto {
            Primary::Resume
        } else {
            Primary::Waiting
        }
    }

    pub(in crate::studio_gui_shell) fn pr76_controls_enabled(&self) -> bool {
        !self.has_modal_dialog()
            && !self.command_palette.open
            && self.pending_identity_initialization.is_none()
    }

    pub(in crate::studio_gui_shell) fn pr76_awaits_resume(&self) -> bool {
        self.pr76_auto.session.state().mode == Mode::Paused
            && self.pr76_primary() == Primary::Resume
    }

    pub(super) fn can_resume_pr76(&self) -> bool {
        self.pr76_auto.session.can_resume()
            && !self.pr76_inputs_pending()
            && !self.pr76_basis.validating()
            && self.pr76_basis.binding_failure().is_none()
    }

    pub(super) fn resume_pr76(&mut self) {
        // Refresh committed data even if the user reached this button via a
        // shortcut in the same frame. Only finish_pr76_frame can start a run.
        self.sync_pr76_inputs();
        if self.can_resume_pr76() {
            self.pr76_auto.resume();
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_primary(&mut self, ui: &mut egui::Ui) {
        self.sync_pr76_inputs();
        let l = self.locale;
        let action = self.pr76_primary();
        // Appearing or disappearing status labels must not renumber the
        // Cancel button between a press and a release on the same attempt.
        ui.scope(|ui| {
            ui.strong(self.pr76_run_status());
            if self.pr76_inputs_pending() {
                let pending = if self.pr76_drafts().pending_count() > 0 {
                    tr(l, "规格待应用", "Pending specifications")
                } else {
                    tr(l, "编辑待处理", "Pending edits")
                };
                render_status_chip(ui, pending, egui::Color32::from_rgb(160, 120, 40));
            }
            if self.pr76_basis.validating() {
                ui.small(self.pr76_basis.status(l));
            }
        });
        let enabled = self.pr76_controls_enabled()
            && match action {
                Primary::Waiting | Primary::Cancelling => false,
                Primary::Resume => self.can_resume_pr76(),
                _ => true,
            };
        let label = action.label(l);
        let remaining = ui.available_size_before_wrap().x;
        let button_width = ui
            .painter()
            .layout_no_wrap(
                label.into(),
                egui::TextStyle::Button.resolve(ui.style()),
                ui.visuals().text_color(),
            )
            .size()
            .x
            + 2.0 * ui.spacing().button_padding.x;
        let width = if remaining >= button_width {
            remaining
        } else {
            ui.available_width()
        };
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let attempt = self
            .pr76_auto
            .task
            .as_ref()
            .map(|worker| worker.cancel_scope);
        let response = ui
            .allocate_ui_with_layout(egui::vec2(width, 0.0), layout, |ui| {
                ui.push_id(("pr76-primary", action, attempt), |ui| {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(egui::RichText::new(label).strong())
                            .wrap_mode(egui::TextWrapMode::Extend),
                    )
                })
                .inner
            })
            .inner;
        if let Some(trace) = &mut self.pr76_auto.trace
            && ui.is_rect_visible(response.rect)
            && ui.clip_rect().contains_rect(response.rect)
        {
            trace.controls(
                action == Primary::Cancelling,
                action == Primary::Resume && response.enabled(),
            );
        }
        if !response.clicked() || !enabled {
            return;
        }
        Self::consume_link_activation(ui);
        match action {
            Primary::Cancel => {
                if let Some(worker) = &self.pr76_auto.task {
                    if let Some(trace) = &mut self.pr76_auto.trace {
                        trace.cancel_requested();
                    }
                    self.pr76_auto.session.cancel(worker.attempt.run_id());
                    self.pr76_auto.observe_session();
                }
            }
            Primary::Resume => self.resume_pr76(),
            Primary::Results => {
                if self.browser_expanded() {
                    self.close_variable_browser();
                }
                self.screen = StudioShellScreen::Results;
            }
            Primary::Draft => self.locate_pr76_draft(),
            Primary::Check | Primary::Problems => self.locate_pr76_problem(),
            Primary::Cancelling | Primary::Waiting => unreachable!("disabled action"),
        }
        ui.ctx().request_repaint();
    }
}
