use std::ops::ControlFlow;
use std::path::Path;

use rf_solver::SolveFailureContext;
use rf_store::StoredAuthCacheIndex;
use rf_types::{ErrorCode, RfError, RfResult};
use rf_ui::{
    AppLogEntry, AppLogLevel, AppState, DiagnosticSeverity, DiagnosticSummary, DraftValue,
    RunStatus, SimulationMode, SolvePendingReason, latest_snapshot, latest_snapshot_id,
};

use crate::{
    StudioModelingReadinessTask, StudioSolveRequest, WorkspaceRunCommand,
    WorkspaceRunPackageSelection, WorkspaceSolveDispatch, WorkspaceSolveService,
    WorkspaceSolveSkipReason, WorkspaceSolveTrigger, resolve_workspace_run_package_id,
    solver_bridge::WORKSPACE_RUN_DIAGNOSTIC_LOCAL_CACHE_UNAVAILABLE,
    studio_modeling_run_blocked_detail_en,
    workspace_run_command::{
        WORKSPACE_RUN_DIAGNOSTIC_CACHED_PACKAGE_MISSING,
        WORKSPACE_RUN_DIAGNOSTIC_ENTITLEMENT_MISMATCH,
        WORKSPACE_RUN_DIAGNOSTIC_EXPLICIT_PACKAGE_SELECTION_REQUIRED,
        WORKSPACE_RUN_DIAGNOSTIC_INVALID_SELECTION,
    },
    workspace_run_owner::FlowSubmissionError,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioAppCommand {
    RunWorkspace(WorkspaceRunCommand),
    ResumeWorkspace(WorkspaceRunPackageSelection),
    SetWorkspaceSimulationMode(SimulationMode),
    SyncEntitlement,
    RefreshOfflineLease,
}

impl StudioAppCommand {
    pub fn run_workspace(command: WorkspaceRunCommand) -> Self {
        Self::RunWorkspace(command)
    }

    pub fn resume_workspace(selection: WorkspaceRunPackageSelection) -> Self {
        Self::ResumeWorkspace(selection)
    }

    pub fn set_workspace_simulation_mode(mode: SimulationMode) -> Self {
        Self::SetWorkspaceSimulationMode(mode)
    }

    pub fn sync_entitlement() -> Self {
        Self::SyncEntitlement
    }

    pub fn refresh_offline_lease() -> Self {
        Self::RefreshOfflineLease
    }

    pub fn execution_boundary(&self) -> StudioAppExecutionBoundary {
        match self {
            Self::RunWorkspace(_) | Self::ResumeWorkspace(_) => {
                StudioAppExecutionBoundary::Inline(StudioAppExecutionLane::WorkspaceSolve)
            }
            Self::SetWorkspaceSimulationMode(_) => {
                StudioAppExecutionBoundary::Inline(StudioAppExecutionLane::WorkspaceControl)
            }
            Self::SyncEntitlement | Self::RefreshOfflineLease => {
                StudioAppExecutionBoundary::Inline(StudioAppExecutionLane::EntitlementControl)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioAppExecutionLane {
    WorkspaceSolve,
    WorkspaceControl,
    EntitlementControl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioAppExecutionBoundary {
    Inline(StudioAppExecutionLane),
    Background(StudioAppExecutionLane),
}

#[derive(Debug, Clone, Copy)]
pub struct StudioAppAuthCacheContext<'a> {
    pub cache_root: &'a Path,
    pub auth_cache_index: &'a StoredAuthCacheIndex,
}

impl<'a> StudioAppAuthCacheContext<'a> {
    pub fn new(cache_root: &'a Path, auth_cache_index: &'a StoredAuthCacheIndex) -> Self {
        Self {
            cache_root,
            auth_cache_index,
        }
    }
}

#[derive(Debug)]
pub struct StudioAppMutableAuthCacheContext<'a> {
    pub cache_root: &'a Path,
    pub auth_cache_index: &'a mut StoredAuthCacheIndex,
}

impl<'a> StudioAppMutableAuthCacheContext<'a> {
    pub fn new(cache_root: &'a Path, auth_cache_index: &'a mut StoredAuthCacheIndex) -> Self {
        Self {
            cache_root,
            auth_cache_index,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioWorkspaceRunDispatch {
    pub formal_receipt: Option<Box<crate::run_actions::StudioRunReply>>,
    pub package_id: Option<String>,
    pub outcome: StudioWorkspaceRunOutcome,
    pub simulation_mode: SimulationMode,
    pub pending_reason: Option<SolvePendingReason>,
    pub latest_snapshot_id: Option<String>,
    pub latest_snapshot_summary: Option<String>,
    pub run_status: RunStatus,
    pub log_entry_count: usize,
    pub latest_log_entry: Option<AppLogEntry>,
}

impl StudioWorkspaceRunDispatch {
    fn with_formal_receipt(mut self, app: &AppState, previous: Option<crate::StudioRunId>) -> Self {
        self.formal_receipt = Some(Box::new(crate::run_actions::normalize_flow_dispatch(
            app,
            previous,
            self.clone(),
        )));
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioWorkspaceRunBlockedReason {
    CachedPackageMissing,
    ExplicitPackageSelectionRequired,
    EntitlementMismatch,
    InvalidSelection,
    ModelingInputsNotReady,
    MissingProjectComponents,
    PendingInspectorDrafts,
    PendingFlowPlanDrafts,
    FlowPlanNotReady,
    UnnormalizedStreamComposition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioWorkspaceRunBlocked {
    pub reason: StudioWorkspaceRunBlockedReason,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioWorkspaceRunFailedReason {
    LocalCacheUnavailable,
    SolveFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioWorkspaceRunFailed {
    pub reason: StudioWorkspaceRunFailedReason,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioWorkspaceRunOutcome {
    Started(StudioSolveRequest),
    Background(crate::StudioRunSubmission),
    Skipped(WorkspaceSolveSkipReason),
    Blocked(StudioWorkspaceRunBlocked),
    Failed(StudioWorkspaceRunFailed),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioWorkspaceModeDispatch {
    pub simulation_mode: SimulationMode,
    pub pending_reason: Option<SolvePendingReason>,
    pub latest_snapshot_id: Option<String>,
    pub latest_snapshot_summary: Option<String>,
    pub run_status: RunStatus,
    pub log_entry_count: usize,
    pub latest_log_entry: Option<AppLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioAppResultDispatch {
    WorkspaceRun(StudioWorkspaceRunDispatch),
    WorkspaceMode(StudioWorkspaceModeDispatch),
    Entitlement(crate::StudioEntitlementActionOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioAppCommandOutcome {
    pub boundary: StudioAppExecutionBoundary,
    pub dispatch: StudioAppResultDispatch,
}

#[derive(Debug, Clone, Default)]
pub struct StudioAppFacade {
    solve_service: WorkspaceSolveService,
    pub(crate) background: Option<crate::studio_run_owner::BackgroundRunSession>,
}

impl StudioAppFacade {
    fn execution_boundary(&self, command: &StudioAppCommand) -> StudioAppExecutionBoundary {
        if self.background.is_some()
            && matches!(
                command,
                StudioAppCommand::RunWorkspace(_) | StudioAppCommand::ResumeWorkspace(_)
            )
        {
            StudioAppExecutionBoundary::Background(StudioAppExecutionLane::WorkspaceSolve)
        } else {
            command.execution_boundary()
        }
    }
    pub fn new() -> Self {
        Self::default()
    }

    pub fn execute_with_auth_cache(
        &self,
        app_state: &mut AppState,
        context: &StudioAppAuthCacheContext<'_>,
        command: &StudioAppCommand,
    ) -> RfResult<StudioAppCommandOutcome> {
        let boundary = self.execution_boundary(command);
        let dispatch = match command {
            StudioAppCommand::RunWorkspace(run_command) => StudioAppResultDispatch::WorkspaceRun(
                self.run_workspace_from_auth_cache(app_state, context, run_command)?,
            ),
            StudioAppCommand::ResumeWorkspace(selection) => StudioAppResultDispatch::WorkspaceRun(
                self.resume_workspace_from_auth_cache(app_state, context, selection)?,
            ),
            StudioAppCommand::SetWorkspaceSimulationMode(mode) => {
                StudioAppResultDispatch::WorkspaceMode(
                    self.set_workspace_simulation_mode(app_state, *mode),
                )
            }
            StudioAppCommand::SyncEntitlement | StudioAppCommand::RefreshOfflineLease => {
                return Err(RfError::invalid_input(
                    "control plane entitlement commands require mutable auth cache context and access token",
                ));
            }
        };

        Ok(StudioAppCommandOutcome { boundary, dispatch })
    }

    pub fn execute_with_control_plane<Client>(
        &self,
        app_state: &mut AppState,
        context: &mut StudioAppMutableAuthCacheContext<'_>,
        control_plane_client: &Client,
        access_token: &str,
        command: &StudioAppCommand,
    ) -> RfResult<StudioAppCommandOutcome>
    where
        Client: crate::RadishFlowControlPlaneClient,
    {
        let boundary = self.execution_boundary(command);
        let dispatch = match command {
            StudioAppCommand::RunWorkspace(run_command) => {
                let readonly_context =
                    StudioAppAuthCacheContext::new(context.cache_root, &*context.auth_cache_index);
                StudioAppResultDispatch::WorkspaceRun(self.run_workspace_from_auth_cache(
                    app_state,
                    &readonly_context,
                    run_command,
                )?)
            }
            StudioAppCommand::ResumeWorkspace(selection) => {
                let readonly_context =
                    StudioAppAuthCacheContext::new(context.cache_root, &*context.auth_cache_index);
                StudioAppResultDispatch::WorkspaceRun(self.resume_workspace_from_auth_cache(
                    app_state,
                    &readonly_context,
                    selection,
                )?)
            }
            StudioAppCommand::SetWorkspaceSimulationMode(mode) => {
                StudioAppResultDispatch::WorkspaceMode(
                    self.set_workspace_simulation_mode(app_state, *mode),
                )
            }
            StudioAppCommand::SyncEntitlement => {
                StudioAppResultDispatch::Entitlement(crate::sync_entitlement_with_control_plane(
                    control_plane_client,
                    app_state,
                    access_token,
                ))
            }
            StudioAppCommand::RefreshOfflineLease => StudioAppResultDispatch::Entitlement(
                crate::refresh_offline_lease_with_control_plane(
                    control_plane_client,
                    app_state,
                    context.cache_root,
                    context.auth_cache_index,
                    access_token,
                ),
            ),
        };

        Ok(StudioAppCommandOutcome { boundary, dispatch })
    }

    pub fn run_workspace_from_auth_cache(
        &self,
        app_state: &mut AppState,
        context: &StudioAppAuthCacheContext<'_>,
        command: &WorkspaceRunCommand,
    ) -> RfResult<StudioWorkspaceRunDispatch> {
        if let Some(background) = &self.background {
            let submission = background.owner.borrow_mut().submit_flow_typed(
                app_state,
                background.root.clone(),
                context.auth_cache_index,
                command,
                std::time::SystemTime::now(),
            );
            return background_run_dispatch(app_state, None, submission);
        }
        let previous = crate::run_actions::flow_execution_id(app_state);
        let dispatch = self.run_workspace_inline(app_state, context, command);
        Ok(dispatch.with_formal_receipt(app_state, previous))
    }

    fn run_workspace_inline(
        &self,
        app_state: &mut AppState,
        context: &StudioAppAuthCacheContext<'_>,
        command: &WorkspaceRunCommand,
    ) -> StudioWorkspaceRunDispatch {
        let package_id =
            match preflight_workspace_run(app_state, Some(context.auth_cache_index), command)
                .for_dispatch(app_state)
            {
                ControlFlow::Continue(id) => id,
                ControlFlow::Break(dispatch) => return dispatch,
            };

        let outcome = match self.solve_service.dispatch_from_auth_cache(
            app_state,
            context.cache_root,
            context.auth_cache_index,
            package_id.clone(),
            command.trigger,
        ) {
            Ok(dispatch) => map_workspace_solve_dispatch(dispatch),
            Err(error) => StudioWorkspaceRunOutcome::Failed(map_workspace_run_failed(
                app_state,
                &package_id,
                &error,
            )),
        };
        record_workspace_run_outcome(app_state, &outcome);
        map_workspace_run_dispatch(app_state, Some(package_id), outcome)
    }

    pub(crate) fn run_workspace_project_model(
        &self,
        app: &mut AppState,
    ) -> crate::run_actions::StudioRunReply {
        let previous = crate::run_actions::flow_execution_id(app);
        let command = WorkspaceRunCommand::new(
            WorkspaceSolveTrigger::Manual,
            WorkspaceRunPackageSelection::Preferred,
        );
        let outcome = match preflight_workspace_run(app, None, &command) {
            WorkspaceRunPreflight::Blocked { blocked, .. } => {
                StudioWorkspaceRunOutcome::Blocked(blocked)
            }
            WorkspaceRunPreflight::Skipped(reason) => StudioWorkspaceRunOutcome::Skipped(reason),
            WorkspaceRunPreflight::Ready(source) => {
                let run = (|| {
                    let request = self.solve_service.build_request(app, &source)?;
                    app.request_manual_run();
                    let mut completion =
                        crate::solver_bridge::prepare_workspace_solve(app, &request)?
                            .execute_project_model();
                    crate::solver_bridge::complete_workspace_solve(app, &mut completion);
                    completion.completion_result()?;
                    Ok(request)
                })();
                match run {
                    Ok(request) => StudioWorkspaceRunOutcome::Started(request),
                    Err(error) => StudioWorkspaceRunOutcome::Failed(map_workspace_run_failed(
                        app, &source, &error,
                    )),
                }
            }
        };
        record_workspace_run_outcome(app, &outcome);
        let dispatch = map_workspace_run_dispatch(app, None, outcome);
        crate::run_actions::normalize_flow_dispatch(app, previous, dispatch)
    }

    pub fn resume_workspace_from_auth_cache(
        &self,
        app_state: &mut AppState,
        context: &StudioAppAuthCacheContext<'_>,
        selection: &WorkspaceRunPackageSelection,
    ) -> RfResult<StudioWorkspaceRunDispatch> {
        // Check this explicit request while still on Hold. The actual submission
        // below uses Automatic, including its method-specific run policy.
        let check = WorkspaceRunCommand::new(WorkspaceSolveTrigger::Manual, selection.clone());
        let package_id =
            match preflight_workspace_run(app_state, Some(context.auth_cache_index), &check)
                .for_dispatch(app_state)
            {
                ControlFlow::Continue(id) => id,
                ControlFlow::Break(dispatch) => {
                    return Ok(dispatch.with_formal_receipt(app_state, None));
                }
            };

        if let Some(background) = &self.background {
            let submission = background.owner.borrow_mut().resume_flow(
                app_state,
                background.root.clone(),
                context.auth_cache_index,
                &package_id,
                std::time::SystemTime::now(),
            );
            let busy_package =
                matches!(submission, Ok(crate::StudioRunSubmission::Busy(_))).then_some(package_id);
            return background_run_dispatch(app_state, busy_package, submission);
        }
        activate_for_resume(app_state);

        self.run_workspace_from_auth_cache(
            app_state,
            context,
            &WorkspaceRunCommand::new(WorkspaceSolveTrigger::Automatic, selection.clone()),
        )
    }

    pub fn set_workspace_simulation_mode(
        &self,
        app_state: &mut AppState,
        mode: SimulationMode,
    ) -> StudioWorkspaceModeDispatch {
        if app_state.workspace.solve_session.mode == SimulationMode::Hold
            && mode == SimulationMode::Active
            && let Some(background) = &self.background
        {
            background.owner.borrow_mut().workspace_reactivated();
        }
        app_state.set_simulation_mode(mode);
        app_state.push_log(
            AppLogLevel::Info,
            format!(
                "Set workspace simulation mode to {}",
                describe_simulation_mode(mode)
            ),
        );
        map_workspace_mode_dispatch(app_state)
    }
}

pub(crate) enum WorkspaceRunPreflight {
    Ready(String),
    Skipped(WorkspaceSolveSkipReason),
    Blocked {
        package_id: Option<String>,
        blocked: StudioWorkspaceRunBlocked,
    },
}

impl WorkspaceRunPreflight {
    fn for_dispatch(self, app: &mut AppState) -> ControlFlow<StudioWorkspaceRunDispatch, String> {
        let (package_id, outcome) = match self {
            Self::Ready(id) => return ControlFlow::Continue(id),
            Self::Skipped(reason) => (None, StudioWorkspaceRunOutcome::Skipped(reason)),
            Self::Blocked {
                package_id,
                blocked,
            } => (package_id, StudioWorkspaceRunOutcome::Blocked(blocked)),
        };
        record_workspace_run_outcome(app, &outcome);
        ControlFlow::Break(map_workspace_run_dispatch(app, package_id, outcome))
    }
}

/// Shared read-only gates for synchronous and background submission. Logging
/// and result publication remain the responsibility of their respective owner.
pub(crate) fn preflight_workspace_run(
    app: &AppState,
    index: Option<&StoredAuthCacheIndex>,
    command: &WorkspaceRunCommand,
) -> WorkspaceRunPreflight {
    if let Some(blocked) = workspace_pending_flow_draft_block(app)
        .or_else(|| workspace_pending_inspector_draft_block(app))
    {
        return WorkspaceRunPreflight::Blocked {
            package_id: None,
            blocked,
        };
    }
    if let Some(reason) = WorkspaceSolveService::new().skip_reason(app, command.trigger) {
        return WorkspaceRunPreflight::Skipped(reason);
    }
    if matches!(
        app.workspace.flow_plan.current(),
        rf_ui::flow_plan::FlowPlanConfiguration::EquationOriented(_)
            | rf_ui::flow_plan::FlowPlanConfiguration::Mixed(_)
            | rf_ui::flow_plan::FlowPlanConfiguration::SinglePhase(_)
            | rf_ui::flow_plan::FlowPlanConfiguration::SinglePhaseRecycle(_)
    ) && let Err(error) = app
        .workspace
        .flow_plan
        .current()
        .validate_for(&app.workspace.document.flowsheet)
    {
        return WorkspaceRunPreflight::Blocked {
            package_id: None,
            blocked: StudioWorkspaceRunBlocked {
                reason: StudioWorkspaceRunBlockedReason::FlowPlanNotReady,
                message: error.to_string(),
            },
        };
    }
    let selected = match index {
        Some(index) => resolve_workspace_run_package_id(app, index, &command.package),
        None => app
            .workspace
            .flow_plan
            .current()
            .project_model_method()
            .map(str::to_owned)
            .ok_or_else(|| {
                RfError::invalid_input("the selected plan requires property package resources")
            }),
    };
    let package_id = match selected {
        Ok(id) => id,
        Err(error) => {
            return WorkspaceRunPreflight::Blocked {
                package_id: None,
                blocked: map_workspace_run_blocked(&error),
            };
        }
    };
    if let Some(blocked) = workspace_modeling_readiness_block(app) {
        return WorkspaceRunPreflight::Blocked {
            package_id: Some(package_id),
            blocked,
        };
    }
    WorkspaceRunPreflight::Ready(package_id)
}

pub(crate) fn activate_for_resume(app: &mut AppState) {
    app.set_simulation_mode(SimulationMode::Active);
    app.push_log(AppLogLevel::Info, "Activated workspace simulation mode");
}

fn background_run_dispatch(
    app: &mut AppState,
    package_id: Option<String>,
    submission: Result<crate::StudioRunSubmission, FlowSubmissionError>,
) -> RfResult<StudioWorkspaceRunDispatch> {
    use crate::run_actions::{StudioRunReply, StudioRunStartFailure};
    use crate::{StudioRunSubmission, WorkspaceRunBlock, WorkspaceRunSubmission};
    let submission = match submission {
        Ok(submission) => submission,
        Err(FlowSubmissionError::Preparation(error)) => return Err(error),
        Err(FlowSubmissionError::WorkerStart { id, error, .. }) => {
            // The owner has already settled this receipt and recorded its diagnostic.
            let outcome = StudioWorkspaceRunOutcome::Failed(StudioWorkspaceRunFailed {
                reason: StudioWorkspaceRunFailedReason::SolveFailed,
                message: error.message().to_owned(),
            });
            let mut dispatch = map_workspace_run_dispatch(app, package_id, outcome);
            dispatch.formal_receipt = Some(Box::new(StudioRunReply::StartFailed {
                id: Some(crate::StudioRunId::Flow(id)),
                error: StudioRunStartFailure::Infrastructure(error),
            }));
            return Ok(dispatch);
        }
    };
    let outcome = match submission {
        StudioRunSubmission::Flow(WorkspaceRunSubmission::Blocked(
            WorkspaceRunBlock::Preflight(blocked),
        )) => StudioWorkspaceRunOutcome::Blocked(blocked),
        StudioRunSubmission::Flow(WorkspaceRunSubmission::Skipped(reason)) => {
            StudioWorkspaceRunOutcome::Skipped(reason)
        }
        submission => StudioWorkspaceRunOutcome::Background(submission),
    };
    record_workspace_run_outcome(app, &outcome);
    Ok(map_workspace_run_dispatch(app, package_id, outcome).with_formal_receipt(app, None))
}

fn record_workspace_run_outcome(app_state: &mut AppState, outcome: &StudioWorkspaceRunOutcome) {
    match outcome {
        StudioWorkspaceRunOutcome::Started(_) | StudioWorkspaceRunOutcome::Background(_) => {}
        StudioWorkspaceRunOutcome::Skipped(reason) => {
            push_log_if_needed(
                app_state,
                AppLogLevel::Info,
                &format!(
                    "Skipped workspace run because {}",
                    describe_workspace_skip_reason(*reason)
                ),
            );
        }
        StudioWorkspaceRunOutcome::Blocked(blocked) => {
            push_log_if_needed(
                app_state,
                AppLogLevel::Warning,
                &format!("Blocked workspace run because {}", blocked.message),
            );
        }
        StudioWorkspaceRunOutcome::Failed(failed) => {
            if !matches!(app_state.workspace.solve_session.status, RunStatus::Error) {
                let revision = app_state.workspace.document.revision;
                let context = SolveFailureContext::from_message(&failed.message);
                let mut summary = DiagnosticSummary::new(
                    revision,
                    DiagnosticSeverity::Error,
                    failed.message.clone(),
                );
                if let Some(primary_code) = context.primary_code {
                    summary = summary.with_primary_code(primary_code);
                }
                if !context.related_unit_ids.is_empty() {
                    summary = summary.with_related_unit_ids(context.related_unit_ids);
                }
                if !context.related_stream_ids.is_empty() {
                    summary = summary.with_related_stream_ids(context.related_stream_ids);
                }
                if !context.related_port_targets.is_empty() {
                    summary = summary.with_related_port_targets(context.related_port_targets);
                }
                app_state.record_failure(revision, RunStatus::Error, summary);
            }
            push_log_if_needed(app_state, AppLogLevel::Error, &failed.message);
        }
    }
}

fn push_log_if_needed(app_state: &mut AppState, level: AppLogLevel, message: &str) {
    let duplicated = app_state
        .log_feed
        .entries
        .back()
        .map(|entry| entry.level == level && entry.message == message)
        .unwrap_or(false);
    if !duplicated {
        app_state.push_log(level, message.to_string());
    }
}

fn map_workspace_solve_dispatch(dispatch: WorkspaceSolveDispatch) -> StudioWorkspaceRunOutcome {
    match dispatch {
        WorkspaceSolveDispatch::Started(request) => StudioWorkspaceRunOutcome::Started(request),
        WorkspaceSolveDispatch::Skipped(reason) => StudioWorkspaceRunOutcome::Skipped(reason),
    }
}

pub(crate) fn workspace_pending_inspector_draft_block(
    app_state: &AppState,
) -> Option<StudioWorkspaceRunBlocked> {
    let mut invalid_draft_count = 0;
    let mut dirty_draft_count = 0;
    for validation in blocking_inspector_drafts(app_state) {
        if validation == rf_ui::DraftValidationState::Invalid {
            invalid_draft_count += 1;
        } else {
            dirty_draft_count += 1;
        }
    }
    if invalid_draft_count > 0 {
        return Some(StudioWorkspaceRunBlocked {
            reason: StudioWorkspaceRunBlockedReason::PendingInspectorDrafts,
            message: format!(
                "Inspector has {invalid_draft_count} invalid draft{}. Fix or revert invalid values before running; drafts are not part of the document until they are applied.",
                plural_suffix(invalid_draft_count),
            ),
        });
    }

    if dirty_draft_count > 0 {
        return Some(StudioWorkspaceRunBlocked {
            reason: StudioWorkspaceRunBlockedReason::PendingInspectorDrafts,
            message: format!(
                "Inspector has {dirty_draft_count} uncommitted draft{}. Apply or revert inspector drafts before running; the solver only reads the committed flowsheet document.",
                plural_suffix(dirty_draft_count),
            ),
        });
    }

    None
}

fn blocking_inspector_drafts(app: &AppState) -> impl Iterator<Item = rf_ui::DraftValidationState> {
    app.workspace.drafts.fields.values().filter_map(|draft| {
        let validation = draft_validation(draft);
        (validation == rf_ui::DraftValidationState::Invalid || draft_is_dirty(draft))
            .then_some(validation)
    })
}

pub(crate) fn workspace_flow_drafts_block_run(app: &AppState) -> bool {
    app.workspace.flow_plan.draft_blocks_run_and_output()
        || blocking_inspector_drafts(app).next().is_some()
}

fn workspace_modeling_readiness_block(app_state: &AppState) -> Option<StudioWorkspaceRunBlocked> {
    crate::studio_modeling_readiness::studio_workspace_modeling_run_blocker(&app_state.workspace)
        .map(|blocker| StudioWorkspaceRunBlocked {
            reason: modeling_readiness_blocked_reason(&blocker.task),
            message: studio_modeling_run_blocked_detail_en(&blocker.task),
        })
}

fn modeling_readiness_blocked_reason(
    task: &StudioModelingReadinessTask,
) -> StudioWorkspaceRunBlockedReason {
    match task {
        StudioModelingReadinessTask::SelectProjectComponents
        | StudioModelingReadinessTask::SelectReferencedProjectComponent { .. } => {
            StudioWorkspaceRunBlockedReason::MissingProjectComponents
        }
        StudioModelingReadinessTask::NormalizeStreamComposition { .. }
        | StudioModelingReadinessTask::FixStreamCompositionValues { .. } => {
            StudioWorkspaceRunBlockedReason::UnnormalizedStreamComposition
        }
        StudioModelingReadinessTask::PlaceFirstUnit
        | StudioModelingReadinessTask::FixFeedSourceTemperature { .. }
        | StudioModelingReadinessTask::FixFeedSourcePressure { .. }
        | StudioModelingReadinessTask::FixFeedSourceMolarFlow { .. }
        | StudioModelingReadinessTask::CommitFeedComposition { .. }
        | StudioModelingReadinessTask::CommitUnitParameter { .. } => {
            StudioWorkspaceRunBlockedReason::ModelingInputsNotReady
        }
    }
}

fn draft_is_dirty(draft: &DraftValue) -> bool {
    match draft {
        DraftValue::Numeric(session) => session.is_pending(),
        DraftValue::Text(draft) | DraftValue::Number(draft) | DraftValue::Choice(draft) => {
            draft.is_dirty
        }
    }
}

fn draft_validation(draft: &DraftValue) -> rf_ui::DraftValidationState {
    match draft {
        DraftValue::Numeric(session) => session.draft_validation(),
        DraftValue::Text(draft) | DraftValue::Number(draft) | DraftValue::Choice(draft) => {
            draft.validation
        }
    }
}

fn plural_suffix(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

fn map_workspace_run_blocked(error: &RfError) -> StudioWorkspaceRunBlocked {
    let reason = match error.context().diagnostic_code() {
        Some(WORKSPACE_RUN_DIAGNOSTIC_CACHED_PACKAGE_MISSING) => {
            StudioWorkspaceRunBlockedReason::CachedPackageMissing
        }
        Some(WORKSPACE_RUN_DIAGNOSTIC_EXPLICIT_PACKAGE_SELECTION_REQUIRED) => {
            StudioWorkspaceRunBlockedReason::ExplicitPackageSelectionRequired
        }
        Some(WORKSPACE_RUN_DIAGNOSTIC_ENTITLEMENT_MISMATCH) => {
            StudioWorkspaceRunBlockedReason::EntitlementMismatch
        }
        Some(WORKSPACE_RUN_DIAGNOSTIC_INVALID_SELECTION) => {
            StudioWorkspaceRunBlockedReason::InvalidSelection
        }
        _ => match error.code() {
            ErrorCode::MissingEntity => StudioWorkspaceRunBlockedReason::CachedPackageMissing,
            _ => StudioWorkspaceRunBlockedReason::InvalidSelection,
        },
    };

    StudioWorkspaceRunBlocked {
        reason,
        message: error.message().to_string(),
    }
}

fn map_workspace_run_failed(
    app_state: &AppState,
    package_id: &str,
    error: &RfError,
) -> StudioWorkspaceRunFailed {
    let latest_solver_error = app_state
        .log_feed
        .entries
        .back()
        .filter(|entry| entry.level == AppLogLevel::Error)
        .map(|entry| entry.message.clone());

    let reason = match error.context().diagnostic_code() {
        Some(WORKSPACE_RUN_DIAGNOSTIC_LOCAL_CACHE_UNAVAILABLE) => {
            StudioWorkspaceRunFailedReason::LocalCacheUnavailable
        }
        _ if matches!(app_state.workspace.solve_session.status, RunStatus::Error) => {
            StudioWorkspaceRunFailedReason::SolveFailed
        }
        _ => StudioWorkspaceRunFailedReason::LocalCacheUnavailable,
    };

    let message = match reason {
        StudioWorkspaceRunFailedReason::SolveFailed => latest_solver_error.unwrap_or_else(|| {
            format!(
                "workspace run with property package `{package_id}` failed: {}",
                error.message()
            )
        }),
        StudioWorkspaceRunFailedReason::LocalCacheUnavailable => format!(
            "failed to prepare local property package cache for `{package_id}`: {}",
            error.message()
        ),
    };

    StudioWorkspaceRunFailed { reason, message }
}

fn describe_workspace_skip_reason(reason: WorkspaceSolveSkipReason) -> &'static str {
    match reason {
        WorkspaceSolveSkipReason::HoldMode => "simulation mode is Hold",
        WorkspaceSolveSkipReason::NoPendingRequest => "there is no pending solve request",
        WorkspaceSolveSkipReason::ExplicitRunRequired => "mixed recycle requires an explicit run",
    }
}

fn map_workspace_run_dispatch(
    app_state: &AppState,
    package_id: Option<String>,
    outcome: StudioWorkspaceRunOutcome,
) -> StudioWorkspaceRunDispatch {
    StudioWorkspaceRunDispatch {
        formal_receipt: None,
        package_id,
        outcome,
        simulation_mode: app_state.workspace.solve_session.mode,
        pending_reason: app_state.workspace.solve_session.pending_reason,
        latest_snapshot_id: latest_snapshot_id(&app_state.workspace)
            .map(|snapshot_id| snapshot_id.as_str().to_string()),
        latest_snapshot_summary: latest_snapshot(&app_state.workspace)
            .map(|snapshot| snapshot.summary.primary_message.clone()),
        run_status: app_state.workspace.solve_session.status,
        log_entry_count: app_state.log_feed.entries.len(),
        latest_log_entry: app_state.log_feed.entries.back().cloned(),
    }
}

fn map_workspace_mode_dispatch(app_state: &AppState) -> StudioWorkspaceModeDispatch {
    StudioWorkspaceModeDispatch {
        simulation_mode: app_state.workspace.solve_session.mode,
        pending_reason: app_state.workspace.solve_session.pending_reason,
        latest_snapshot_id: latest_snapshot_id(&app_state.workspace)
            .map(|snapshot_id| snapshot_id.as_str().to_string()),
        latest_snapshot_summary: latest_snapshot(&app_state.workspace)
            .map(|snapshot| snapshot.summary.primary_message.clone()),
        run_status: app_state.workspace.solve_session.status,
        log_entry_count: app_state.log_feed.entries.len(),
        latest_log_entry: app_state.log_feed.entries.back().cloned(),
    }
}

fn describe_simulation_mode(mode: SimulationMode) -> &'static str {
    match mode {
        SimulationMode::Active => "Active",
        SimulationMode::Hold => "Hold",
    }
}

#[cfg(test)]
mod tests;

fn workspace_pending_flow_draft_block(app: &AppState) -> Option<StudioWorkspaceRunBlocked> {
    app.workspace
        .flow_plan
        .draft_blocks_run_and_output()
        .then(|| StudioWorkspaceRunBlocked {
            reason: StudioWorkspaceRunBlockedReason::PendingFlowPlanDrafts,
            message: "Apply or discard the steady-state plan draft before running.".into(),
        })
}
