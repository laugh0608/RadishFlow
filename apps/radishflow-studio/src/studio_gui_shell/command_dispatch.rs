use super::modeling_readiness::CheckedModelingReadiness;
use super::*;

impl ReadyAppState {
    pub(super) fn dispatch_run_panel_widget(&mut self, event: RunPanelWidgetEvent) {
        match event {
            RunPanelWidgetEvent::Dispatched { intent, .. } => match intent {
                RunPanelIntent::RunManual(_) => self.dispatch_ui_command("run_panel.run_manual"),
                RunPanelIntent::Resume(_) => self.dispatch_ui_command("run_panel.resume_workspace"),
                RunPanelIntent::SetMode(SimulationMode::Hold) => {
                    self.dispatch_ui_command("run_panel.set_hold")
                }
                RunPanelIntent::SetMode(SimulationMode::Active) => {
                    self.dispatch_ui_command("run_panel.set_active")
                }
            },
            RunPanelWidgetEvent::Disabled { .. } | RunPanelWidgetEvent::Missing { .. } => {}
        }
    }

    pub(super) fn dispatch_menu_command(&mut self, command: &StudioGuiCommandMenuCommandModel) {
        self.dispatch_ui_command(&command.command_id);
    }

    pub(super) fn dispatch_ui_command(&mut self, command_id: impl Into<String>) {
        self.dispatch_ui_command_with_readiness(command_id.into(), None);
    }

    pub(super) fn dispatch_ui_command_with_readiness(
        &mut self,
        command_id: String,
        readiness: Option<CheckedModelingReadiness>,
    ) {
        if self.is_pr76_authoring() && pr76_authoring::blocked_command(&command_id) {
            self.project_open.notice = Some(ProjectOpenNotice {
                level: ProjectOpenNoticeLevel::Info,
                title: locale::tr(self.locale, "PR76 · 编辑中", "PR76 · Editing").into(),
                detail: locale::tr(self.locale,
                    "可搭建进料、加热器、阀和闪蒸罐。计算已配置的工程请使用「文件 → PR76 只读复算」。",
                    "Place Feed, Heater, Valve or Flash Drum. Use File → PR76 read-only review to run a configured project.").into(),
            });
            return;
        }
        if command_id == "view.variable_browser" {
            self.open_variable_browser();
            return;
        }
        if self.dispatch_unit_command(&command_id)
            || self.dispatch_background_cancel_command(&command_id)
        {
            return;
        }
        if self.intercept_recommendation_command(&command_id) {
            return;
        }
        if command_id == radishflow_studio::FILE_SAVE_COMMAND_ID {
            self.save_project();
            return;
        }
        if command_id == "canvas.delete_selected_unit" {
            self.request_unit_deletion();
            return;
        }
        if self.screen == StudioShellScreen::Equipment
            && let Some(history) = radishflow_studio::document_history_command_from_id(&command_id)
        {
            self.equipment_command(
                rf_ui::engineering::editor::EquipmentEditorCommand::History {
                    redo: matches!(
                        history,
                        radishflow_studio::StudioDocumentHistoryCommand::Redo
                    ),
                },
            );
            return;
        }
        if self.intercept_input_action(&command_id) {
            return;
        }
        self.dispatch_confirmed_ui_command(command_id, readiness);
    }

    fn dispatch_confirmed_ui_command(
        &mut self,
        command_id: String,
        readiness: Option<CheckedModelingReadiness>,
    ) {
        if matches!(
            command_id.as_str(),
            "run_panel.run_manual"
                | background_run::START_PAUSED
                | temperature_watch::START
                | "run_panel.resume_workspace"
                | "run_panel.set_active"
        ) && self.flow_plan_draft_blocks_run_and_output()
        {
            self.screen = StudioShellScreen::Run;
            self.platform_host
                .record_activity_line(self.locale.text(ShellText::ResolveFlowPlanDraft));
            return;
        }
        if self.intercept_recommendation_command(&command_id) {
            return;
        }
        if !readiness.as_ref().is_some_and(|checked| {
            checked.applies_to(&command_id, &self.platform_host.modeling_inputs().workspace)
        }) && self.intercept_modeling_readiness_run_if_needed(&command_id)
        {
            return;
        }
        if command_id == temperature_watch::START {
            self.start_temperature_watch();
            return;
        }
        if command_id == background_run::START_PAUSED {
            self.start_flow_paused();
            return;
        }

        let canvas_navigation = self.canvas_object_navigation_request(&command_id);
        match self.dispatch_event_result(StudioGuiEvent::UiCommandRequested {
            command_id: command_id.clone(),
        }) {
            Ok(dispatch) => {
                let viewport_requested = self.record_canvas_viewport_navigation_for_command(
                    &command_id,
                    canvas_navigation.as_ref(),
                );
                self.record_canvas_object_navigation_feedback(
                    canvas_navigation.as_ref(),
                    viewport_requested,
                    None,
                );
                self.record_canvas_unit_layout_move_feedback(&dispatch);
                self.record_ui_command_ignored_feedback(&dispatch.dispatch.outcome);
                self.refresh_active_modeling_readiness_notice();
            }
            Err(error) => {
                let message = format!("[{}] {}", error.code().as_str(), error.message());
                self.platform_host
                    .record_activity_line(format!("event failed: {message}"));
                self.record_canvas_object_navigation_feedback(
                    canvas_navigation.as_ref(),
                    false,
                    Some(message.as_str()),
                );
            }
        }
    }
}
