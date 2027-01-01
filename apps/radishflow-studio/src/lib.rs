mod app_facade;
mod auth_cache_sync;
mod bootstrap;
mod builtin_property_package_data;
mod confirmed_input_action;
mod control_plane_client;
mod control_plane_sync;
pub mod design_specifications;
pub mod equation_actions;
pub mod equation_evidence;
pub mod equation_result_projection;
pub mod flow_plan_actions;
pub mod mixed_evidence;
pub mod mixed_result_projection;
pub mod modular_evidence;
mod modular_result_projection;
mod result_evidence;
mod result_evidence_text;
pub use confirmed_input_action::{StudioConfirmedInputAction, StudioInputAction};
mod document_history_driver;
mod document_lifecycle_driver;
mod entitlement_control;
mod entitlement_panel_driver;
mod entitlement_preflight;
mod entitlement_session_driver;
mod entitlement_session_host;
mod entitlement_session_host_presentation;
mod entitlement_session_host_runtime;
pub mod flow_actions;
pub mod headless;
mod inspector_draft_driver;
mod inspector_target_driver;
pub mod material_balance_actions;
pub mod modeling_actions;
pub mod modeling_recommendations;
pub mod modeling_specifications;
pub mod pr76_edit_session;
pub mod pr76_review;
pub mod pr76_workbench;
mod property_package_cache_root;
mod property_package_download;
mod property_package_download_client;
mod result_review;
pub mod run_actions;
pub use result_review::{
    EquipmentResultGuard, FlowResultGuard, FlowResultReview, equipment_origin_lines,
    flow_origin_lines,
};
pub mod outlet_temperature;
mod run_panel_driver;
mod solver_bridge;
mod studio_app_host;
mod studio_document_history_command;
mod studio_example_projects;
mod studio_gui_canvas_presentation;
mod studio_gui_canvas_widget;
mod studio_gui_command_registry;
mod studio_gui_driver;
mod studio_gui_host;
mod studio_gui_layout_store;
mod studio_gui_platform_host;
mod studio_gui_platform_timer_driver;
mod studio_gui_shortcut_router;
mod studio_gui_snapshot;
mod studio_gui_timer_host;
mod studio_gui_window_layout;
mod studio_gui_window_model;
mod studio_inspector_draft_command;
mod studio_inspector_target_command;
mod studio_local_rules;
mod studio_modeling_readiness;
mod studio_project_component_selection;
mod studio_property_package_selection;
mod studio_run_owner;
mod studio_runtime;
mod studio_stream_reconnect_presentation;
mod studio_window_host;
mod studio_window_host_manager;
mod studio_window_session;
mod studio_window_timer_driver;
#[doc(hidden)]
pub mod test_support;
mod workspace_control;
mod workspace_run_command;
mod workspace_run_owner;
pub use studio_run_owner::{
    SharedStudioRunOwner, StudioBackgroundRunAction, StudioBackgroundRunReply, StudioRunActivity,
    StudioRunId, StudioRunOutcome, StudioRunOwner, StudioRunSubmission, StudioRunSummary,
};
mod workspace_solve_service;

pub use app_facade::{
    StudioAppAuthCacheContext, StudioAppCommand, StudioAppCommandOutcome,
    StudioAppExecutionBoundary, StudioAppExecutionLane, StudioAppFacade,
    StudioAppMutableAuthCacheContext, StudioAppResultDispatch, StudioWorkspaceModeDispatch,
    StudioWorkspaceRunBlocked, StudioWorkspaceRunBlockedReason, StudioWorkspaceRunDispatch,
    StudioWorkspaceRunFailed, StudioWorkspaceRunFailedReason, StudioWorkspaceRunOutcome,
};
pub use auth_cache_sync::{
    apply_offline_refresh_to_auth_cache, build_auth_cache_index, build_offline_refresh_request,
    persist_downloaded_package_to_cache, persist_offline_refresh_manifests_to_cache,
    record_downloaded_package, sync_auth_cache_index,
};
pub use bootstrap::{
    StudioBootstrapConfig, StudioBootstrapDispatch, StudioBootstrapEntitlementSessionEvent,
    StudioBootstrapReport, StudioBootstrapTrigger, run_studio_bootstrap,
};
pub use control_plane_client::{
    HttpRadishFlowControlPlaneClient, RadishFlowControlPlaneClient,
    RadishFlowControlPlaneClientError, RadishFlowControlPlaneClientErrorKind,
    RadishFlowControlPlaneEndpoints, RadishFlowControlPlaneHttpMethod,
    RadishFlowControlPlaneHttpRequest, RadishFlowControlPlaneHttpResponse,
    RadishFlowControlPlaneHttpTransport, RadishFlowControlPlaneHttpTransportError,
    RadishFlowControlPlaneHttpTransportErrorKind, RadishFlowControlPlaneResponse,
    ReqwestRadishFlowControlPlaneHttpTransport, ReqwestRadishFlowControlPlaneHttpTransportOptions,
};
pub use control_plane_sync::{EntitlementSyncResult, RadishFlowControlPlaneSyncService};
pub use document_history_driver::{
    DocumentHistoryOutcome, dispatch_document_history, dispatch_document_history_at,
};
pub use document_lifecycle_driver::{
    DocumentLifecycleOutcome, FILE_SAVE_AS_COMMAND_ID, FILE_SAVE_COMMAND_ID,
    H3AssociationPreviewState, H3AssociationSaveTarget, H3FlowPreview, H3FlowRating, H3FlowReview,
    H3FlowReviewPhase, H3FlowReviewResult, H3FlowStream, H3PureWaterQualification,
    H3WaterPropertySource, PreparedFlowPlanSave, PreparedH3FlowAssociationSave,
    PreparedMixedRecycleSave, PreparedObjectIdentityInitialization, ProjectSaveCompatibility,
    StudioDocumentLifecycleAction, StudioDocumentLifecycleCommand, StudioH3AssociationEditor,
    StudioH3FlowReview, StudioH3Review, StudioProjectOpen, StudioReadOnlyProject, blank_pr76_app,
    dispatch_document_lifecycle, load_project_app_state, open_studio_project_for_editing,
    prepare_mixed_recycle_save, prepare_mixed_serial_recycle_save,
    prepare_object_identity_initialization, prepare_product_composition_save,
    project_save_compatibility, project_save_requires_upgrade, project_save_version,
    read_studio_project, read_studio_project_for_editing, read_studio_project_for_review,
    read_studio_project_with_support,
};
pub use entitlement_control::{
    StudioEntitlementAction, StudioEntitlementActionOutcome, StudioEntitlementFailure,
    StudioEntitlementFailureReason, StudioEntitlementOutcome,
    refresh_offline_lease_with_control_plane, sync_entitlement_with_control_plane,
};
pub use entitlement_panel_driver::{
    EntitlementPanelDriverOutcome, EntitlementPanelDriverState,
    EntitlementPanelWidgetDispatchOutcome, dispatch_entitlement_panel_intent_with_control_plane,
    dispatch_entitlement_panel_primary_action_with_control_plane,
    dispatch_entitlement_panel_widget_action_with_control_plane,
    dispatch_entitlement_panel_widget_event_with_control_plane,
    map_entitlement_intent_to_app_command, snapshot_entitlement_panel_driver_state,
};
pub use entitlement_preflight::{
    EntitlementPreflightAction, EntitlementPreflightDecision, EntitlementPreflightOutcome,
    EntitlementPreflightPolicy, EntitlementSessionBackoff, EntitlementSessionPolicy,
    EntitlementSessionRuntime, EntitlementSessionSchedule, EntitlementSessionState,
    EntitlementSessionTickOutcome, decide_entitlement_preflight_action,
    dispatch_entitlement_preflight_with_control_plane,
    dispatch_entitlement_session_tick_with_control_plane, record_entitlement_session_dispatch,
    record_entitlement_session_outcome, snapshot_entitlement_session_schedule,
};
pub use entitlement_session_driver::{
    EntitlementSessionDriverState, EntitlementSessionEvent, EntitlementSessionEventDriverOutcome,
    EntitlementSessionEventOutcome, EntitlementSessionPanelDriverOutcome,
    EntitlementSessionTickDriverOutcome, dispatch_entitlement_session_event_with_control_plane,
    dispatch_entitlement_session_panel_primary_action_with_control_plane,
    dispatch_entitlement_session_panel_widget_action_with_control_plane,
    dispatch_entitlement_session_panel_widget_event_with_control_plane,
    dispatch_entitlement_session_tick_driver_with_control_plane,
    snapshot_entitlement_session_driver_state,
};
pub use entitlement_session_host::{
    EntitlementSessionHostContext, EntitlementSessionHostDispatch, EntitlementSessionHostOutcome,
    EntitlementSessionHostSnapshot, EntitlementSessionHostState, EntitlementSessionHostTrigger,
    EntitlementSessionLifecycleEvent, EntitlementSessionTimerArm, EntitlementSessionTimerCommand,
    EntitlementSessionTimerReason,
    dispatch_entitlement_session_host_trigger_with_context_and_control_plane,
    dispatch_entitlement_session_host_trigger_with_control_plane,
    dispatch_entitlement_session_lifecycle_event_with_context_and_control_plane,
    dispatch_entitlement_session_lifecycle_event_with_control_plane,
    plan_entitlement_session_timer_command, snapshot_entitlement_session_host,
    snapshot_entitlement_session_host_state, snapshot_entitlement_session_host_with_context,
    snapshot_entitlement_session_panel_driver_state_with_host_notice,
};
pub use entitlement_session_host_presentation::{
    EntitlementSessionHostPresentation, EntitlementSessionHostTextView,
};
pub use entitlement_session_host_runtime::{
    EntitlementSessionHostRuntime, EntitlementSessionHostRuntimeDispatchOutcome,
    EntitlementSessionHostRuntimeOutput, EntitlementSessionHostTimerEffect,
};
pub use inspector_draft_driver::{
    InspectorCompositionComponentAddOutcome, InspectorCompositionComponentRemoveOutcome,
    InspectorCompositionNormalizeOutcome, InspectorDraftBatchCommitOutcome,
    InspectorDraftBatchDiscardOutcome, InspectorDraftCommitOutcome, InspectorDraftDiscardOutcome,
    InspectorDraftUpdateOutcome, add_inspector_composition_component,
    add_inspector_composition_component_at, commit_inspector_draft, commit_inspector_draft_at,
    commit_inspector_drafts, commit_inspector_drafts_at, discard_inspector_draft,
    discard_inspector_drafts, normalize_inspector_composition, normalize_inspector_composition_at,
    remove_inspector_composition_component, remove_inspector_composition_component_at,
    update_inspector_draft,
};
pub use inspector_target_driver::{
    InspectorTargetClearOutcome, InspectorTargetFocusOutcome, clear_inspector_target,
    focus_inspector_target,
};
pub use property_package_download::{
    PROPERTY_PACKAGE_DOWNLOAD_KIND, PROPERTY_PACKAGE_DOWNLOAD_SCHEMA_VERSION,
    PropertyPackageDownload, PropertyPackageDownloadAntoineCoefficients,
    PropertyPackageDownloadComponent, PropertyPackageDownloadLiquidPhaseModel,
    PropertyPackageDownloadMethod, PropertyPackageDownloadVaporPhaseModel,
    parse_property_package_download_json, persist_downloaded_package_response_to_cache,
};
pub use property_package_download_client::{
    HttpPropertyPackageDownloadFetcher, PropertyPackageDownloadFetchError,
    PropertyPackageDownloadFetchErrorKind, PropertyPackageDownloadFetcher,
    PropertyPackageDownloadHttpRequest, PropertyPackageDownloadHttpResponse,
    PropertyPackageDownloadHttpTransport, PropertyPackageDownloadHttpTransportError,
    PropertyPackageDownloadHttpTransportErrorKind, PropertyPackageDownloadResponse,
    PropertyPackageDownloadRetryPolicy, ReqwestPropertyPackageDownloadHttpTransport,
    ReqwestPropertyPackageDownloadHttpTransportOptions, download_property_package_to_cache,
    download_property_package_to_cache_with_retry_policy,
};
pub use run_panel_driver::{
    RunPanelDriverOutcome, RunPanelDriverState, RunPanelRecoveryOutcome,
    apply_run_panel_recovery_action, dispatch_run_panel_primary_action_with_auth_cache,
    dispatch_run_panel_widget_action_with_auth_cache, snapshot_run_panel_driver_state,
};
pub use solver_bridge::{
    CompletedWorkspaceSolve, PreparedWorkspaceSolve, StudioSolveRequest, WorkspaceExecutionOutcome,
    WorkspaceSolveProgress, complete_workspace_solve, next_solver_snapshot_sequence,
    prepare_workspace_solve, solve_workspace_from_auth_cache,
    solve_workspace_with_property_package,
};
pub use studio_app_host::{
    StudioAppHost, StudioAppHostChangeSet, StudioAppHostCloseEffects,
    StudioAppHostCloseWindowResult, StudioAppHostCommand, StudioAppHostCommandOutcome,
    StudioAppHostController, StudioAppHostDispatchEffects, StudioAppHostEntitlementTimerEffect,
    StudioAppHostEntitlementTimerState, StudioAppHostEntitlementTimerStateChange,
    StudioAppHostGlobalEventResult, StudioAppHostOpenWindowResult, StudioAppHostOutput,
    StudioAppHostProjection, StudioAppHostSnapshot, StudioAppHostState, StudioAppHostStore,
    StudioAppHostTimerSlotChange, StudioAppHostUiAction, StudioAppHostUiActionAvailability,
    StudioAppHostUiActionDisabledReason, StudioAppHostUiActionModel, StudioAppHostUiActionState,
    StudioAppHostUiCommandDispatchResult, StudioAppHostUiCommandGroup, StudioAppHostUiCommandModel,
    StudioAppHostWindowChange, StudioAppHostWindowDispatchResult,
    StudioAppHostWindowSelectionChange, StudioAppHostWindowSnapshot, StudioAppHostWindowState,
};
pub use studio_document_history_command::{
    EDIT_REDO_COMMAND_ID, EDIT_UNDO_COMMAND_ID, StudioDocumentHistoryCommand,
    document_history_command_from_id,
};
pub use studio_example_projects::{StudioExampleProjectModel, studio_example_project_models};
pub use studio_gui_canvas_presentation::{
    StudioGuiCanvasCommandResultCommandSurfaceViewModel, StudioGuiCanvasCommandResultViewModel,
    StudioGuiCanvasCommandTargetViewModel, StudioGuiCanvasFocusCalloutViewModel,
    StudioGuiCanvasLegendItemViewModel, StudioGuiCanvasLegendViewModel,
    StudioGuiCanvasObjectListFilterOptionViewModel, StudioGuiCanvasObjectListItemViewModel,
    StudioGuiCanvasObjectListViewModel, StudioGuiCanvasPendingEditViewModel,
    StudioGuiCanvasPlaceUnitKind, StudioGuiCanvasPlaceUnitOptionViewModel,
    StudioGuiCanvasPlaceUnitPaletteViewModel, StudioGuiCanvasPresentation,
    StudioGuiCanvasRunStatusViewModel, StudioGuiCanvasSelectionViewModel,
    StudioGuiCanvasStatusBadgeViewModel, StudioGuiCanvasStreamLineEndpointViewModel,
    StudioGuiCanvasStreamLineViewModel, StudioGuiCanvasSuggestionViewModel,
    StudioGuiCanvasTextView, StudioGuiCanvasUnitBlockViewModel, StudioGuiCanvasUnitPortViewModel,
    StudioGuiCanvasViewModel, StudioGuiCanvasViewportFocusViewModel,
    StudioGuiCanvasViewportViewModel,
};
pub use studio_gui_canvas_widget::{
    StudioGuiCanvasActionId, StudioGuiCanvasRenderableAction,
    StudioGuiCanvasUnitLayoutNudgeDirection, StudioGuiCanvasWidgetEvent,
    StudioGuiCanvasWidgetModel,
};
pub use studio_gui_command_registry::{
    StudioGuiCommandEntry, StudioGuiCommandGroup, StudioGuiCommandMenuCommandModel,
    StudioGuiCommandMenuNode, StudioGuiCommandPresentation, StudioGuiCommandRegistry,
    StudioGuiCommandSection, StudioGuiShortcut, StudioGuiShortcutKey, StudioGuiShortcutModifier,
    StudioGuiShortcutPlatform,
};
pub use studio_gui_driver::{
    StudioGuiDriver, StudioGuiDriverDispatch, StudioGuiDriverOutcome, StudioGuiEvent,
};
pub use studio_gui_host::{
    StudioGuiCanvasDiagnosticState, StudioGuiCanvasInteractionAction, StudioGuiCanvasState,
    StudioGuiCanvasStreamEndpointState, StudioGuiCanvasStreamState, StudioGuiCanvasUnitPortState,
    StudioGuiCanvasUnitState, StudioGuiHost, StudioGuiHostCanvasInteractionResult,
    StudioGuiHostCanvasSuggestionResult, StudioGuiHostCanvasUnitLayoutMoveResult,
    StudioGuiHostCloseWindowResult, StudioGuiHostCommand, StudioGuiHostCommandOutcome,
    StudioGuiHostDispatch, StudioGuiHostGlobalEventDispatch, StudioGuiHostLifecycleDispatch,
    StudioGuiHostLifecycleEvent, StudioGuiHostUiCommandDispatchResult,
    StudioGuiHostWindowDropPreviewClearResult, StudioGuiHostWindowDropTargetApplyResult,
    StudioGuiHostWindowDropTargetQueryResult, StudioGuiHostWindowLayoutUpdateResult,
    StudioGuiHostWindowOpened,
};
pub use studio_gui_layout_store::{
    load_persisted_canvas_viewport, save_persisted_canvas_layout,
    save_persisted_canvas_unit_positions, save_persisted_canvas_viewport,
};
pub use studio_gui_platform_host::{
    StudioGuiPlatformAsyncRound, StudioGuiPlatformAsyncRoundAction,
    StudioGuiPlatformAsyncRoundInput, StudioGuiPlatformDispatch, StudioGuiPlatformDueTimerDrain,
    StudioGuiPlatformExecutedAsyncRound, StudioGuiPlatformExecutedAsyncRoundAction,
    StudioGuiPlatformExecutedDispatch, StudioGuiPlatformExecutedDueTimerDrain,
    StudioGuiPlatformExecutedNativeTimerCallbackBatch,
    StudioGuiPlatformExecutedNativeTimerCallbackOutcome, StudioGuiPlatformHost,
    StudioGuiPlatformNativeTimerCallbackBatch, StudioGuiPlatformNativeTimerCallbackOutcome,
    StudioGuiPlatformTimerExecutionOutcome, StudioGuiPlatformTimerExecutor,
    StudioGuiPlatformTimerExecutorResponse, StudioGuiPlatformTimerFollowUpCommand,
    StudioGuiPlatformTimerHostOutcome, StudioGuiPlatformTimerRequest,
    StudioGuiPlatformTimerStartFailedFeedback, StudioGuiPlatformTimerStartFailedFeedbackBatch,
    StudioGuiPlatformTimerStartFailedFeedbackEntry, StudioGuiPlatformTimerStartFailedOutcome,
    StudioGuiPlatformTimerStartedFeedback, StudioGuiPlatformTimerStartedFeedbackBatch,
    StudioGuiPlatformTimerStartedFeedbackEntry, StudioGuiPlatformTimerStartedOutcome,
};
pub use studio_gui_platform_timer_driver::{
    StudioGuiPlatformNativeTimerId, StudioGuiPlatformTimerBinding,
    StudioGuiPlatformTimerCallbackResolution, StudioGuiPlatformTimerCommand,
    StudioGuiPlatformTimerDriverState, StudioGuiPlatformTimerStartAckResult,
    StudioGuiPlatformTimerStartAckStatus, StudioGuiPlatformTimerStartFailureResult,
    StudioGuiPlatformTimerStartFailureStatus,
};
pub use studio_gui_shortcut_router::{
    StudioGuiFocusContext, StudioGuiShortcutIgnoreReason, StudioGuiShortcutRoute, route_shortcut,
};
pub use studio_gui_snapshot::{
    StudioGuiDiagnosticStreamSnapshot, StudioGuiFailureDiagnosticContextSnapshot,
    StudioGuiFailureDiagnosticPortSnapshot, StudioGuiInspectorCompositionComponentActionSnapshot,
    StudioGuiInspectorCompositionSummarySnapshot, StudioGuiInspectorConnectionActionSnapshot,
    StudioGuiInspectorPropertyNoticeSnapshot, StudioGuiInspectorTargetDetailSnapshot,
    StudioGuiInspectorTargetFieldSnapshot, StudioGuiInspectorTargetFieldValidationSnapshot,
    StudioGuiInspectorTargetFieldValueKindSnapshot, StudioGuiInspectorTargetPortSnapshot,
    StudioGuiInspectorTargetSummaryRowSnapshot, StudioGuiProjectComponentChoiceSnapshot,
    StudioGuiPropertyPackageChoiceSnapshot, StudioGuiRuntimeSnapshot, StudioGuiSnapshot,
    StudioGuiWorkspaceDocumentSnapshot,
};
pub use studio_gui_timer_host::{
    StudioGuiNativeTimerDueEvent, StudioGuiNativeTimerEffects, StudioGuiNativeTimerOperation,
    StudioGuiNativeTimerRuntime, StudioGuiNativeTimerSchedule,
};
pub use studio_gui_window_layout::{
    StudioGuiWindowAreaId, StudioGuiWindowDockPlacement, StudioGuiWindowDockRegion,
    StudioGuiWindowDropTarget, StudioGuiWindowDropTargetKind, StudioGuiWindowDropTargetQuery,
    StudioGuiWindowLayoutModel, StudioGuiWindowLayoutMutation,
    StudioGuiWindowLayoutPersistenceState, StudioGuiWindowLayoutScope,
    StudioGuiWindowLayoutScopeKind, StudioGuiWindowLayoutState, StudioGuiWindowPanelDisplayMode,
    StudioGuiWindowPanelLayout, StudioGuiWindowPanelLayoutState, StudioGuiWindowRegionWeight,
    StudioGuiWindowStackGroupLayout, StudioGuiWindowStackGroupState, StudioGuiWindowStackTabLayout,
    StudioGuiWindowTitlebarModel,
};
pub use studio_gui_window_model::{
    ResultExecutionLocation, StudioGuiQuantityPresentationError, StudioGuiWindowCanvasAreaModel,
    StudioGuiWindowCommandActionModel, StudioGuiWindowCommandAreaModel,
    StudioGuiWindowCommandListItemModel, StudioGuiWindowCommandListSectionModel,
    StudioGuiWindowCommandPaletteItemModel, StudioGuiWindowCompositionResultModel,
    StudioGuiWindowContextToolbarItemModel, StudioGuiWindowContextToolbarItemTarget,
    StudioGuiWindowContextToolbarModel, StudioGuiWindowContextToolbarSectionModel,
    StudioGuiWindowContextToolbarStatusModel, StudioGuiWindowDiagnosticModel,
    StudioGuiWindowDiagnosticTargetActionModel, StudioGuiWindowDropPreviewModel,
    StudioGuiWindowDropPreviewOverlayModel, StudioGuiWindowDropPreviewState,
    StudioGuiWindowFailureDiagnosticDetailModel, StudioGuiWindowFailureDiagnosticPortTargetModel,
    StudioGuiWindowFailureResultModel, StudioGuiWindowHeaderModel,
    StudioGuiWindowHomeCaseTileModel, StudioGuiWindowHomeCaseTileSource,
    StudioGuiWindowHomeCaseTileStatus, StudioGuiWindowHomeModel, StudioGuiWindowHomePreviewModel,
    StudioGuiWindowInspectorCompositionComponentActionModel,
    StudioGuiWindowInspectorCompositionSummaryModel, StudioGuiWindowInspectorConnectionActionModel,
    StudioGuiWindowInspectorPropertyNoticeModel, StudioGuiWindowInspectorTargetDetailModel,
    StudioGuiWindowInspectorTargetFieldModel, StudioGuiWindowInspectorTargetModel,
    StudioGuiWindowInspectorTargetPortModel, StudioGuiWindowInspectorTargetSummaryRowModel,
    StudioGuiWindowModel, StudioGuiWindowModuleResultsModel, StudioGuiWindowModuleResultsState,
    StudioGuiWindowModuleSettingsModel, StudioGuiWindowModuleSettingsParameterSummaryModel,
    StudioGuiWindowModuleSettingsState, StudioGuiWindowPhaseResultModel,
    StudioGuiWindowPropertyComponentModel, StudioGuiWindowPropertyMetricModel,
    StudioGuiWindowPropertyPackageModel, StudioGuiWindowPropertyPageModel,
    StudioGuiWindowResultInspectorComparisonModel,
    StudioGuiWindowResultInspectorComparisonRowModel,
    StudioGuiWindowResultInspectorCompositionComparisonRowModel,
    StudioGuiWindowResultInspectorModel, StudioGuiWindowResultInspectorPhaseComparisonRowModel,
    StudioGuiWindowResultInspectorStreamOptionModel, StudioGuiWindowResultReviewSummaryModel,
    StudioGuiWindowResultReviewUnitModel, StudioGuiWindowRuntimeAreaModel,
    StudioGuiWindowSolveSnapshotModel, StudioGuiWindowSolveStepModel,
    StudioGuiWindowStaleSolveSnapshotModel, StudioGuiWindowStatusSummaryMetricModel,
    StudioGuiWindowStatusSummaryModel, StudioGuiWindowStreamResultModel,
    StudioGuiWindowStreamResultReferenceModel, StudioGuiWindowStreamSummaryRowModel,
    StudioGuiWindowToolbarItemModel, StudioGuiWindowToolbarSectionModel,
    StudioGuiWindowUnitExecutionResultModel,
};
pub use studio_inspector_draft_command::{
    StudioInspectorCompositionComponentAddCommand,
    StudioInspectorCompositionComponentRemoveCommand, StudioInspectorCompositionNormalizeCommand,
    StudioInspectorDraftBatchCommitCommand, StudioInspectorDraftBatchDiscardCommand,
    StudioInspectorDraftCommitCommand, StudioInspectorDraftDiscardCommand,
    StudioInspectorDraftUpdateCommand, inspector_composition_component_add_command_from_id,
    inspector_composition_component_add_command_id,
    inspector_composition_component_remove_command_from_id,
    inspector_composition_component_remove_command_id,
    inspector_composition_normalize_command_from_id, inspector_composition_normalize_command_id,
    inspector_draft_batch_commit_command_from_id, inspector_draft_batch_commit_command_id,
    inspector_draft_batch_discard_command_from_id, inspector_draft_batch_discard_command_id,
    inspector_draft_commit_command_from_id, inspector_draft_commit_command_id,
    inspector_draft_discard_command_from_id, inspector_draft_discard_command_id,
    inspector_draft_update_command_from_id, inspector_draft_update_command_id,
};
pub use studio_inspector_target_command::{
    inspector_target_command_id, inspector_target_from_command_id,
};
pub use studio_modeling_readiness::{
    StudioModelingFocusTarget, StudioModelingReadinessTask, StudioModelingRunBlocker,
    StudioModelingUnitParameter, studio_modeling_report_run_blocker,
    studio_modeling_run_blocked_detail_en, studio_modeling_run_blocked_detail_zh,
    studio_modeling_run_blocked_title_en, studio_modeling_run_blocked_title_zh,
    studio_modeling_run_blocker,
};
pub use studio_project_component_selection::{
    PROJECT_COMPONENT_REMOVE_COMMAND_PREFIX, PROJECT_COMPONENT_SELECT_COMMAND_PREFIX,
    ProjectComponentSelectionOutcome, STUDIO_BUILTIN_PROJECT_COMPONENTS,
    StudioBuiltinProjectComponent, StudioProjectComponentSelectionCommand,
    builtin_project_component, project_component_remove_command_from_id,
    project_component_remove_command_id, project_component_select_command_from_id,
    project_component_select_command_id, remove_project_component, remove_project_component_at,
    select_project_component, select_project_component_at,
};
pub use studio_property_package_selection::{
    PROPERTY_PACKAGE_SELECT_COMMAND_PREFIX, PropertyPackageSelectionOutcome,
    STUDIO_BUILTIN_PROPERTY_PACKAGES, StudioBuiltinPropertyPackage,
    StudioPropertyPackageSelectionCommand, builtin_property_package,
    property_package_select_command_from_id, property_package_select_command_id,
    select_property_package, select_property_package_at,
};
pub use studio_runtime::{
    StudioRuntime, StudioRuntimeConfig, StudioRuntimeDispatch, StudioRuntimeEffect,
    StudioRuntimeEntitlementPreflight, StudioRuntimeEntitlementSeed,
    StudioRuntimeEntitlementSessionEvent, StudioRuntimeHostAckResult, StudioRuntimeHostAckStatus,
    StudioRuntimeHostEffect, StudioRuntimeHostEffectId, StudioRuntimeHostFollowUp,
    StudioRuntimeOutput, StudioRuntimeReport, StudioRuntimeTimerHandleSlot,
    StudioRuntimeTimerHostCommand, StudioRuntimeTimerHostState, StudioRuntimeTimerHostTransition,
    StudioRuntimeTrigger, StudioRuntimeUntitledProject,
};
pub use studio_window_host::{
    StudioRuntimeHostPort, StudioRuntimeHostPortOutput, StudioWindowHostEvent, StudioWindowHostId,
    StudioWindowHostLifecycleEvent, StudioWindowHostRegistration, StudioWindowHostRetirement,
    StudioWindowHostRole, StudioWindowHostShutdown, StudioWindowHostState,
    StudioWindowHostTimerDriverCommand,
};
pub use studio_window_host_manager::{
    StudioAppWindowHostCanvasInteractionResult, StudioAppWindowHostClose,
    StudioAppWindowHostCommand, StudioAppWindowHostCommandOutcome, StudioAppWindowHostDispatch,
    StudioAppWindowHostGlobalEvent, StudioAppWindowHostManager, StudioAppWindowHostOpenWindow,
    StudioAppWindowHostUiAction, StudioAppWindowHostUiActionAvailability,
    StudioAppWindowHostUiActionDisabledReason, StudioAppWindowHostUiActionState,
    StudioCanvasInteractionAction,
};
pub use studio_window_session::{
    StudioWindowSession, StudioWindowSessionDispatch, StudioWindowSessionOpenWindow,
    StudioWindowSessionShutdown,
};
pub use studio_window_timer_driver::{
    StudioWindowNativeTimerBinding, StudioWindowNativeTimerHandleId,
    StudioWindowPendingTimerBinding, StudioWindowTimerDriverAckResult,
    StudioWindowTimerDriverAckStatus, StudioWindowTimerDriverState,
    StudioWindowTimerDriverTransition,
};
pub use workspace_control::{
    RunPanelWidgetDispatchOutcome, WorkspaceControlAction, WorkspaceControlActionOutcome,
    WorkspaceControlState, dispatch_run_panel_intent_with_auth_cache,
    dispatch_run_panel_widget_event_with_auth_cache,
    dispatch_workspace_control_action_with_auth_cache,
    map_run_panel_intent_to_workspace_control_action,
    map_run_panel_package_selection_to_workspace_run_package_selection,
    map_workspace_control_state_to_run_panel_state, snapshot_workspace_control_state,
};
pub use workspace_run_command::{
    WorkspaceRunCommand, WorkspaceRunDispatchResult, WorkspaceRunPackageSelection,
    dispatch_workspace_run_from_auth_cache, resolve_workspace_run_package_id,
};
pub use workspace_solve_service::{
    WorkspaceSolveDispatch, WorkspaceSolveService, WorkspaceSolveSkipReason, WorkspaceSolveTrigger,
    build_workspace_solve_request,
};

pub use property_package_cache_root::PropertyPackageCacheRoot;

pub use workspace_run_owner::{
    RunAuthorizationRefusal, UnitControlReply, UnitRunCommand, UnitRunControl, UnitRunPhase,
    WorkspaceExecutionTrace, WorkspaceRunBlock, WorkspaceRunCancelReason, WorkspaceRunCancelReply,
    WorkspaceRunOwner, WorkspaceRunPhase, WorkspaceRunProgress, WorkspaceRunState,
    WorkspaceRunSubmission, WorkspaceRunSummary, WorkspaceTraceCoverage, WorkspaceTraceDiagnostic,
    WorkspaceTracePackage, WorkspaceTracePhase, WorkspaceTraceRecord, WorkspaceTraceStep,
    WorkspaceTraceStop, WorkspaceTraceStreams,
};

#[cfg(test)]
mod qs1_test_support;
#[cfg(test)]
mod qs2_test_support;
#[cfg(test)]
mod qs3_test_support;
#[cfg(test)]
mod qs4_test_support;
