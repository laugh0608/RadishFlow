use super::*;
use crate::studio_gui_shell::{locale::tr, pr76_specs::Surface};
use radishflow_studio::modeling_specifications::SpecificationTarget;
use rf_ui::result_query::ResultStatus;

impl ReadyAppState {
    pub(super) fn render_module_settings_panel(
        &mut self,
        ui: &mut egui::Ui,
        settings: &radishflow_studio::StudioGuiWindowModuleSettingsModel,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(self.locale.runtime_label(settings.title).as_ref()).strong(),
            );
            render_status_chip(
                ui,
                self.locale.runtime_label(settings.state_label).as_ref(),
                module_settings_state_color(settings.state),
            );
            if let Some(unit) = settings.selected_unit.as_ref() {
                ui.small(self.locale.runtime_label(unit.kind_label).as_ref());
                let _ = self.render_small_command_action(ui, &unit.action);
            }
        });
        render_wrapped_label(ui, &settings.detail);

        if !settings.summary_rows.is_empty() {
            egui::Grid::new(format!(
                "module-settings-summary:{}",
                settings
                    .selected_unit
                    .as_ref()
                    .map(|unit| unit.command_id.as_str())
                    .unwrap_or("none")
            ))
            .num_columns(2)
            .spacing([8.0, 3.0])
            .show(ui, |ui| {
                for row in &settings.summary_rows {
                    ui.small(egui::RichText::new(&row.label).strong());
                    render_wrapped_small(ui, &row.value);
                    ui.end_row();
                }
            });
        }

        if !settings.connection_actions.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.small(egui::RichText::new("Connections").strong());
                for action in &settings.connection_actions {
                    if ui
                        .add_enabled(
                            action.enabled,
                            egui::Button::new(
                                egui::RichText::new(
                                    self.locale.runtime_label(&action.label).as_ref(),
                                )
                                .small(),
                            ),
                        )
                        .on_hover_text(self.locale.runtime_label(&action.hover_text).as_ref())
                        .clicked()
                    {
                        self.dispatch_ui_command(&action.command_id);
                    }
                }
            });
        }

        let target = settings
            .selected_unit
            .as_ref()
            .and_then(|unit| radishflow_studio::inspector_target_from_command_id(&unit.command_id));
        let group = target
            .as_ref()
            .and_then(|target| self.pr76_spec_owner(target));
        if let Some(id) = &group {
            self.render_pr76_spec(ui, id, Surface::Unit);
        } else if let Some(summary) = settings.parameter_summary.as_ref() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.small(
                    egui::RichText::new(self.locale.runtime_label(summary.title).as_ref()).strong(),
                );
                render_status_chip(
                    ui,
                    self.locale.runtime_label(summary.status_label).as_ref(),
                    inspector_field_status_color(summary.status_label),
                );
                render_status_chip(
                    ui,
                    &format!(
                        "{} {}",
                        summary.total_field_count,
                        self.locale.runtime_label("Fields")
                    ),
                    egui::Color32::from_rgb(86, 118, 168),
                );
                render_status_chip(
                    ui,
                    &format!(
                        "{} {}",
                        summary.dirty_field_count,
                        self.locale.runtime_label("Drafts")
                    ),
                    inspector_field_status_color(if summary.dirty_field_count > 0 {
                        "Draft"
                    } else {
                        "Synced"
                    }),
                );
                render_status_chip(
                    ui,
                    &format!(
                        "{} {}",
                        summary.issue_count,
                        self.locale.runtime_label("Issues")
                    ),
                    inspector_field_status_color(if summary.issue_count > 0 {
                        "Invalid"
                    } else {
                        "Synced"
                    }),
                );
                render_status_chip(
                    ui,
                    &format!(
                        "{} {}",
                        summary.notice_count,
                        self.locale.runtime_label("Notices")
                    ),
                    egui::Color32::from_rgb(96, 106, 118),
                );
                if summary.batch_commit_available {
                    render_status_chip(
                        ui,
                        self.locale.runtime_label("Commit ready").as_ref(),
                        egui::Color32::from_rgb(54, 128, 84),
                    );
                }
            });
            render_wrapped_small(ui, &summary.detail);
        }

        if let Some(id) = &group {
            let name = rf_ui::unit_inspector_draft_key(id, &rf_ui::UnitInspectorDraftField::Name);
            if let Some(field) = settings
                .parameter_fields
                .iter()
                .find(|field| field.key == name)
            {
                self.render_inspector_property_field(ui, field, None);
            }
        } else if !settings.parameter_fields.is_empty()
            && !self.pr76_specs.editing_unit(target.as_ref())
        {
            ui.add_space(4.0);
            ui.small(
                egui::RichText::new(self.locale.text(ShellText::InspectorProperties)).strong(),
            );
            if let Some(command_id) = settings.parameter_batch_commit_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorFieldApplyAll))
                    .clicked()
            {
                self.dispatch_inspector_field_draft_batch_commit(command_id.clone());
            }
            if let Some(command_id) = settings.parameter_batch_discard_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorFieldDiscardAll))
                    .clicked()
            {
                self.dispatch_inspector_field_draft_batch_discard(command_id.clone());
            }
            for notice in &settings.parameter_notices {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    render_status_chip(
                        ui,
                        self.locale.runtime_label(notice.status_label).as_ref(),
                        inspector_field_status_color(notice.status_label),
                    );
                    render_wrapped_small(ui, self.locale.runtime_label(&notice.message).as_ref());
                });
            }
            for field in &settings.parameter_fields {
                self.render_inspector_property_field(ui, field, None);
            }
        }

        if group.is_none()
            && !self.pr76_specs.on_results()
            && let Some(rf_ui::InspectorTarget::Unit(id)) = &target
        {
            self.render_pr76_unit_readings(ui, id);
        }
        if !settings.ports.is_empty() {
            ui.add_space(4.0);
            ui.small(egui::RichText::new(self.locale.text(ShellText::InspectorPorts)).strong());
            egui::Grid::new(format!(
                "module-settings-ports:{}",
                settings
                    .selected_unit
                    .as_ref()
                    .map(|unit| unit.command_id.as_str())
                    .unwrap_or("none")
            ))
            .num_columns(5)
            .spacing([8.0, 3.0])
            .show(ui, |ui| {
                ui.small(
                    egui::RichText::new(self.locale.text(ShellText::InspectorPortName)).strong(),
                );
                ui.small(
                    egui::RichText::new(self.locale.text(ShellText::InspectorPortDirection))
                        .strong(),
                );
                ui.small(
                    egui::RichText::new(self.locale.text(ShellText::InspectorPortKind)).strong(),
                );
                ui.small(
                    egui::RichText::new(self.locale.text(ShellText::InspectorPortStream)).strong(),
                );
                ui.small(egui::RichText::new("Attention").strong());
                ui.end_row();
                for port in &settings.ports {
                    self.render_specification_port(
                        ui,
                        settings
                            .selected_unit
                            .as_ref()
                            .map_or("", |unit| unit.target_id.as_str()),
                        &port.name,
                    );
                    render_wrapped_small(ui, &port.direction);
                    render_wrapped_small(ui, &port.kind);
                    match (&port.stream_id, &port.stream_action) {
                        (Some(stream_id), Some(action)) => {
                            self.render_port_stream_action(ui, stream_id, action);
                        }
                        (None, Some(action)) => {
                            let _ = self.render_small_command_action(ui, action);
                        }
                        (Some(stream_id), None) => render_wrapped_small(ui, stream_id),
                        (None, None) => {
                            ui.small("-");
                        }
                    };
                    if let Some(summary) = port.attention_summary.as_ref() {
                        ui.vertical(|ui| {
                            render_status_chip(
                                ui,
                                "attention",
                                notice_color(rf_ui::RunPanelNoticeLevel::Warning),
                            );
                            render_wrapped_small(ui, summary);
                        });
                    } else {
                        ui.small("-");
                    }
                    ui.end_row();
                }
            });
        }

        ui.add_space(4.0);
        ui.small(egui::RichText::new(self.locale.runtime_label("Help").as_ref()).strong());
        if settings.help_actions.is_empty() {
            render_wrapped_small(ui, &settings.help_detail);
        } else {
            ui.horizontal_wrapped(|ui| {
                for action in &settings.help_actions {
                    let _ = self.render_small_command_action(ui, action);
                }
            });
        }

        if !settings.diagnostic_actions.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(self.locale.text(ShellText::DiagnosticTargets), |ui| {
                self.render_diagnostic_target_actions(ui, &settings.diagnostic_actions);
            });
        }

        if !settings.related_diagnostics.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(self.locale.text(ShellText::RelatedDiagnostics), |ui| {
                for (index, diagnostic) in settings.related_diagnostics.iter().enumerate() {
                    self.render_diagnostic_summary(
                        ui,
                        diagnostic,
                        format!("module-settings:diagnostic:{index}"),
                        None,
                    );
                    ui.add_space(4.0);
                }
            });
        }
    }

    pub(super) fn render_active_inspector_detail(
        &mut self,
        ui: &mut egui::Ui,
        detail: &radishflow_studio::StudioGuiWindowInspectorTargetDetailModel,
    ) {
        if !self.render_inspector_view_controls(ui) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(self.locale.text(ShellText::ActiveInspectorTarget)).strong(),
            );
            render_status_chip(
                ui,
                self.locale.runtime_label(detail.target.kind_label).as_ref(),
                egui::Color32::from_rgb(86, 118, 168),
            );
            ui.small(&detail.target.target_id);
        });
        let title = ui.add(
            egui::Label::new(&detail.title)
                .wrap()
                .sense(egui::Sense::focusable_noninteractive()),
        );
        let inspector =
            radishflow_studio::inspector_target_from_command_id(&detail.target.command_id);
        if let Some(target) = &inspector {
            self.focus_specification_inspector(&title, target);
        }
        if let Some(rf_ui::InspectorTarget::Stream(id)) = &inspector {
            if !self.pr76_specs.has_stream_card(id) && self.render_pr76_card_navigation(ui, id) {
                return;
            }
            self.render_reconnect_picker(ui, id.as_str());
        }

        if !detail.summary_rows.is_empty() {
            if detail.stream_result_status.is_some() {
                ui.small(
                    egui::RichText::new(tr(self.locale, "工程输入（SI）", "Project inputs (SI)"))
                        .strong(),
                );
            }
            egui::Grid::new(format!("inspector-summary:{}", detail.target.command_id))
                .num_columns(2)
                .spacing([8.0, 3.0])
                .show(ui, |ui| {
                    for row in &detail.summary_rows {
                        ui.small(egui::RichText::new(&row.label).strong());
                        render_wrapped_small(ui, &row.value);
                        ui.end_row();
                    }
                });
        }

        if self.is_pr76_authoring()
            && let Some(rf_ui::InspectorTarget::Stream(id)) = &inspector
        {
            self.sync_pr76_inputs();
            self.render_pr76_stream_readings(ui, id);
        } else if let Some(status) = detail.stream_result_status {
            ui.add_space(4.0);
            let heading = match status {
                ResultStatus::Current if detail.latest_stream_result.is_some() => {
                    tr(self.locale, "当前求解结果", "Current solve result")
                }
                ResultStatus::Current => tr(
                    self.locale,
                    "当前结果未包含此流股",
                    "Stream absent from current result",
                ),
                ResultStatus::Missing => tr(self.locale, "尚无求解结果", "No solve result yet"),
                ResultStatus::Stale => tr(
                    self.locale,
                    "求解结果已过期，请重新运行",
                    "Solve result is stale. Run again.",
                ),
                ResultStatus::Failed => tr(
                    self.locale,
                    "求解失败，当前流股无结果",
                    "Solve failed. No result for this stream.",
                ),
            };
            ui.small(egui::RichText::new(heading).strong());
            if let Some(stream) = &detail.latest_stream_result {
                self.render_stream_result_summary(ui, stream);
            }
            self.render_sensible_tear_inspector(ui, &detail.target.target_id);
        }

        if !detail.connection_actions.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.small(egui::RichText::new("Connections").strong());
                for action in &detail.connection_actions {
                    if action.command_id == "canvas.reconnect_selected_stream"
                        && !action.enabled
                        && self.render_reconnect_entry(ui, &detail.target.target_id, "inspector")
                    {
                        continue;
                    }
                    let hint = self.locale.runtime_label(&action.hover_text);
                    if ui
                        .add_enabled(
                            action.enabled,
                            egui::Button::new(
                                egui::RichText::new(
                                    self.locale.runtime_label(&action.label).as_ref(),
                                )
                                .small(),
                            ),
                        )
                        .on_hover_text(hint.as_ref())
                        .on_disabled_hover_text(hint.as_ref())
                        .clicked()
                    {
                        self.dispatch_ui_command(&action.command_id);
                    }
                }
            });
        }

        let group = inspector
            .as_ref()
            .and_then(|target| self.pr76_spec_owner(target));
        if let (Some(target), Some(id)) = (&inspector, &group) {
            let surface = match target {
                rf_ui::InspectorTarget::Unit(_) => Surface::Unit,
                rf_ui::InspectorTarget::Stream(_) => Surface::FeedOutlet,
            };
            self.render_pr76_spec(ui, id, surface);
            let name = match target {
                rf_ui::InspectorTarget::Unit(id) => {
                    rf_ui::unit_inspector_draft_key(id, &rf_ui::UnitInspectorDraftField::Name)
                }
                rf_ui::InspectorTarget::Stream(id) => {
                    rf_ui::stream_inspector_draft_key(id, &rf_ui::StreamInspectorDraftField::Name)
                }
            };
            if let Some(field) = detail
                .property_fields
                .iter()
                .find(|field| field.key == name)
            {
                self.render_inspector_property_field(ui, field, None);
            }
        } else if !detail.property_fields.is_empty()
            && !self.pr76_specs.editing_unit(inspector.as_ref())
        {
            ui.add_space(4.0);
            ui.small(
                egui::RichText::new(self.locale.text(ShellText::InspectorProperties)).strong(),
            );
            if let Some(command_id) = detail.property_batch_commit_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorFieldApplyAll))
                    .clicked()
            {
                self.dispatch_inspector_field_draft_batch_commit(command_id.clone());
            }
            if let Some(command_id) = detail.property_batch_discard_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorFieldDiscardAll))
                    .clicked()
            {
                self.dispatch_inspector_field_draft_batch_discard(command_id.clone());
            }
            if let Some(command_id) = detail.property_composition_normalize_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorNormalizeComposition))
                    .clicked()
            {
                self.dispatch_inspector_composition_normalize(command_id.clone());
            }
            for notice in &detail.property_notices {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    render_status_chip(
                        ui,
                        self.locale.runtime_label(notice.status_label).as_ref(),
                        inspector_field_status_color(notice.status_label),
                    );
                    render_wrapped_small(ui, self.locale.runtime_label(&notice.message).as_ref());
                });
            }
            if let Some(summary) = detail.property_composition_summary.as_ref() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.small(
                        egui::RichText::new(
                            self.locale.text(ShellText::InspectorCompositionSummary),
                        )
                        .strong(),
                    );
                    render_status_chip(
                        ui,
                        self.locale.runtime_label(summary.status_label).as_ref(),
                        inspector_field_status_color(summary.status_label),
                    );
                    ui.small(format!(
                        "{} {}",
                        self.locale.text(ShellText::InspectorCompositionSum),
                        summary.current_sum_text
                    ));
                });
                render_wrapped_small(
                    ui,
                    format!(
                        "{}: {}",
                        self.locale.text(ShellText::InspectorNormalizedPreview),
                        summary.normalized_preview_text
                    ),
                );
            }
            if let Some(rf_ui::InspectorTarget::Stream(id)) = &inspector {
                self.render_composition_actions(ui, detail, id.clone());
            }
            for field in &detail.property_fields {
                self.render_inspector_property_field(
                    ui,
                    field,
                    self.current_window_id().map(rf_ui::DisplayUnitViewId),
                );
            }
        }

        if group.is_none()
            && !self.pr76_specs.on_results()
            && let Some(rf_ui::InspectorTarget::Unit(id)) = &inspector
        {
            self.render_pr76_unit_readings(ui, id);
        }
        if !detail.unit_ports.is_empty() {
            ui.add_space(4.0);
            ui.small(egui::RichText::new(self.locale.text(ShellText::InspectorPorts)).strong());
            egui::Grid::new(format!("inspector-ports:{}", detail.target.command_id))
                .num_columns(5)
                .spacing([8.0, 3.0])
                .show(ui, |ui| {
                    ui.small(
                        egui::RichText::new(self.locale.text(ShellText::InspectorPortName))
                            .strong(),
                    );
                    ui.small(
                        egui::RichText::new(self.locale.text(ShellText::InspectorPortDirection))
                            .strong(),
                    );
                    ui.small(
                        egui::RichText::new(self.locale.text(ShellText::InspectorPortKind))
                            .strong(),
                    );
                    ui.small(
                        egui::RichText::new(self.locale.text(ShellText::InspectorPortStream))
                            .strong(),
                    );
                    ui.small(egui::RichText::new("Attention").strong());
                    ui.end_row();
                    for port in &detail.unit_ports {
                        self.render_specification_port(ui, &detail.target.target_id, &port.name);
                        render_wrapped_small(ui, &port.direction);
                        render_wrapped_small(ui, &port.kind);
                        match (&port.stream_id, &port.stream_action) {
                            (Some(stream_id), Some(action)) => {
                                self.render_port_stream_action(ui, stream_id, action);
                            }
                            (None, Some(action)) => {
                                let _ = self.render_small_command_action(ui, action);
                            }
                            (Some(stream_id), None) => render_wrapped_small(ui, stream_id),
                            (None, None) => {
                                ui.small("-");
                            }
                        };
                        if let Some(summary) = port.attention_summary.as_ref() {
                            ui.vertical(|ui| {
                                render_status_chip(
                                    ui,
                                    "attention",
                                    notice_color(rf_ui::RunPanelNoticeLevel::Warning),
                                );
                                render_wrapped_small(ui, summary);
                            });
                        } else {
                            ui.small("-");
                        }
                        ui.end_row();
                    }
                });
        }

        if let Some(unit) = detail.latest_unit_result.as_ref() {
            ui.add_space(4.0);
            ui.small(
                egui::RichText::new(self.locale.text(ShellText::InspectorLatestResult)).strong(),
            );
            self.render_unit_execution_result_inspector(ui, unit);
        }

        if let Some(stream) = detail.latest_stream_result.as_ref() {
            ui.add_space(4.0);
            ui.small(
                egui::RichText::new(tr(self.locale, "流股结果详情", "Stream result details"))
                    .strong(),
            );
            ui.push_id(
                format!(
                    "active-inspector-latest-stream:{}",
                    detail.target.command_id
                ),
                |ui| self.render_stream_result_details(ui, stream),
            );
        }

        if !detail.related_steps.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(self.locale.text(ShellText::RelatedSolveSteps), |ui| {
                for step in &detail.related_steps {
                    self.render_solve_step_inspector(ui, step);
                }
            });
        }

        if !detail.diagnostic_actions.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(self.locale.text(ShellText::DiagnosticTargets), |ui| {
                self.render_diagnostic_target_actions(ui, &detail.diagnostic_actions);
            });
        }

        if !detail.related_diagnostics.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(self.locale.text(ShellText::RelatedDiagnostics), |ui| {
                for (index, diagnostic) in detail.related_diagnostics.iter().enumerate() {
                    self.render_diagnostic_summary(
                        ui,
                        diagnostic,
                        format!(
                            "active-inspector:{}:diagnostic:{index}",
                            detail.target.command_id
                        ),
                        None,
                    );
                    ui.add_space(4.0);
                }
            });
        }
    }

    fn render_composition_actions(
        &mut self,
        ui: &mut egui::Ui,
        detail: &radishflow_studio::StudioGuiWindowInspectorTargetDetailModel,
        stream_id: rf_types::StreamId,
    ) {
        let actions = &detail.property_composition_component_actions;
        // Empty compositions have no summary or fraction editor. Resolve the navigation
        // now so a future edit cannot receive focus from this request.
        let target = SpecificationTarget::Composition(stream_id);
        let focus_heading = detail.property_composition_summary.is_none()
            && self.modeling_problems.is_destination(&target);
        if actions.is_empty() && !focus_heading {
            return;
        }
        let title = if actions.is_empty() {
            tr(
                self.locale,
                "请先在物性页选择项目组分。",
                "Select project components on the Property page first.",
            )
        } else {
            tr(self.locale, "添加组分", "Add component")
        };
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let heading = egui::RichText::new(title).small().strong();
            if focus_heading {
                let response = ui
                    .add(egui::Label::new(heading).sense(egui::Sense::focusable_noninteractive()));
                self.focus_specification_section(&response, target);
            } else {
                ui.label(heading);
            }
            for component in actions {
                let (label, hint) = self.locale.inspector_component_add(component);
                if ui.small_button(label).on_hover_text(hint).clicked() {
                    self.dispatch_inspector_composition_component_add(
                        component.action.command_id.clone(),
                    );
                }
            }
        });
    }

    pub(in crate::studio_gui_shell) fn render_inspector_property_field(
        &mut self,
        ui: &mut egui::Ui,
        field: &radishflow_studio::StudioGuiWindowInspectorTargetFieldModel,
        view: Option<rf_ui::DisplayUnitViewId>,
    ) {
        self.render_browser_field_link(ui, field);
        let label = self.locale.inspector_field_label(&field.label);
        if let Some(numeric) = &field.numeric {
            match numeric {
                Ok(numeric) => {
                    let mut numeric = numeric.clone();
                    numeric.view = view;
                    self.render_numeric_property_field(ui, &field.key, label, &numeric);
                }
                Err(reason) => {
                    ui.label(label);
                    ui.label(reason);
                }
            }
            if let Some(constraint) = &field.constraint_text {
                render_wrapped_small(
                    ui,
                    localized_inspector_constraint(self.locale, constraint).as_ref(),
                );
            }
            return;
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(label).strong());
            render_status_chip(
                ui,
                self.locale.runtime_label(field.status_label).as_ref(),
                inspector_field_status_color(field.status_label),
            );
            ui.small(self.locale.runtime_label(field.value_kind_label).as_ref());
        });

        ui.horizontal_wrapped(|ui| {
            let input_width = (ui.available_width() * 0.58).clamp(120.0, 240.0);
            let mut draft_value = field.current_value.clone();
            let response = ui.add_sized(
                [input_width, 24.0],
                egui::TextEdit::singleline(&mut draft_value)
                    .id_salt(format!("inspector-property-field:{}", field.key)),
            );
            self.apply_specification_key_focus(&response, &field.key);
            self.apply_browser_key_focus(&response, &field.key);
            if response.changed() {
                self.dispatch_inspector_field_draft_update(
                    field.draft_update_command_id.clone(),
                    draft_value,
                );
            }
            let submit_on_enter = response.lost_focus()
                && ui.input(|input| {
                    input.key_pressed(egui::Key::Enter) && input.modifiers == egui::Modifiers::NONE
                });
            if let Some(unit_label) = inspector_field_unit_label(field) {
                ui.small(egui::RichText::new(unit_label).strong());
            }

            if let Some(command_id) = field.commit_command_id.as_ref()
                && (submit_on_enter
                    || ui
                        .small_button(self.locale.text(ShellText::InspectorFieldApply))
                        .clicked())
            {
                self.dispatch_inspector_field_draft_commit(command_id.clone());
            }
            if let Some(command_id) = field.discard_command_id.as_ref()
                && ui
                    .small_button(self.locale.text(ShellText::InspectorFieldDiscard))
                    .clicked()
            {
                self.dispatch_inspector_field_draft_discard(command_id.clone());
            }
            if let Some(remove_command_id) = field.remove_command_id.as_ref()
                && ui
                    .small_button(
                        self.locale
                            .text(ShellText::InspectorRemoveCompositionComponent),
                    )
                    .clicked()
            {
                self.dispatch_inspector_composition_component_remove(remove_command_id.clone());
            }
        });

        if let Some(constraint_text) = field.constraint_text.as_ref() {
            render_wrapped_small(
                ui,
                localized_inspector_constraint(self.locale, constraint_text).as_ref(),
            );
        }
    }

    fn render_port_stream_action(
        &mut self,
        ui: &mut egui::Ui,
        stream_id: &str,
        action: &radishflow_studio::StudioGuiWindowCommandActionModel,
    ) {
        ui.horizontal_wrapped(|ui| {
            render_wrapped_small(ui, stream_id);
            let label = match self.locale {
                StudioShellLocale::En => "Open stream",
                StudioShellLocale::ZhCn => "打开流股",
            };
            let response = ui
                .add_enabled(
                    action.result_is_current(&self.platform_host.modeling_inputs().workspace),
                    egui::Button::new(label).small(),
                )
                .on_hover_text(&action.hover_text);
            if response.clicked() {
                self.dispatch_result_action(action);
            }
        });
    }
}

fn inspector_field_unit_label(
    field: &radishflow_studio::StudioGuiWindowInspectorTargetFieldModel,
) -> Option<&str> {
    field
        .label
        .rsplit_once(" (")
        .and_then(|(_, unit)| unit.strip_suffix(')'))
}

fn localized_inspector_constraint<'a>(
    locale: StudioShellLocale,
    text: &'a str,
) -> std::borrow::Cow<'a, str> {
    if !matches!(locale, StudioShellLocale::ZhCn) {
        return std::borrow::Cow::Borrowed(text);
    }

    match text {
        "Absolute source outlet temperature must be finite and above 0 K; commit syncs the Feed outlet template." => {
            std::borrow::Cow::Borrowed("绝对温度须为有限值且高于 0 K；提交后同步 Feed 出口。")
        }
        "Absolute flash temperature must be finite and above 0 K; commit syncs liquid/vapor outlet templates." => {
            std::borrow::Cow::Borrowed("绝对温度须为有限值且高于 0 K；提交后同步液相 / 气相出口。")
        }
        "Absolute outlet temperature must be finite and above 0 K; commit syncs the outlet stream template." => {
            std::borrow::Cow::Borrowed("绝对温度须为有限值且高于 0 K；提交后同步出口流股。")
        }
        "Absolute source outlet pressure must be finite and above 0 Pa; commit syncs the Feed outlet template." => {
            std::borrow::Cow::Borrowed("绝对压力须为有限值且高于 0 Pa；提交后同步 Feed 出口。")
        }
        "Absolute flash pressure must be finite and above 0 Pa; commit syncs liquid/vapor outlet templates." => {
            std::borrow::Cow::Borrowed("绝对压力须为有限值且高于 0 Pa；提交后同步液相 / 气相出口。")
        }
        _ => {
            if let Some(limit) = text.strip_prefix(
                "Absolute outlet pressure must be finite and above 0 Pa; cannot exceed connected inlet pressure. Inlet limit: ",
            ) {
                return std::borrow::Cow::Owned(format!(
                    "绝对压力须为有限值且高于 0 Pa，不能高于已连接入口压力。入口上限: {limit}"
                ));
            }
            if text
                == "Absolute outlet pressure must be finite and above 0 Pa; cannot exceed connected inlet pressure."
            {
                return std::borrow::Cow::Borrowed(
                    "绝对压力须为有限值且高于 0 Pa，不能高于已连接入口压力。",
                );
            }
            locale.runtime_label(text)
        }
    }
}

fn module_settings_state_color(
    state: radishflow_studio::StudioGuiWindowModuleSettingsState,
) -> egui::Color32 {
    match state {
        radishflow_studio::StudioGuiWindowModuleSettingsState::Ready => {
            egui::Color32::from_rgb(74, 132, 92)
        }
        radishflow_studio::StudioGuiWindowModuleSettingsState::UnitDetailUnavailable
        | radishflow_studio::StudioGuiWindowModuleSettingsState::NoUnitSelected => {
            egui::Color32::from_rgb(160, 120, 40)
        }
    }
}
