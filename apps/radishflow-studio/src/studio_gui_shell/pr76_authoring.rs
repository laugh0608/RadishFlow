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
            ui.small(self.pr76_basis.status(locale));
            if self.pr76_specs.pending_count() > 0 {
                ui.label(format!(
                    "{} {}",
                    locale::tr(locale, "规格待应用", "Pending specifications"),
                    self.pr76_specs.pending_names()
                ));
            }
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
}
