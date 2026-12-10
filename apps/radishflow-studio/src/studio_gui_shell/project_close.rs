use super::app::{
    close_workspace_canceled_notice_title, close_workspace_discard_notice_detail,
    current_workspace_remains_open_notice_detail, unsaved_changes_notice_title,
};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PendingWindowClose {
    window_id: StudioWindowHostId,
    retry_layout: bool,
}

impl ReadyAppState {
    pub(super) fn sync_viewport_close(&mut self, ctx: &egui::Context) -> bool {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return false;
        }

        let should_stop_rendering = self.close_current_window_for_viewport_request();
        if !should_stop_rendering {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        should_stop_rendering
    }

    pub(super) fn close_current_window_for_viewport_request(&mut self) -> bool {
        if self
            .project_open
            .pending_close_window_confirmation
            .is_some()
        {
            return false;
        }
        if self
            .platform_host
            .modeling_inputs()
            .workspace
            .equipment_editor
            .confirmation()
            .is_some()
            || self.unit_settings.is_open()
            || self.pending_format_upgrade.is_some()
            || self.pending_identity_initialization.is_some()
            || self.export_overwrite_pending()
        {
            return false;
        }
        let Some(window_id) = self.current_window_id() else {
            return true;
        };

        if self
            .platform_host
            .snapshot()
            .runtime
            .workspace_document
            .save_state
            .needs_close_confirmation()
        {
            self.request_close_window_confirmation(window_id);
            return false;
        }

        self.close_window_without_confirmation(window_id)
    }

    fn request_close_window_confirmation(&mut self, window_id: StudioWindowHostId) {
        self.project_open.departure_checkpoint = Some(self.project_departure_checkpoint());
        self.project_open.pending_confirmation = None;
        self.project_open.pending_blank_project_confirmation = false;
        self.project_open.pending_authoring_blank_project = None;
        self.project_open.pending_save_as_overwrite = None;
        self.project_open.pending_close_window_confirmation = Some(PendingWindowClose {
            window_id,
            retry_layout: false,
        });
        self.project_open.notice = None;
        self.platform_host
            .record_activity_line("close blocked by unsaved workspace changes".to_string());
    }

    pub(super) fn render_project_confirmations(
        &mut self,
        ctx: &egui::Context,
        actions: Vec<egui::Event>,
    ) {
        let scoped = !actions.is_empty();
        if scoped {
            ctx.input_mut(|input| input.events.extend(actions));
        }
        ctx.with_accessibility_parent(egui::accesskit_root_id(), || {
            self.render_pending_close_window_dialog(ctx);
            self.render_unit_deletion_dialog(ctx);
        });
        if scoped {
            ctx.input_mut(|input| {
                input
                    .events
                    .retain(|event| !matches!(event, egui::Event::AccessKitActionRequest(_)))
            });
        }
    }

    pub(super) fn render_pending_close_window_dialog(&mut self, ctx: &egui::Context) {
        if self.render_identity_initialization(ctx)
            || self.render_format_upgrade(ctx)
            || self.render_unit_settings(ctx)
        {
            return;
        }
        let Some(pending) = self.project_open.pending_close_window_confirmation else {
            return;
        };
        if let Some(review) = &self.project_open.pending_save_as_overwrite {
            self.render_close_save_target(
                ctx,
                review.button_label(),
                review.path.display().to_string(),
            );
            return;
        }
        let state = self
            .platform_host
            .snapshot()
            .runtime
            .workspace_document
            .save_state;
        let layout_only = pending.retry_layout && !state.needs_close_confirmation();

        let response = egui::Modal::new(egui::Id::new("close-project-confirmation"))
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 32.0).clamp(240.0, 520.0));
                if layout_only {
                    ui.heading(locale::tr(self.locale, "画布布局尚未保存", "Canvas layout not saved"));
                } else {
                    ui.heading(unsaved_changes_notice_title(self.locale));
                }
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 160.0).max(120.0))
                    .show(ui, |ui| {
                        if !layout_only {
                            render_wrapped_label(ui, close_workspace_discard_notice_detail(self.locale));
                        }
                        self.render_project_departure_inputs(ui);
                        if let Some(notice) = &self.project_open.notice {
                            render_wrapped_label(ui, &notice.detail);
                        }
                        render_project_save_state(ui, &state, self.locale);
                        if state.pending_input_count > 0 {
                            ui.label(match self.locale {
                                StudioShellLocale::ZhCn => {
                                    "保存仅写入已提交内容。请取消关闭并处理未提交输入，或明确放弃后关闭。"
                                }
                                StudioShellLocale::En => concat!(
                                    "Saving includes committed content only. Cancel closing to handle ",
                                    "unsubmitted inputs, or explicitly discard them before closing."
                                ),
                            });
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let save = ui.button(if layout_only {
                        locale::tr(self.locale, "重试保存布局并关闭", "Retry layout save and close")
                    } else {
                        self.locale.text(ShellText::SaveAndCloseProject)
                    });
                    if save.clicked() && self.save_pending_close_window() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    let discard = ui.button(if layout_only {
                        locale::tr(self.locale, "放弃布局更改并关闭", "Discard layout changes and close")
                    } else {
                        self.locale.text(ShellText::DiscardAndCloseProject)
                    });
                    if discard.clicked() && self.confirm_pending_close_window() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    let cancel = ui.button(self.locale.text(ShellText::CancelCloseProject));
                    if !save.has_focus() && !discard.has_focus() && !cancel.has_focus() {
                        // Start on the action that preserves the document and drafts.
                        cancel.request_focus();
                    }
                    if cancel.clicked() {
                        self.cancel_pending_close_window();
                    }
                });
            });
        if response.should_close() {
            self.cancel_pending_close_window();
        }
    }

    fn render_close_save_target(&mut self, ctx: &egui::Context, action: ShellText, path: String) {
        let response = egui::Modal::new(egui::Id::new((
            "close-save-target",
            self.locale.text(action),
        )))
        .show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 32.0).clamp(240.0, 520.0));
            ui.heading(self.locale.text(action));
            if action == ShellText::ConfirmSaveAsOverwrite {
                ui.label(locale::tr(
                    self.locale,
                    "将用当前工程替换以下文件。",
                    "Replace this file with the current project.",
                ));
                render_wrapped_label(ui, &path);
            } else if let Some(notice) = &self.project_open.notice {
                render_wrapped_label(ui, &notice.detail);
            }
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button(self.locale.text(ShellText::CancelSaveAsOverwrite));
                let confirm = ui.button(self.locale.text(action));
                if !cancel.has_focus() && !confirm.has_focus() && !confirm.lost_focus() {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    self.cancel_pending_save_as_overwrite();
                }
                if confirm.clicked()
                    && self.confirm_pending_save_as_overwrite()
                    && self.finish_saved_close()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        if response.should_close() {
            self.cancel_pending_save_as_overwrite();
        }
    }

    pub(super) fn save_pending_close_window(&mut self) -> bool {
        let Some(pending) = self.project_open.pending_close_window_confirmation else {
            return false;
        };
        if !self.validate_project_departure() {
            return false;
        }
        if pending.retry_layout
            && !self
                .platform_host
                .snapshot()
                .runtime
                .workspace_document
                .has_unsaved_changes
        {
            self.project_open.notice = None;
            self.persist_saved_canvas_layout(false);
            return self.finish_saved_close();
        }
        self.save_project() && self.finish_saved_close()
    }

    pub(super) fn validate_save_during_close(&mut self) -> bool {
        self.project_open
            .pending_close_window_confirmation
            .is_none()
            || self.validate_project_departure()
    }

    pub(super) fn record_close_layout_result(&mut self, saved: bool) {
        if let Some(close) = self.project_open.pending_close_window_confirmation.as_mut() {
            close.retry_layout = !saved;
            // The project save advanced its baseline even if writing the layout failed.
            self.project_open.departure_checkpoint = Some(self.project_departure_checkpoint());
        }
    }

    pub(super) fn finish_saved_close(&mut self) -> bool {
        let Some(pending) = self.project_open.pending_close_window_confirmation else {
            return false;
        };
        if pending.retry_layout
            || self
                .platform_host
                .snapshot()
                .runtime
                .workspace_document
                .save_state
                .needs_close_confirmation()
        {
            return false;
        }
        self.confirm_pending_close_window()
    }

    pub(super) fn confirm_pending_close_window(&mut self) -> bool {
        if self
            .project_open
            .pending_close_window_confirmation
            .is_none()
            || !self.validate_project_departure()
        {
            return false;
        }
        let Some(pending) = self.project_open.pending_close_window_confirmation.take() else {
            return false;
        };
        self.close_window_without_confirmation(pending.window_id)
    }

    pub(super) fn cancel_pending_close_window(&mut self) {
        self.project_open.pending_close_window_confirmation = None;
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Info,
            title: close_workspace_canceled_notice_title(self.locale).to_string(),
            detail: current_workspace_remains_open_notice_detail(self.locale).to_string(),
        });
    }

    pub(super) fn close_window_without_confirmation(
        &mut self,
        window_id: StudioWindowHostId,
    ) -> bool {
        if self.logical_window_count() <= 1 && self.background_busy() {
            self.begin_background_exit(window_id);
            return false;
        }

        self.cancel_drag_session(Some(window_id));
        self.dispatch_event(StudioGuiEvent::CloseWindowRequested { window_id });
        self.reconcile_flow_path();
        self.logical_window_count() == 0
    }
}
