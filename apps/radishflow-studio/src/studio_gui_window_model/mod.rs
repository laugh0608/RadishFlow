mod mixed;
mod result_navigation;
use std::collections::BTreeSet;

mod drop_preview;
mod result_inspector;
mod result_presentation;
pub use result_presentation::StudioGuiQuantityPresentationError;
use result_presentation::{
    ResultValuePresentation, solve_snapshot_model_from_ui, stream_result_numeric_summary,
    stream_result_reference_model_from_window_stream,
};
mod snapshot_export;
mod studio_main;
use crate::{
    EntitlementSessionHostRuntimeOutput, StudioExampleProjectModel, StudioGuiCanvasWidgetModel,
    StudioGuiCommandEntry, StudioGuiCommandGroup, StudioGuiCommandMenuNode,
    StudioGuiCommandRegistry, StudioGuiCommandSection, StudioGuiDiagnosticStreamSnapshot,
    StudioGuiFailureDiagnosticContextSnapshot, StudioGuiSnapshot, StudioGuiWindowAreaId,
    StudioGuiWindowDockRegion, StudioGuiWindowDropTarget, StudioGuiWindowDropTargetKind,
    StudioGuiWindowDropTargetQuery, StudioGuiWindowLayoutModel, StudioGuiWindowLayoutState,
    StudioGuiWorkspaceDocumentSnapshot, StudioWindowHostId, WorkspaceControlState,
};
use drop_preview::{build_drop_preview_overlay, changed_area_ids_for_preview};
pub use studio_main::{
    StudioGuiWindowHomeCaseTileModel, StudioGuiWindowHomeCaseTileSource,
    StudioGuiWindowHomeCaseTileStatus, StudioGuiWindowHomeModel, StudioGuiWindowHomePreviewModel,
    StudioGuiWindowModuleResultsModel, StudioGuiWindowModuleResultsState,
    StudioGuiWindowModuleSettingsModel, StudioGuiWindowModuleSettingsParameterSummaryModel,
    StudioGuiWindowModuleSettingsState, StudioGuiWindowPropertyComponentModel,
    StudioGuiWindowPropertyMetricModel, StudioGuiWindowPropertyPackageModel,
    StudioGuiWindowPropertyPageModel, StudioGuiWindowStatusSummaryMetricModel,
    StudioGuiWindowStatusSummaryModel,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowHeaderModel {
    pub title: &'static str,
    pub status_line: String,
    pub registered_window_count: usize,
    pub foreground_window_id: Option<StudioWindowHostId>,
    pub entitlement_timer_owner_window_id: Option<StudioWindowHostId>,
    pub has_parked_entitlement_timer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowCommandAreaModel {
    pub title: &'static str,
    pub command_list_sections: Vec<StudioGuiWindowCommandListSectionModel>,
    pub toolbar_sections: Vec<StudioGuiWindowToolbarSectionModel>,
    pub menu_tree: Vec<StudioGuiCommandMenuNode>,
    pub total_command_count: usize,
    pub enabled_command_count: usize,
    sections: Vec<StudioGuiCommandSection>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowCommandListSectionModel {
    pub title: &'static str,
    pub items: Vec<StudioGuiWindowCommandListItemModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowCommandListItemModel {
    pub command_id: String,
    pub enabled: bool,
    pub label: String,
    pub detail: String,
    pub menu_path_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowToolbarSectionModel {
    pub title: &'static str,
    pub items: Vec<StudioGuiWindowToolbarItemModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowToolbarItemModel {
    pub command_id: String,
    pub enabled: bool,
    pub label: String,
    pub hover_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowContextToolbarModel {
    pub title: &'static str,
    pub sections: Vec<StudioGuiWindowContextToolbarSectionModel>,
    pub status_items: Vec<StudioGuiWindowContextToolbarStatusModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowContextToolbarSectionModel {
    pub title: &'static str,
    pub items: Vec<StudioGuiWindowContextToolbarItemModel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioGuiWindowContextToolbarItemTarget {
    Command,
    FlowsheetModeling,
    ExecutionTrace,
    Convergence,
    Suggestions,
    Diagnostics,
    ModuleResults,
    ResultsTable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowContextToolbarItemModel {
    pub target: StudioGuiWindowContextToolbarItemTarget,
    pub command_id: Option<String>,
    pub enabled: bool,
    pub label: String,
    pub detail: String,
    pub status_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowContextToolbarStatusModel {
    pub label: &'static str,
    pub value: String,
    pub status_label: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowCommandPaletteItemModel {
    pub command_id: String,
    pub enabled: bool,
    pub label: String,
    pub detail: String,
    pub menu_path_text: String,
    pub hover_text: String,
}

impl StudioGuiWindowCommandAreaModel {
    fn filtered_commands(&self, query: &str) -> Vec<&StudioGuiCommandEntry> {
        self.sections
            .iter()
            .flat_map(|section| section.commands.iter())
            .filter(|command| command.matches_palette_query(query))
            .collect()
    }

    pub fn palette_items(&self, query: &str) -> Vec<StudioGuiWindowCommandPaletteItemModel> {
        self.filtered_commands(query)
            .into_iter()
            .map(|command| {
                let presentation = command.presentation();
                StudioGuiWindowCommandPaletteItemModel {
                    command_id: command.command_id.clone(),
                    enabled: command.enabled,
                    label: presentation.palette_label,
                    detail: command.detail.clone(),
                    menu_path_text: presentation.menu_path_text,
                    hover_text: presentation.hover_text,
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowCanvasAreaModel {
    pub title: &'static str,
    pub widget: StudioGuiCanvasWidgetModel,
    pub focused_suggestion_id: Option<String>,
    pub suggestion_count: usize,
    pub enabled_action_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowRuntimeAreaModel {
    pub result_review: crate::FlowResultReview,
    pub title: &'static str,
    pub workspace_document: StudioGuiWorkspaceDocumentSnapshot,
    pub example_projects: Vec<StudioExampleProjectModel>,
    pub control_state: WorkspaceControlState,
    pub run_panel: rf_ui::RunPanelWidgetModel,
    pub latest_solve_snapshot: Option<StudioGuiWindowSolveSnapshotModel>,
    pub stale_solve_snapshot: Option<StudioGuiWindowStaleSolveSnapshotModel>,
    pub latest_failure: Option<StudioGuiWindowFailureResultModel>,
    pub active_inspector_target: Option<StudioGuiWindowInspectorTargetModel>,
    pub active_inspector_detail: Option<StudioGuiWindowInspectorTargetDetailModel>,
    pub entitlement_host: Option<EntitlementSessionHostRuntimeOutput>,
    pub platform_notice: Option<rf_ui::RunPanelNotice>,
    pub platform_timer_lines: Vec<String>,
    pub gui_activity_lines: Vec<String>,
    pub log_entries: Vec<rf_ui::AppLogEntry>,
    pub latest_log_entry: Option<rf_ui::AppLogEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultExecutionLocation {
    Step(usize),
    Block(usize),
    EquationVerification,
    RecycleVerification,
    NotRun,
}
impl std::fmt::Display for ResultExecutionLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Step(i) => write!(f, "#{i}"),
            Self::Block(i) => write!(f, "Block #{}", i + 1),
            Self::NotRun => f.write_str("Not run"),
            Self::EquationVerification => f.write_str("EO verification"),
            Self::RecycleVerification => f.write_str("Recycle verification"),
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowPartitionedModel {
    pub result: std::sync::Arc<rf_solver::partitioned::PartitionedSolveResult>,
    pub units: Vec<StudioGuiWindowUnitExecutionResultModel>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowSimultaneousModel {
    pub result: std::sync::Arc<rf_solver::simultaneous::ModularResult>,
    pub units: Vec<StudioGuiWindowUnitExecutionResultModel>,
    pub evidence_lines: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowEquationModel {
    pub evidence_lines: Vec<String>,
    pub result: std::sync::Arc<rf_solver::equation_oriented::EquationResult>,
    pub units: Vec<StudioGuiWindowUnitExecutionResultModel>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowSolveSnapshotModel {
    stream_ports: std::collections::BTreeMap<String, StreamComparisonPorts>,
    sensible_energy: Option<snapshot_export::SensibleEnergyEvidence>,
    pub mixed: Option<mixed::StudioGuiWindowMixedModel>,
    pub equation_oriented: Option<StudioGuiWindowEquationModel>,
    pub simultaneous: Option<StudioGuiWindowSimultaneousModel>,
    pub partitioned: Option<StudioGuiWindowPartitionedModel>,
    pub single_phase_recycle_units: Option<Vec<StudioGuiWindowUnitExecutionResultModel>>,
    pub origin: Option<rf_ui::result_query::FlowResultOrigin>,
    pub result_guard: Option<crate::FlowResultGuard>,
    pub snapshot_id: String,
    pub sequence: u64,
    pub document_revision: u64,
    pub status_label: &'static str,
    pub summary: String,
    pub diagnostic_count: usize,
    pub step_count: usize,
    pub stream_count: usize,
    pub review_summary: StudioGuiWindowResultReviewSummaryModel,
    pub display_units: rf_types::units::DisplayUnitSet,
    pub presentation_errors: Vec<StudioGuiQuantityPresentationError>,
    pub streams: Vec<StudioGuiWindowStreamResultModel>,
    pub steps: Vec<StudioGuiWindowSolveStepModel>,
    pub diagnostics: Vec<StudioGuiWindowDiagnosticModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowStaleSolveSnapshotModel {
    pub snapshot_id: String,
    pub sequence: u64,
    pub snapshot_document_revision: u64,
    pub current_document_revision: u64,
    pub title: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowResultReviewSummaryModel {
    pub status_label: &'static str,
    pub diagnostic_count: usize,
    pub source_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub intermediate_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub terminal_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub unit_results: Vec<StudioGuiWindowResultReviewUnitModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowResultReviewUnitModel {
    pub unit_id: String,
    pub location: ResultExecutionLocation,
    pub status_label: &'static str,
    pub summary: String,
    pub consumed_stream_ids: Vec<String>,
    pub produced_stream_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowFailureResultModel {
    pub status_label: &'static str,
    pub title: String,
    pub message: String,
    pub diagnostic_detail: Option<StudioGuiWindowFailureDiagnosticDetailModel>,
    pub recovery_title: Option<&'static str>,
    pub recovery_detail: Option<&'static str>,
    pub recovery_action: Option<StudioGuiWindowCommandActionModel>,
    pub recovery_target: Option<StudioGuiWindowInspectorTargetModel>,
    pub diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
    pub latest_log_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowFailureDiagnosticDetailModel {
    pub document_revision: u64,
    pub severity_label: &'static str,
    pub primary_code: Option<String>,
    pub diagnostic_count: usize,
    pub related_units: Vec<StudioGuiWindowInspectorTargetModel>,
    pub related_streams: Vec<StudioGuiWindowInspectorTargetModel>,
    pub related_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub related_ports: Vec<StudioGuiWindowFailureDiagnosticPortTargetModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowFailureDiagnosticPortTargetModel {
    pub unit_id: String,
    pub port_name: String,
    pub summary: String,
    pub unit_action: StudioGuiWindowCommandActionModel,
    pub stream_result: Option<StudioGuiWindowStreamResultReferenceModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowCommandActionModel {
    pub result_guard: Option<crate::FlowResultGuard>,
    pub label: String,
    pub hover_text: String,
    pub command_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorConnectionActionModel {
    pub label: String,
    pub hover_text: String,
    pub command_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorTargetModel {
    pub kind_label: &'static str,
    pub target_id: String,
    pub summary: String,
    pub command_id: String,
    pub action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowDiagnosticTargetActionModel {
    pub source_label: &'static str,
    pub target_label: &'static str,
    pub summary: String,
    pub action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowInspectorTargetDetailModel {
    pub target: StudioGuiWindowInspectorTargetModel,
    pub title: String,
    pub summary_rows: Vec<StudioGuiWindowInspectorTargetSummaryRowModel>,
    pub property_fields: Vec<StudioGuiWindowInspectorTargetFieldModel>,
    pub property_notices: Vec<StudioGuiWindowInspectorPropertyNoticeModel>,
    pub property_composition_summary: Option<StudioGuiWindowInspectorCompositionSummaryModel>,
    pub property_batch_commit_command_id: Option<String>,
    pub property_batch_discard_command_id: Option<String>,
    pub property_composition_normalize_command_id: Option<String>,
    pub property_composition_component_actions:
        Vec<StudioGuiWindowInspectorCompositionComponentActionModel>,
    pub connection_actions: Vec<StudioGuiWindowInspectorConnectionActionModel>,
    pub unit_ports: Vec<StudioGuiWindowInspectorTargetPortModel>,
    pub latest_unit_result: Option<StudioGuiWindowUnitExecutionResultModel>,
    pub stream_result_status: Option<rf_ui::result_query::ResultStatus>,
    pub latest_stream_result: Option<StudioGuiWindowStreamResultModel>,
    pub related_steps: Vec<StudioGuiWindowSolveStepModel>,
    pub related_diagnostics: Vec<StudioGuiWindowDiagnosticModel>,
    pub diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorTargetSummaryRowModel {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorTargetFieldModel {
    pub numeric: Option<Result<rf_ui::NumericFieldPresentation, String>>,
    pub key: String,
    pub label: String,
    pub constraint_text: Option<String>,
    pub value_kind_label: &'static str,
    pub original_value: String,
    pub current_value: String,
    pub status_label: &'static str,
    pub is_dirty: bool,
    pub draft_update_command_id: String,
    pub commit_command_id: Option<String>,
    pub discard_command_id: Option<String>,
    pub remove_command_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorPropertyNoticeModel {
    pub status_label: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorCompositionSummaryModel {
    pub current_sum_text: String,
    pub normalized_preview_text: String,
    pub status_label: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorCompositionComponentActionModel {
    pub component_id: String,
    pub component_name: String,
    pub action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowInspectorTargetPortModel {
    pub name: String,
    pub direction: String,
    pub kind: String,
    pub stream_id: Option<String>,
    pub stream_action: Option<StudioGuiWindowCommandActionModel>,
    pub attention_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowUnitExecutionResultModel {
    pub unit_id: String,
    pub location: ResultExecutionLocation,
    pub status_label: &'static str,
    pub summary: String,
    pub consumed_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub consumed_stream_actions: Vec<StudioGuiWindowCommandActionModel>,
    pub produced_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub produced_stream_actions: Vec<StudioGuiWindowCommandActionModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowStreamResultReferenceModel {
    pub stream_id: String,
    pub summary: String,
    pub focus_action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowStreamResultModel {
    pub result_guard: Option<crate::FlowResultGuard>,
    pub stream_id: String,
    pub label: String,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub molar_enthalpy_j_per_mol: Option<f64>,
    pub temperature_text: String,
    pub pressure_text: String,
    pub molar_flow_text: String,
    pub molar_enthalpy_text: Option<String>,
    pub bubble_dew_window: Option<StudioGuiWindowBubbleDewWindowModel>,
    pub summary_rows: Vec<StudioGuiWindowStreamSummaryRowModel>,
    pub composition_rows: Vec<StudioGuiWindowCompositionResultModel>,
    pub phase_rows: Vec<StudioGuiWindowPhaseResultModel>,
    pub composition_text: String,
    pub phase_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowBubbleDewWindowModel {
    pub phase_region: String,
    pub bubble_pressure_pa: f64,
    pub dew_pressure_pa: f64,
    pub bubble_temperature_k: f64,
    pub dew_temperature_k: f64,
    pub bubble_pressure_text: String,
    pub dew_pressure_text: String,
    pub bubble_temperature_text: String,
    pub dew_temperature_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowStreamSummaryRowModel {
    pub label: &'static str,
    pub detail_label: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowCompositionResultModel {
    pub component_id: String,
    pub fraction: f64,
    pub fraction_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowPhaseResultModel {
    pub label: String,
    pub phase_fraction: f64,
    pub phase_fraction_text: String,
    pub molar_flow_mol_s: f64,
    pub molar_flow_text: String,
    pub composition_text: String,
    pub molar_enthalpy_j_per_mol: Option<f64>,
    pub molar_enthalpy_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowSolveStepModel {
    pub index: usize,
    pub unit_id: String,
    pub summary: String,
    pub execution_status_label: &'static str,
    pub consumed_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub consumed_stream_actions: Vec<StudioGuiWindowCommandActionModel>,
    pub unit_action: StudioGuiWindowCommandActionModel,
    pub produced_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub produced_stream_actions: Vec<StudioGuiWindowCommandActionModel>,
    pub diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
}

impl StudioGuiWindowSolveStepModel {
    fn consumed_stream_ids(&self) -> impl Iterator<Item = &str> {
        self.consumed_stream_results
            .iter()
            .map(|stream| stream.stream_id.as_str())
    }

    fn produced_stream_ids(&self) -> impl Iterator<Item = &str> {
        self.produced_stream_results
            .iter()
            .map(|stream| stream.stream_id.as_str())
    }

    fn has_related_stream_id(&self, stream_id: &str) -> bool {
        self.consumed_stream_ids()
            .chain(self.produced_stream_ids())
            .any(|candidate| candidate == stream_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowDiagnosticModel {
    pub severity_label: &'static str,
    pub code: String,
    pub message: String,
    pub related_unit_ids: Vec<String>,
    pub related_stream_ids: Vec<String>,
    pub related_stream_results: Vec<StudioGuiWindowStreamResultReferenceModel>,
    pub target_candidates: Vec<StudioGuiWindowInspectorTargetModel>,
    pub diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
    pub related_units_text: Option<String>,
    pub related_streams_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowResultInspectorModel {
    pub snapshot_id: String,
    pub selected_stream_id: Option<String>,
    pub selected_stream: Option<StudioGuiWindowStreamResultModel>,
    pub comparison_stream_id: Option<String>,
    pub comparison_stream: Option<StudioGuiWindowStreamResultModel>,
    pub stream_options: Vec<StudioGuiWindowResultInspectorStreamOptionModel>,
    pub comparison_options: Vec<StudioGuiWindowResultInspectorStreamOptionModel>,
    pub comparison: Option<StudioGuiWindowResultInspectorComparisonModel>,
    pub related_steps: Vec<StudioGuiWindowSolveStepModel>,
    pub related_diagnostics: Vec<StudioGuiWindowDiagnosticModel>,
    pub diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
    pub has_stale_selection: bool,
    pub has_stale_comparison: bool,
    pub unit_options: Vec<StudioGuiWindowResultInspectorUnitOptionModel>,
    pub selected_unit_id: Option<String>,
    pub selected_unit: Option<StudioGuiWindowUnitExecutionResultModel>,
    pub unit_related_steps: Vec<StudioGuiWindowSolveStepModel>,
    pub unit_related_diagnostics: Vec<StudioGuiWindowDiagnosticModel>,
    pub unit_diagnostic_actions: Vec<StudioGuiWindowDiagnosticTargetActionModel>,
    pub has_stale_unit_selection: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowResultInspectorStreamOptionModel {
    pub stream_id: String,
    pub label: String,
    pub summary: String,
    pub is_selected: bool,
    pub focus_action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowResultInspectorUnitOptionModel {
    pub unit_id: String,
    pub status_label: &'static str,
    pub location: ResultExecutionLocation,
    pub summary: String,
    pub is_selected: bool,
    pub focus_action: StudioGuiWindowCommandActionModel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamComparisonPorts {
    pub source: Option<String>,
    pub sinks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowResultInspectorComparisonModel {
    pub base_label: String,
    pub compared_label: String,
    pub base_ports: StreamComparisonPorts,
    pub compared_ports: StreamComparisonPorts,
    pub base_stream_id: String,
    pub compared_stream_id: String,
    pub base_stream_focus_action: StudioGuiWindowCommandActionModel,
    pub compared_stream_focus_action: StudioGuiWindowCommandActionModel,
    pub summary_rows: Vec<StudioGuiWindowResultInspectorComparisonRowModel>,
    pub composition_rows: Vec<StudioGuiWindowResultInspectorCompositionComparisonRowModel>,
    pub phase_rows: Vec<StudioGuiWindowResultInspectorPhaseComparisonRowModel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowResultInspectorComparisonRowModel {
    pub label: &'static str,
    pub detail_label: &'static str,
    pub base_value: String,
    pub compared_value: String,
    pub delta_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowResultInspectorCompositionComparisonRowModel {
    pub component_id: String,
    pub base_fraction_text: String,
    pub compared_fraction_text: String,
    pub delta_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowResultInspectorPhaseComparisonRowModel {
    pub phase_label: String,
    pub base_fraction_text: String,
    pub compared_fraction_text: String,
    pub fraction_delta_text: String,
    pub base_molar_flow_text: String,
    pub compared_molar_flow_text: String,
    pub molar_flow_delta_text: String,
    pub base_molar_enthalpy_text: String,
    pub compared_molar_enthalpy_text: String,
    pub molar_enthalpy_delta_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowDropPreviewState {
    pub query: StudioGuiWindowDropTargetQuery,
    pub drop_target: StudioGuiWindowDropTarget,
    pub preview_layout_state: StudioGuiWindowLayoutState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowDropPreviewOverlayModel {
    pub drag_area_id: StudioGuiWindowAreaId,
    pub kind: StudioGuiWindowDropTargetKind,
    pub target_dock_region: StudioGuiWindowDockRegion,
    pub target_stack_group: u8,
    pub target_group_index: usize,
    pub target_tab_index: usize,
    pub target_stack_area_ids: Vec<StudioGuiWindowAreaId>,
    pub target_stack_active_area_id: StudioGuiWindowAreaId,
    pub highlighted_area_ids: Vec<StudioGuiWindowAreaId>,
    pub anchor_area_id: Option<StudioGuiWindowAreaId>,
    pub creates_new_stack: bool,
    pub merges_into_existing_stack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioGuiWindowDropPreviewModel {
    pub query: StudioGuiWindowDropTargetQuery,
    pub drop_target: StudioGuiWindowDropTarget,
    pub overlay: StudioGuiWindowDropPreviewOverlayModel,
    pub preview_layout_state: StudioGuiWindowLayoutState,
    pub preview_layout: StudioGuiWindowLayoutModel,
    pub changed_area_ids: Vec<StudioGuiWindowAreaId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioGuiWindowModel {
    pub header: StudioGuiWindowHeaderModel,
    pub commands: StudioGuiWindowCommandAreaModel,
    pub home: StudioGuiWindowHomeModel,
    pub property_page: StudioGuiWindowPropertyPageModel,
    pub module_settings: StudioGuiWindowModuleSettingsModel,
    pub module_results: StudioGuiWindowModuleResultsModel,
    pub property_context_toolbar: StudioGuiWindowContextToolbarModel,
    pub flowsheet_context_toolbar: StudioGuiWindowContextToolbarModel,
    pub run_context_toolbar: StudioGuiWindowContextToolbarModel,
    pub result_context_toolbar: StudioGuiWindowContextToolbarModel,
    pub canvas: StudioGuiWindowCanvasAreaModel,
    pub runtime: StudioGuiWindowRuntimeAreaModel,
    pub status_summary: StudioGuiWindowStatusSummaryModel,
    pub layout_state: StudioGuiWindowLayoutState,
    pub drop_preview: Option<StudioGuiWindowDropPreviewModel>,
}

impl StudioGuiWindowModel {
    pub fn from_snapshot(snapshot: &StudioGuiSnapshot) -> Self {
        Self::from_snapshot_for_window(snapshot, None)
    }

    pub fn from_snapshot_for_window(
        snapshot: &StudioGuiSnapshot,
        window_id: Option<StudioWindowHostId>,
    ) -> Self {
        let derived_layout_state =
            StudioGuiWindowLayoutState::from_snapshot_for_window(snapshot, window_id);
        let layout_state =
            if snapshot.layout_state.scope.layout_key == derived_layout_state.scope.layout_key {
                snapshot.layout_state.clone()
            } else {
                derived_layout_state
            };
        let drop_preview_state = snapshot
            .window_drop_previews
            .get(&layout_state.scope.layout_key)
            .cloned()
            .or_else(|| {
                layout_state
                    .scope
                    .legacy_layout_key()
                    .as_ref()
                    .and_then(|layout_key| snapshot.window_drop_previews.get(layout_key))
                    .cloned()
            });
        let runtime = runtime_from_snapshot(snapshot);
        let commands = commands_from_registry(&snapshot.command_registry);
        let home = StudioGuiWindowHomeModel::from_runtime(&runtime);
        let property_page = StudioGuiWindowPropertyPageModel::from_runtime(&runtime);
        let module_settings = StudioGuiWindowModuleSettingsModel::from_runtime(&runtime);
        let module_results = StudioGuiWindowModuleResultsModel::from_runtime(&runtime);
        let canvas = canvas_from_snapshot(snapshot);
        let status_summary = StudioGuiWindowStatusSummaryModel::from_runtime(&runtime);
        let property_context_toolbar =
            StudioGuiWindowContextToolbarModel::from_property_page(&property_page);
        let flowsheet_context_toolbar = StudioGuiWindowContextToolbarModel::from_flowsheet_sources(
            &commands,
            &module_results,
            &runtime,
            &status_summary,
        );
        let run_context_toolbar = StudioGuiWindowContextToolbarModel::from_run_sources(
            &commands,
            &runtime,
            &canvas,
            &status_summary,
        );
        let result_context_toolbar = StudioGuiWindowContextToolbarModel::from_result_sources(
            &commands,
            &module_results,
            &runtime,
            &status_summary,
        );
        let mut window = Self {
            header: header_from_snapshot(snapshot),
            commands,
            home,
            property_page,
            module_settings,
            module_results,
            property_context_toolbar,
            flowsheet_context_toolbar,
            run_context_toolbar,
            result_context_toolbar,
            canvas,
            status_summary,
            runtime,
            layout_state,
            drop_preview: None,
        };
        window.drop_preview = drop_preview_state.map(|preview| {
            let preview_layout = StudioGuiWindowLayoutModel::from_window_model_with_layout_state(
                &window,
                &preview.preview_layout_state,
            );
            StudioGuiWindowDropPreviewModel {
                query: preview.query,
                overlay: build_drop_preview_overlay(&preview_layout, &preview.drop_target),
                drop_target: preview.drop_target,
                changed_area_ids: changed_area_ids_for_preview(
                    &window.layout_state,
                    &preview.preview_layout_state,
                ),
                preview_layout_state: preview.preview_layout_state,
                preview_layout,
            }
        });
        window
    }

    pub fn with_layout_state(&self, layout_state: StudioGuiWindowLayoutState) -> Self {
        let mut window = self.clone();
        window.layout_state = layout_state;
        window.drop_preview = None;
        window
    }
}

impl StudioGuiSnapshot {
    pub fn window_model(&self) -> StudioGuiWindowModel {
        StudioGuiWindowModel::from_snapshot(self)
    }

    pub fn window_model_for_window(
        &self,
        window_id: Option<StudioWindowHostId>,
    ) -> StudioGuiWindowModel {
        StudioGuiWindowModel::from_snapshot_for_window(self, window_id)
    }
}

fn header_from_snapshot(snapshot: &StudioGuiSnapshot) -> StudioGuiWindowHeaderModel {
    let state = &snapshot.app_host_state;
    let registered_window_count = state.registered_windows.len();
    let foreground_window_id = state.foreground_window_id;
    let entitlement_timer_owner_window_id = state.entitlement_timer_owner_window_id();
    let has_parked_entitlement_timer = state.parked_entitlement_timer().is_some();
    let status_line = [
        format!("registered windows: {registered_window_count}"),
        foreground_window_id
            .map(|window_id| format!("foreground: #{window_id}"))
            .unwrap_or_else(|| "foreground: none".to_string()),
        match entitlement_timer_owner_window_id {
            Some(window_id) => format!("timer owner: #{window_id}"),
            None if has_parked_entitlement_timer => "timer owner: parked".to_string(),
            None => "timer owner: none".to_string(),
        },
    ]
    .join(" | ");

    StudioGuiWindowHeaderModel {
        title: "RadishFlow Studio",
        status_line,
        registered_window_count,
        foreground_window_id,
        entitlement_timer_owner_window_id,
        has_parked_entitlement_timer,
    }
}

fn commands_from_registry(registry: &StudioGuiCommandRegistry) -> StudioGuiWindowCommandAreaModel {
    let total_command_count = registry
        .sections
        .iter()
        .map(|section| section.commands.len())
        .sum();
    let enabled_command_count = registry
        .sections
        .iter()
        .flat_map(|section| section.commands.iter())
        .filter(|command| command.enabled)
        .count();

    StudioGuiWindowCommandAreaModel {
        title: "Commands",
        sections: registry.sections.clone(),
        command_list_sections: command_list_sections_from_sections(&registry.sections),
        toolbar_sections: toolbar_sections_from_sections(&registry.sections),
        menu_tree: registry.menu_tree(),
        total_command_count,
        enabled_command_count,
    }
}

fn command_list_sections_from_sections(
    sections: &[StudioGuiCommandSection],
) -> Vec<StudioGuiWindowCommandListSectionModel> {
    sections
        .iter()
        .filter_map(|section| {
            let items = section
                .commands
                .iter()
                .map(|command| {
                    let presentation = command.presentation();
                    StudioGuiWindowCommandListItemModel {
                        command_id: command.command_id.clone(),
                        enabled: command.enabled,
                        label: presentation.label_with_shortcut,
                        detail: command.detail.clone(),
                        menu_path_text: presentation.menu_path_text,
                    }
                })
                .collect::<Vec<_>>();
            if items.is_empty() {
                None
            } else {
                Some(StudioGuiWindowCommandListSectionModel {
                    title: section.title,
                    items,
                })
            }
        })
        .collect()
}

fn toolbar_sections_from_sections(
    sections: &[StudioGuiCommandSection],
) -> Vec<StudioGuiWindowToolbarSectionModel> {
    sections
        .iter()
        .filter_map(|section| {
            let items = section
                .commands
                .iter()
                .map(|command| {
                    let presentation = command.presentation();
                    StudioGuiWindowToolbarItemModel {
                        command_id: command.command_id.clone(),
                        enabled: command.enabled,
                        label: presentation.label,
                        hover_text: presentation.hover_text,
                    }
                })
                .collect::<Vec<_>>();
            if items.is_empty() {
                None
            } else {
                Some(StudioGuiWindowToolbarSectionModel {
                    title: section.title,
                    items,
                })
            }
        })
        .collect()
}

impl StudioGuiWindowContextToolbarModel {
    fn from_flowsheet_sources(
        commands: &StudioGuiWindowCommandAreaModel,
        module_results: &StudioGuiWindowModuleResultsModel,
        runtime: &StudioGuiWindowRuntimeAreaModel,
        status_summary: &StudioGuiWindowStatusSummaryModel,
    ) -> Self {
        let canvas_items =
            context_command_items(commands, StudioGuiCommandGroup::Canvas, |entry| {
                matches!(
                    entry.command_id.as_str(),
                    "canvas.accept_focused"
                        | "canvas.reject_focused"
                        | "canvas.focus_next"
                        | "canvas.focus_previous"
                        | "canvas.cancel_pending_edit"
                )
            });
        let run_items = context_command_items(commands, StudioGuiCommandGroup::RunPanel, |entry| {
            matches!(
                entry.command_id.as_str(),
                "run_panel.run_manual"
                    | "run_panel.resume_workspace"
                    | "run_panel.set_hold"
                    | "run_panel.set_active"
            )
        });
        let review_items = vec![
            StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::ModuleResults,
                command_id: None,
                enabled: true,
                label: "Module Results".to_string(),
                detail: module_results.detail.clone(),
                status_label: Some(module_results.state_label.to_string()),
            },
            StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::ResultsTable,
                command_id: None,
                enabled: true,
                label: "Results Table".to_string(),
                detail: results_table_context_detail(runtime),
                status_label: Some(results_table_context_status_label(runtime).to_string()),
            },
        ];

        let mut sections = Vec::new();
        push_context_toolbar_section(&mut sections, "Canvas", canvas_items);
        push_context_toolbar_section(&mut sections, "Run", run_items);
        push_context_toolbar_section(&mut sections, "Review", review_items);

        Self {
            title: "Flowsheet Context",
            sections,
            status_items: context_status_items(status_summary),
        }
    }

    fn from_property_page(property_page: &StudioGuiWindowPropertyPageModel) -> Self {
        let package_items = property_page
            .package_choices
            .iter()
            .filter(|choice| choice.enabled && !choice.selected)
            .map(|choice| StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::Command,
                command_id: Some(choice.command_id.clone()),
                enabled: choice.enabled,
                label: choice.label.clone(),
                detail: choice.detail.clone(),
                status_label: Some("Available".to_string()),
            })
            .collect::<Vec<_>>();
        let component_items = property_page
            .component_choices
            .iter()
            .filter_map(property_component_context_toolbar_item)
            .collect::<Vec<_>>();
        let modeling_items = vec![StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::FlowsheetModeling,
            command_id: None,
            enabled: property_page.flowsheet_modeling_enabled,
            label: "Enter Flowsheet Modeling".to_string(),
            detail: property_page.flowsheet_modeling_detail.clone(),
            status_label: Some(property_page.flowsheet_modeling_status_label.to_string()),
        }];

        let mut sections = Vec::new();
        push_context_toolbar_section(&mut sections, "Package", package_items);
        push_context_toolbar_section(&mut sections, "Components", component_items);
        push_context_toolbar_section(&mut sections, "Modeling", modeling_items);

        Self {
            title: "Property Context",
            sections,
            status_items: property_context_status_items(property_page),
        }
    }

    fn from_run_sources(
        commands: &StudioGuiWindowCommandAreaModel,
        runtime: &StudioGuiWindowRuntimeAreaModel,
        canvas: &StudioGuiWindowCanvasAreaModel,
        status_summary: &StudioGuiWindowStatusSummaryModel,
    ) -> Self {
        let control_items =
            context_command_items(commands, StudioGuiCommandGroup::RunPanel, |entry| {
                matches!(
                    entry.command_id.as_str(),
                    "run_panel.run_manual"
                        | "run_panel.resume_workspace"
                        | "run_panel.set_hold"
                        | "run_panel.set_active"
                )
            });
        let recovery_items =
            context_command_items(commands, StudioGuiCommandGroup::Recovery, |entry| {
                entry.command_id == "run_panel.recover_failure"
            });
        let monitor_items = run_context_monitor_items(runtime, canvas, status_summary);

        let mut sections = Vec::new();
        push_context_toolbar_section(&mut sections, "Control", control_items);
        push_context_toolbar_section(&mut sections, "Recovery", recovery_items);
        push_context_toolbar_section(&mut sections, "Monitor", monitor_items);

        Self {
            title: "Run Context",
            sections,
            status_items: run_context_status_items(runtime, status_summary),
        }
    }

    fn from_result_sources(
        commands: &StudioGuiWindowCommandAreaModel,
        module_results: &StudioGuiWindowModuleResultsModel,
        runtime: &StudioGuiWindowRuntimeAreaModel,
        status_summary: &StudioGuiWindowStatusSummaryModel,
    ) -> Self {
        let review_items = result_context_review_items(module_results, runtime);
        let focus_items = result_context_focus_items(commands);

        let mut sections = Vec::new();
        push_context_toolbar_section(&mut sections, "Review", review_items);
        push_context_toolbar_section(&mut sections, "Focus", focus_items);

        Self {
            title: "Result Context",
            sections,
            status_items: result_context_status_items(runtime, status_summary),
        }
    }
}

fn property_component_context_toolbar_item(
    component: &StudioGuiWindowPropertyComponentModel,
) -> Option<StudioGuiWindowContextToolbarItemModel> {
    if component.selected {
        return component
            .remove_enabled
            .then(|| StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::Command,
                command_id: Some(component.remove_command_id.clone()),
                enabled: component.remove_enabled,
                label: format!("Remove {}", component.name),
                detail: component.remove_detail.clone(),
                status_label: Some("Selected".to_string()),
            });
    }

    Some(StudioGuiWindowContextToolbarItemModel {
        target: StudioGuiWindowContextToolbarItemTarget::Command,
        command_id: Some(component.select_command_id.clone()),
        enabled: true,
        label: format!("Select {}", component.name),
        detail: component.component_id.clone(),
        status_label: Some("Available".to_string()),
    })
}

fn property_context_status_items(
    property_page: &StudioGuiWindowPropertyPageModel,
) -> Vec<StudioGuiWindowContextToolbarStatusModel> {
    vec![
        StudioGuiWindowContextToolbarStatusModel {
            label: "Package",
            value: property_context_selected_package_label(property_page),
            status_label: property_page.package_status_label.to_string(),
            detail: "Property package selection stored in the flowsheet document.".to_string(),
        },
        StudioGuiWindowContextToolbarStatusModel {
            label: "Components",
            value: property_page.selected_component_count.to_string(),
            status_label: if property_page.selected_component_count > 0 {
                "Selected".to_string()
            } else {
                "Unselected".to_string()
            },
            detail: "Project component selection stored in the flowsheet document.".to_string(),
        },
        StudioGuiWindowContextToolbarStatusModel {
            label: "Modeling",
            value: if property_page.flowsheet_modeling_enabled {
                "Flowsheet".to_string()
            } else {
                "Property".to_string()
            },
            status_label: property_page.flowsheet_modeling_status_label.to_string(),
            detail: property_page.flowsheet_modeling_detail.clone(),
        },
        StudioGuiWindowContextToolbarStatusModel {
            label: "Source",
            value: "Built-in".to_string(),
            status_label: "Available".to_string(),
            detail: "MVP scope only exposes controlled built-in property assets.".to_string(),
        },
    ]
}

fn property_context_selected_package_label(
    property_page: &StudioGuiWindowPropertyPageModel,
) -> String {
    property_page
        .package_choices
        .iter()
        .find(|choice| choice.selected)
        .map(|choice| choice.label.clone())
        .or_else(|| property_page.selected_package_id.clone())
        .unwrap_or_else(|| "Unselected".to_string())
}

fn run_context_monitor_items(
    runtime: &StudioGuiWindowRuntimeAreaModel,
    canvas: &StudioGuiWindowCanvasAreaModel,
    status_summary: &StudioGuiWindowStatusSummaryModel,
) -> Vec<StudioGuiWindowContextToolbarItemModel> {
    let convergence = status_summary_metric(status_summary, "Convergence");
    let diagnostics = status_summary_metric(status_summary, "Diagnostics");
    vec![
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::ExecutionTrace,
            command_id: None,
            enabled: true,
            label: "Execution trace".to_string(),
            detail: runtime
                .run_panel
                .view()
                .latest_log_message
                .clone()
                .unwrap_or_else(|| "Review completed flowsheet execution.".to_string()),
            status_label: Some(if runtime.latest_log_entry.is_some() {
                "Available".to_string()
            } else {
                "None".to_string()
            }),
        },
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::Convergence,
            command_id: None,
            enabled: true,
            label: "Convergence".to_string(),
            detail: convergence
                .map(|metric| metric.detail.clone())
                .unwrap_or_else(|| "Open the bottom convergence summary.".to_string()),
            status_label: convergence.map(|metric| metric.status_label.clone()),
        },
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::Suggestions,
            command_id: None,
            enabled: true,
            label: "Suggestions".to_string(),
            detail: format!(
                "{} canvas suggestion(s) are available from the current canvas presentation.",
                canvas.suggestion_count
            ),
            status_label: Some(if canvas.suggestion_count > 0 {
                "Available".to_string()
            } else {
                "None".to_string()
            }),
        },
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::Diagnostics,
            command_id: None,
            enabled: true,
            label: "Diagnostics".to_string(),
            detail: diagnostics
                .map(|metric| metric.detail.clone())
                .unwrap_or_else(|| "Open the bottom diagnostics view.".to_string()),
            status_label: diagnostics.map(|metric| metric.status_label.clone()),
        },
    ]
}

fn run_context_status_items(
    runtime: &StudioGuiWindowRuntimeAreaModel,
    status_summary: &StudioGuiWindowStatusSummaryModel,
) -> Vec<StudioGuiWindowContextToolbarStatusModel> {
    let run_panel_view = runtime.run_panel.view();
    let mut items = vec![StudioGuiWindowContextToolbarStatusModel {
        label: "Mode",
        value: run_panel_view.mode_label.to_string(),
        status_label: run_panel_view.mode_label.to_string(),
        detail: "Simulation mode from the formal Run Panel state.".to_string(),
    }];
    items.extend(
        status_summary
            .metrics
            .iter()
            .filter(|metric| {
                matches!(
                    metric.label,
                    "Run" | "Convergence" | "Steps" | "Blocks" | "Diagnostics"
                )
            })
            .map(|metric| StudioGuiWindowContextToolbarStatusModel {
                label: metric.label,
                value: metric.value.clone(),
                status_label: metric.status_label.clone(),
                detail: metric.detail.clone(),
            }),
    );
    if let Some(pending) = run_panel_view.pending_label {
        items.push(StudioGuiWindowContextToolbarStatusModel {
            label: "Pending",
            value: pending.to_string(),
            status_label: pending.to_string(),
            detail: "Pending reason from the formal Run Panel state.".to_string(),
        });
    }
    items.push(StudioGuiWindowContextToolbarStatusModel {
        label: "Snapshot",
        value: status_summary.snapshot_consistency_label.to_string(),
        status_label: status_summary.snapshot_consistency_label.to_string(),
        detail: status_summary.snapshot_consistency_detail.clone(),
    });
    items
}

fn result_context_review_items(
    module_results: &StudioGuiWindowModuleResultsModel,
    runtime: &StudioGuiWindowRuntimeAreaModel,
) -> Vec<StudioGuiWindowContextToolbarItemModel> {
    vec![
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::ModuleResults,
            command_id: None,
            enabled: true,
            label: "Module Results".to_string(),
            detail: module_results.detail.clone(),
            status_label: Some(module_results.state_label.to_string()),
        },
        StudioGuiWindowContextToolbarItemModel {
            target: StudioGuiWindowContextToolbarItemTarget::ResultsTable,
            command_id: None,
            enabled: true,
            label: "Results Table".to_string(),
            detail: results_table_context_detail(runtime),
            status_label: Some(results_table_context_status_label(runtime).to_string()),
        },
    ]
}

fn result_context_focus_items(
    commands: &StudioGuiWindowCommandAreaModel,
) -> Vec<StudioGuiWindowContextToolbarItemModel> {
    commands
        .sections
        .iter()
        .filter(|section| section.group == StudioGuiCommandGroup::Result)
        .flat_map(|section| section.commands.iter())
        .filter(|entry| entry.enabled)
        .take(4)
        .map(|entry| {
            let presentation = entry.presentation();
            StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::Command,
                command_id: Some(entry.command_id.clone()),
                enabled: entry.enabled,
                label: presentation.label,
                detail: presentation.hover_text,
                status_label: Some("Current".to_string()),
            }
        })
        .collect()
}

fn result_context_status_items(
    runtime: &StudioGuiWindowRuntimeAreaModel,
    status_summary: &StudioGuiWindowStatusSummaryModel,
) -> Vec<StudioGuiWindowContextToolbarStatusModel> {
    let mut items = vec![StudioGuiWindowContextToolbarStatusModel {
        label: "Snapshot",
        value: status_summary.snapshot_consistency_label.to_string(),
        status_label: status_summary.snapshot_consistency_label.to_string(),
        detail: status_summary.snapshot_consistency_detail.clone(),
    }];
    if let Some(snapshot) = runtime.latest_solve_snapshot.as_ref() {
        items.extend([
            StudioGuiWindowContextToolbarStatusModel {
                label: "Streams",
                value: snapshot.stream_count.to_string(),
                status_label: "Current".to_string(),
                detail: "Stream results from the current SolveSnapshot.".to_string(),
            },
            StudioGuiWindowContextToolbarStatusModel {
                label: "Units",
                value: snapshot.review_summary.unit_results.len().to_string(),
                status_label: "Current".to_string(),
                detail: "Unit results from the current SolveSnapshot review summary.".to_string(),
            },
            StudioGuiWindowContextToolbarStatusModel {
                label: "Diagnostics",
                value: snapshot.diagnostic_count.to_string(),
                status_label: "Diagnostics".to_string(),
                detail: "Diagnostics from the current SolveSnapshot.".to_string(),
            },
        ]);
    } else if let Some(stale) = runtime.stale_solve_snapshot.as_ref() {
        items.push(StudioGuiWindowContextToolbarStatusModel {
            label: "Stale Snapshot",
            value: stale.snapshot_id.clone(),
            status_label: "Stale".to_string(),
            detail: stale.detail.clone(),
        });
    } else {
        items.push(StudioGuiWindowContextToolbarStatusModel {
            label: "Streams",
            value: "N/A".to_string(),
            status_label: "SnapshotMissing".to_string(),
            detail: "No current SolveSnapshot is available for result review.".to_string(),
        });
    }
    items
}

fn status_summary_metric<'a>(
    status_summary: &'a StudioGuiWindowStatusSummaryModel,
    label: &str,
) -> Option<&'a StudioGuiWindowStatusSummaryMetricModel> {
    status_summary
        .metrics
        .iter()
        .find(|metric| metric.label == label)
}

fn context_command_items(
    commands: &StudioGuiWindowCommandAreaModel,
    group: StudioGuiCommandGroup,
    filter: impl Fn(&StudioGuiCommandEntry) -> bool,
) -> Vec<StudioGuiWindowContextToolbarItemModel> {
    commands
        .sections
        .iter()
        .filter(|section| section.group == group)
        .flat_map(|section| section.commands.iter())
        .filter(|entry| entry.enabled && filter(entry))
        .map(|entry| {
            let presentation = entry.presentation();
            StudioGuiWindowContextToolbarItemModel {
                target: StudioGuiWindowContextToolbarItemTarget::Command,
                command_id: Some(entry.command_id.clone()),
                enabled: entry.enabled,
                label: presentation.label,
                detail: presentation.hover_text,
                status_label: None,
            }
        })
        .collect()
}

fn push_context_toolbar_section(
    sections: &mut Vec<StudioGuiWindowContextToolbarSectionModel>,
    title: &'static str,
    items: Vec<StudioGuiWindowContextToolbarItemModel>,
) {
    if !items.is_empty() {
        sections.push(StudioGuiWindowContextToolbarSectionModel { title, items });
    }
}

fn results_table_context_status_label(runtime: &StudioGuiWindowRuntimeAreaModel) -> &'static str {
    if runtime.latest_solve_snapshot.is_some() {
        "Current"
    } else if runtime.stale_solve_snapshot.is_some() {
        "Stale"
    } else {
        "SnapshotMissing"
    }
}

fn results_table_context_detail(runtime: &StudioGuiWindowRuntimeAreaModel) -> String {
    if let Some(snapshot) = runtime.latest_solve_snapshot.as_ref() {
        format!(
            "Open the bottom results table for current SolveSnapshot {}.",
            snapshot.snapshot_id
        )
    } else if let Some(stale_snapshot) = runtime.stale_solve_snapshot.as_ref() {
        stale_snapshot.detail.clone()
    } else {
        "Open the bottom results table; no current SolveSnapshot is available yet.".to_string()
    }
}

fn context_status_items(
    status_summary: &StudioGuiWindowStatusSummaryModel,
) -> Vec<StudioGuiWindowContextToolbarStatusModel> {
    let mut items = status_summary
        .metrics
        .iter()
        .filter(|metric| matches!(metric.label, "Run" | "Convergence" | "Diagnostics"))
        .map(|metric| StudioGuiWindowContextToolbarStatusModel {
            label: metric.label,
            value: metric.value.clone(),
            status_label: metric.status_label.clone(),
            detail: metric.detail.clone(),
        })
        .collect::<Vec<_>>();
    items.push(StudioGuiWindowContextToolbarStatusModel {
        label: "Snapshot",
        value: status_summary.snapshot_consistency_label.to_string(),
        status_label: status_summary.snapshot_consistency_label.to_string(),
        detail: status_summary.snapshot_consistency_detail.clone(),
    });
    items
}

fn canvas_from_snapshot(snapshot: &StudioGuiSnapshot) -> StudioGuiWindowCanvasAreaModel {
    let widget = snapshot.canvas.clone();
    let focused_suggestion_id = widget.view().focused_suggestion_id.clone();
    let suggestion_count = widget.view().suggestion_count;
    let enabled_action_count = widget
        .actions
        .iter()
        .filter(|action| action.enabled)
        .count();

    StudioGuiWindowCanvasAreaModel {
        title: "Canvas",
        widget,
        focused_suggestion_id,
        suggestion_count,
        enabled_action_count,
    }
}

fn runtime_from_snapshot(snapshot: &StudioGuiSnapshot) -> StudioGuiWindowRuntimeAreaModel {
    let latest_solve_snapshot = snapshot
        .runtime
        .latest_solve_snapshot
        .as_ref()
        .map(|result| {
            let mut model = solve_snapshot_model_from_ui(
                result,
                snapshot
                    .runtime
                    .workspace_document
                    .presentation
                    .display_units(),
            );
            model.capture_comparison_ports(snapshot);
            model
        });
    let stale_solve_snapshot =
        snapshot
            .runtime
            .stale_solve_snapshot
            .as_ref()
            .map(|stale_snapshot| {
                stale_solve_snapshot_model_from_ui(
                    stale_snapshot,
                    snapshot.runtime.workspace_document.revision,
                )
            });
    let mut latest_failure = latest_solve_snapshot
        .is_none()
        .then(|| {
            failure_result_model_from_control_state(
                &snapshot.runtime.control_state,
                snapshot.runtime.latest_failure_diagnostic_context.as_ref(),
            )
        })
        .flatten();
    if let Some(failure) = &mut latest_failure {
        result_navigation::qualify_failure(failure, snapshot.runtime.result_review.guard.as_ref());
    }
    let active_inspector_detail = snapshot
        .runtime
        .active_inspector_detail
        .as_ref()
        .map(|detail| {
            let latest_diagnostic_for_document = snapshot
                .runtime
                .control_state
                .latest_diagnostic
                .as_ref()
                .filter(|diagnostic| {
                    diagnostic.document_revision == snapshot.runtime.workspace_document.revision
                });
            let presentation = &snapshot.runtime.workspace_document.presentation;
            let view = snapshot
                .layout_state
                .scope
                .window_id
                .map(rf_ui::DisplayUnitViewId);
            let units = rf_types::units::DisplayUnitSet::try_from_entries(
                presentation
                    .display_units()
                    .entries()
                    .map(|(quantity, _)| (quantity, presentation.effective_unit(view, quantity))),
            )
            .expect("project and view units are validated when applied");
            let inspector_result = (units != *presentation.display_units())
                .then(|| {
                    snapshot
                        .runtime
                        .latest_solve_snapshot
                        .as_ref()
                        .map(|result| solve_snapshot_model_from_ui(result, &units))
                })
                .flatten();
            inspector_target_detail_model_from_snapshot(
                detail,
                snapshot.runtime.result_review.status,
                inspector_result.as_ref().or(latest_solve_snapshot.as_ref()),
                latest_diagnostic_for_document,
            )
        });

    StudioGuiWindowRuntimeAreaModel {
        result_review: snapshot.runtime.result_review.clone(),
        title: "Runtime",
        workspace_document: snapshot.runtime.workspace_document.clone(),
        example_projects: snapshot.runtime.example_projects.clone(),
        control_state: snapshot.runtime.control_state.clone(),
        run_panel: snapshot.runtime.run_panel.clone(),
        latest_solve_snapshot,
        stale_solve_snapshot,
        latest_failure,
        active_inspector_target: snapshot
            .runtime
            .active_inspector_target
            .as_ref()
            .map(inspector_target_model_from_ui),
        active_inspector_detail,
        entitlement_host: snapshot.runtime.entitlement_host.clone(),
        platform_notice: snapshot.runtime.platform_notice.clone(),
        platform_timer_lines: snapshot.runtime.platform_timer_lines.clone(),
        gui_activity_lines: snapshot.runtime.gui_activity_lines.clone(),
        latest_log_entry: snapshot.runtime.log_entries.last().cloned(),
        log_entries: snapshot.runtime.log_entries.clone(),
    }
}

fn failure_result_model_from_control_state(
    control_state: &WorkspaceControlState,
    diagnostic_context: Option<&StudioGuiFailureDiagnosticContextSnapshot>,
) -> Option<StudioGuiWindowFailureResultModel> {
    if !matches!(control_state.run_status, rf_ui::RunStatus::Error) {
        return None;
    }

    let notice = control_state.notice.as_ref()?;
    if !matches!(notice.level, rf_ui::RunPanelNoticeLevel::Error) {
        return None;
    }

    let recovery_action = notice
        .recovery_action
        .as_ref()
        .map(failure_recovery_action_model);
    let recovery_target = notice
        .recovery_action
        .as_ref()
        .and_then(inspector_target_model_from_recovery_action);
    let mut diagnostic_actions = Vec::new();
    if let Some(action) = recovery_action.as_ref() {
        let recovery_action = notice
            .recovery_action
            .as_ref()
            .expect("expected source recovery action");
        diagnostic_actions.push(StudioGuiWindowDiagnosticTargetActionModel {
            source_label: recovery_action_source_label(recovery_action),
            target_label: recovery_action_target_label(recovery_action),
            summary: format!("{}: {}", recovery_action.effect_label(), notice.title),
            action: action.clone(),
        });
    }
    if let Some(target) = recovery_target.as_ref() {
        diagnostic_actions.push(diagnostic_target_action_from_target(
            "Recovery target",
            target,
        ));
    }
    let diagnostic_detail = control_state
        .latest_diagnostic
        .as_ref()
        .map(|summary| failure_diagnostic_detail_model_from_summary(summary, diagnostic_context));
    if let Some(detail) = diagnostic_detail.as_ref() {
        diagnostic_actions.extend(failure_diagnostic_actions(detail));
    }
    diagnostic_actions = dedupe_diagnostic_actions(diagnostic_actions);

    Some(StudioGuiWindowFailureResultModel {
        status_label: run_status_label(control_state.run_status),
        title: notice.title.clone(),
        message: notice.message.clone(),
        diagnostic_detail,
        recovery_title: notice.recovery_action.as_ref().map(|action| action.title),
        recovery_detail: notice.recovery_action.as_ref().map(|action| action.detail),
        recovery_action,
        recovery_target,
        diagnostic_actions,
        latest_log_message: control_state
            .latest_log_entry
            .as_ref()
            .map(|entry| entry.message.clone()),
    })
}

fn failure_diagnostic_detail_model_from_summary(
    summary: &rf_ui::DiagnosticSummary,
    diagnostic_context: Option<&StudioGuiFailureDiagnosticContextSnapshot>,
) -> StudioGuiWindowFailureDiagnosticDetailModel {
    StudioGuiWindowFailureDiagnosticDetailModel {
        document_revision: summary.document_revision,
        severity_label: diagnostic_severity_label(summary.highest_severity),
        primary_code: summary.primary_code.clone(),
        diagnostic_count: summary.diagnostic_count,
        related_units: summary
            .related_unit_ids
            .iter()
            .map(|unit_id| {
                inspector_target_model_from_ui(&rf_ui::InspectorTarget::Unit(unit_id.clone()))
            })
            .collect(),
        related_streams: failure_related_stream_targets(summary, diagnostic_context),
        related_stream_results: diagnostic_context
            .map(|context| {
                context
                    .related_streams
                    .iter()
                    .map(stream_result_reference_model_from_diagnostic_snapshot)
                    .collect()
            })
            .unwrap_or_default(),
        related_ports: summary
            .related_port_targets
            .iter()
            .enumerate()
            .map(|(index, target)| {
                let unit_id = target.unit_id.as_str().to_string();
                let port_name = target.port_name.clone();
                StudioGuiWindowFailureDiagnosticPortTargetModel {
                    unit_id: unit_id.clone(),
                    port_name: port_name.clone(),
                    summary: format!("Unit {unit_id} port {port_name}"),
                    unit_action: inspector_unit_action(&unit_id),
                    stream_result: diagnostic_context
                        .and_then(|context| context.related_ports.get(index))
                        .and_then(|port| port.stream.as_ref())
                        .map(stream_result_reference_model_from_diagnostic_snapshot),
                }
            })
            .collect(),
    }
}

fn failure_related_stream_targets(
    summary: &rf_ui::DiagnosticSummary,
    diagnostic_context: Option<&StudioGuiFailureDiagnosticContextSnapshot>,
) -> Vec<StudioGuiWindowInspectorTargetModel> {
    let existing_stream_ids = diagnostic_context.map(|context| {
        context
            .related_streams
            .iter()
            .map(|stream| stream.stream_id.as_str())
            .collect::<BTreeSet<_>>()
    });

    summary
        .related_stream_ids
        .iter()
        .filter(|stream_id| {
            existing_stream_ids
                .as_ref()
                .map(|ids| ids.contains(stream_id.as_str()))
                .unwrap_or(true)
        })
        .map(|stream_id| {
            inspector_target_model_from_ui(&rf_ui::InspectorTarget::Stream(stream_id.clone()))
        })
        .collect()
}

fn failure_diagnostic_actions(
    detail: &StudioGuiWindowFailureDiagnosticDetailModel,
) -> Vec<StudioGuiWindowDiagnosticTargetActionModel> {
    let unit_actions = detail
        .related_units
        .iter()
        .map(|target| diagnostic_target_action_from_target("Failure diagnostic", target));
    let stream_actions = detail
        .related_streams
        .iter()
        .map(|target| diagnostic_target_action_from_target("Failure diagnostic", target));
    let port_actions = detail.related_ports.iter().map(|port| {
        diagnostic_target_action_from_action(
            "Failure port",
            "Port",
            port.summary.clone(),
            &port.unit_action,
        )
    });
    let port_stream_actions = detail.related_ports.iter().filter_map(|port| {
        let stream = port.stream_result.as_ref()?;
        Some(diagnostic_target_action_from_action(
            "Failure port stream",
            "Stream",
            format!(
                "Unit {} port {} stream {}",
                port.unit_id, port.port_name, stream.stream_id
            ),
            &stream.focus_action,
        ))
    });

    dedupe_diagnostic_actions(
        unit_actions
            .chain(stream_actions)
            .chain(port_actions)
            .chain(port_stream_actions),
    )
}

fn failure_recovery_action_model(
    action: &rf_ui::RunPanelRecoveryAction,
) -> StudioGuiWindowCommandActionModel {
    StudioGuiWindowCommandActionModel {
        result_guard: None,
        label: action.title.to_string(),
        hover_text: format!("{}: {}", action.effect_detail(), action.detail),
        command_id: "run_panel.recover_failure".to_string(),
    }
}

fn recovery_action_source_label(action: &rf_ui::RunPanelRecoveryAction) -> &'static str {
    if action.mutation.is_some() {
        "Recovery mutation"
    } else {
        "Recovery focus"
    }
}

fn recovery_action_target_label(action: &rf_ui::RunPanelRecoveryAction) -> &'static str {
    if action.mutation.is_some() {
        "Document"
    } else {
        "Inspector"
    }
}

fn inspector_target_model_from_recovery_action(
    action: &rf_ui::RunPanelRecoveryAction,
) -> Option<StudioGuiWindowInspectorTargetModel> {
    if let Some(unit_id) = action.target_unit_id.as_ref() {
        return Some(inspector_target_model_from_ui(
            &rf_ui::InspectorTarget::Unit(unit_id.clone()),
        ));
    }
    if let Some(stream_id) = action.target_stream_id.as_ref() {
        return Some(inspector_target_model_from_ui(
            &rf_ui::InspectorTarget::Stream(stream_id.clone()),
        ));
    }
    None
}

fn inspector_target_model_from_ui(
    target: &rf_ui::InspectorTarget,
) -> StudioGuiWindowInspectorTargetModel {
    match target {
        rf_ui::InspectorTarget::Unit(unit_id) => {
            let target_id = unit_id.as_str().to_string();
            let summary = format!("Unit {target_id}");
            let command_id = crate::inspector_target_command_id(target);
            StudioGuiWindowInspectorTargetModel {
                kind_label: "Unit",
                target_id: target_id.clone(),
                summary: summary.clone(),
                command_id: command_id.clone(),
                action: StudioGuiWindowCommandActionModel {
                    result_guard: None,
                    label: format!("Unit {target_id}"),
                    hover_text: summary,
                    command_id,
                },
            }
        }
        rf_ui::InspectorTarget::Stream(stream_id) => {
            let target_id = stream_id.as_str().to_string();
            let summary = format!("Stream {target_id}");
            let command_id = crate::inspector_target_command_id(target);
            StudioGuiWindowInspectorTargetModel {
                kind_label: "Stream",
                target_id: target_id.clone(),
                summary: summary.clone(),
                command_id: command_id.clone(),
                action: StudioGuiWindowCommandActionModel {
                    result_guard: None,
                    label: format!("Stream {target_id}"),
                    hover_text: summary,
                    command_id,
                },
            }
        }
    }
}

fn inspector_target_detail_model_from_snapshot(
    detail: &crate::StudioGuiInspectorTargetDetailSnapshot,
    result_status: rf_ui::result_query::ResultStatus,
    latest_solve_snapshot: Option<&StudioGuiWindowSolveSnapshotModel>,
    latest_diagnostic: Option<&rf_ui::DiagnosticSummary>,
) -> StudioGuiWindowInspectorTargetDetailModel {
    let target = inspector_target_model_from_ui(&detail.target);
    let latest_unit_result = latest_solve_snapshot
        .and_then(|snapshot| latest_unit_result_for_target(snapshot, &detail.target));
    let latest_stream_result = match &detail.target {
        rf_ui::InspectorTarget::Stream(stream_id) => latest_solve_snapshot.and_then(|snapshot| {
            snapshot
                .streams
                .iter()
                .find(|stream| stream.stream_id == stream_id.as_str())
                .cloned()
        }),
        rf_ui::InspectorTarget::Unit(_) => None,
    };
    let related_steps = latest_solve_snapshot
        .map(|snapshot| related_steps_for_target(snapshot, &detail.target))
        .unwrap_or_default();
    let related_diagnostics = latest_solve_snapshot
        .map(|snapshot| related_diagnostics_for_target(snapshot, &detail.target))
        .unwrap_or_default();
    let mut diagnostic_actions = inspector_detail_diagnostic_actions(
        &target,
        latest_unit_result.as_ref(),
        &related_steps,
        &related_diagnostics,
    );

    if let Some(result) = latest_solve_snapshot {
        result_navigation::qualify_diagnostics(
            &mut diagnostic_actions,
            result.result_guard.as_ref(),
        );
    }
    StudioGuiWindowInspectorTargetDetailModel {
        stream_result_status: matches!(&detail.target, rf_ui::InspectorTarget::Stream(_))
            .then_some(result_status),
        target,
        title: detail.title.clone(),
        summary_rows: detail
            .summary_rows
            .iter()
            .map(|row| StudioGuiWindowInspectorTargetSummaryRowModel {
                label: row.label.clone(),
                value: row.value.clone(),
            })
            .collect(),
        property_fields: detail
            .property_fields
            .iter()
            .map(inspector_field_model_from_snapshot)
            .collect(),
        property_notices: detail
            .property_notices
            .iter()
            .map(inspector_property_notice_model_from_snapshot)
            .collect(),
        property_composition_summary: detail
            .property_composition_summary
            .as_ref()
            .map(inspector_composition_summary_model_from_snapshot),
        property_batch_commit_command_id: detail.property_batch_commit_command_id.clone(),
        property_batch_discard_command_id: detail.property_batch_discard_command_id.clone(),
        property_composition_normalize_command_id: detail
            .property_composition_normalize_command_id
            .clone(),
        property_composition_component_actions: detail
            .property_composition_component_actions
            .iter()
            .map(inspector_composition_component_action_model_from_snapshot)
            .collect(),
        connection_actions: detail
            .connection_actions
            .iter()
            .map(|action| StudioGuiWindowInspectorConnectionActionModel {
                label: action.label.clone(),
                hover_text: action.detail.clone(),
                command_id: action.command_id.clone(),
                enabled: action.enabled,
            })
            .collect(),
        unit_ports: detail
            .unit_ports
            .iter()
            .map(|port| StudioGuiWindowInspectorTargetPortModel {
                name: port.name.clone(),
                direction: port.direction.clone(),
                kind: port.kind.clone(),
                stream_id: port.stream_id.clone(),
                stream_action: port
                    .stream_id
                    .as_ref()
                    .map(|stream_id| inspector_stream_action(stream_id)),
                attention_summary: inspector_port_attention_summary(
                    &detail.target,
                    &port.name,
                    latest_diagnostic,
                ),
            })
            .collect(),
        latest_unit_result,
        latest_stream_result,
        related_steps,
        related_diagnostics,
        diagnostic_actions,
    }
}

fn inspector_port_attention_summary(
    target: &rf_ui::InspectorTarget,
    port_name: &str,
    latest_diagnostic: Option<&rf_ui::DiagnosticSummary>,
) -> Option<String> {
    let rf_ui::InspectorTarget::Unit(unit_id) = target else {
        return None;
    };
    let diagnostic = latest_diagnostic?;
    if !matches!(
        diagnostic.highest_severity,
        rf_ui::DiagnosticSeverity::Warning | rf_ui::DiagnosticSeverity::Error
    ) {
        return None;
    }
    if !diagnostic.related_port_targets.iter().any(|port_target| {
        port_target.unit_id.as_str() == unit_id.as_str()
            && port_target.port_name.as_str() == port_name
    }) {
        return None;
    }

    let mut parts = vec![
        diagnostic_severity_label(diagnostic.highest_severity).to_string(),
        format!("port {}:{}", unit_id.as_str(), port_name),
    ];
    if let Some(code) = diagnostic.primary_code.as_ref() {
        parts.push(format!("code {code}"));
    }
    parts.push(format!("count {}", diagnostic.diagnostic_count));

    Some(format!("attention: {}", parts.join("; ")))
}

fn inspector_property_notice_model_from_snapshot(
    notice: &crate::StudioGuiInspectorPropertyNoticeSnapshot,
) -> StudioGuiWindowInspectorPropertyNoticeModel {
    StudioGuiWindowInspectorPropertyNoticeModel {
        status_label: notice.status_label,
        message: notice.message.clone(),
    }
}

fn inspector_composition_summary_model_from_snapshot(
    summary: &crate::StudioGuiInspectorCompositionSummarySnapshot,
) -> StudioGuiWindowInspectorCompositionSummaryModel {
    StudioGuiWindowInspectorCompositionSummaryModel {
        current_sum_text: summary.current_sum_text.clone(),
        normalized_preview_text: summary.normalized_preview_text.clone(),
        status_label: summary.status_label,
    }
}

fn inspector_composition_component_action_model_from_snapshot(
    action: &crate::StudioGuiInspectorCompositionComponentActionSnapshot,
) -> StudioGuiWindowInspectorCompositionComponentActionModel {
    StudioGuiWindowInspectorCompositionComponentActionModel {
        component_id: action.component_id.clone(),
        component_name: action.component_name.clone(),
        action: StudioGuiWindowCommandActionModel {
            result_guard: None,
            label: format!("Add {}", action.component_name),
            hover_text: format!(
                "Add `{}` to this stream. The first component has a mole fraction of 1. Each additional component starts at 0.",
                action.component_id
            ),
            command_id: action.command_id.clone(),
        },
    }
}

fn inspector_field_model_from_snapshot(
    field: &crate::StudioGuiInspectorTargetFieldSnapshot,
) -> StudioGuiWindowInspectorTargetFieldModel {
    StudioGuiWindowInspectorTargetFieldModel {
        numeric: field.numeric.clone(),
        key: field.key.clone(),
        label: field.label.clone(),
        constraint_text: field.constraint_text.clone(),
        value_kind_label: inspector_field_kind_label(field.value_kind),
        original_value: field.original_value.clone(),
        current_value: field.current_value.clone(),
        status_label: inspector_field_status_label(field.validation, field.is_dirty),
        is_dirty: field.is_dirty,
        draft_update_command_id: field.draft_update_command_id.clone(),
        commit_command_id: field.commit_command_id.clone(),
        discard_command_id: field.discard_command_id.clone(),
        remove_command_id: field.remove_command_id.clone(),
    }
}

fn inspector_field_kind_label(
    value_kind: crate::StudioGuiInspectorTargetFieldValueKindSnapshot,
) -> &'static str {
    match value_kind {
        crate::StudioGuiInspectorTargetFieldValueKindSnapshot::Text => "Text",
        crate::StudioGuiInspectorTargetFieldValueKindSnapshot::Number => "Number",
        crate::StudioGuiInspectorTargetFieldValueKindSnapshot::Choice => "Choice",
    }
}

fn inspector_field_status_label(
    validation: crate::StudioGuiInspectorTargetFieldValidationSnapshot,
    is_dirty: bool,
) -> &'static str {
    match validation {
        crate::StudioGuiInspectorTargetFieldValidationSnapshot::Invalid => "Invalid",
        crate::StudioGuiInspectorTargetFieldValidationSnapshot::Valid if is_dirty => "Draft",
        crate::StudioGuiInspectorTargetFieldValidationSnapshot::Valid => "Valid",
        crate::StudioGuiInspectorTargetFieldValidationSnapshot::Unknown if is_dirty => "Draft",
        crate::StudioGuiInspectorTargetFieldValidationSnapshot::Unknown => "Synced",
    }
}

fn inspector_stream_action(stream_id: &str) -> StudioGuiWindowCommandActionModel {
    let target = rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(stream_id.to_string()));
    StudioGuiWindowCommandActionModel {
        result_guard: None,
        label: stream_id.to_string(),
        hover_text: format!("Stream {stream_id}"),
        command_id: crate::inspector_target_command_id(&target),
    }
}

fn inspector_unit_action(unit_id: &str) -> StudioGuiWindowCommandActionModel {
    let target = rf_ui::InspectorTarget::Unit(rf_types::UnitId::new(unit_id.to_string()));
    StudioGuiWindowCommandActionModel {
        result_guard: None,
        label: unit_id.to_string(),
        hover_text: format!("Unit {unit_id}"),
        command_id: crate::inspector_target_command_id(&target),
    }
}

fn related_steps_for_target(
    snapshot: &StudioGuiWindowSolveSnapshotModel,
    target: &rf_ui::InspectorTarget,
) -> Vec<StudioGuiWindowSolveStepModel> {
    match target {
        rf_ui::InspectorTarget::Unit(unit_id) => snapshot
            .steps
            .iter()
            .filter(|step| step.unit_id == unit_id.as_str())
            .cloned()
            .collect(),
        rf_ui::InspectorTarget::Stream(stream_id) => snapshot
            .steps
            .iter()
            .filter(|step| step.has_related_stream_id(stream_id.as_str()))
            .cloned()
            .collect(),
    }
}

fn related_diagnostics_for_target(
    snapshot: &StudioGuiWindowSolveSnapshotModel,
    target: &rf_ui::InspectorTarget,
) -> Vec<StudioGuiWindowDiagnosticModel> {
    match target {
        rf_ui::InspectorTarget::Unit(unit_id) => snapshot
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .related_unit_ids
                    .iter()
                    .any(|candidate| candidate == unit_id.as_str())
            })
            .cloned()
            .collect(),
        rf_ui::InspectorTarget::Stream(stream_id) => snapshot
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .related_stream_ids
                    .iter()
                    .any(|candidate| candidate == stream_id.as_str())
            })
            .cloned()
            .collect(),
    }
}

fn latest_unit_result_for_target(
    snapshot: &StudioGuiWindowSolveSnapshotModel,
    target: &rf_ui::InspectorTarget,
) -> Option<StudioGuiWindowUnitExecutionResultModel> {
    let rf_ui::InspectorTarget::Unit(unit_id) = target else {
        return None;
    };
    if let Some(units) = snapshot.final_unit_results() {
        return units
            .iter()
            .find(|u| u.unit_id == unit_id.as_str())
            .cloned();
    }
    snapshot
        .steps
        .iter()
        .rev()
        .find(|step| step.unit_id == unit_id.as_str())
        .map(|step| StudioGuiWindowUnitExecutionResultModel {
            unit_id: step.unit_id.clone(),
            location: ResultExecutionLocation::Step(step.index),
            status_label: step.execution_status_label,
            summary: step.summary.clone(),
            consumed_stream_results: step.consumed_stream_results.clone(),
            consumed_stream_actions: step.consumed_stream_actions.clone(),
            produced_stream_results: step.produced_stream_results.clone(),
            produced_stream_actions: step.produced_stream_actions.clone(),
        })
}

fn stale_solve_snapshot_model_from_ui(
    snapshot: &rf_ui::FlowResultRecord,
    current_document_revision: u64,
) -> StudioGuiWindowStaleSolveSnapshotModel {
    StudioGuiWindowStaleSolveSnapshotModel {
        snapshot_id: snapshot.id.as_str().to_string(),
        sequence: snapshot.sequence,
        snapshot_document_revision: snapshot.document_revision,
        current_document_revision,
        title: "Results are out of date",
        detail: format!(
            "Snapshot {} was produced from document revision {}; current document revision is {}. Run again before reviewing or exporting results.",
            snapshot.id.as_str(),
            snapshot.document_revision,
            current_document_revision
        ),
    }
}

fn result_review_summary_model_from_parts(
    status_label: &'static str,
    diagnostic_count: usize,
    streams: &[StudioGuiWindowStreamResultModel],
    steps: &[StudioGuiWindowSolveStepModel],
) -> StudioGuiWindowResultReviewSummaryModel {
    let mut consumed_stream_ids = BTreeSet::new();
    let mut produced_stream_ids = BTreeSet::new();
    let mut source_unit_produced_stream_ids = BTreeSet::new();
    for step in steps {
        consumed_stream_ids.extend(step.consumed_stream_ids().map(str::to_string));
        produced_stream_ids.extend(step.produced_stream_ids().map(str::to_string));
        if step.consumed_stream_results.is_empty() {
            source_unit_produced_stream_ids.extend(step.produced_stream_ids().map(str::to_string));
        }
    }

    let source_stream_results = streams
        .iter()
        .filter(|stream| {
            consumed_stream_ids.contains(&stream.stream_id)
                && source_unit_produced_stream_ids.contains(&stream.stream_id)
        })
        .map(stream_result_reference_model_from_window_stream)
        .collect();
    let intermediate_stream_results = streams
        .iter()
        .filter(|stream| {
            consumed_stream_ids.contains(&stream.stream_id)
                && produced_stream_ids.contains(&stream.stream_id)
                && !source_unit_produced_stream_ids.contains(&stream.stream_id)
        })
        .map(stream_result_reference_model_from_window_stream)
        .collect();
    let terminal_stream_results = streams
        .iter()
        .filter(|stream| {
            produced_stream_ids.contains(&stream.stream_id)
                && !consumed_stream_ids.contains(&stream.stream_id)
        })
        .map(stream_result_reference_model_from_window_stream)
        .collect();
    let unit_results = latest_unit_steps_for_review(steps)
        .into_iter()
        .map(|step| StudioGuiWindowResultReviewUnitModel {
            unit_id: step.unit_id.clone(),
            location: ResultExecutionLocation::Step(step.index),
            status_label: step.execution_status_label,
            summary: step.summary.clone(),
            consumed_stream_ids: step.consumed_stream_ids().map(str::to_string).collect(),
            produced_stream_ids: step.produced_stream_ids().map(str::to_string).collect(),
        })
        .collect();

    StudioGuiWindowResultReviewSummaryModel {
        status_label,
        diagnostic_count,
        source_stream_results,
        intermediate_stream_results,
        terminal_stream_results,
        unit_results,
    }
}

fn latest_unit_steps_for_review(
    steps: &[StudioGuiWindowSolveStepModel],
) -> Vec<&StudioGuiWindowSolveStepModel> {
    let mut unit_steps = Vec::new();
    for step in steps {
        if let Some(index) = unit_steps
            .iter()
            .position(|existing: &&StudioGuiWindowSolveStepModel| existing.unit_id == step.unit_id)
        {
            unit_steps[index] = step;
        } else {
            unit_steps.push(step);
        }
    }
    unit_steps
}

fn diagnostic_model_from_ui(
    diagnostic: &rf_ui::DiagnosticSnapshot,
    streams: &[rf_ui::StreamStateSnapshot],
    presentation: &mut ResultValuePresentation<'_>,
) -> StudioGuiWindowDiagnosticModel {
    let related_unit_ids = diagnostic
        .related_unit_ids
        .iter()
        .map(|unit_id| unit_id.as_str().to_string())
        .collect::<Vec<_>>();
    let related_stream_ids = diagnostic
        .related_stream_ids
        .iter()
        .map(|stream_id| stream_id.as_str().to_string())
        .collect::<Vec<_>>();

    let mut target_candidates = diagnostic_target_candidates_from_ui(diagnostic);
    for target in &mut target_candidates {
        target.action = target
            .action
            .clone()
            .with_result_guard(presentation.guard.as_ref());
    }
    let diagnostic_actions = target_candidates
        .iter()
        .map(|target| diagnostic_target_action_from_target("Diagnostic", target))
        .collect();
    let related_stream_results = streams
        .iter()
        .filter(|stream| diagnostic.related_stream_ids.contains(&stream.stream_id))
        .map(|stream| presentation.reference(stream))
        .collect();

    StudioGuiWindowDiagnosticModel {
        severity_label: diagnostic_severity_label(diagnostic.severity),
        code: diagnostic.code.clone(),
        message: diagnostic.message.clone(),
        related_stream_results,
        target_candidates,
        diagnostic_actions,
        related_units_text: non_empty_join(related_unit_ids.iter().map(String::as_str).collect()),
        related_streams_text: non_empty_join(
            related_stream_ids.iter().map(String::as_str).collect(),
        ),
        related_unit_ids,
        related_stream_ids,
    }
}

fn diagnostic_target_candidates_from_ui(
    diagnostic: &rf_ui::DiagnosticSnapshot,
) -> Vec<StudioGuiWindowInspectorTargetModel> {
    diagnostic
        .related_unit_ids
        .iter()
        .map(|unit_id| {
            inspector_target_model_from_ui(&rf_ui::InspectorTarget::Unit(unit_id.clone()))
        })
        .chain(diagnostic.related_stream_ids.iter().map(|stream_id| {
            inspector_target_model_from_ui(&rf_ui::InspectorTarget::Stream(stream_id.clone()))
        }))
        .collect()
}

fn diagnostic_target_action_from_target(
    source_label: &'static str,
    target: &StudioGuiWindowInspectorTargetModel,
) -> StudioGuiWindowDiagnosticTargetActionModel {
    StudioGuiWindowDiagnosticTargetActionModel {
        source_label,
        target_label: target.kind_label,
        summary: target.summary.clone(),
        action: target.action.clone(),
    }
}

fn diagnostic_target_action_from_action(
    source_label: &'static str,
    target_label: &'static str,
    summary: String,
    action: &StudioGuiWindowCommandActionModel,
) -> StudioGuiWindowDiagnosticTargetActionModel {
    StudioGuiWindowDiagnosticTargetActionModel {
        source_label,
        target_label,
        summary,
        action: action.clone(),
    }
}

fn dedupe_diagnostic_actions(
    actions: impl IntoIterator<Item = StudioGuiWindowDiagnosticTargetActionModel>,
) -> Vec<StudioGuiWindowDiagnosticTargetActionModel> {
    let mut seen = BTreeSet::new();
    actions
        .into_iter()
        .filter(|action| {
            seen.insert((
                action.source_label,
                action.target_label,
                action.summary.clone(),
                action.action.command_id.clone(),
            ))
        })
        .collect()
}

fn solve_step_diagnostic_actions(
    step_index: usize,
    unit_id: &rf_types::UnitId,
    unit_action: &StudioGuiWindowCommandActionModel,
    consumed_streams: &[String],
    consumed_stream_actions: &[StudioGuiWindowCommandActionModel],
    produced_streams: &[String],
    produced_stream_actions: &[StudioGuiWindowCommandActionModel],
) -> Vec<StudioGuiWindowDiagnosticTargetActionModel> {
    let unit_summary = format!("Step #{step_index} unit {}", unit_id.as_str());
    let unit =
        diagnostic_target_action_from_action("Solve step", "Unit", unit_summary, unit_action);
    let consumed = consumed_streams
        .iter()
        .zip(consumed_stream_actions.iter())
        .map(|(stream_id, action)| {
            diagnostic_target_action_from_action(
                "Solve step",
                "Stream",
                format!("Step #{step_index} input stream {stream_id}"),
                action,
            )
        });
    let streams = produced_streams
        .iter()
        .zip(produced_stream_actions.iter())
        .map(|(stream_id, action)| {
            diagnostic_target_action_from_action(
                "Solve step",
                "Stream",
                format!("Step #{step_index} output stream {stream_id}"),
                action,
            )
        });
    dedupe_diagnostic_actions(std::iter::once(unit).chain(consumed).chain(streams))
}

fn inspector_detail_diagnostic_actions(
    target: &StudioGuiWindowInspectorTargetModel,
    latest_unit_result: Option<&StudioGuiWindowUnitExecutionResultModel>,
    related_steps: &[StudioGuiWindowSolveStepModel],
    related_diagnostics: &[StudioGuiWindowDiagnosticModel],
) -> Vec<StudioGuiWindowDiagnosticTargetActionModel> {
    let active_target = std::iter::once(diagnostic_target_action_from_target(
        "Inspector target",
        target,
    ));
    let latest_result_actions = latest_unit_result.into_iter().flat_map(|unit| {
        unit.produced_stream_results
            .iter()
            .zip(unit.produced_stream_actions.iter())
            .map(|(stream, action)| {
                diagnostic_target_action_from_action(
                    "Latest result",
                    "Stream",
                    format!("Latest result output stream {}", stream.stream_id),
                    action,
                )
            })
    });
    let step_actions = related_steps
        .iter()
        .flat_map(|step| step.diagnostic_actions.iter().cloned());
    let diagnostic_actions = related_diagnostics
        .iter()
        .flat_map(|diagnostic| diagnostic.diagnostic_actions.iter().cloned());

    dedupe_diagnostic_actions(
        active_target
            .chain(latest_result_actions)
            .chain(step_actions)
            .chain(diagnostic_actions),
    )
}

fn stream_result_reference_model_from_diagnostic_snapshot(
    stream: &StudioGuiDiagnosticStreamSnapshot,
) -> StudioGuiWindowStreamResultReferenceModel {
    let temperature_text = format!("{:.2} K", stream.temperature_k);
    let pressure_text = format!("{:.0} Pa", stream.pressure_pa);
    let molar_flow_text = format!("{:.6} mol/s", stream.total_molar_flow_mol_s);
    let composition_text = stream
        .overall_mole_fractions
        .iter()
        .map(|(id, value)| format!("{id}={value:.4}"))
        .collect::<Vec<_>>()
        .join(", ");
    StudioGuiWindowStreamResultReferenceModel {
        stream_id: stream.stream_id.clone(),
        summary: stream_result_numeric_summary(
            &temperature_text,
            &pressure_text,
            &molar_flow_text,
            None,
            Some(&composition_text),
        ),
        focus_action: inspector_stream_action(&stream.stream_id),
    }
}

fn non_empty_join(values: Vec<&str>) -> Option<String> {
    (!values.is_empty()).then(|| values.join(", "))
}

fn run_status_label(status: rf_ui::RunStatus) -> &'static str {
    match status {
        rf_ui::RunStatus::Idle => "Idle",
        rf_ui::RunStatus::Dirty => "Dirty",
        rf_ui::RunStatus::Checking => "Checking",
        rf_ui::RunStatus::Runnable => "Runnable",
        rf_ui::RunStatus::Solving => "Solving",
        rf_ui::RunStatus::Converged => "Converged",
        rf_ui::RunStatus::UnderSpecified => "Under-specified",
        rf_ui::RunStatus::OverSpecified => "Over-specified",
        rf_ui::RunStatus::Unconverged => "Unconverged",
        rf_ui::RunStatus::Error => "Error",
    }
}

fn diagnostic_severity_label(severity: rf_ui::DiagnosticSeverity) -> &'static str {
    match severity {
        rf_ui::DiagnosticSeverity::Info => "Info",
        rf_ui::DiagnosticSeverity::Warning => "Warning",
        rf_ui::DiagnosticSeverity::Error => "Error",
    }
}

#[doc(hidden)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod partitioned_tests;

impl StudioGuiWindowSolveSnapshotModel {
    pub fn final_unit_results(&self) -> Option<&[StudioGuiWindowUnitExecutionResultModel]> {
        self.partitioned
            .as_ref()
            .map(|p| p.units.as_slice())
            .or_else(|| self.simultaneous.as_ref().map(|s| s.units.as_slice()))
            .or_else(|| self.equation_oriented.as_ref().map(|s| s.units.as_slice()))
            .or(self.single_phase_recycle_units.as_deref())
            .or_else(|| self.mixed.as_ref().map(|s| s.units.as_slice()))
    }
    pub fn block_count(&self) -> Option<usize> {
        self.partitioned
            .as_ref()
            .map(|p| p.result.blocks.len())
            .or_else(|| self.simultaneous.as_ref().map(|s| s.result.blocks.len()))
            .or_else(|| self.mixed.as_ref().map(|s| s.result.blocks.len()))
    }
}

#[cfg(test)]
mod simultaneous_tests;

#[cfg(test)]
mod equation_tests;
