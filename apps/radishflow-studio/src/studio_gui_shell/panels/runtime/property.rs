use super::*;

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn render_property_workspace_page(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        if self.is_pr76_authoring() {
            self.render_pr76_basis(ui);
            return;
        }
        let property_page = &window.property_page;
        self.render_modeling_problem_return(ui);
        ui.horizontal_wrapped(|ui| {
            ui.heading(self.locale.runtime_label(property_page.title).as_ref());
            render_status_chip(
                ui,
                self.locale
                    .runtime_label(property_page.package_status_label)
                    .as_ref(),
                egui::Color32::from_rgb(66, 118, 92),
            );
            ui.small(format!(
                "{}: {}",
                self.locale.runtime_label("Components"),
                property_page.selected_component_count
            ));
        });
        render_wrapped_small(
            ui,
            match self.locale {
                StudioShellLocale::En => {
                    "Property page state is backed by the current flowsheet document."
                }
                StudioShellLocale::ZhCn => "物性页状态来自当前 flowsheet 文档。",
            },
        );

        if let Some(platform_notice) = window.runtime.platform_notice.as_ref() {
            ui.add_space(6.0);
            ui.colored_label(notice_color(platform_notice.level), &platform_notice.title);
            render_wrapped_label(ui, &platform_notice.message);
        }

        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(format!(
                "scroll:{}:property-page",
                window.layout_state.scope.layout_key
            ))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |columns| {
                    self.render_property_workspace_selection(&mut columns[0], property_page);
                    self.render_property_workspace_summary(&mut columns[1], window);
                });
            });
    }

    fn render_property_workspace_selection(
        &mut self,
        ui: &mut egui::Ui,
        property_page: &radishflow_studio::StudioGuiWindowPropertyPageModel,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(self.locale.text(ShellText::PropertyPackage)).strong());
            render_wrapped_small(
                ui,
                match self.locale {
                    StudioShellLocale::En => {
                        "Choose the built-in package written to the current flowsheet."
                    }
                    StudioShellLocale::ZhCn => "选择写入当前 flowsheet 的内置物性包。",
                },
            );
            ui.add_space(6.0);
            for choice in &property_page.package_choices {
                let label = property_package_choice_label(self.locale, choice);
                let response = ui
                    .add_enabled(
                        choice.enabled,
                        egui::Button::new(label)
                            .selected(choice.selected)
                            .min_size(egui::vec2(ui.available_width(), 30.0)),
                    )
                    .on_hover_text(&choice.detail);
                render_wrapped_small(ui, &choice.component_summary);
                if response.clicked() {
                    self.dispatch_ui_command(&choice.command_id);
                }
                ui.add_space(6.0);
            }
        });

        ui.add_space(8.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let components = ui.add(
                egui::Label::new(
                    egui::RichText::new(match self.locale {
                        StudioShellLocale::En => "Project components",
                        StudioShellLocale::ZhCn => "项目组分",
                    })
                    .strong(),
                )
                .sense(egui::Sense::focusable_noninteractive()),
            );
            self.focus_specification_section(
                &components,
                radishflow_studio::modeling_specifications::SpecificationTarget::ProjectComponents,
            );
            let label = ui.small(locale::tr(self.locale, "查找组分", "Find a component"));
            ui.add(
                egui::TextEdit::singleline(&mut self.component_filter)
                    .id_salt("property-component-filter")
                    .desired_width(f32::INFINITY)
                    .hint_text(locale::tr(
                        self.locale,
                        "名称、分子式或 ID",
                        "Name, formula or ID",
                    )),
            )
            .labelled_by(label.id);
            ui.add_space(6.0);
            let query = self.component_filter.trim().to_lowercase();
            let matching = matching_components(&property_page.component_choices, &query);
            if matching.is_empty() && !query.is_empty() {
                render_wrapped_small(
                    ui,
                    locale::tr(self.locale, "没有匹配的组分", "No matching components"),
                );
            }
            for component in matching {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(&component.name).strong());
                    if let Some(formula) = component.formula.as_ref() {
                        ui.small(formula);
                    }
                    render_status_chip(
                        ui,
                        self.locale
                            .runtime_label(if component.selected {
                                "Selected"
                            } else {
                                "Available"
                            })
                            .as_ref(),
                        if component.selected {
                            egui::Color32::from_rgb(66, 118, 92)
                        } else {
                            egui::Color32::from_rgb(86, 96, 108)
                        },
                    );
                });

                if component.selected {
                    let remove_label = match self.locale {
                        StudioShellLocale::En => "Remove",
                        StudioShellLocale::ZhCn => "移除",
                    };
                    if ui
                        .add_enabled(
                            component.remove_enabled,
                            egui::Button::new(remove_label)
                                .min_size(egui::vec2(ui.available_width(), 28.0)),
                        )
                        .on_hover_text(&component.remove_detail)
                        .clicked()
                    {
                        self.dispatch_ui_command(&component.remove_command_id);
                    }
                    if !component.remove_enabled {
                        self.render_component_removal_reason(ui, component);
                    }
                } else {
                    let select_label = match self.locale {
                        StudioShellLocale::En => "Select",
                        StudioShellLocale::ZhCn => "选择",
                    };
                    if ui
                        .button(select_label)
                        .on_hover_text(&component.component_id)
                        .clicked()
                    {
                        self.dispatch_ui_command(&component.select_command_id);
                    }
                }
                render_wrapped_small(ui, &component.component_id);
                ui.add_space(6.0);
            }
        });
    }

    fn render_component_removal_reason(
        &self,
        ui: &mut egui::Ui,
        component: &radishflow_studio::StudioGuiWindowPropertyComponentModel,
    ) {
        let component_id = rf_types::ComponentId::new(component.component_id.as_str());
        let mut streams = self
            .platform_host
            .document()
            .flowsheet
            .streams_with_overall_component(&component_id)
            .peekable();
        render_wrapped_small(ui, self.locale.runtime_label(&component.remove_detail));
        let row = |ui: &mut egui::Ui, stream: &rf_model::MaterialStreamState| {
            if stream.name.is_empty() || stream.name == stream.id.as_str() {
                render_wrapped_small(ui, stream.id.as_str());
            } else {
                render_wrapped_small(ui, format!("{} ({})", stream.name, stream.id));
            }
        };
        for stream in streams.by_ref().take(5) {
            row(ui, stream);
        }
        if streams.peek().is_some() {
            egui::CollapsingHeader::new(locale::tr(
                self.locale,
                "其他引用流股",
                "More referencing streams",
            ))
            .id_salt(("component-references", &component.component_id))
            .show(ui, |ui| {
                for stream in streams {
                    row(ui, stream);
                }
            });
        }
    }

    fn render_property_workspace_summary(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        let property_page = &window.property_page;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(match self.locale {
                    StudioShellLocale::En => "Summary",
                    StudioShellLocale::ZhCn => "摘要",
                })
                .strong(),
            );
            for metric in &property_page.metrics {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(self.locale.runtime_label(metric.label).as_ref())
                            .strong(),
                    );
                    render_status_chip(
                        ui,
                        self.locale.runtime_label(&metric.value).as_ref(),
                        egui::Color32::from_rgb(86, 118, 168),
                    );
                });
                render_wrapped_small(ui, &metric.detail);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                render_status_chip(
                    ui,
                    self.locale
                        .runtime_label(property_page.flowsheet_modeling_status_label)
                        .as_ref(),
                    property_modeling_status_color(property_page.flowsheet_modeling_status_label),
                );
                if ui
                    .add_enabled(
                        property_page.flowsheet_modeling_enabled,
                        egui::Button::new(
                            self.locale
                                .runtime_label("Enter Flowsheet Modeling")
                                .as_ref(),
                        ),
                    )
                    .on_hover_text(
                        self.locale
                            .runtime_label(&property_page.flowsheet_modeling_detail)
                            .as_ref(),
                    )
                    .clicked()
                {
                    self.enter_flowsheet_modeling_from_property();
                }
            });
            render_wrapped_small(
                ui,
                self.locale
                    .runtime_label(&property_page.flowsheet_modeling_detail)
                    .as_ref(),
            );
        });

        if let Some(entitlement_host) = window.runtime.entitlement_host.as_ref() {
            let entitlement = &entitlement_host.presentation.panel.view;
            ui.add_space(8.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(self.locale.text(ShellText::Platform)).strong());
                render_wrapped_small(
                    ui,
                    format!(
                        "{}: {}",
                        self.locale.text(ShellText::AllowedPackages),
                        entitlement.allowed_package_count
                    ),
                );
                render_wrapped_small(
                    ui,
                    format!(
                        "{}: {}",
                        self.locale.text(ShellText::CachedManifests),
                        entitlement.package_manifest_count
                    ),
                );
                if let Some(notice) = entitlement.notice.as_ref() {
                    ui.add_space(4.0);
                    ui.colored_label(
                        notice_color_from_entitlement(notice.level),
                        property_platform_notice_title(self.locale, notice),
                    );
                    render_wrapped_label(ui, property_platform_notice_message(self.locale, notice));
                }
            });
        }
    }
}

fn property_package_choice_label(
    locale: StudioShellLocale,
    choice: &radishflow_studio::StudioGuiWindowPropertyPackageModel,
) -> String {
    match locale {
        StudioShellLocale::En => choice.label.clone(),
        StudioShellLocale::ZhCn => match choice.package_id.as_str() {
            "binary-hydrocarbon-lite-v1" => "二元烃 Lite".to_string(),
            _ => choice.label.clone(),
        },
    }
}

fn property_platform_notice_title(
    locale: StudioShellLocale,
    notice: &rf_ui::EntitlementNotice,
) -> String {
    match (locale, notice.title.as_str()) {
        (StudioShellLocale::En, "Automatic check scheduled") => {
            "Automatic entitlement check scheduled".to_string()
        }
        (StudioShellLocale::ZhCn, "Automatic check scheduled") => "已安排自动授权检查".to_string(),
        (StudioShellLocale::En, "Automatic retry scheduled") => {
            "Automatic entitlement retry scheduled".to_string()
        }
        (StudioShellLocale::ZhCn, "Automatic retry scheduled") => "已安排自动授权重试".to_string(),
        _ => locale.runtime_label(&notice.title).into_owned(),
    }
}

fn property_platform_notice_message(
    locale: StudioShellLocale,
    notice: &rf_ui::EntitlementNotice,
) -> String {
    match (locale, notice.title.as_str()) {
        (StudioShellLocale::En, "Automatic check scheduled") => {
            "Studio will check entitlement again in the background.".to_string()
        }
        (StudioShellLocale::ZhCn, "Automatic check scheduled") => {
            "Studio 会在后台按计划复查授权状态。".to_string()
        }
        (StudioShellLocale::En, "Automatic retry scheduled") => {
            "Studio will retry entitlement sync in the background.".to_string()
        }
        (StudioShellLocale::ZhCn, "Automatic retry scheduled") => {
            "Studio 会在后台稍后重试授权同步。".to_string()
        }
        _ => locale.runtime_label(&notice.message).into_owned(),
    }
}

fn matching_components<'a>(
    choices: &'a [radishflow_studio::StudioGuiWindowPropertyComponentModel],
    query: &str,
) -> Vec<&'a radishflow_studio::StudioGuiWindowPropertyComponentModel> {
    if query.is_empty() {
        return choices.iter().collect();
    }
    let mut exact = Vec::new();
    let mut partial = Vec::new();
    for component in choices {
        let mut fields = [
            Some(component.name.as_str()),
            Some(component.component_id.as_str()),
            component.formula.as_deref(),
        ]
        .into_iter()
        .flatten();
        if fields.clone().any(|field| field.to_lowercase() == query) {
            exact.push(component);
        } else if fields.any(|field| field.to_lowercase().contains(query)) {
            partial.push(component);
        }
    }
    exact.extend(partial);
    exact
}

fn property_modeling_status_color(status_label: &str) -> egui::Color32 {
    match status_label {
        "Ready" => egui::Color32::from_rgb(54, 128, 84),
        "Incomplete" => egui::Color32::from_rgb(180, 120, 20),
        _ => run_status_color(status_label),
    }
}
