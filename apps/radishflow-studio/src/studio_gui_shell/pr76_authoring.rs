//! Acyclic PR76 authoring uses the editable workspace, never a review session.
use super::*;
use rf_ui::flow_plan::{FlowPlanConfiguration, FlowPlanState};

pub(super) fn new_blank_host(config: &StudioRuntimeConfig) -> RfResult<StudioGuiPlatformHost> {
    let blank = config.untitled_blank_project.as_ref().ok_or_else(|| {
        rf_types::RfError::invalid_input("PR76 authoring requires a blank project")
    })?;
    let title = "PR76";
    let mut app = rf_ui::AppState::new(rf_app::FlowsheetDocument::new(
        rf_model::Flowsheet::new(title),
        rf_app::DocumentMetadata::new(blank.document_id.as_str(), title, blank.created_at),
    ));
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: Default::default(),
    });
    StudioGuiPlatformHost::from_project_app(config, app)
}

pub(super) fn blocked_command(id: &str) -> bool {
    matches!(
        id,
        "run_panel.run_manual"
            | "run_panel.set_active"
            | "run_panel.resume_workspace"
            | background_run::START_PAUSED
            | temperature_watch::START
            | "canvas.begin_place_unit.cooler"
            | "canvas.begin_place_unit.mixer"
            | "canvas.begin_place_unit.splitter"
    )
}

impl ReadyAppState {
    pub(super) fn is_pr76_authoring(&self) -> bool {
        matches!(
            self.platform_host
                .modeling_inputs()
                .workspace
                .flow_plan
                .current(),
            FlowPlanConfiguration::Pr76 { .. }
        )
    }

    pub(super) fn pr76_new_label(&self) -> &'static str {
        locale::tr(self.locale, "新建空白 PR76 工程", "New blank PR76 project")
    }

    pub(super) fn render_pr76_guide(&mut self, ui: &mut egui::Ui) {
        let locale = self.locale;
        let flow = &self.platform_host.document().flowsheet;
        let missing = flow
            .units
            .values()
            .flat_map(|unit| &unit.ports)
            .filter(|port| port.stream_id.is_none())
            .count();
        ui.group(|ui| {
            ui.strong(locale::tr(locale, "PR76 · 待补全", "PR76 · Incomplete"));
            ui.small(locale::tr(
                locale,
                "可先搭图，随时保存。",
                "Build the flowsheet and save at any time.",
            ));
            if missing != 0 {
                ui.small(format!(
                    "{} {missing}",
                    locale::tr(locale, "未连接端口", "Unconnected ports")
                ));
            }
            if ui
                .button(locale::tr(
                    locale,
                    "查看物性与组分",
                    "Review property basis",
                ))
                .clicked()
            {
                self.screen = StudioShellScreen::Property;
            }
        });
    }

    pub(super) fn render_pr76_basis(&mut self, ui: &mut egui::Ui) {
        let locale = self.locale;
        ui.heading(locale::tr(
            locale,
            "物性与组分 · PR76",
            "Property basis · PR76",
        ));
        let flow = &self.platform_host.document().flowsheet;
        ui.label(locale::tr(
            locale,
            "无回路稳态 · 编辑工作区未绑定物性包",
            "Acyclic steady state · no package bound for editing",
        ));
        if let Some(id) = flow.property_package_id() {
            ui.label(format!(
                "{}  {id}",
                locale::tr(locale, "工程声明的包", "Package declared by the project")
            ));
        }
        for component in flow.components.values() {
            ui.label(format!("{}  ·  {}", component.name, component.id.as_str()));
        }
        if flow.components.is_empty() {
            ui.label(locale::tr(
                locale,
                "尚未配置组分",
                "No components configured",
            ));
        }
        ui.separator();
        ui.label(locale::tr(locale,
            "可先连接进料、加热器、阀和闪蒸罐并保存。已配置的工程可通过「文件 → PR76 只读复算」选包运行。",
            "Place and connect Feed, Heater, Valve and Flash Drum, then save. To run a configured file, choose File → PR76 read-only review."));
        if ui
            .button(locale::tr(locale, "返回流程图", "Back to flowsheet"))
            .clicked()
        {
            self.enter_flowsheet_modeling_from_property();
        }
    }
}
