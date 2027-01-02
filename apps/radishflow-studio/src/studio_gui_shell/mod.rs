use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::studio_gui_preferences_store::{
    default_studio_preferences_path, load_recent_project_paths,
};
use eframe::egui;
use radishflow_studio::{
    StudioAppHostWindowState, StudioGuiCommandEntry, StudioGuiCommandMenuCommandModel,
    StudioGuiCommandMenuNode, StudioGuiDriverOutcome, StudioGuiEvent, StudioGuiFocusContext,
    StudioGuiPlatformExecutedDispatch, StudioGuiPlatformExecutedNativeTimerCallbackBatch,
    StudioGuiPlatformExecutedNativeTimerCallbackOutcome, StudioGuiPlatformHost,
    StudioGuiPlatformNativeTimerId, StudioGuiPlatformTimerCommand, StudioGuiPlatformTimerExecutor,
    StudioGuiPlatformTimerExecutorResponse, StudioGuiPlatformTimerFollowUpCommand,
    StudioGuiShortcut, StudioGuiShortcutKey, StudioGuiShortcutModifier, StudioGuiWindowAreaId,
    StudioGuiWindowContextToolbarItemTarget, StudioGuiWindowDockPlacement,
    StudioGuiWindowDockRegion, StudioGuiWindowDropTargetQuery, StudioGuiWindowHomeCaseTileModel,
    StudioGuiWindowLayoutModel, StudioGuiWindowLayoutMutation, StudioGuiWindowModel,
    StudioGuiWindowStackGroupLayout, StudioGuiWindowToolbarSectionModel, StudioRuntimeConfig,
    StudioRuntimeEntitlementPreflight, StudioRuntimeTrigger, StudioRuntimeUntitledProject,
    StudioWindowHostId, StudioWindowHostRole, load_persisted_canvas_viewport,
    save_persisted_canvas_viewport,
};
use rf_types::RfResult;
use rf_ui::{
    RunPanelIntent, RunPanelNoticeLevel, RunPanelRecoveryWidgetEvent, RunPanelWidgetEvent,
    SimulationMode,
};

mod app;
mod authoring;
mod canvas_navigation;
mod canvas_stream_layer;
mod choice_selector;
mod chrome;
mod command_dispatch;
mod command_palette_rows;
mod csv;
mod design_spec;
mod equipment;
mod failure_recovery;
mod file_target;
mod flow_diagnostics;
mod flow_path;
mod flow_plan;
mod fonts;
mod home_dashboard;
mod input_departure;
mod keyboard;
mod locale;
mod material_balance;
mod modeling_problems;
mod modeling_readiness;
mod modeling_recommendations;
mod numeric_input;
mod panels;
mod pr76_authoring;
mod pr76_auto;
mod pr76_basis;
mod pr76_specs;
mod project_close;
mod project_identity_save;
mod project_layout_save;
mod project_picker;
mod project_read_only;
mod project_save;
mod recycle_material;
mod result_export;
mod result_review;
mod result_table;
mod state_presentation;
mod stream_reconnect;
mod temperature_watch;
mod unit_deletion;
mod unit_settings;
mod utils;
mod variable_browser;
mod view_units;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod timer_tests;

use self::command_palette_rows::CommandPaletteRows;
use self::locale::{ShellText, StudioShellLocale};
use self::project_layout_save::ManualCanvasViewport;
use self::project_picker::{NativeProjectFilePicker, ProjectFilePicker, ResultExportFormat};
use self::state_presentation::{render_project_notice, render_project_save_state};
use self::utils::*;

const STUDIO_INITIAL_WINDOW_SIZE: [f32; 2] = [1280.0, 860.0];
const STUDIO_MIN_WINDOW_SIZE: [f32; 2] = [1024.0, 720.0];

pub fn run() -> eframe::Result<()> {
    let native_options = studio_native_options();
    eframe::run_native(
        "RadishFlow Studio",
        native_options,
        Box::new(|cc| {
            fonts::configure_studio_fonts(&cc.egui_ctx);
            Ok(Box::new(RadishFlowStudioApp::new()))
        }),
    )
}

fn studio_native_options() -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(STUDIO_INITIAL_WINDOW_SIZE)
            .with_min_inner_size(STUDIO_MIN_WINDOW_SIZE),
        ..Default::default()
    };
    configure_studio_macos_event_loop(&mut options);
    configure_studio_wgpu_backend(&mut options);
    options
}

#[cfg(target_os = "macos")]
fn configure_studio_macos_event_loop(options: &mut eframe::NativeOptions) {
    use winit::platform::macos::EventLoopBuilderExtMacOS;

    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_default_menu(false);
    }));
}

#[cfg(not(target_os = "macos"))]
fn configure_studio_macos_event_loop(_options: &mut eframe::NativeOptions) {}

#[cfg(target_os = "macos")]
fn configure_studio_wgpu_backend(options: &mut eframe::NativeOptions) {
    options.renderer = eframe::Renderer::Wgpu;
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = eframe::wgpu::Backends::METAL;
    }
}

#[cfg(not(target_os = "macos"))]
fn configure_studio_wgpu_backend(_options: &mut eframe::NativeOptions) {}

struct RadishFlowStudioApp {
    state: AppState,
}

#[allow(clippy::large_enum_variant)]
enum AppState {
    Ready(ReadyAppState),
    Failed(String),
}

mod background_run;
mod execution_trace;
use background_run::{ActivityLogFocus, RunLogOrigin};

struct ReadyAppState {
    background_runs: Option<radishflow_studio::SharedStudioRunOwner>,
    h3_flow_run: radishflow_studio::WorkspaceRunOwner,
    pr76_basis: pr76_basis::Basis,
    pr76_specs: pr76_specs::Editor,
    pr76_auto: pr76_auto::Controller,
    pr76_run: Option<project_read_only::pr76::Worker>,
    pending_run_exit: Option<background_run::PendingRunExit>,
    run_log_origin: Option<RunLogOrigin>,
    run_log_return_button: Option<egui::Id>,
    activity_log_return_focus: Option<ActivityLogFocus>,
    execution_trace: execution_trace::ExecutionTraceView,
    platform_host: StudioGuiPlatformHost,
    platform_timer_executor: EguiPlatformTimerExecutor,
    command_palette: CommandPaletteState,
    project_open: ProjectOpenState,
    pending_unit_deletion: Option<unit_deletion::PendingUnitDeletion>,
    pending_input_action: Option<input_departure::PendingInputAction>,
    pending_result_export: Option<result_export::PendingResultExport>,
    pending_format_upgrade: Option<project_save::PendingFormatUpgrade>,
    pending_identity_initialization: Option<project_identity_save::PendingIdentityInitialization>,
    read_only_project: Option<project_read_only::ReadOnlyProjectView>,
    unit_settings: unit_settings::UnitSettingsState,
    home_workspace_return_available: bool,
    home_selected_current_workspace: bool,
    home_selected_recent_project: Option<PathBuf>,
    home_selected_example_project: Option<PathBuf>,
    active_authoring_case: Option<AuthoringCaseKind>,
    result_inspector: ResultInspectorState,
    screen: StudioShellScreen,
    equipment: equipment::EquipmentPageState,
    material: material_balance::MaterialPanelState,
    design_spec: design_spec::Panel,
    flow_plan: flow_plan::FlowPlanPanelState,
    temperature_watch: temperature_watch::TemperatureWatchDraft,
    left_sidebar_tab: StudioShellLeftSidebarTab,
    reconnect_picker: Option<stream_reconnect::ReconnectPicker>,
    right_sidebar_tab: StudioShellRightSidebarTab,
    bottom_drawer_tab: StudioShellBottomDrawerTab,
    module_palette_filter: String,
    component_filter: String,
    variable_browser: variable_browser::VariableBrowserState,
    modeling_problems: modeling_problems::ModelingProblemsState,
    run_diagnostic_navigation: Option<flow_diagnostics::RunDiagnosticNavigation>,
    flow_path: flow_path::FlowPathState,
    canvas_stream_layer: canvas_stream_layer::CanvasStreamLayer,
    canvas_viewport_navigation: CanvasViewportNavigationState,
    canvas_initial_viewport_fit: CanvasInitialViewportFitState,
    manual_canvas_viewport: ManualCanvasViewport,
    canvas_viewport_fit_to_content_requested: bool,
    canvas_viewport_drag: Option<CanvasViewportDragState>,
    canvas_unit_drag: Option<CanvasUnitDragState>,
    canvas_command_result: Option<radishflow_studio::StudioGuiCanvasCommandResultViewModel>,
    project_file_picker: Box<dyn ProjectFilePicker>,
    preferences_path: PathBuf,
    locale: StudioShellLocale,
    last_area_focus: Option<StudioGuiWindowAreaId>,
    drag_session: Option<PanelDragSession>,
    active_drop_preview: Option<ActiveDropPreview>,
    drop_preview_overlay_anchor: Option<DropPreviewOverlayAnchor>,
    last_viewport_focused: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum StudioShellScreen {
    #[default]
    Home,
    Property,
    Workbench,
    Equipment,
    Run,
    Results,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PanelDragSession {
    area_id: StudioGuiWindowAreaId,
    window_id: Option<StudioWindowHostId>,
}

#[derive(Debug, Clone, PartialEq)]
struct CanvasUnitDragState {
    unit_id: String,
    start_position: rf_ui::CanvasPoint,
    pointer_offset: egui::Vec2,
    current_position: rf_ui::CanvasPoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveDropPreview {
    window_id: Option<StudioWindowHostId>,
    query: StudioGuiWindowDropTargetQuery,
}

#[derive(Debug, Clone, Copy)]
struct DropPreviewOverlayAnchor {
    rect: egui::Rect,
    priority: u8,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct CommandPaletteState {
    background_target_captured: bool,
    background_target: Option<radishflow_studio::StudioRunActivity>,
    open: bool,
    query: String,
    selected_index: usize,
    focus_query_input: bool,
    rows: CommandPaletteRows,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProjectOpenState {
    path_input: String,
    recent_projects: Vec<PathBuf>,
    recent_case_tiles: Vec<StudioGuiWindowHomeCaseTileModel>,
    notice: Option<ProjectOpenNotice>,
    pending_confirmation: Option<ProjectOpenRequest>,
    pending_blank_project_confirmation: bool,
    pending_authoring_blank_project: Option<AuthoringCaseKind>,
    pending_save_as_overwrite: Option<project_save::PendingSaveAs>,
    pending_close_window_confirmation: Option<project_close::PendingWindowClose>,
    departure_checkpoint: Option<rf_ui::ProjectDepartureCheckpoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthoringCaseKind {
    Pr76,
    MixerFlash,
    HeaterFlash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectOpenNotice {
    level: ProjectOpenNoticeLevel,
    title: String,
    detail: String,
}

impl ProjectOpenNotice {
    fn path_not_recorded(locale: StudioShellLocale) -> Self {
        Self {
            level: ProjectOpenNoticeLevel::Warning,
            title: locale::tr(locale, "未加入最近项目", "Not added to recent projects").into(),
            detail: locale::tr(
                locale,
                "此路径包含无法以 Unicode 表示的字符。当前工程仍使用原路径，最近项目保持不变。",
                "This path contains non-Unicode characters. The workspace keeps the original path and recent projects are unchanged.",
            ).into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectOpenNoticeLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectOpenMode {
    Edit,
    ReviewPr76,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectOpenRequest {
    project_path: PathBuf,
    source_label: String,
    mode: ProjectOpenMode,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ResultInspectorState {
    snapshot_id: Option<String>,
    selected_stream_id: Option<String>,
    comparison_stream_id: Option<String>,
    selected_unit_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum StudioShellLeftSidebarTab {
    #[default]
    Project,
    Palette,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum StudioShellRightSidebarTab {
    #[default]
    Inspector,
    ModuleSettings,
    ModuleResults,
    Variables,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum StudioShellBottomDrawerTab {
    #[default]
    Messages,
    ExecutionTrace,
    Convergence,
    Suggestions,
    Diagnostics,
    ResultsTable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CanvasViewportNavigationState {
    active_anchor: Option<CanvasViewportAnchorNavigation>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CanvasInitialViewportFitState {
    pending: bool,
    offset: egui::Vec2,
}

impl Default for CanvasInitialViewportFitState {
    fn default() -> Self {
        Self {
            pending: true,
            offset: egui::Vec2::ZERO,
        }
    }
}

impl CanvasInitialViewportFitState {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn restore(offset: egui::Vec2) -> Self {
        Self {
            pending: false,
            offset,
        }
    }

    fn set_offset(&mut self, offset: egui::Vec2) {
        self.pending = false;
        self.offset = offset;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CanvasViewportDragState {
    start_offset: egui::Vec2,
    pointer_origin: egui::Pos2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CanvasViewportAnchorNavigation {
    anchor_label: String,
    pending_scroll: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CanvasObjectListFilter {
    #[default]
    All,
    Attention,
    Units,
    Streams,
}

#[derive(Debug, Default)]
struct EguiPlatformTimerExecutor {
    next_native_timer_id: StudioGuiPlatformNativeTimerId,
    active_native_timers: BTreeMap<StudioGuiPlatformNativeTimerId, EguiNativeTimerRegistration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EguiNativeTimerRegistration {
    schedule: radishflow_studio::StudioGuiNativeTimerSchedule,
}

impl RadishFlowStudioApp {
    fn new() -> Self {
        let config = studio_shell_runtime_config(None);
        let preferences_path = default_studio_preferences_path();
        let state = match ReadyAppState::from_config(&config, preferences_path) {
            Ok(mut ready) => {
                // The desktop application owns workers across replaceable document hosts.
                ready.enable_background_runs();
                ready.pr76_auto.enable_trace();
                AppState::Ready(ready)
            }
            Err(error) => AppState::Failed(format!(
                "Studio 初始化失败 [{}]: {}",
                error.code().as_str(),
                error.message()
            )),
        };

        Self { state }
    }
}

fn read_studio_gui_project(
    path: &std::path::Path,
) -> RfResult<radishflow_studio::StudioProjectOpen> {
    radishflow_studio::read_studio_project_for_review(path)
}

fn studio_shell_runtime_config(project_path: Option<PathBuf>) -> StudioRuntimeConfig {
    let mut config = StudioRuntimeConfig {
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        ..StudioRuntimeConfig::default()
    };
    if let Some(project_path) = project_path {
        config.project_path = project_path;
    }
    config
}

fn studio_shell_blank_runtime_config() -> StudioRuntimeConfig {
    let now = SystemTime::now();
    let timestamp = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    StudioRuntimeConfig {
        untitled_blank_project: Some(StudioRuntimeUntitledProject::new(
            format!("blank-project-{timestamp}"),
            "Blank Project",
            now,
        )),
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        ..StudioRuntimeConfig::default()
    }
}

impl ReadyAppState {
    fn from_config(config: &StudioRuntimeConfig, preferences_path: PathBuf) -> RfResult<Self> {
        Self::from_config_with_project_file_picker(
            config,
            preferences_path,
            Box::<NativeProjectFilePicker>::default(),
        )
    }

    fn from_config_with_project_file_picker(
        config: &StudioRuntimeConfig,
        preferences_path: PathBuf,
        project_file_picker: Box<dyn ProjectFilePicker>,
    ) -> RfResult<Self> {
        let (recent_projects, preferences_notice) =
            match load_recent_project_paths(&preferences_path) {
                Ok(recent_projects) => (recent_projects, None),
                Err(error) => (
                    Vec::new(),
                    Some(ProjectOpenNotice {
                        level: ProjectOpenNoticeLevel::Warning,
                        title: "Recent projects not loaded".to_string(),
                        detail: format!(
                            "[{}] {} ({})",
                            error.code().as_str(),
                            error.message(),
                            preferences_path.display()
                        ),
                    }),
                ),
            };
        let (read_only_project, platform_host) = if config.untitled_blank_project.is_none() {
            match read_studio_gui_project(&config.project_path)? {
                radishflow_studio::StudioProjectOpen::ReadOnly(project) => (
                    Some(project_read_only::ReadOnlyProjectView::new(
                        config.project_path.clone(),
                        project,
                    )),
                    StudioGuiPlatformHost::new(&studio_shell_blank_runtime_config())?,
                ),
                radishflow_studio::StudioProjectOpen::Editable(app) => {
                    (None, StudioGuiPlatformHost::from_project_app(config, *app)?)
                }
            }
        } else {
            (None, StudioGuiPlatformHost::new(config)?)
        };
        let modeling_problems =
            modeling_problems::ModelingProblemsState::new(platform_host.document());
        let manual_canvas_viewport = ManualCanvasViewport::load(
            platform_host
                .modeling_inputs()
                .workspace
                .document_path
                .as_deref(),
        )?;
        let mut ready = ReadyAppState {
            background_runs: None,
            h3_flow_run: radishflow_studio::WorkspaceRunOwner::new(),
            pr76_basis: Default::default(),
            pr76_specs: Default::default(),
            pr76_auto: Default::default(),
            pr76_run: None,
            pending_run_exit: None,
            run_log_origin: None,
            run_log_return_button: None,
            activity_log_return_focus: None,
            execution_trace: execution_trace::ExecutionTraceView::default(),
            material: material_balance::MaterialPanelState::default(),
            design_spec: Default::default(),
            flow_plan: flow_plan::FlowPlanPanelState::default(),
            temperature_watch: Default::default(),
            platform_host,
            platform_timer_executor: EguiPlatformTimerExecutor::default(),
            command_palette: CommandPaletteState::default(),
            pending_unit_deletion: None,
            pending_input_action: None,
            pending_result_export: None,
            pending_format_upgrade: None,
            pending_identity_initialization: None,
            read_only_project,
            unit_settings: unit_settings::UnitSettingsState::load(&preferences_path),
            project_open: ProjectOpenState::from_path_and_recent(
                &config.project_path,
                recent_projects,
            ),
            home_workspace_return_available: false,
            home_selected_current_workspace: false,
            home_selected_recent_project: None,
            home_selected_example_project: None,
            active_authoring_case: None,
            result_inspector: ResultInspectorState::default(),
            screen: StudioShellScreen::default(),
            equipment: equipment::EquipmentPageState::default(),
            left_sidebar_tab: StudioShellLeftSidebarTab::default(),
            reconnect_picker: None,
            right_sidebar_tab: StudioShellRightSidebarTab::default(),
            bottom_drawer_tab: StudioShellBottomDrawerTab::default(),
            module_palette_filter: String::new(),
            component_filter: String::new(),
            variable_browser: variable_browser::VariableBrowserState::default(),
            modeling_problems,
            run_diagnostic_navigation: None,
            flow_path: flow_path::FlowPathState::default(),
            canvas_stream_layer: canvas_stream_layer::CanvasStreamLayer::default(),
            canvas_viewport_navigation: CanvasViewportNavigationState::default(),
            canvas_initial_viewport_fit: manual_canvas_viewport.initial_fit(),
            manual_canvas_viewport,
            canvas_viewport_fit_to_content_requested: false,
            canvas_viewport_drag: None,
            canvas_unit_drag: None,
            canvas_command_result: None,
            project_file_picker,
            preferences_path,
            locale: StudioShellLocale::default(),
            last_area_focus: None,
            drag_session: None,
            active_drop_preview: None,
            drop_preview_overlay_anchor: None,
            last_viewport_focused: None,
        };
        if let Some(notice) = preferences_notice {
            ready.project_open.notice = Some(notice);
        } else if ready
            .current_project_path()
            .is_some_and(|path| path.to_str().is_none())
        {
            ready.project_open.notice = Some(ProjectOpenNotice::path_not_recorded(ready.locale));
        }
        if let Err(error) = &ready.unit_settings.default_units {
            ready.project_open.notice = Some(ProjectOpenNotice {
                level: ProjectOpenNoticeLevel::Warning,
                title: "个人单位默认未加载".into(),
                detail: format!(
                    "{error}。原文件已保留；新建时可明确选择 SI，或在显示单位设置中恢复默认。"
                ),
            });
        }
        ready.dispatch_event(StudioGuiEvent::OpenWindowRequested);
        if config.untitled_blank_project.is_some() {
            match &ready.unit_settings.default_units {
                Ok(units) => ready.initialize_new_project_units(units.clone()),
                Err(_) => ready.unit_settings.pending_new = Some(None),
            }
        }
        ready.apply_default_hidden_commands_panel_for_current_window()?;
        Ok(ready)
    }
}

impl ResultInspectorState {
    fn selected_stream_id_for_snapshot(
        &mut self,
        snapshot: &radishflow_studio::StudioGuiWindowSolveSnapshotModel,
    ) -> Option<String> {
        if self.snapshot_id.as_deref() != Some(snapshot.snapshot_id.as_str()) {
            self.snapshot_id = Some(snapshot.snapshot_id.clone());
            self.selected_stream_id = None;
            self.comparison_stream_id = None;
            self.selected_unit_id = None;
        }

        if self
            .selected_stream_id
            .as_deref()
            .is_some_and(|selected_id| {
                !snapshot
                    .streams
                    .iter()
                    .any(|stream| stream.stream_id == selected_id)
            })
        {
            self.selected_stream_id = None;
        }
        if self
            .comparison_stream_id
            .as_deref()
            .is_some_and(|comparison_id| {
                !snapshot
                    .streams
                    .iter()
                    .any(|stream| stream.stream_id == comparison_id)
                    || self
                        .selected_stream_id
                        .as_deref()
                        .map(|selected_id| selected_id == comparison_id)
                        .unwrap_or(false)
            })
        {
            self.comparison_stream_id = None;
        }

        if self.selected_stream_id.is_none() {
            self.selected_stream_id = snapshot
                .streams
                .first()
                .map(|stream| stream.stream_id.clone());
        }
        if self.comparison_stream_id.as_deref() == self.selected_stream_id.as_deref() {
            self.comparison_stream_id = None;
        }

        self.selected_stream_id.clone()
    }

    fn selected_unit_id_for_snapshot(
        &mut self,
        snapshot: &radishflow_studio::StudioGuiWindowSolveSnapshotModel,
    ) -> Option<String> {
        if self.snapshot_id.as_deref() != Some(snapshot.snapshot_id.as_str()) {
            // selected_stream_id_for_snapshot is expected to run first and
            // already reset selections; this branch keeps the helper safe to
            // call independently.
            self.snapshot_id = Some(snapshot.snapshot_id.clone());
            self.selected_stream_id = None;
            self.comparison_stream_id = None;
            self.selected_unit_id = None;
        }

        if self
            .selected_unit_id
            .as_deref()
            .is_some_and(|selected_unit| {
                !snapshot
                    .steps
                    .iter()
                    .any(|step| step.unit_id == selected_unit)
            })
        {
            self.selected_unit_id = None;
        }

        if self.selected_unit_id.is_none() {
            self.selected_unit_id = snapshot.steps.first().map(|step| step.unit_id.clone());
        }

        self.selected_unit_id.clone()
    }

    fn select_stream(&mut self, snapshot_id: &str, stream_id: impl Into<String>) {
        let stream_id = stream_id.into();
        self.snapshot_id = Some(snapshot_id.to_string());
        if self.comparison_stream_id.as_deref() == Some(stream_id.as_str()) {
            self.comparison_stream_id = None;
        }
        self.selected_stream_id = Some(stream_id);
    }

    fn select_comparison_stream(&mut self, snapshot_id: &str, stream_id: impl Into<String>) {
        self.snapshot_id = Some(snapshot_id.to_string());
        self.comparison_stream_id = Some(stream_id.into());
    }

    fn select_unit(&mut self, snapshot_id: &str, unit_id: impl Into<String>) {
        self.snapshot_id = Some(snapshot_id.to_string());
        self.selected_unit_id = Some(unit_id.into());
    }

    fn reset(&mut self) {
        self.snapshot_id = None;
        self.selected_stream_id = None;
        self.comparison_stream_id = None;
        self.selected_unit_id = None;
    }
}

impl CanvasViewportNavigationState {
    fn request_anchor(&mut self, anchor_label: impl Into<String>) -> String {
        let anchor_label = anchor_label.into();
        self.active_anchor = Some(CanvasViewportAnchorNavigation {
            anchor_label: anchor_label.clone(),
            pending_scroll: true,
        });
        anchor_label
    }

    fn request_for_command(
        &mut self,
        command_id: &str,
        focus: Option<&radishflow_studio::StudioGuiCanvasViewportFocusViewModel>,
    ) -> Option<String> {
        let Some(focus) = focus else {
            self.active_anchor = None;
            return None;
        };
        if focus.command_id != command_id {
            self.active_anchor = None;
            return None;
        }

        self.active_anchor = Some(CanvasViewportAnchorNavigation {
            anchor_label: focus.anchor_label.clone(),
            pending_scroll: true,
        });
        Some(focus.anchor_label.clone())
    }

    fn is_active_anchor(&self, anchor_label: &str) -> bool {
        self.active_anchor
            .as_ref()
            .map(|focus| focus.anchor_label == anchor_label)
            .unwrap_or(false)
    }

    fn take_pending_scroll_for_anchor(&mut self, anchor_label: &str) -> bool {
        let Some(active) = self.active_anchor.as_mut() else {
            return false;
        };
        if active.anchor_label == anchor_label && active.pending_scroll {
            active.pending_scroll = false;
            return true;
        }
        false
    }
}

#[cfg(test)]
impl CanvasObjectListFilter {
    fn from_filter_id(filter_id: &str) -> Option<Self> {
        match filter_id {
            "all" => Some(Self::All),
            "attention" => Some(Self::Attention),
            "units" => Some(Self::Units),
            "streams" => Some(Self::Streams),
            _ => None,
        }
    }

    fn filter_id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Attention => "attention",
            Self::Units => "units",
            Self::Streams => "streams",
        }
    }

    fn matches(self, item: &radishflow_studio::StudioGuiCanvasObjectListItemViewModel) -> bool {
        match self {
            Self::All => true,
            Self::Attention => !item.status_badges.is_empty(),
            Self::Units => item.kind_label == "Unit",
            Self::Streams => item.kind_label == "Stream",
        }
    }
}

impl CommandPaletteState {
    fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    fn open(&mut self) {
        self.background_target_captured = false;
        self.background_target = None;
        self.open = true;
        self.query.clear();
        self.selected_index = 0;
        self.focus_query_input = true;
        self.rows = CommandPaletteRows::default();
    }

    fn close(&mut self) {
        self.background_target_captured = false;
        self.background_target = None;
        self.open = false;
        self.query.clear();
        self.selected_index = 0;
        self.focus_query_input = false;
        self.rows = CommandPaletteRows::default();
    }

    fn sync_selection<T: PaletteSelectable>(&mut self, commands: &[T]) {
        let selected = normalized_palette_selection(commands, self.selected_index);
        self.select_with_keyboard(selected);
    }

    fn move_selection<T: PaletteSelectable>(&mut self, delta: isize, commands: &[T]) {
        let selected = moved_palette_selection(commands, self.selected_index, delta);
        self.select_with_keyboard(selected);
    }

    fn select_with_keyboard(&mut self, selected: usize) {
        if selected != self.selected_index {
            self.selected_index = selected;
            self.rows.reveal_selection();
        }
    }
}

impl ProjectOpenState {
    const MAX_RECENT_PROJECTS: usize = 8;

    fn from_path_and_recent(path: &std::path::Path, recent_projects: Vec<PathBuf>) -> Self {
        let mut state = Self {
            path_input: path.to_str().unwrap_or_default().to_owned(),
            recent_projects: Vec::new(),
            recent_case_tiles: Vec::new(),
            notice: None,
            pending_confirmation: None,
            pending_blank_project_confirmation: false,
            pending_authoring_blank_project: None,
            pending_save_as_overwrite: None,
            pending_close_window_confirmation: None,
            departure_checkpoint: None,
        };
        state.replace_recent_projects(recent_projects);
        state
    }

    fn replace_recent_projects(&mut self, recent_projects: Vec<PathBuf>) {
        self.recent_projects.clear();
        for project_path in recent_projects.into_iter().rev() {
            self.record_recent_project(project_path);
        }
    }

    fn entered_path(&self) -> Option<PathBuf> {
        let trimmed = self.path_input.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    fn record_recent_project(&mut self, project_path: PathBuf) {
        self.recent_projects
            .retain(|recent| !paths_match(recent, &project_path));
        self.recent_projects.insert(0, project_path);
        self.recent_projects.truncate(Self::MAX_RECENT_PROJECTS);
    }
}

impl ReadyAppState {
    fn current_project_path(&self) -> Option<&std::path::Path> {
        self.platform_host
            .modeling_inputs()
            .workspace
            .document_path
            .as_deref()
    }

    fn is_current_project_path(&self, path: &std::path::Path) -> bool {
        self.current_project_path()
            .is_some_and(|current| paths_match(current, path))
    }
}

fn paths_match(left: &std::path::Path, right: &std::path::Path) -> bool {
    left == right
        || left
            .canonicalize()
            .ok()
            .zip(right.canonicalize().ok())
            .map(|(left, right)| left == right)
            .unwrap_or(false)
}

impl eframe::App for RadishFlowStudioApp {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if input.viewport_id == egui::ViewportId::ROOT
            && let AppState::Ready(app) = &mut self.state
            && let Some(trace) = &mut app.pr76_auto.trace
        {
            trace.raw_input();
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let AppState::Ready(app) = &mut self.state {
            app.pr76_auto.finish_trace();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let panic_message = match &mut self.state {
            AppState::Failed(message) => {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.heading("RadishFlow Studio");
                    ui.separator();
                    ui.colored_label(egui::Color32::from_rgb(180, 40, 40), message);
                });
                None
            }
            AppState::Ready(app) => panic::catch_unwind(AssertUnwindSafe(|| app.update(ctx)))
                .err()
                .map(panic_payload_message),
        };

        if let Some(message) = panic_message {
            eprintln!("[radishflow-studio] fatal gui panic: {message}");
            self.state = AppState::Failed(format!(
                "GUI event failed with an internal panic. See stderr for details. {message}"
            ));
        }
    }
}

fn panic_payload_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_string();
    }
    "panic payload is not a string".to_string()
}
