use super::*;
use radishflow_studio::{StudioConfirmedInputAction, StudioInputAction};
use rf_ui::{BuiltinUnitKind, InputDiscardScope, InputEditCheckpoint, UnitInspectorDraftField};

impl ProjectOpenRequest {
    pub(super) fn confirmation_notice(&self, locale: StudioShellLocale) -> ProjectOpenNotice {
        let path = self.project_path.display();
        let detail = match (self.mode, locale) {
            (ProjectOpenMode::ReviewPr76, _) => format!(
                "{} {path}",
                locale::tr(
                    locale,
                    "只读复算使用磁盘上的工程。当前工作区的未保存更改和草稿会保留。",
                    "Read-only review uses the project on disk. Your unsaved changes and drafts stay in the workspace.",
                )
            ),
            (ProjectOpenMode::Edit, StudioShellLocale::En) => format!(
                "Opening {} will discard unsaved project content, display settings and unsubmitted input: {path}",
                self.source_label
            ),
            (ProjectOpenMode::Edit, StudioShellLocale::ZhCn) => format!(
                "打开{}会放弃未保存的工程内容、显示设置和未提交输入: {path}",
                app::localized_project_source_label(&self.source_label)
            ),
        };
        ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: app::unsaved_changes_notice_title(locale).to_owned(),
            detail,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct PendingInputAction {
    request: StudioConfirmedInputAction,
    affected: Vec<String>,
}

impl ReadyAppState {
    pub(super) fn input_checkpoint(&self) -> InputEditCheckpoint {
        self.platform_host
            .modeling_inputs()
            .workspace
            .input_edit_checkpoint()
    }

    pub(super) fn project_departure_checkpoint(&self) -> rf_ui::ProjectDepartureCheckpoint {
        self.platform_host
            .modeling_inputs()
            .workspace
            .project_departure_checkpoint()
    }

    pub(super) fn window_save_state(&self) -> rf_ui::ProjectSaveState {
        let mut state = self
            .platform_host
            .modeling_inputs()
            .workspace
            .project_save_state();
        state.pending_input_count += self.pr76_drafts().pending_count();
        state
    }

    pub(super) fn remember_project_departure(&mut self) {
        self.project_open.departure_checkpoint = Some(self.project_departure_checkpoint());
        self.pr76_auto.session.drafts.remember_departure();
    }

    pub(super) fn validate_project_departure(&mut self) -> bool {
        if self.unit_settings.is_open() {
            self.project_open.notice = Some(ProjectOpenNotice {
                level: ProjectOpenNoticeLevel::Warning,
                title: "请先处理单位设置".into(),
                detail: "应用或取消尚未关闭的设置后，再继续工程操作。".into(),
            });
            return false;
        }
        let current = self.project_departure_checkpoint();
        if self.project_open.departure_checkpoint.as_ref() != Some(&current)
            || !self.pr76_drafts().departure_matches()
        {
            self.remember_project_departure();
            self.report_stale_departure();
            return false;
        }
        true
    }

    pub(super) fn report_stale_departure(&mut self) {
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: locale::tr(self.locale, "操作尚未执行", "Confirmation expired").into(),
            detail: locale::tr(
                self.locale,
                "工程、显示设置或未提交输入已变化。已保留编辑，请重新检查影响后确认。",
                "The project, display settings or unsubmitted inputs changed. Review your edits and confirm again.",
            ).into(),
        });
    }

    pub(super) fn intercept_input_action(&mut self, command_id: &str) -> bool {
        let snapshot = self.platform_host.snapshot();
        let action = if let Some(command) =
            radishflow_studio::document_history_command_from_id(command_id)
        {
            StudioInputAction::History(command)
        } else if command_id == "canvas.delete_selected_stream" {
            let Some(target @ rf_ui::InspectorTarget::Stream(_)) =
                snapshot.runtime.active_inspector_target
            else {
                return false;
            };
            StudioInputAction::Delete(target)
        } else if command_id == "run_panel.recover_failure" {
            let Some(action) = snapshot
                .runtime
                .run_panel
                .recovery_action()
                .filter(|action| action.mutation.is_some())
            else {
                return false;
            };
            let Some(failure) = snapshot.runtime.result_review.guard.filter(|guard| {
                guard.is_current_failure(&self.platform_host.modeling_inputs().workspace)
            }) else {
                self.report_expired_repair();
                return true;
            };
            StudioInputAction::Repair {
                action: action.clone(),
                failure,
            }
        } else {
            return false;
        };
        let scope = action.discard_scope();
        if self.guard_pr76_drafts(&scope) {
            return true;
        }
        let affected_keys =
            scope.pending_keys(&self.platform_host.modeling_inputs().workspace.drafts.fields);
        if affected_keys.is_empty() {
            if matches!(action, StudioInputAction::Delete(_)) {
                self.execute_confirmed_input_action(StudioConfirmedInputAction {
                    checkpoint: self.input_checkpoint(),
                    action,
                });
                return true;
            }
            return false;
        }
        self.project_open.notice = None;
        self.pending_input_action = Some(PendingInputAction {
            request: StudioConfirmedInputAction {
                checkpoint: self.input_checkpoint(),
                action,
            },
            affected: self.describe_affected_inputs(&affected_keys),
        });
        true
    }

    pub(super) fn execute_confirmed_input_action(
        &mut self,
        request: StudioConfirmedInputAction,
    ) -> bool {
        if self.guard_pr76_drafts(&request.action.discard_scope()) {
            return false;
        }
        let Some(window_id) = self.current_window_id() else {
            return false;
        };
        match self.dispatch_event_result(StudioGuiEvent::WindowTriggerRequested {
            window_id,
            trigger: StudioRuntimeTrigger::ConfirmedInputAction(Box::new(request)),
        }) {
            Ok(_) => {
                self.refresh_active_modeling_readiness_notice();
                true
            }
            Err(error) => {
                self.project_open.notice = Some(ProjectOpenNotice {
                    level: ProjectOpenNoticeLevel::Error,
                    title: "操作未完成，输入已保留".into(),
                    detail: error.message().to_string(),
                });
                false
            }
        }
    }

    pub(super) fn confirm_input_action(&mut self) {
        let Some(mut pending) = self.pending_input_action.take() else {
            return;
        };
        if let StudioInputAction::Repair { failure, .. } = &pending.request.action
            && !failure.is_current_failure(&self.platform_host.modeling_inputs().workspace)
        {
            self.report_expired_repair();
            return;
        }
        let current = self.input_checkpoint();
        if pending.request.checkpoint != current {
            pending.request.checkpoint = current;
            let keys = pending
                .request
                .action
                .discard_scope()
                .pending_keys(&self.platform_host.modeling_inputs().workspace.drafts.fields);
            pending.affected = self.describe_affected_inputs(&keys);
            self.pending_input_action = Some(pending);
            self.report_stale_departure();
            return;
        }
        self.execute_confirmed_input_action(pending.request);
    }

    fn report_expired_repair(&mut self) {
        self.bottom_drawer_tab = StudioShellBottomDrawerTab::Messages;
        self.run_log_origin = None;
        self.activity_log_return_focus = None;
        let (title, detail) = match self.locale {
            StudioShellLocale::ZhCn => (
                "原修复操作已失效",
                "草稿已保留。请从当前运行诊断重新发起修复。",
            ),
            StudioShellLocale::En => (
                "Repair action expired",
                "Your drafts are preserved. Start the repair from the current run diagnostic.",
            ),
        };
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: title.into(),
            detail: detail.into(),
        });
    }

    pub(super) fn render_input_action_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_input_action.clone() else {
            return;
        };
        let zh = self.locale == StudioShellLocale::ZhCn;
        let title = match &pending.request.action {
            StudioInputAction::History(radishflow_studio::StudioDocumentHistoryCommand::Undo) => {
                if zh {
                    "撤销工程修改"
                } else {
                    "Undo project change"
                }
            }
            StudioInputAction::History(_) => {
                if zh {
                    "重做工程修改"
                } else {
                    "Redo project change"
                }
            }
            StudioInputAction::Delete(_) => {
                if zh {
                    "删除流股及其连接"
                } else {
                    "Delete stream and connections"
                }
            }
            StudioInputAction::Repair { .. } => {
                if zh {
                    "修复模型"
                } else {
                    "Repair model"
                }
            }
        };
        let response =
            egui::Modal::new(egui::Id::new("input-departure-confirmation")).show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 32.0).clamp(240.0, 520.0));
                ui.heading(title);
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 160.0).max(120.0))
                    .show(ui, |ui| {
                        ui.label(if zh {
                            "以下未提交输入将被放弃；此操作不会自动应用输入："
                        } else {
                            "The following unsubmitted inputs will be discarded; this action does not apply them:"
                        });
                        render_affected_inputs(ui, &pending.affected);
                        if let Some(notice) = &self.project_open.notice {
                            ui.label(&notice.detail);
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let cancel = ui.button(if zh { "返回编辑" } else { "Return to editing" });
                    let confirm = ui.button(if zh {
                        "放弃受影响编辑后继续"
                    } else {
                        "Discard affected edits and continue"
                    });
                    if !cancel.has_focus() && !confirm.has_focus() && !confirm.lost_focus() {
                        // Let egui finish Tab wrapping before assigning the initial focus.
                        cancel.request_focus();
                    }
                    if cancel.clicked() {
                        self.pending_input_action = None;
                    }
                    if confirm.clicked() {
                        self.confirm_input_action();
                    }
                });
            });
        if response.should_close() {
            self.pending_input_action = None;
        }
    }

    pub(super) fn render_project_departure_inputs(&self, ui: &mut egui::Ui) {
        if self
            .project_open
            .pending_confirmation
            .as_ref()
            .is_some_and(|request| request.mode == ProjectOpenMode::ReviewPr76)
        {
            return;
        }
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if self.pr76_drafts().pending_count() > 0 {
            ui.label(format!(
                "{} {}",
                locale::tr(
                    self.locale,
                    "离开将放弃以下未应用的规格。",
                    "Leaving discards the pending specifications for"
                ),
                self.pr76_pending_names()
            ));
        }
        for target in workspace.equipment_editor.pending_targets() {
            ui.label(format!(
                "{}：{}",
                if self.locale == StudioShellLocale::ZhCn {
                    "将放弃未提交设备输入（保存不会应用）"
                } else {
                    "Unsubmitted equipment input will be discarded (saving does not apply it)"
                },
                equipment::target_label(self.locale, &target, workspace.engineering.inputs())
            ));
        }
        let affected = InputDiscardScope::All.pending_keys(&workspace.drafts.fields);
        if !affected.is_empty() {
            ui.label(match self.locale {
                StudioShellLocale::ZhCn => {
                    "继续离开将放弃以下未提交输入；保存不会自动应用这些输入："
                }
                StudioShellLocale::En => {
                    "Continuing will discard these unsubmitted inputs; saving does not apply them:"
                }
            });
            render_affected_inputs(ui, &self.describe_affected_inputs(&affected));
        }
    }

    pub(super) fn describe_affected_inputs(&self, keys: &[String]) -> Vec<String> {
        let zh = self.locale == StudioShellLocale::ZhCn;
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let flowsheet = &workspace.document.flowsheet;
        keys.iter()
            .filter_map(|key| {
                let value = workspace.drafts.fields.get(key)?;
                let (object, field) =
                    if let Some((id, field)) = rf_ui::stream_inspector_draft_key_parts(key) {
                        let object = flowsheet
                            .streams
                            .get(&id)
                            .map_or_else(|| id.as_str().to_string(), |stream| stream.name.clone());
                        let field = match field {
                            rf_ui::StreamInspectorDraftField::Name => {
                                if zh { "名称" } else { "Name" }.into()
                            }
                            rf_ui::StreamInspectorDraftField::TemperatureK => {
                                if zh { "温度" } else { "Temperature" }.into()
                            }
                            rf_ui::StreamInspectorDraftField::PressurePa => {
                                if zh { "压力" } else { "Pressure" }.into()
                            }
                            rf_ui::StreamInspectorDraftField::TotalMolarFlowMolS => {
                                if zh { "摩尔流量" } else { "Molar flow" }.into()
                            }
                            rf_ui::StreamInspectorDraftField::OverallMoleFraction(id) => {
                                if zh {
                                    format!("组分 {} 摩尔分数", id.as_str())
                                } else {
                                    format!("Component {} mole fraction", id.as_str())
                                }
                            }
                        };
                        (object, field)
                    } else if let Some((id, field)) = rf_ui::unit_inspector_draft_key_parts(key) {
                        let unit = flowsheet.units.get(&id);
                        let object = unit.map_or(id.as_str(), |unit| unit.name.as_str());
                        let kind = unit.and_then(|unit| BuiltinUnitKind::parse(&unit.kind));
                        let label = unit_draft_label(kind, field);
                        (
                            object.to_string(),
                            self.locale.inspector_field_label(label).to_string(),
                        )
                    } else {
                        return Some(if zh {
                            format!("未识别的待提交输入：{key}")
                        } else {
                            format!("Unrecognized unsubmitted input: {key}")
                        });
                    };
                let text = match value {
                    rf_ui::DraftValue::Numeric(session) => format!(
                        "{} {}",
                        session.raw_text(),
                        session.input_unit().definition().symbol
                    ),
                    rf_ui::DraftValue::Text(draft)
                    | rf_ui::DraftValue::Number(draft)
                    | rf_ui::DraftValue::Choice(draft) => draft.current.clone(),
                };
                Some(format!("{object} · {field}：{text}"))
            })
            .collect()
    }
}

// Drafts can belong to units other than the one currently shown in the inspector.
fn unit_draft_label(kind: Option<BuiltinUnitKind>, field: UnitInspectorDraftField) -> &'static str {
    use UnitInspectorDraftField::*;
    match (kind, field) {
        (_, Name) => "Name",
        (_, OutletASplitFraction) => "Outlet A split fraction",
        (Some(BuiltinUnitKind::Feed), OutletTemperatureK) => "Source temperature",
        (Some(BuiltinUnitKind::Feed), OutletPressurePa) => "Source pressure",
        (Some(BuiltinUnitKind::FlashDrum), OutletTemperatureK) => "Flash temperature",
        (Some(BuiltinUnitKind::FlashDrum), OutletPressurePa) => "Flash pressure",
        (_, OutletTemperatureK) => "Outlet temperature",
        (_, OutletPressurePa) => "Outlet pressure",
    }
}

pub(super) fn render_affected_inputs(ui: &mut egui::Ui, keys: &[String]) {
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .show(ui, |ui| {
            for key in keys {
                ui.label(key);
            }
        });
}
