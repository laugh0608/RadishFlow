use super::*;
use flow_diagnostics::RunDiagnosticSurface;
use radishflow_studio::modeling_specifications::SpecificationTarget;
use radishflow_studio::{
    StudioGuiHostCommandOutcome, StudioGuiHostUiCommandDispatchResult, StudioRuntimeDispatch,
    run_actions::StudioRunReply,
};

impl ReadyAppState {
    pub(super) fn render_failure_recovery_action(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        let Some(failure) = window.runtime.latest_failure.as_ref() else {
            return;
        };
        let Some(action) = failure.recovery_action.as_ref() else {
            return;
        };
        let recovery = window
            .runtime
            .control_state
            .notice
            .as_ref()
            .and_then(|notice| notice.recovery_action.as_ref());
        let Some(recovery) = recovery else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.small(match (self.locale, recovery.mutation.is_some()) {
                (StudioShellLocale::ZhCn, true) => "修复模型（可撤销）",
                (StudioShellLocale::ZhCn, false) => "定位问题（不修改模型）",
                (StudioShellLocale::En, true) => "Repair model (undoable)",
                (StudioShellLocale::En, false) => "Locate problem (no model changes)",
            });
            self.render_run_diagnostic_action(ui, action, RunDiagnosticSurface::Toolbar, None);
        });
    }

    pub(super) fn follow_run_and_recovery_outcome(
        &mut self,
        dispatch: &StudioGuiPlatformExecutedDispatch,
    ) {
        let Some(runtime_dispatch) = runtime_dispatch_from_gui(dispatch) else {
            return;
        };
        let recovery = match runtime_dispatch {
            StudioRuntimeDispatch::AppCommand(outcome) => {
                let radishflow_studio::StudioAppResultDispatch::WorkspaceRun(run) =
                    &outcome.dispatch
                else {
                    return;
                };
                if let Some(receipt) = &run.formal_receipt {
                    self.present_run_command_reply(receipt);
                    // A rejected request can still carry the previous run's result or failure.
                    if matches!(receipt.as_ref(), StudioRunReply::Completed(run) if run.applied) {
                        self.update_workbench_tabs_after_run(&dispatch.dispatch.window);
                    }
                }
                return;
            }
            StudioRuntimeDispatch::RunPanelRecovery(recovery) => recovery,
            _ => return,
        };
        self.update_workbench_tabs_after_run(&dispatch.dispatch.window);
        let Some(target) = recovery.applied_target.as_ref() else {
            // A successful recovery can remove its target (for example an orphan stream).
            // Clear the old location instead of reporting the intentional removal as a failure.
            self.canvas_command_result = None;
            self.canvas_viewport_navigation.active_anchor = None;
            return;
        };
        if let rf_ui::InspectorTarget::Stream(stream) = target
            && let Some(SpecificationTarget::Composition(id)) = flow_diagnostics::recovery_target(
                &recovery.action,
                &self.platform_host.modeling_inputs().workspace,
            )
            && stream == &id
        {
            self.reveal_diagnostic_target(SpecificationTarget::Composition(id));
        }
        let command_id = radishflow_studio::inspector_target_command_id(target);
        let navigation = self.canvas_object_navigation_request(&command_id);
        let located =
            self.record_canvas_viewport_navigation_for_command(&command_id, navigation.as_ref());
        self.record_canvas_object_navigation_feedback(navigation.as_ref(), located, None);
    }

    fn update_workbench_tabs_after_run(&mut self, window: &StudioGuiWindowModel) {
        if window.runtime.latest_failure.is_some() {
            self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
            self.bottom_drawer_tab = StudioShellBottomDrawerTab::Messages;
        } else if window.runtime.latest_solve_snapshot.is_some() {
            self.right_sidebar_tab = StudioShellRightSidebarTab::ModuleResults;
            self.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;
        } else {
            self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
            self.bottom_drawer_tab = StudioShellBottomDrawerTab::ExecutionTrace;
        }
    }
}

pub(super) fn runtime_dispatch_from_gui(
    dispatch: &StudioGuiPlatformExecutedDispatch,
) -> Option<&StudioRuntimeDispatch> {
    let executed = match &dispatch.dispatch.outcome {
        StudioGuiDriverOutcome::HostCommand(StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::Executed(executed),
        ))
        | StudioGuiDriverOutcome::HostCommand(StudioGuiHostCommandOutcome::WindowDispatched(
            executed,
        )) => Some(executed),
        StudioGuiDriverOutcome::HostCommand(StudioGuiHostCommandOutcome::LifecycleDispatched(
            lifecycle,
        )) => lifecycle.dispatch.as_ref(),
        _ => None,
    };
    executed.map(|executed| &executed.effects.runtime_report.dispatch)
}
