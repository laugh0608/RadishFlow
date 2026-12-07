use std::ops::ControlFlow;

use super::*;

fn take_command_palette_key(input: &mut egui::InputState) -> Option<egui::Key> {
    use egui::Key::{ArrowDown, ArrowUp, Enter, Escape};
    let keys = [Escape, ArrowDown, ArrowUp, Enter];
    let selected = keys.into_iter().find(|&key| input.key_pressed(key))?;
    // Act on one key per frame, but keep every palette press out of the underlying view.
    input.events.retain(
        |event| !matches!(event, egui::Event::Key { key, pressed: true, .. } if keys.contains(key)),
    );
    Some(selected)
}

impl ReadyAppState {
    pub(super) fn handle_quit_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let quit_requested =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Q));
        if !quit_requested {
            return false;
        }

        if self.close_current_window_for_viewport_request() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        true
    }

    pub(super) fn handle_command_palette_toggle_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if self.has_modal_dialog() {
            self.command_palette.close();
            return false;
        }
        let toggle_requested =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::K));
        if toggle_requested {
            self.command_palette.toggle();
        }
        toggle_requested
    }

    pub(super) fn handle_command_palette_keyboard(
        &mut self,
        ctx: &egui::Context,
        commands: &radishflow_studio::StudioGuiWindowCommandAreaModel,
    ) -> bool {
        if self.has_modal_dialog() {
            self.command_palette.close();
            return false;
        }
        if !self.command_palette.open {
            return false;
        }

        self.capture_background_palette_target();
        let palette_items = self.command_palette_items(commands, &self.command_palette.query);
        self.command_palette.sync_selection(&palette_items);

        match ctx.input_mut(take_command_palette_key) {
            Some(egui::Key::Escape) => self.command_palette.close(),
            Some(egui::Key::ArrowDown) => self.command_palette.move_selection(1, &palette_items),
            Some(egui::Key::ArrowUp) => self.command_palette.move_selection(-1, &palette_items),
            Some(egui::Key::Enter) => {
                if let Some(command_id) = selected_palette_item_command_id(
                    &palette_items,
                    self.command_palette.selected_index,
                ) {
                    self.dispatch_ui_command(command_id);
                    self.command_palette.close();
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn dispatch_shortcuts(&mut self, ctx: &egui::Context) {
        let focus_context = self.focus_context(ctx);
        if matches!(
            focus_context,
            StudioGuiFocusContext::CommandPalette | StudioGuiFocusContext::ModalDialog
        ) {
            return;
        }

        if self.reconnect_picker_shortcut(ctx) {
            return;
        }

        if self.variable_browser.owns_shortcuts(ctx) {
            // Keep navigation local, but retain the shared save/history routes.
            // Text focus and open unit menus retain their own input history.
            // egui's wants_keyboard_input also includes focused buttons; those
            // must not suppress engineering history in the browser.
            let focus_context = if numeric_input::owns_keyboard(ctx)
                || ctx
                    .memory(|memory| memory.focused())
                    .and_then(|id| egui::TextEdit::load_state(ctx, id))
                    .is_some()
            {
                StudioGuiFocusContext::TextInput
            } else {
                StudioGuiFocusContext::Global
            };
            if !ctx.memory(|memory| memory.any_popup_open()) {
                for shortcut in ctx.input(collect_shortcuts) {
                    if let radishflow_studio::StudioGuiShortcutRoute::DispatchCommandId {
                        command_id,
                    } = radishflow_studio::route_shortcut(
                        &self.platform_host.snapshot().command_registry,
                        &shortcut,
                        focus_context,
                    ) && (command_id == radishflow_studio::FILE_SAVE_COMMAND_ID
                        || radishflow_studio::document_history_command_from_id(&command_id)
                            .is_some())
                    {
                        self.dispatch_ui_command(command_id);
                    }
                }
            }
            return;
        }

        if self.screen == StudioShellScreen::Equipment {
            use rf_ui::engineering::editor::EquipmentEditorCommand;
            if focus_context != StudioGuiFocusContext::TextInput {
                let history = ctx.input_mut(|i| {
                    if i.consume_key(
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                        egui::Key::Z,
                    ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                    {
                        Some(true)
                    } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                        Some(false)
                    } else {
                        None
                    }
                });
                if let Some(redo) = history {
                    self.equipment_command(EquipmentEditorCommand::History { redo });
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
                self.calculate_active_equipment();
            }
            if !self.run_log_return_owns_escape(ctx)
                && !ctx.memory(|memory| memory.any_popup_open())
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.return_from_equipment_source();
            }
            // Only file-save shortcuts are global on this page. TextEdit owns local history.
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
                self.save_project();
            }
            return;
        }

        if self.recommendation_preview_shortcuts(ctx) {
            return;
        }

        if self.drag_session.is_some() && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.cancel_drag_session(self.current_window_id());
            return;
        }

        let shortcuts = ctx.input(collect_shortcuts);
        for shortcut in shortcuts {
            let ControlFlow::Continue(readiness) =
                self.check_modeling_readiness_shortcut(&shortcut)
            else {
                continue;
            };
            if let radishflow_studio::StudioGuiShortcutRoute::DispatchCommandId { command_id } =
                radishflow_studio::route_shortcut(
                    &self.platform_host.snapshot().command_registry,
                    &shortcut,
                    focus_context,
                )
            {
                // Menu, palette and keyboard commands share shell confirmations and pickers.
                ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
                });
                self.dispatch_ui_command_with_readiness(command_id, readiness);
                continue;
            }
            self.dispatch_event(StudioGuiEvent::ShortcutPressed {
                shortcut,
                focus_context,
            });
        }
    }

    fn run_log_return_owns_escape(&self, ctx: &egui::Context) -> bool {
        // Page shortcuts run before the drawer, and egui can release focus on Escape.
        self.run_log_origin.is_some()
            && self.run_log_return_button.is_some_and(|button| {
                ctx.memory(|memory| memory.has_focus(button) || memory.had_focus_last_frame(button))
            })
    }

    fn has_modal_dialog(&self) -> bool {
        self.platform_host
            .modeling_inputs()
            .workspace
            .equipment_editor
            .confirmation()
            .is_some()
            || self.unit_settings.is_open()
            || self.pending_format_upgrade.is_some()
            || self.pending_run_exit.is_some()
            || self.browser_navigation_pending()
            || self.pending_input_action.is_some()
            || self.pending_unit_deletion.is_some()
            || self.pending_result_export.is_some()
            || self.equipment.pending_export.is_some()
            || self.equipment.creating_task
            || self.equipment.adoption.is_some()
            || self.equipment.adoption_evidence.is_some()
            || self.project_open.pending_confirmation.is_some()
            || self.project_open.pending_blank_project_confirmation
            || self.project_open.pending_save_as_overwrite.is_some()
            || self
                .project_open
                .pending_close_window_confirmation
                .is_some()
    }

    pub(super) fn focus_context(&self, ctx: &egui::Context) -> StudioGuiFocusContext {
        if self.has_modal_dialog() {
            StudioGuiFocusContext::ModalDialog
        } else if self.command_palette.open {
            StudioGuiFocusContext::CommandPalette
        } else if ctx.wants_keyboard_input() || numeric_input::owns_keyboard(ctx) {
            StudioGuiFocusContext::TextInput
        } else if self.last_area_focus == Some(StudioGuiWindowAreaId::Canvas)
            && ctx.memory(|m| m.focused().is_none())
            && self
                .platform_host
                .modeling_inputs()
                .workspace
                .canvas_interaction
                .focused_suggestion_id
                .is_some()
        {
            StudioGuiFocusContext::CanvasSuggestionFocused
        } else if self.last_area_focus == Some(StudioGuiWindowAreaId::Canvas) {
            StudioGuiFocusContext::Canvas
        } else {
            StudioGuiFocusContext::Global
        }
    }
}
