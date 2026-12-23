mod auth;
mod canvas_interaction;
mod commands;
pub mod composition_commands;
mod diagnostics;
pub mod engineering;
mod entitlement_panel;
mod entitlement_panel_presenter;
mod entitlement_panel_text;
mod entitlement_panel_view;
mod entitlement_panel_widget;
pub mod flow_plan;
pub mod pr76_feed;
pub use state::pr76_edit;
mod flow_results;
pub use flow_results::{
    EquationFlowSnapshot, FlowResultRecord, FlowSnapshotHeader, MixedFlowSnapshot,
    PartitionedFlowSnapshot, SimultaneousFlowSnapshot, SinglePhaseRecycleSnapshot, UnitResultView,
};
mod flow_run;
mod ids;
pub mod material_balance;
pub mod project_query;
mod quantity_presentation;
pub mod result_query;
mod run;
mod run_panel;
mod run_panel_presenter;
mod run_panel_text;
mod run_panel_view;
mod run_panel_widget;
mod state;
pub mod variable_browser;
pub mod variable_commands;

// Keep document and run identity paths stable for clients of rf-ui.
pub use rf_app::{
    DateTimeUtc, DocumentId, DocumentMetadata, FlowExecutionQualification, FlowRunDiscardReason,
    FlowRunDisposition, FlowRunId, FlowRunQualification, FlowsheetDocument,
};
// Public input type for canonical unit creation; re-export avoids an extra caller dependency.
pub use rf_unitops::BuiltinUnitKind;

pub use auth::{
    AuditUsageAck, AuditUsageRequest, AuthSessionState, AuthSessionStatus, AuthenticatedUser,
    EntitlementNotice, EntitlementNoticeLevel, EntitlementSnapshot, EntitlementState,
    EntitlementStatus, OfflineLeaseRefreshRequest, OfflineLeaseRefreshResponse,
    PropertyPackageClassification, PropertyPackageLeaseGrant, PropertyPackageLeaseRequest,
    PropertyPackageManifest, PropertyPackageManifestList, PropertyPackageSource,
    PropertyPackageUsageEvent, PropertyPackageUsageEventKind, SecureCredentialHandle, TokenLease,
};
pub use canvas_interaction::{
    CanvasEditIntent, CanvasInteractionState, CanvasSuggestedMaterialConnection,
    CanvasSuggestedStreamBinding, CanvasSuggestion, CanvasSuggestionAcceptance, CanvasViewMode,
    GhostElement, GhostElementKind, StreamAnimationMode, StreamVisualKind, StreamVisualState,
    SuggestionSource, SuggestionStatus,
};
pub use commands::{
    CanvasPoint, CommandHistory, CommandHistoryEntry, CommandValue, DocumentCommand,
    StreamPortBinding, StreamSpecificationValue,
};
pub use diagnostics::{DiagnosticSeverity, DiagnosticSnapshot, DiagnosticSummary};
pub use entitlement_panel::{
    EntitlementActionId, EntitlementActionModel, EntitlementCommandModel, EntitlementIntent,
    EntitlementPanelState,
};
pub use entitlement_panel_presenter::EntitlementPanelPresentation;
pub use entitlement_panel_text::EntitlementPanelTextView;
pub use entitlement_panel_view::{
    EntitlementActionProminence, EntitlementPanelViewModel, EntitlementRenderableAction,
};
pub use entitlement_panel_widget::{EntitlementPanelWidgetEvent, EntitlementPanelWidgetModel};
pub use ids::{CanvasSuggestionId, SolveSnapshotId};
pub use quantity_presentation::{format_display_number, format_quantity, format_quantity_delta};
pub use run::{
    BubbleDewWindowSnapshot, PhaseStateSnapshot, RunStatus, SimulationMode, SolvePendingReason,
    SolveSessionState, SolveSnapshot, StepSnapshot, StreamStateSnapshot, UnitExecutionSnapshot,
};
pub use run_panel::{
    RunPanelActionId, RunPanelActionModel, RunPanelCommandModel, RunPanelIntent, RunPanelNotice,
    RunPanelNoticeLevel, RunPanelPackageSelection, RunPanelRecoveryAction,
    RunPanelRecoveryActionKind, RunPanelRecoveryMutation, RunPanelState, run_panel_failure_notice,
    run_panel_failure_recovery_action_for_diagnostic_code,
    run_panel_failure_title_for_diagnostic_code,
};
pub use run_panel_presenter::RunPanelPresentation;
pub use run_panel_text::RunPanelTextView;
pub use run_panel_view::{RunPanelActionProminence, RunPanelRenderableAction, RunPanelViewModel};
pub use run_panel_widget::{RunPanelRecoveryWidgetEvent, RunPanelWidgetEvent, RunPanelWidgetModel};
pub use state::{
    AppLogEntry, AppLogFeed, AppLogLevel, AppState, AppTheme, CanvasEditCommitResult,
    DocumentHistoryApplyResult, DocumentHistoryDirection, DraftValidationState, DraftValue,
    FieldDraft, InspectorDraftState, InspectorTarget, LocaleCode, PanelLayoutPreferences,
    ProjectPresentationCommand, ProjectPresentationState, ProjectSaveState, SelectionState,
    StreamConnectionEditResult, StreamInspectorCompositionComponentAddResult,
    StreamInspectorCompositionComponentRemoveResult, StreamInspectorDraftBatchCommitResult,
    StreamInspectorDraftBatchDiscardResult, StreamInspectorDraftCommitResult,
    StreamInspectorDraftDiscardResult, StreamInspectorDraftField, StreamInspectorDraftUpdateResult,
    StreamReconnectEditResult, UiPanelsState, UnitCreateResult, UnitInspectorDraftCommitResult,
    UnitInspectorDraftDiscardResult, UnitInspectorDraftField, UnitInspectorDraftUpdateResult,
    UserPreferences, WorkspaceState, inlet_pressure_limit, latest_snapshot, latest_snapshot_id,
    stale_snapshot, stream_inspector_draft_key, stream_inspector_draft_key_parts,
    unit_inspector_draft_fields, unit_inspector_draft_key, unit_inspector_draft_key_parts,
    unit_inspector_parameter_is_explicit, unit_inspector_parameter_value,
    unit_outlet_pressure_cannot_exceed_inlet,
};
pub use state::{StreamReconnect, StreamReconnectOptions, stream_reconnect_options};

#[cfg(test)]
mod tests;

pub use state::{
    CheckedFeedMolarFlowBatch, FeedMolarFlowBatchError, FeedMolarFlowBatchReceipt, InputUnitOrigin,
    NumericEditError, NumericEditEvent, NumericEditReceipt, NumericEditSession, NumericParseError,
    NumericParseOutcome, NumericPrecisionSource, parse_numeric_input,
};

pub use state::{
    NumericEditCommand, NumericFieldIssue, NumericFieldPresentation, NumericFieldSource,
};

pub use state::{DisplayUnitViewId, ViewDisplayUnits};
pub use state::{InputDiscardScope, InputEditCheckpoint, ProjectDepartureCheckpoint};

pub use flow_run::{FlowRunReceipt, FrozenFlowRun};
