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

    pub(super) fn render_pr76_bottom(&mut self, ui: &mut egui::Ui) {
        let reviewing = self.modeling_problems.recommendation_ui.review.is_some();
        egui::ScrollArea::vertical()
            .id_salt(("pr76-bottom", reviewing))
            .show(ui, |ui| {
                self.render_recommendation_notice(ui);
                if !self.render_recommendation_review(ui) {
                    if let Some(receipt) = self.modeling_problems.recommendations.last_receipt()
                        && receipt.revision == self.platform_host.document().revision
                    {
                        ui.small(format!(
                            "✓ {} · r{}",
                            locale::tr(
                                self.locale,
                                "已应用推荐，可撤销",
                                "Recommendation applied, undo available"
                            ),
                            receipt.revision
                        ));
                    }
                    self.render_pr76_run_summary(ui);
                }
            });
    }

    pub(super) fn render_pr76_guide(&mut self, ui: &mut egui::Ui) {
        let locale = self.locale;
        let flow = &self.platform_host.document().flowsheet;
        let empty = flow.units.is_empty();
        let missing = flow
            .units
            .values()
            .flat_map(|unit| &unit.ports)
            .filter(|port| port.stream_id.is_none())
            .count();
        ui.group(|ui| {
            ui.strong(self.pr76_run_status());
            ui.small(self.pr76_basis.status(locale));
            if self.pr76_specs.pending_count() > 0 {
                ui.label(format!(
                    "{} {}",
                    locale::tr(locale, "规格待应用", "Pending specifications"),
                    self.pr76_specs.pending_names()
                ));
            }
            if empty {
                ui.small(locale::tr(locale, "先选进料，再点画布放置。选包前也能建图和保存。", "Choose Feed, then click the canvas. You can build and save before choosing a package."));
            } else if missing != 0 {
                ui.small(locale::tr(locale, "在模块下方预览流股和连接。可先保存，重开后继续。", "Preview streams and connections below the modules. Save at any time and continue after reopening."));
            } else if self.pr76_basis.binding().is_none() {
                ui.small(locale::tr(locale, "选择本地物性包并确认组分。", "Choose a local property package and confirm its components."));
            }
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
