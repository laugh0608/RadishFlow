use std::ops::ControlFlow;

use super::*;
use radishflow_studio::{
    StudioModelingFocusTarget as ModelingFocusTarget,
    StudioModelingReadinessTask as ModelingReadinessTask, studio_modeling_report_run_blocker,
    studio_modeling_run_blocked_detail_en, studio_modeling_run_blocked_detail_zh,
    studio_modeling_run_blocked_title_en, studio_modeling_run_blocked_title_zh,
};

/// A successful check carried only through the same shortcut dispatch.
pub(super) struct CheckedModelingReadiness {
    command_id: &'static str,
    qualification: rf_ui::FlowExecutionQualification,
}

impl CheckedModelingReadiness {
    pub(super) fn applies_to(&self, command_id: &str, workspace: &rf_ui::WorkspaceState) -> bool {
        self.command_id == command_id
            && self.qualification == workspace.flow_execution_qualification()
    }
}

impl ReadyAppState {
    pub(super) fn refresh_active_modeling_readiness_notice(&mut self) {
        if !self.has_active_modeling_readiness_notice() {
            return;
        }

        self.refresh_modeling_problems();
        let blocker = self
            .modeling_problems
            .checks()
            .current_report()
            .and_then(studio_modeling_report_run_blocker);
        match blocker {
            Some(blocker) => {
                self.project_open.notice = Some(ProjectOpenNotice {
                    level: ProjectOpenNoticeLevel::Warning,
                    title: modeling_run_blocked_title(self.locale).to_string(),
                    detail: modeling_run_blocked_detail(self.locale, &blocker.task),
                });
            }
            None => {
                self.project_open.notice = None;
            }
        }
    }

    fn has_active_modeling_readiness_notice(&self) -> bool {
        self.project_open.notice.as_ref().is_some_and(|notice| {
            notice.title == studio_modeling_run_blocked_title_en()
                || notice.title == studio_modeling_run_blocked_title_zh()
        })
    }

    pub(super) fn check_modeling_readiness_shortcut(
        &mut self,
        shortcut: &StudioGuiShortcut,
    ) -> ControlFlow<(), Option<CheckedModelingReadiness>> {
        let Some(command_id) = modeling_readiness_run_command_from_shortcut(shortcut) else {
            return ControlFlow::Continue(None);
        };
        if self.intercept_modeling_readiness_run_if_needed(command_id) {
            return ControlFlow::Break(());
        }
        let checked =
            self.modeling_problems
                .checks()
                .current_report()
                .map(|_| CheckedModelingReadiness {
                    command_id,
                    qualification: self
                        .platform_host
                        .modeling_inputs()
                        .workspace
                        .flow_execution_qualification(),
                });
        ControlFlow::Continue(checked)
    }

    pub(super) fn intercept_modeling_readiness_run_if_needed(&mut self, command_id: &str) -> bool {
        if !matches!(
            command_id,
            "run_panel.run_manual"
                | background_run::START_PAUSED
                | temperature_watch::START
                | "run_panel.resume_workspace"
        ) {
            return false;
        }

        self.modeling_problems
            .recommendations
            .recheck(self.platform_host.modeling_inputs());

        let blocker = self
            .modeling_problems
            .checks()
            .current_report()
            .and_then(studio_modeling_report_run_blocker);
        let Some(blocker) = blocker else {
            return false;
        };

        self.focus_modeling_readiness_blocker(&blocker.focus_target);
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: modeling_run_blocked_title(self.locale).to_string(),
            detail: modeling_run_blocked_detail(self.locale, &blocker.task),
        });
        self.bottom_drawer_tab = StudioShellBottomDrawerTab::Messages;
        self.platform_host.record_activity_line(format!(
            "blocked modeling run before solve: {:?}",
            blocker.task
        ));
        true
    }

    fn focus_modeling_readiness_blocker(&mut self, focus_target: &ModelingFocusTarget) {
        match focus_target {
            ModelingFocusTarget::Package => {
                self.screen = StudioShellScreen::Property;
                self.left_sidebar_tab = StudioShellLeftSidebarTab::Project;
            }
            ModelingFocusTarget::Palette => {
                self.screen = StudioShellScreen::Workbench;
                self.left_sidebar_tab = StudioShellLeftSidebarTab::Palette;
                self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
            }
            ModelingFocusTarget::Stream(stream_id) => {
                self.screen = StudioShellScreen::Workbench;
                self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
                self.dispatch_ui_command(format!("inspector.focus_stream:{stream_id}"));
            }
            ModelingFocusTarget::Unit(unit_id) => {
                self.screen = StudioShellScreen::Workbench;
                self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
                self.dispatch_ui_command(format!("inspector.focus_unit:{unit_id}"));
            }
        }
    }
}

fn modeling_readiness_run_command_from_shortcut(
    shortcut: &StudioGuiShortcut,
) -> Option<&'static str> {
    match (shortcut.modifiers.as_slice(), shortcut.key) {
        ([], StudioGuiShortcutKey::F5) => Some("run_panel.run_manual"),
        ([StudioGuiShortcutModifier::Shift], StudioGuiShortcutKey::F5) => {
            Some("run_panel.resume_workspace")
        }
        _ => None,
    }
}

fn modeling_run_blocked_title(locale: StudioShellLocale) -> &'static str {
    match locale {
        StudioShellLocale::En => studio_modeling_run_blocked_title_en(),
        StudioShellLocale::ZhCn => studio_modeling_run_blocked_title_zh(),
    }
}

fn modeling_run_blocked_detail(locale: StudioShellLocale, task: &ModelingReadinessTask) -> String {
    match locale {
        StudioShellLocale::En => studio_modeling_run_blocked_detail_en(task),
        StudioShellLocale::ZhCn => studio_modeling_run_blocked_detail_zh(task),
    }
}
