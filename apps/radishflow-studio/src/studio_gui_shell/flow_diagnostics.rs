//! Session-local return navigation for read-only run diagnostic actions.
use super::*;
use radishflow_studio::StudioGuiWindowCommandActionModel;
use radishflow_studio::modeling_specifications::SpecificationTarget;
use rf_ui::material_balance::{MaterialBalanceQualification, MaterialBalanceResultView};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RunDiagnosticSurface {
    Toolbar,
    Drawer,
    FlowPlan,
    MaterialBalance,
    Runtime(StudioGuiWindowAreaId),
}

enum RunDiagnosticSource {
    Flow(StudioGuiWindowCommandActionModel),
    Material(MaterialBalanceQualification),
}

impl RunDiagnosticSource {
    fn is_current(&self, workspace: &rf_ui::WorkspaceState) -> bool {
        match self {
            Self::Flow(action) => action.result_is_current(workspace),
            Self::Material(qualification) => matches!(
                workspace.material_balance_result(),
                MaterialBalanceResultView::Failed { origin, .. }
                    if origin.qualification() == qualification
            ),
        }
    }
}

pub(super) struct RunDiagnosticNavigation {
    screen: StudioShellScreen,
    window: Option<StudioWindowHostId>,
    drawer: StudioShellBottomDrawerTab,
    inspector: StudioShellRightSidebarTab,
    variable_browser_open: bool,
    runtime_details: bool,
    run_log_origin: Option<RunLogOrigin>,
    surface: RunDiagnosticSurface,
    button: egui::Id,
    source: RunDiagnosticSource,
    target: SpecificationTarget,
    phase: ReturnPhase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReturnPhase {
    AtTarget,
    RestoreButton,
    ShowNotice {
        reason: ReturnNotice,
        focus_pending: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReturnNotice {
    TargetRemoved,
    ResultChanged,
    ActionUnavailable,
}

impl ReadyAppState {
    pub(super) fn render_flow_page_context(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        let title = match self.screen {
            StudioShellScreen::Run => ShellText::FlowsheetRun,
            StudioShellScreen::Results => ShellText::FlowsheetResults,
            _ => return,
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.locale.text(title));
            render_wrapped_label(ui, &window.runtime.workspace_document.flowsheet_name);
            if self.is_pr76_authoring() {
                // The PR76 drawer shows the editor's own run and diagnostic controls.
                return;
            }
            if self.screen == StudioShellScreen::Results
                && ui
                    .button(text(self.locale, "计算过程", "Execution trace"))
                    .clicked()
            {
                self.open_execution_trace();
            }
            if ui
                .button(text(self.locale, "运行诊断", "Run diagnostics"))
                .clicked()
            {
                self.open_flow_diagnostics();
            }
        });
    }

    pub(super) fn open_flow_diagnostics(&mut self) {
        self.bottom_drawer_tab = StudioShellBottomDrawerTab::Diagnostics;
        self.run_log_origin = None;
        self.modeling_problems.set_runtime_details(true);
    }

    pub(super) fn at_run_diagnostic_target(&self) -> bool {
        self.run_diagnostic_navigation
            .as_ref()
            .is_some_and(|navigation| navigation.phase == ReturnPhase::AtTarget)
    }

    pub(super) fn current_run_diagnostic_port(&self, unit_id: &str) -> Option<&str> {
        let origin = self.run_diagnostic_navigation.as_ref()?;
        let SpecificationTarget::Port(port) = &origin.target else {
            return None;
        };
        (origin.phase == ReturnPhase::AtTarget
            && port.unit_id.as_str() == unit_id
            && origin.window == self.current_window_id()
            && origin
                .source
                .is_current(&self.platform_host.modeling_inputs().workspace))
        .then_some(port.port_name.as_str())
    }

    pub(super) fn render_run_diagnostic_return(&mut self, ui: &mut egui::Ui) {
        if self.screen == StudioShellScreen::Workbench
            && self
                .run_diagnostic_navigation
                .as_ref()
                .is_some_and(|navigation| {
                    navigation.phase == ReturnPhase::AtTarget
                        && navigation.window == self.current_window_id()
                })
            && ui
                .button(text(
                    self.locale,
                    "← 返回原运行诊断",
                    "← Back to originating run diagnostic",
                ))
                .clicked()
        {
            ui.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                input.consume_key(egui::Modifiers::NONE, egui::Key::Space);
            });
            self.return_to_run_diagnostic();
        }
    }

    fn return_to_run_diagnostic(&mut self) {
        let Some(mut navigation) = self.run_diagnostic_navigation.take() else {
            return;
        };
        self.modeling_problems.clear_destination();
        self.screen = navigation.screen;
        self.bottom_drawer_tab = navigation.drawer;
        self.right_sidebar_tab = navigation.inspector;
        self.variable_browser.open = navigation.variable_browser_open;
        self.run_log_origin = navigation.run_log_origin;
        self.modeling_problems
            .set_runtime_details(navigation.runtime_details);
        let workspace = &self.platform_host.modeling_inputs().workspace;
        navigation.phase = if !navigation.target.exists(&workspace.document) {
            ReturnPhase::ShowNotice {
                reason: ReturnNotice::TargetRemoved,
                focus_pending: true,
            }
        } else if !navigation.source.is_current(workspace) {
            ReturnPhase::ShowNotice {
                reason: ReturnNotice::ResultChanged,
                focus_pending: true,
            }
        } else {
            ReturnPhase::RestoreButton
        };
        self.run_diagnostic_navigation = Some(navigation);
    }

    pub(super) fn activate_run_diagnostic(
        &mut self,
        surface: RunDiagnosticSurface,
        button: egui::Id,
        action: &StudioGuiWindowCommandActionModel,
        port: Option<rf_types::DiagnosticPortTarget>,
    ) {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let recovery_command = action.command_id == "run_panel.recover_failure";
        let target = if recovery_command {
            workspace
                .run_panel
                .notice
                .as_ref()
                .and_then(|notice| notice.recovery_action.as_ref())
                .filter(|recovery| recovery.mutation.is_none())
                .and_then(|action| recovery_target(action, workspace))
        } else if let Some(port) = port {
            Some(SpecificationTarget::Port(port))
        } else {
            radishflow_studio::inspector_target_from_command_id(&action.command_id)
                .map(specification_target)
        };
        let Some(target) = target.filter(|target| {
            action.result_guard.is_some()
                && action.result_is_current(workspace)
                && target.exists(&workspace.document)
        }) else {
            self.dispatch_result_action(action);
            return;
        };
        let origin = self.capture_run_diagnostic_navigation(
            surface,
            button,
            RunDiagnosticSource::Flow(action.clone()),
            target,
        );
        self.dispatch_result_action(action);
        self.show_run_diagnostic_target(origin);
    }

    pub(super) fn render_material_diagnostic_target(
        &mut self,
        ui: &mut egui::Ui,
        qualification: &MaterialBalanceQualification,
        target: SpecificationTarget,
        label: String,
    ) {
        let surface = RunDiagnosticSurface::MaterialBalance;
        let button = ui.button(label);
        self.restore_diagnostic_button(surface, &button, |source| {
            matches!(source, RunDiagnosticSource::Material(original) if original == qualification)
        });
        if !button.clicked() {
            return;
        }
        let source = RunDiagnosticSource::Material(qualification.clone());
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if !source.is_current(workspace) || !target.exists(&workspace.document) {
            return;
        }
        let inspector = match &target {
            SpecificationTarget::Unit(id)
            | SpecificationTarget::Port(rf_types::DiagnosticPortTarget { unit_id: id, .. }) => {
                rf_ui::InspectorTarget::Unit(id.clone())
            }
            SpecificationTarget::Stream(id) => rf_ui::InspectorTarget::Stream(id.clone()),
            _ => return,
        };
        let origin = self.capture_run_diagnostic_navigation(surface, button.id, source, target);
        self.dispatch_ui_command(radishflow_studio::inspector_target_command_id(&inspector));
        self.show_run_diagnostic_target(origin);
    }

    fn capture_run_diagnostic_navigation(
        &self,
        surface: RunDiagnosticSurface,
        button: egui::Id,
        source: RunDiagnosticSource,
        target: SpecificationTarget,
    ) -> RunDiagnosticNavigation {
        RunDiagnosticNavigation {
            screen: self.screen,
            window: self.current_window_id(),
            drawer: self.bottom_drawer_tab,
            inspector: self.right_sidebar_tab,
            variable_browser_open: self.variable_browser.open,
            runtime_details: self.modeling_problems.runtime_details(),
            run_log_origin: self.run_log_origin,
            surface,
            button,
            source,
            target,
            phase: ReturnPhase::AtTarget,
        }
    }

    fn show_run_diagnostic_target(&mut self, origin: RunDiagnosticNavigation) {
        self.reveal_diagnostic_target(origin.target.clone());
        self.run_diagnostic_navigation = Some(origin);
    }

    pub(super) fn reveal_diagnostic_target(&mut self, target: SpecificationTarget) {
        self.screen = StudioShellScreen::Workbench;
        if let SpecificationTarget::Stream(id) | SpecificationTarget::Composition(id) = &target {
            self.flow_path.select(self.current_window_id(), id.clone());
        }
        self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
        self.variable_browser.open = false;
        if let Some(view) = self.current_window_id().map(rf_ui::DisplayUnitViewId) {
            self.unit_settings.closed_inspectors.remove(&view);
        }
        if matches!(target, SpecificationTarget::Port(_)) {
            self.bottom_drawer_tab = StudioShellBottomDrawerTab::Diagnostics;
            self.run_log_origin = None;
            self.modeling_problems.set_runtime_details(false);
        }
        self.modeling_problems.show_destination(target);
    }

    fn returning_to_run_diagnostic(&self, surface: RunDiagnosticSurface) -> bool {
        self.run_diagnostic_navigation
            .as_ref()
            .is_some_and(|navigation| {
                navigation.phase != ReturnPhase::AtTarget
                    && navigation.surface == surface
                    && navigation.screen == self.screen
                    && navigation.window == self.current_window_id()
                    && (surface != RunDiagnosticSurface::Drawer
                        || (navigation.drawer == self.bottom_drawer_tab
                            && navigation.runtime_details
                                == self.modeling_problems.runtime_details()
                            && navigation.run_log_origin == self.run_log_origin))
            })
    }

    pub(super) fn restore_run_diagnostic_button(
        &mut self,
        surface: RunDiagnosticSurface,
        action: &StudioGuiWindowCommandActionModel,
        response: &egui::Response,
    ) {
        self.restore_diagnostic_button(
            surface,
            response,
            |source| matches!(source, RunDiagnosticSource::Flow(original) if original == action),
        );
    }

    fn restore_diagnostic_button(
        &mut self,
        surface: RunDiagnosticSurface,
        response: &egui::Response,
        matches_source: impl FnOnce(&RunDiagnosticSource) -> bool,
    ) {
        if self.returning_to_run_diagnostic(surface)
            && self
                .run_diagnostic_navigation
                .as_ref()
                .is_some_and(|navigation| {
                    navigation.phase == ReturnPhase::RestoreButton
                        && navigation.button == response.id
                        && matches_source(&navigation.source)
                        && response.enabled()
                })
        {
            response.scroll_to_me(None);
            response.request_focus();
            self.run_diagnostic_navigation = None;
        }
    }

    pub(super) fn render_run_diagnostic_return_notice(
        &mut self,
        ui: &mut egui::Ui,
        surface: RunDiagnosticSurface,
    ) {
        if !self.returning_to_run_diagnostic(surface) {
            return;
        }
        let navigation = self
            .run_diagnostic_navigation
            .as_mut()
            .expect("matching return");
        let (reason, needs_focus) = match navigation.phase {
            ReturnPhase::RestoreButton => (ReturnNotice::ActionUnavailable, true),
            ReturnPhase::ShowNotice {
                reason,
                focus_pending,
            } => (reason, focus_pending),
            ReturnPhase::AtTarget => unreachable!("already in the target"),
        };
        let message = match reason {
            ReturnNotice::TargetRemoved => text(
                self.locale,
                "原诊断目标已移除。",
                "The original diagnostic target was removed.",
            ),
            ReturnNotice::ResultChanged => text(
                self.locale,
                "运行或输入已变化，原诊断已失效。",
                "The run or inputs changed. The original diagnostic is no longer current.",
            ),
            ReturnNotice::ActionUnavailable => text(
                self.locale,
                "原诊断操作在当前视图中不可用。",
                "The original diagnostic action is unavailable in this view.",
            ),
        };
        let response = ui.add(
            egui::Label::new(message)
                .wrap()
                .sense(egui::Sense::focusable_noninteractive()),
        );
        if needs_focus {
            response.scroll_to_me(None);
            response.request_focus();
        }
        navigation.phase = ReturnPhase::ShowNotice {
            reason,
            focus_pending: false,
        };
    }
}

pub(super) fn recovery_target(
    action: &rf_ui::RunPanelRecoveryAction,
    workspace: &rf_ui::WorkspaceState,
) -> Option<SpecificationTarget> {
    match (
        &action.target_unit_id,
        &action.target_stream_id,
        &action.target_port_name,
    ) {
        (Some(unit), _, Some(port)) => Some(SpecificationTarget::Port(
            rf_types::DiagnosticPortTarget::new(unit.clone(), port.clone()),
        )),
        (Some(unit), _, _) => Some(SpecificationTarget::Unit(unit.clone())),
        (_, Some(stream), _)
            if action.kind == rf_ui::RunPanelRecoveryActionKind::InspectExecutionInputs
                && workspace.failure_composition_stream() == Some(stream) =>
        {
            Some(SpecificationTarget::Composition(stream.clone()))
        }
        (_, Some(stream), _) => Some(SpecificationTarget::Stream(stream.clone())),
        _ => None,
    }
}

fn specification_target(target: rf_ui::InspectorTarget) -> SpecificationTarget {
    match target {
        rf_ui::InspectorTarget::Unit(unit) => SpecificationTarget::Unit(unit),
        rf_ui::InspectorTarget::Stream(stream) => SpecificationTarget::Stream(stream),
    }
}

fn text(locale: StudioShellLocale, zh: &'static str, en: &'static str) -> &'static str {
    match locale {
        StudioShellLocale::ZhCn => zh,
        StudioShellLocale::En => en,
    }
}
