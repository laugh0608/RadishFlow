mod canvas;
mod commands;
mod runtime;

use super::*;

impl ReadyAppState {
    pub(super) fn render_center_stage(
        &mut self,
        ctx: &egui::Context,
        window: &StudioGuiWindowModel,
        hovered_drop_target: &mut bool,
    ) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.screen == StudioShellScreen::Run {
                self.render_run_plan_page(ui, window);
                return;
            }
            if self.is_pr76_authoring() && self.screen == StudioShellScreen::Results {
                let page = self
                    .pr76_page_scroll("pr76-results")
                    .show(ui, |ui| self.render_pr76_results(ui));
                self.record_pr76_page_offset(page.state.offset.y);
                return;
            }
            self.render_pr76_table_dock(ui);
            if self.screen == StudioShellScreen::Results {
                self.render_design_import(ui);
            }
            if self.screen == StudioShellScreen::Results
                && self.render_results_comparison(ui, window)
            {
                return;
            }
            let bounds = ui.available_rect_before_wrap();
            self.render_region(
                ui,
                window,
                StudioGuiWindowDockRegion::CenterStage,
                hovered_drop_target,
            );
            self.render_pr76_card(ctx, bounds, window);
        });
    }
}
