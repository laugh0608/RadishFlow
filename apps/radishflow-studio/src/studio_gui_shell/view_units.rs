use super::*;
use rf_types::units::{ALL_UNITS, QuantityKind};
use rf_ui::{DisplayUnitViewId, ProjectPresentationCommand, ViewDisplayUnits};

#[derive(Clone)]
pub(super) struct ViewUnitSettingsDraft {
    document: String,
    view: DisplayUnitViewId,
    units: ViewDisplayUnits,
    notice: Option<String>,
}

impl ReadyAppState {
    pub(super) fn open_view_unit_settings(&mut self, view: DisplayUnitViewId) {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let draft = ViewUnitSettingsDraft {
            document: workspace.document.metadata.document_id.as_str().to_string(),
            view,
            units: workspace.project_presentation.view_units(view),
            notice: None,
        };
        self.unit_settings.draft = None;
        self.command_palette.close();
        self.unit_settings.view_draft = Some(draft);
    }

    pub(super) fn close_inspector_view(&mut self, view: DisplayUnitViewId) -> RfResult<()> {
        self.apply_presentation_command(ProjectPresentationCommand::CloseView(view))?;
        self.unit_settings.closed_inspectors.insert(view);
        if self
            .unit_settings
            .view_draft
            .as_ref()
            .is_some_and(|draft| draft.view == view)
        {
            self.unit_settings.view_draft = None;
        }
        Ok(())
    }

    /// Inspector is one logical view per window; switching tabs/objects does not retire it.
    pub(super) fn render_inspector_view_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(view) = self.current_window_id().map(DisplayUnitViewId) else {
            return false;
        };
        let zh = matches!(self.locale, StudioShellLocale::ZhCn);
        if self.unit_settings.closed_inspectors.contains(&view) {
            if ui
                .button(if zh {
                    "重新打开检查器"
                } else {
                    "Reopen Inspector"
                })
                .clicked()
            {
                self.unit_settings.closed_inspectors.remove(&view);
            }
            return false;
        }
        let mut closed = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if zh {
                    "本视图显示单位…"
                } else {
                    "View display units…"
                })
                .clicked()
            {
                self.open_view_unit_settings(view);
            }
            if ui
                .small_button(if zh {
                    "关闭检查器"
                } else {
                    "Close Inspector"
                })
                .clicked()
            {
                match self.close_inspector_view(view) {
                    Ok(()) => closed = true,
                    Err(error) => self.platform_host.record_activity_line(error.to_string()),
                }
            }
        });
        let units = self
            .platform_host
            .modeling_inputs()
            .workspace
            .project_presentation
            .view_units(view);
        ui.small(if units.is_empty() {
            if zh {
                "显示跟随项目；临时输入单位另行保留。"
            } else {
                "Display follows project; input units stay with each edit."
            }
        } else if self.is_pr76_authoring() && units.unit_for(QuantityKind::Power).is_some() {
            if zh {
                "功率显示同步到本视图画布，不随工程保存。"
            } else {
                "Power units also apply to this canvas and are not saved."
            }
        } else if zh {
            "仅本检查器覆盖显示；不随工程保存。"
        } else {
            "Display overridden only in this Inspector; not saved with the project."
        });
        !closed
    }

    pub(super) fn render_view_unit_settings(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut draft) = self.unit_settings.view_draft.clone() else {
            return false;
        };
        if draft.document != self.platform_host.document().metadata.document_id.as_str()
            || self.current_window_id() != Some(draft.view.0)
            || self.platform_host.state().window(draft.view.0).is_none()
            || self.unit_settings.closed_inspectors.contains(&draft.view)
        {
            self.unit_settings.view_draft = None;
            return false;
        }
        let zh = matches!(self.locale, StudioShellLocale::ZhCn);
        let mut close = false;
        let response = super::unit_settings::unit_settings_modal(
            ctx,
            "inspector-display-units",
            |ui| {
                ui.heading(if zh {
                    "仅本视图：检查器显示单位"
                } else {
                    "This view: Inspector display units"
                });
                ui.label(if zh {
                    "切换对象或标签页时保留，关闭检查器或窗口后清除。当前输入、项目设置、模块设置和结果页保持各自单位。"
                } else {
                    "Kept across objects and tabs until the Inspector or window closes. Active inputs, project and module settings and results keep their units."
                });
                let show_power = self.is_pr76_authoring();
                if show_power {
                    ui.small(if zh {
                        "功率单位也用于画布上已应用的加热器负荷。"
                    } else {
                        "The canvas also shows applied heater duties in the selected power unit."
                    });
                }
                for (quantity, label) in [
                    (
                        QuantityKind::AbsoluteTemperature,
                        if zh { "温度" } else { "Temperature" },
                    ),
                    (
                        QuantityKind::AbsolutePressure,
                        if zh { "压力" } else { "Pressure" },
                    ),
                    (
                        QuantityKind::MolarFlow,
                        if zh { "摩尔流量" } else { "Molar flow" },
                    ),
                    (
                        QuantityKind::Power,
                        self.locale.quantity_name(QuantityKind::Power),
                    ),
                ] {
                    if quantity == QuantityKind::Power && !show_power {
                        continue;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label);
                        let selected = draft.units.unit_for(quantity);
                        let mut choices =
                            vec![(None, if zh { "跟随项目" } else { "Follow project" })];
                        choices.extend(
                            ALL_UNITS
                                .iter()
                                .filter(|unit| {
                                    draft.units.clone().set_unit(quantity, Some(**unit)).is_ok()
                                })
                                .map(|unit| (Some(*unit), unit.definition().symbol)),
                        );
                        let accessible_label = if zh {
                            format!("检查器显示单位：{label}")
                        } else {
                            format!("Inspector display unit: {label}")
                        };
                        if let Some(unit) = super::choice_selector::choice_selector(
                            ui,
                            quantity.definition().id,
                            &accessible_label,
                            selected,
                            &choices,
                        )
                        .inner
                        {
                            draft
                                .units
                                .set_unit(quantity, unit)
                                .expect("menu contains valid units");
                        }
                        ui.small(format!(
                            "{} {}",
                            if zh { "项目" } else { "Project" },
                            self.platform_host
                                .modeling_inputs()
                                .workspace
                                .project_presentation
                                .display_units()
                                .unit_for(quantity)
                                .definition()
                                .symbol
                        ));
                    });
                }
                if ui
                    .button(if zh {
                        "全部跟随项目"
                    } else {
                        "Follow project for all"
                    })
                    .clicked()
                {
                    draft.units = ViewDisplayUnits::default();
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(if zh {
                            "应用本视图"
                        } else {
                            "Apply to this view"
                        })
                        .clicked()
                    {
                        match self.apply_presentation_command(
                            ProjectPresentationCommand::ApplyView {
                                view: draft.view,
                                units: draft.units.clone(),
                            },
                        ) {
                            Ok(()) => close = true,
                            Err(error) => draft.notice = Some(error.to_string()),
                        }
                    }
                    if ui.button(if zh { "取消" } else { "Cancel" }).clicked() {
                        close = true;
                    }
                });
                ui.separator();
                ui.label(if zh { "呈现历史包含项目与检查器显示变更；工程输入历史独立。" } else { "Presentation history includes project and Inspector display changes; input history is separate." });
                for (label, command, enabled) in [
                    (
                        if zh {
                            "撤销呈现变更"
                        } else {
                            "Undo presentation"
                        },
                        ProjectPresentationCommand::Undo,
                        self.platform_host
                            .modeling_inputs()
                            .workspace
                            .project_presentation
                            .can_undo(),
                    ),
                    (
                        if zh {
                            "重做呈现变更"
                        } else {
                            "Redo presentation"
                        },
                        ProjectPresentationCommand::Redo,
                        self.platform_host
                            .modeling_inputs()
                            .workspace
                            .project_presentation
                            .can_redo(),
                    ),
                ] {
                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                        match self.apply_presentation_command(command) {
                            Ok(()) => {
                                draft.units = self
                                    .platform_host
                                    .modeling_inputs()
                                    .workspace
                                    .project_presentation
                                    .view_units(draft.view)
                            }
                            Err(error) => draft.notice = Some(error.to_string()),
                        }
                    }
                }
                if draft.units
                    != self
                        .platform_host
                        .modeling_inputs()
                        .workspace
                        .project_presentation
                        .view_units(draft.view)
                {
                    super::state_presentation::light_state_surface(ui, |ui| {
                        ui.colored_label(
                            super::state_presentation::StudioStateTokens::SECONDARY,
                            if zh {
                                "本视图选择尚未应用；不写入工程文件。"
                            } else {
                                "View choices not yet applied; not saved in the project file."
                            },
                        );
                    });
                }
                render_project_save_state(
                    ui,
                    &self
                        .platform_host
                        .modeling_inputs()
                        .workspace
                        .project_save_state(),
                    self.locale,
                );
                if let Some(detail) = &draft.notice {
                    render_project_notice(
                        ui,
                        &ProjectOpenNotice {
                            level: ProjectOpenNoticeLevel::Error,
                            title: if zh {
                                "视图设置未修改"
                            } else {
                                "View settings unchanged"
                            }
                            .into(),
                            detail: detail.clone(),
                        },
                    );
                }
            },
        );
        self.unit_settings.view_draft = if close || response.should_close() {
            None
        } else {
            Some(draft)
        };
        true
    }
}
