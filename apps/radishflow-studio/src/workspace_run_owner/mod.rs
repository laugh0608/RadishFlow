//! Application-owned background flow execution. Keep this owner outside the
//! replaceable document host; poll until idle before dropping it or exiting.
//! The desktop StudioRunOwner shares its numeric slot with device calculations.
mod authorization;
#[cfg(test)]
mod tests;
mod trace;
mod unit_control;
pub use unit_control::{UnitControlReply, UnitRunCommand, UnitRunControl, UnitRunPhase};
mod worker;

use std::{collections::VecDeque, sync::mpsc::TryRecvError, thread::JoinHandle, time::SystemTime};

use rf_property_package::PropertyPackageProvider;
use rf_store::StoredAuthCacheIndex;
use rf_types::{RfError, RfResult};
use rf_ui::FlowExecutionQualification;
use rf_ui::flow_plan::FlowPlanConfiguration;
use rf_ui::{
    AppState, FlowRunDiscardReason, FlowRunDisposition, FlowRunId, FlowRunReceipt, SimulationMode,
};

use crate::{
    CompletedWorkspaceSolve, PropertyPackageCacheRoot, StudioSolveRequest,
    StudioWorkspaceRunBlocked, WorkspaceExecutionOutcome, WorkspaceRunCommand,
    WorkspaceSolveSkipReason, WorkspaceSolveTrigger,
    app_facade::{WorkspaceRunPreflight, preflight_workspace_run},
    build_workspace_solve_request, prepare_workspace_solve,
    solver_bridge::execution::{
        WorkerFailureEvidence, complete_background_workspace_solve, load_cached_context,
        load_local_context,
    },
};
pub(crate) use authorization::RunAuthorization;
pub use authorization::RunAuthorizationRefusal;
use trace::TraceRecorder;
pub use trace::{
    WorkspaceExecutionTrace, WorkspaceTraceCoverage, WorkspaceTraceDiagnostic,
    WorkspaceTracePackage, WorkspaceTracePhase, WorkspaceTraceRecord, WorkspaceTraceStep,
    WorkspaceTraceStop, WorkspaceTraceStreams,
};
pub use worker::WorkspaceRunProgress;
use worker::{
    PackageLoader, ThreadSpawner, WorkerChannels, WorkerResult, WorkerSpawner, WorkerTerminal,
    infrastructure_error, spawn_worker,
};

pub(crate) const HISTORY_LIMIT: usize = 8;

pub(crate) enum CachedFlowStart {
    Run(WorkspaceSolveTrigger),
    Resume,
}

#[derive(Debug)]
pub(crate) enum FlowSubmissionError {
    Preparation(RfError),
    WorkerStart {
        id: FlowRunId,
        disposition: FlowRunDisposition,
        error: RfError,
    },
}
impl From<RfError> for FlowSubmissionError {
    fn from(error: RfError) -> Self {
        Self::Preparation(error)
    }
}
impl FlowSubmissionError {
    pub(crate) fn into_error(self) -> RfError {
        match self {
            Self::Preparation(error) | Self::WorkerStart { error, .. } => error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceRunBlock {
    Preflight(StudioWorkspaceRunBlocked),
    Authorization(RunAuthorizationRefusal),
    Closing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceRunSubmission {
    Accepted(FlowRunId),
    AlreadyRunning(FlowRunId),
    Busy(FlowRunId),
    Blocked(WorkspaceRunBlock),
    Skipped(WorkspaceSolveSkipReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRunPhase {
    Preparing,
    Running,
    CancelRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRunCancelReason {
    ObservationUnavailable,
    UserRequested,
    QualificationChanged,
    Authorization(RunAuthorizationRefusal),
    Detached,
    Closing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRunCancelReply {
    Requested,
    AlreadyRequested,
    AlreadyFinished,
    UnknownRun,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceRunState {
    pub unit_control: Option<UnitRunControl>,
    pub run_id: FlowRunId,
    pub phase: WorkspaceRunPhase,
    pub submitted_at: SystemTime,
    pub started_at: Option<SystemTime>,
    pub progress: Option<WorkspaceRunProgress>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceRunSummary {
    pub observation: Option<crate::outlet_temperature::TemperatureObservation>,
    pub run_id: FlowRunId,
    pub qualification: FlowExecutionQualification,
    pub trace: WorkspaceTraceRecord,
    pub object_identities_enabled: bool,
    pub submitted_at: SystemTime,
    pub started_at: Option<SystemTime>,
    pub finished_at: SystemTime,
    pub outcome: WorkspaceExecutionOutcome,
    pub disposition: FlowRunDisposition,
    pub cancellation: Option<WorkspaceRunCancelReason>,
    pub diagnostic_code: Option<String>,
    /// Execution evidence only; this never grants Current result qualification.
    pub mixed_diagnostic: Option<std::sync::Arc<rf_solver::mixed::MixedFailure>>,
    pub equation_diagnostic: Option<std::sync::Arc<rf_solver::equation_oriented::EquationFailure>>,
    pub simultaneous_diagnostic: Option<std::sync::Arc<rf_solver::simultaneous::ModularFailure>>,
}

struct ActiveRun {
    plan: rf_ui::flow_plan::FlowPlanConfiguration,
    receipt: FlowRunReceipt,
    request: StudioSolveRequest,
    authorization: RunAuthorization,
    object_identities_enabled: bool,
    submitted_at: SystemTime,
    started_at: Option<SystemTime>,
    cancel_reason: Option<WorkspaceRunCancelReason>,
    // An internal stop can precede the user's first explicit cancellation.
    held_for_user_cancel: bool,
    channels: WorkerChannels,
    handle: JoinHandle<()>,
    received: Option<WorkerTerminal>,
    progress: Option<WorkspaceRunProgress>,
    progress_sequence: u64,
}

impl ActiveRun {
    fn invalidation(
        &self,
        app: Option<&AppState>,
        now: SystemTime,
    ) -> Option<WorkspaceRunCancelReason> {
        match app {
            None => Some(WorkspaceRunCancelReason::Detached),
            Some(app)
                if self.receipt.execution_qualification()
                    != app.workspace.flow_execution_qualification()
                    || app.workspace.pending_flow_run() != Some(self.receipt.run_id()) =>
            {
                Some(WorkspaceRunCancelReason::QualificationChanged)
            }
            Some(app) => (if self.started_at.is_none() {
                self.authorization.allow_start(app, now)
            } else {
                self.authorization.check_revocation(app)
            })
            .err()
            .map(WorkspaceRunCancelReason::Authorization),
        }
    }
}

/// Owns at most one worker and no queue. `begin_shutdown` rejects new work;
/// continue polling and use `try_close` to prove all handles have been reaped.
/// There is deliberately no blocking Drop or forced thread termination.
#[must_use = "keep the run owner alive and drain it before closing its application"]
pub struct WorkspaceRunOwner {
    spawner: &'static (dyn WorkerSpawner + Sync),
    active: Option<Box<ActiveRun>>,
    history: VecDeque<WorkspaceRunSummary>,
    accepting: bool,
}

impl Default for WorkspaceRunOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceRunOwner {
    pub fn new() -> Self {
        Self {
            spawner: &ThreadSpawner,
            active: None,
            history: VecDeque::new(),
            accepting: true,
        }
    }

    pub fn is_idle(&self) -> bool {
        self.active.is_none()
    }
    pub fn history(&self) -> &VecDeque<WorkspaceRunSummary> {
        &self.history
    }
    pub(crate) fn forget_summary(&mut self, id: &FlowRunId) {
        self.history.retain(|summary| &summary.run_id != id);
    }

    #[cfg(test)]
    pub(crate) fn wait_for_unaccepted_worker_result(&mut self, now: SystemTime) {
        let run = self.active.as_mut().expect("active run");
        let timeout = std::time::Duration::from_secs(5);
        run.channels.ready.recv_timeout(timeout).unwrap();
        run.channels.start.try_send(true).unwrap();
        run.started_at = Some(now);
        run.received = Some(run.channels.result.recv_timeout(timeout).unwrap());
    }

    pub fn state(&self) -> Option<WorkspaceRunState> {
        self.active.as_ref().map(|active| WorkspaceRunState {
            unit_control: active.channels.units.as_ref().map(|gate| gate.snapshot()),
            run_id: active.receipt.run_id().clone(),
            phase: if active.cancel_reason.is_some() {
                WorkspaceRunPhase::CancelRequested
            } else if active.started_at.is_some() {
                WorkspaceRunPhase::Running
            } else {
                WorkspaceRunPhase::Preparing
            },
            submitted_at: active.submitted_at,
            started_at: active.started_at,
            progress: active.progress.clone(),
        })
    }

    /// This method performs existing read-only input preflight, reserves the one
    /// slot, then freezes inputs. Cache IO and all numeric work occur on worker.
    pub fn submit_cached(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        command: &WorkspaceRunCommand,
        now: SystemTime,
    ) -> RfResult<WorkspaceRunSubmission> {
        self.submit_cached_typed(app, root, index, command, now)
            .map_err(FlowSubmissionError::into_error)
    }

    pub(crate) fn submit_cached_typed(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        command: &WorkspaceRunCommand,
        now: SystemTime,
    ) -> Result<WorkspaceRunSubmission, FlowSubmissionError> {
        if !self.accepting {
            return Ok(WorkspaceRunSubmission::Blocked(WorkspaceRunBlock::Closing));
        }
        let package_id = match preflight_workspace_run(app, Some(index), command) {
            WorkspaceRunPreflight::Ready(id) => id,
            WorkspaceRunPreflight::Skipped(reason) => {
                return Ok(WorkspaceRunSubmission::Skipped(reason));
            }
            WorkspaceRunPreflight::Blocked { blocked, .. } => {
                return Ok(WorkspaceRunSubmission::Blocked(
                    WorkspaceRunBlock::Preflight(blocked),
                ));
            }
        };
        self.submit_selected_cached(
            app,
            root,
            index,
            package_id,
            CachedFlowStart::Run(command.trigger),
            now,
        )
    }

    pub(crate) fn submit_selected_cached(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        package_id: String,
        start: CachedFlowStart,
        now: SystemTime,
    ) -> Result<WorkspaceRunSubmission, FlowSubmissionError> {
        // A manual-only plan can change mode without starting a package-backed calculation.
        if matches!(start, CachedFlowStart::Resume)
            && crate::workspace_solve_service::plan_requires_manual_run(app)
        {
            crate::app_facade::activate_for_resume(app);
            return Ok(WorkspaceRunSubmission::Skipped(
                WorkspaceSolveSkipReason::ExplicitRunRequired,
            ));
        }
        let authorization = match RunAuthorization::capture(app, &package_id, now) {
            Ok(authorization) => authorization,
            Err(reason) => {
                return Ok(WorkspaceRunSubmission::Blocked(
                    WorkspaceRunBlock::Authorization(reason),
                ));
            }
        };
        if let Some(reply) = self.existing_submission(app, &package_id) {
            return Ok(reply);
        }
        let request = build_workspace_solve_request(app, package_id)?;
        if matches!(start, CachedFlowStart::Resume) {
            crate::app_facade::activate_for_resume(app);
        }
        let index = index.clone();
        let load: PackageLoader = Box::new(move |id| {
            // Consuming this closure releases the root lease immediately after
            // loading, before Ready or a potentially long numeric calculation.
            load_cached_context(root.path(), &index, id)
        });
        if matches!(start, CachedFlowStart::Run(WorkspaceSolveTrigger::Manual)) {
            app.request_manual_run();
        }
        self.spawn(app, request, authorization, load, true, now, self.spawner)
    }

    pub(crate) fn submit_local(
        &mut self,
        app: &mut AppState,
        request: StudioSolveRequest,
        provider: impl PropertyPackageProvider + Send + 'static,
        now: SystemTime,
    ) -> RfResult<WorkspaceRunSubmission> {
        self.submit_local_typed(app, request, provider, now)
            .map_err(FlowSubmissionError::into_error)
    }

    pub(crate) fn submit_local_typed(
        &mut self,
        app: &mut AppState,
        request: StudioSolveRequest,
        provider: impl PropertyPackageProvider + Send + 'static,
        now: SystemTime,
    ) -> Result<WorkspaceRunSubmission, FlowSubmissionError> {
        if !self.accepting {
            return Ok(WorkspaceRunSubmission::Blocked(WorkspaceRunBlock::Closing));
        }
        let authorization = match RunAuthorization::capture(app, &request.package_id, now) {
            Ok(authorization) => authorization,
            Err(reason) => {
                return Ok(WorkspaceRunSubmission::Blocked(
                    WorkspaceRunBlock::Authorization(reason),
                ));
            }
        };
        if let Some(reply) = self.existing_submission(app, &request.package_id) {
            return Ok(reply);
        }
        let load: PackageLoader = Box::new(move |id| load_local_context(&provider, id));
        app.request_manual_run();
        self.spawn(app, request, authorization, load, false, now, self.spawner)
    }

    fn existing_submission(&self, app: &AppState, package: &str) -> Option<WorkspaceRunSubmission> {
        self.active.as_ref().map(|active| {
            let id = active.receipt.run_id().clone();
            if active.cancel_reason.is_none()
                && active.request.package_id == package
                && active.receipt.execution_qualification()
                    == app.workspace.flow_execution_qualification()
                && app.workspace.pending_flow_run() == Some(&id)
            {
                WorkspaceRunSubmission::AlreadyRunning(id)
            } else {
                WorkspaceRunSubmission::Busy(id)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn(
        &mut self,
        app: &mut AppState,
        request: StudioSolveRequest,
        authorization: RunAuthorization,
        load: PackageLoader,
        cached: bool,
        now: SystemTime,
        spawner: &dyn WorkerSpawner,
    ) -> Result<WorkspaceRunSubmission, FlowSubmissionError> {
        let object_identities_enabled = app.workspace.object_identities_enabled();
        let prepared = prepare_workspace_solve(app, &request)?;
        let plan = prepared.plan().clone();
        let (receipt, job) = prepared.into_job();
        let id = receipt.run_id().clone();
        let collect_trace = plan == FlowPlanConfiguration::Acyclic;
        let (channels, control, result) =
            WorkerChannels::new(id.clone(), collect_trace, cached && collect_trace);
        let handle = match spawn_worker(spawner, job, load, cached, control, result) {
            Ok(handle) => handle,
            Err(error) => {
                let error = infrastructure_error(
                    "spawn_failed",
                    &format!("failed to start solve worker: {error}"),
                );
                let qualification = receipt.execution_qualification();
                let mut completion = CompletedWorkspaceSolve::infrastructure_failure(
                    receipt,
                    request,
                    plan.clone(),
                    WorkerFailureEvidence::BeforeSolverDispatch,
                    error.clone(),
                );
                let disposition = complete_background_workspace_solve(app, &mut completion);
                self.record_summary(WorkspaceRunSummary {
                    observation: None,
                    run_id: id.clone(),
                    qualification,
                    object_identities_enabled,
                    trace: if collect_trace {
                        WorkspaceTraceRecord::Recorded(
                            TraceRecorder::new().finish(Some(&error)).into(),
                        )
                    } else {
                        WorkspaceTraceRecord::NotCollected
                    },
                    submitted_at: now,
                    started_at: None,
                    finished_at: now,
                    outcome: WorkspaceExecutionOutcome::InfrastructureFailed,
                    disposition,
                    cancellation: None,
                    diagnostic_code: error.context().diagnostic_code().map(str::to_owned),
                    mixed_diagnostic: None,
                    equation_diagnostic: None,
                    simultaneous_diagnostic: None,
                });
                return Err(FlowSubmissionError::WorkerStart {
                    id,
                    disposition,
                    error,
                });
            }
        };
        self.active = Some(Box::new(ActiveRun {
            receipt,
            request,
            plan,
            authorization,
            object_identities_enabled,
            submitted_at: now,
            started_at: None,
            cancel_reason: None,
            held_for_user_cancel: false,
            channels,
            handle,
            received: None,
            progress: None,
            progress_sequence: 0,
        }));
        Ok(WorkspaceRunSubmission::Accepted(id))
    }

    pub(crate) fn arm_new_temperature_condition(
        &self,
        id: &FlowRunId,
        condition: crate::outlet_temperature::TemperatureCondition,
    ) {
        let active = self.active.as_ref().expect("newly accepted flow");
        assert_eq!(active.receipt.run_id(), id);
        assert!(
            active.started_at.is_none(),
            "condition must be frozen before Ready grant"
        );
        active
            .channels
            .units
            .as_ref()
            .expect("acyclic Studio run")
            .arm(condition);
    }

    pub fn control_units(
        &mut self,
        app: &mut AppState,
        id: &FlowRunId,
        command: UnitRunCommand,
        now: SystemTime,
    ) -> UnitControlReply {
        let Some(active) = self.active.as_mut().filter(|a| a.receipt.run_id() == id) else {
            return if self.history.iter().any(|run| &run.run_id == id) {
                UnitControlReply::Finished
            } else {
                UnitControlReply::UnknownRun
            };
        };
        let Some(gate) = active.channels.units.as_ref() else {
            return UnitControlReply::Unsupported;
        };
        if active.cancel_reason.is_some() {
            return UnitControlReply::Cancelling;
        }
        if let Some(reason) = active.invalidation(Some(app), now) {
            Self::cancel_active(active, Some(app), reason);
            return UnitControlReply::Cancelling;
        }
        if active.handle.is_finished() || active.received.is_some() {
            return UnitControlReply::Finished;
        }
        gate.request(command)
    }

    pub fn cancel(&mut self, app: &mut AppState, id: &FlowRunId) -> WorkspaceRunCancelReply {
        let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.receipt.run_id() == id)
        else {
            return if self.history.iter().any(|item| &item.run_id == id) {
                WorkspaceRunCancelReply::AlreadyFinished
            } else {
                WorkspaceRunCancelReply::UnknownRun
            };
        };
        if !active.held_for_user_cancel
            && active
                .receipt
                .qualification()
                .same_session(&app.flow_run_qualification())
        {
            app.set_simulation_mode(SimulationMode::Hold);
            active.held_for_user_cancel = true;
        }
        if active.cancel_reason.is_some() {
            return WorkspaceRunCancelReply::AlreadyRequested;
        }
        Self::cancel_active(active, Some(app), WorkspaceRunCancelReason::UserRequested);
        WorkspaceRunCancelReply::Requested
    }

    pub fn detach(&mut self, app: &mut AppState) {
        if let Some(active) = &mut self.active {
            Self::cancel_active(active, Some(app), WorkspaceRunCancelReason::Detached);
        }
    }

    pub fn begin_shutdown(&mut self, mut app: Option<&mut AppState>) {
        self.accepting = false;
        if let Some(active) = &mut self.active {
            if let Some(app) = app.as_deref_mut()
                && active
                    .receipt
                    .qualification()
                    .same_session(&app.flow_run_qualification())
            {
                app.set_simulation_mode(SimulationMode::Hold);
            }
            Self::cancel_active(active, app, WorkspaceRunCancelReason::Closing);
        }
    }

    /// Cancelling application exit never uncancels a task already asked to stop.
    pub fn resume_submissions(&mut self) {
        self.accepting = true;
    }

    pub fn try_close(self) -> Result<(), Self> {
        if self.active.is_none() {
            Ok(())
        } else {
            Err(self)
        }
    }

    fn cancel_active(
        active: &mut ActiveRun,
        app: Option<&mut AppState>,
        reason: WorkspaceRunCancelReason,
    ) {
        if let Some(app) = app {
            app.workspace.revoke_flow_run(active.receipt.run_id());
        }
        active.cancel_reason.get_or_insert(reason);
        active.progress = None;
        active.channels.request_cancel();
    }

    pub fn poll(&mut self, app: &mut AppState, now: SystemTime) -> Option<WorkspaceRunSummary> {
        self.poll_inner(Some(app), now)
    }

    pub fn poll_detached(&mut self, now: SystemTime) -> Option<WorkspaceRunSummary> {
        self.poll_inner(None, now)
    }

    fn poll_inner(
        &mut self,
        mut app: Option<&mut AppState>,
        now: SystemTime,
    ) -> Option<WorkspaceRunSummary> {
        let active = self.active.as_mut()?;
        if active.cancel_reason.is_none() {
            let reason = active.invalidation(app.as_deref(), now);
            if let Some(reason) = reason {
                Self::cancel_active(active, app.as_deref_mut(), reason);
            }
        }
        if active.channels.ready.try_recv().is_ok() && active.cancel_reason.is_none() {
            let authorization = app.as_deref().expect("attached run has an application");
            match active.authorization.allow_start(authorization, now) {
                Ok(()) => {
                    // No wait on the owner thread. A disconnected start receiver
                    // is handled through its terminal channel / joined worker.
                    if active.channels.start.try_send(true).is_ok() {
                        active.started_at = Some(now);
                    }
                }
                Err(reason) => Self::cancel_active(
                    active,
                    app.as_deref_mut(),
                    WorkspaceRunCancelReason::Authorization(reason),
                ),
            }
        }
        let progress = active
            .channels
            .progress
            .lock()
            .expect("progress slot poisoned")
            .take();
        if let Some(progress) = progress
            && active.cancel_reason.is_none()
            && progress.run_id == *active.receipt.run_id()
            && progress.sequence > active.progress_sequence
        {
            active.progress_sequence = progress.sequence;
            active.progress = Some(progress);
        }
        if active.received.is_none() {
            match active.channels.result.try_recv() {
                Ok(result) => active.received = Some(result),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
        }
        // Never join a running worker, including after a terminal payload arrives.
        if !active.handle.is_finished() {
            return None;
        }
        let mut active = self.active.take().expect("finished active worker");
        let joined = active.handle.join();
        // A send immediately before thread exit can race the preceding try_recv.
        if active.received.is_none() {
            active.received = active.channels.result.try_recv().ok();
        }
        let qualification = active.receipt.execution_qualification();
        let collect_trace = active.plan == FlowPlanConfiguration::Acyclic;
        let (result, trace) = active.received.map_or((None, None), |terminal| {
            (Some(terminal.result), terminal.trace)
        });
        let mut completion = match (joined, result) {
            (Ok(()), Some(WorkerResult::Completed(output))) => {
                CompletedWorkspaceSolve::from_output(active.receipt, *output)
            }
            (Err(_), _) | (_, Some(WorkerResult::Panicked)) => {
                CompletedWorkspaceSolve::infrastructure_failure(
                    active.receipt,
                    active.request,
                    active.plan,
                    WorkerFailureEvidence::UnverifiedExecution,
                    infrastructure_error("worker_panicked", "solve worker panicked"),
                )
            }
            (Ok(()), None) => CompletedWorkspaceSolve::infrastructure_failure(
                active.receipt,
                active.request,
                active.plan,
                WorkerFailureEvidence::UnverifiedExecution,
                infrastructure_error(
                    "completion_disconnected",
                    "solve worker exited without a terminal payload",
                ),
            ),
        };
        let observation = active
            .channels
            .units
            .as_ref()
            .and_then(|gate| gate.snapshot().observation);
        // The gate cannot sample after cancellation. A stored failure therefore
        // precedes any user cancellation received while its terminal was in transit.
        if matches!(
            active.cancel_reason,
            None | Some(WorkspaceRunCancelReason::UserRequested)
        ) && observation.as_ref().is_some_and(|watch| {
            matches!(
                watch.reading,
                crate::outlet_temperature::TemperatureReading::Unavailable { .. }
            )
        }) {
            active.cancel_reason = Some(WorkspaceRunCancelReason::ObservationUnavailable);
            if let Some(app) = app.as_deref_mut() {
                app.workspace.revoke_flow_run(completion.run_id());
            }
        }
        let disposition = match app {
            Some(app) => complete_background_workspace_solve(app, &mut completion),
            None => FlowRunDisposition::Discarded(FlowRunDiscardReason::DifferentSession),
        };
        let summary = WorkspaceRunSummary {
            observation,
            run_id: completion.run_id().clone(),
            qualification,
            object_identities_enabled: active.object_identities_enabled,
            trace: match trace {
                Some(trace) => {
                    WorkspaceTraceRecord::Recorded(trace.finish(completion.failure_error()).into())
                }
                None if collect_trace => WorkspaceTraceRecord::Unavailable,
                None => WorkspaceTraceRecord::NotCollected,
            },
            submitted_at: active.submitted_at,
            started_at: active.started_at,
            finished_at: now,
            outcome: completion.execution_outcome(),
            disposition,
            cancellation: active.cancel_reason,
            diagnostic_code: if active.cancel_reason
                == Some(WorkspaceRunCancelReason::ObservationUnavailable)
            {
                Some("workspace.run.observation_unavailable".into())
            } else {
                completion
                    .completion_result()
                    .err()
                    .and_then(|error| error.context().diagnostic_code().map(str::to_owned))
            },
            mixed_diagnostic: completion
                .mixed_failure_evidence()
                .cloned()
                .map(std::sync::Arc::new),
            equation_diagnostic: completion
                .equation_failure_evidence()
                .cloned()
                .map(std::sync::Arc::new),
            simultaneous_diagnostic: completion
                .simultaneous_failure_evidence()
                .cloned()
                .map(std::sync::Arc::new),
        };
        self.record_summary(summary.clone());
        Some(summary)
    }

    fn record_summary(&mut self, summary: WorkspaceRunSummary) {
        self.history.push_back(summary);
        while self.history.len() > HISTORY_LIMIT {
            self.history.pop_front();
        }
    }
}
