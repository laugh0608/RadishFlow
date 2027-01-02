//! Desktop application lifetime, one numeric worker shared by all calculations.
//! Rc/RefCell is confined to the UI thread. Workers receive frozen values only.
mod equipment;
mod material;
mod numeric_worker;
use crate::workspace_run_owner::FlowSubmissionError;
use crate::{
    PropertyPackageCacheRoot, WorkspaceExecutionOutcome, WorkspaceRunCommand, WorkspaceRunOwner,
    WorkspaceRunPhase, WorkspaceRunSubmission,
};
use equipment::EquipmentRun;
use rf_store::StoredAuthCacheIndex;
use rf_types::{RfError, RfResult};
use rf_ui::engineering::CalculationId;
use rf_ui::engineering::editor::EquipmentEditorCommand;
use rf_ui::{AppState, FlowRunId, FlowRunQualification};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::SystemTime};

pub type SharedStudioRunOwner = Rc<RefCell<StudioRunOwner>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioRunId {
    Flow(FlowRunId),
    Equipment(CalculationId),
    Material(rf_ui::material_balance::MaterialBalanceRunId),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioRunSubmission {
    Flow(WorkspaceRunSubmission),
    Accepted(StudioRunId),
    AlreadyRunning(StudioRunId),
    Busy(StudioRunId),
    DesignBusy,
    Closing,
}
pub(crate) fn design_busy_error() -> RfError {
    RfError::invalid_input("a design specification trial occupies the calculation slot")
        .with_diagnostic_code("studio.design_specifications.trial_busy")
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioRunOutcome {
    Succeeded,
    Failed,
    Cancelled,
    InfrastructureFailed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioRunActivity {
    pub unit_control: Option<crate::UnitRunControl>,
    pub id: StudioRunId,
    pub number: u64,
    pub target: String,
    pub phase: WorkspaceRunPhase,
    pub submitted_at: SystemTime,
    pub cancel_requested_at: Option<SystemTime>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioRunSummary {
    pub activity: StudioRunActivity,
    pub outcome: StudioRunOutcome,
    pub applied: bool,
    pub finished_at: SystemTime,
    pub cancellation: Option<crate::WorkspaceRunCancelReason>,
    pub diagnostic_code: Option<String>,
}

struct StudioRunTerminal {
    outcome: StudioRunOutcome,
    applied: bool,
    cancellation: Option<crate::WorkspaceRunCancelReason>,
    diagnostic_code: Option<String>,
}

/// Retain across document replacement and poll until idle before application exit.
/// This owner never blocks in Drop and cannot forcibly stop a numeric call.
#[must_use]
pub struct StudioRunOwner {
    flow: WorkspaceRunOwner,
    equipment: Option<EquipmentRun>,
    material: Option<material::MaterialRun>,
    // The desktop session holds the strong reference until the trial worker
    // has joined. A trial never receives a formal run ID or history entry.
    design: std::rc::Weak<()>,
    activity: Option<StudioRunActivity>,
    history: VecDeque<StudioRunSummary>,
    next_number: u64,
    accepting: bool,
    last_auto_attempt: Option<(FlowRunQualification, Option<rf_ui::SolvePendingReason>)>,
    waiting_for_flow_drafts: bool,
}
impl std::fmt::Debug for StudioRunOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StudioRunOwner")
            .field("activity", &self.activity)
            .finish_non_exhaustive()
    }
}
impl Default for StudioRunOwner {
    fn default() -> Self {
        Self {
            flow: WorkspaceRunOwner::new(),
            equipment: None,
            material: None,
            design: std::rc::Weak::new(),
            activity: None,
            history: VecDeque::new(),
            next_number: 0,
            accepting: true,
            last_auto_attempt: None,
            waiting_for_flow_drafts: false,
        }
    }
}
impl StudioRunOwner {
    pub fn is_idle(&self) -> bool {
        self.flow.is_idle()
            && self.equipment.is_none()
            && self.material.is_none()
            && self.design.strong_count() == 0
    }
    pub(crate) fn reserve_design(&mut self) -> RfResult<Rc<()>> {
        if !self.accepting {
            return Err(RfError::invalid_input("Studio is closing")
                .with_diagnostic_code("studio.design_specifications.closing"));
        }
        if self.design.strong_count() != 0 {
            return Err(design_busy_error());
        }
        if !self.is_idle() {
            return Err(RfError::invalid_input(
                "a formal calculation occupies the calculation slot",
            )
            .with_diagnostic_code("studio.design_specifications.busy"));
        }
        let token = Rc::new(());
        self.design = Rc::downgrade(&token);
        Ok(token)
    }
    pub(crate) fn owns_design(&self, token: &Rc<()>) -> bool {
        self.design
            .upgrade()
            .is_some_and(|owner| Rc::ptr_eq(&owner, token))
    }
    fn submission_block(&self) -> Option<StudioRunSubmission> {
        if !self.accepting {
            return Some(StudioRunSubmission::Closing);
        }
        (self.design.strong_count() != 0).then_some(StudioRunSubmission::DesignBusy)
    }
    pub fn activity(&self) -> Option<StudioRunActivity> {
        let mut activity = self.activity.clone()?;
        activity.phase = if let Some(run) = &self.material {
            if run.cancel_reason.is_some() {
                WorkspaceRunPhase::CancelRequested
            } else if run.started() {
                WorkspaceRunPhase::Running
            } else {
                WorkspaceRunPhase::Preparing
            }
        } else if let Some(run) = &self.equipment {
            if run.cancel_reason.is_some() {
                WorkspaceRunPhase::CancelRequested
            } else if run.started {
                WorkspaceRunPhase::Running
            } else {
                WorkspaceRunPhase::Preparing
            }
        } else {
            let run = self.flow.state()?;
            activity.unit_control = run.unit_control;
            run.phase
        };
        Some(activity)
    }
    pub fn history(&self) -> &VecDeque<StudioRunSummary> {
        &self.history
    }
    pub fn flow_run_summary(&self, id: &FlowRunId) -> Option<&crate::WorkspaceRunSummary> {
        self.flow
            .history()
            .iter()
            .find(|summary| &summary.run_id == id)
    }
    fn next_activity(
        &mut self,
        id: StudioRunId,
        target: String,
        now: SystemTime,
    ) -> StudioRunActivity {
        self.next_number = self
            .next_number
            .checked_add(1)
            .expect("run display counter exhausted");
        StudioRunActivity {
            unit_control: None,
            id,
            number: self.next_number,
            target,
            phase: WorkspaceRunPhase::Preparing,
            submitted_at: now,
            cancel_requested_at: None,
        }
    }
    fn record_start_failure(
        &mut self,
        activity: StudioRunActivity,
        applied: bool,
        diagnostic_code: Option<String>,
    ) {
        self.record_terminal(StudioRunSummary {
            finished_at: activity.submitted_at,
            activity,
            outcome: StudioRunOutcome::InfrastructureFailed,
            applied,
            cancellation: None,
            diagnostic_code,
        });
    }
    pub fn submit_flow(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        command: &WorkspaceRunCommand,
        now: SystemTime,
    ) -> RfResult<StudioRunSubmission> {
        self.submit_flow_typed(app, root, index, command, now)
            .map_err(FlowSubmissionError::into_error)
    }

    pub(crate) fn submit_flow_typed(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        command: &WorkspaceRunCommand,
        now: SystemTime,
    ) -> Result<StudioRunSubmission, FlowSubmissionError> {
        if let Some(blocked) = self.submission_block() {
            return Ok(blocked);
        }
        if self.equipment.is_some() || self.material.is_some() {
            match crate::app_facade::preflight_workspace_run(app, Some(index), command) {
                crate::app_facade::WorkspaceRunPreflight::Skipped(reason) => {
                    return Ok(StudioRunSubmission::Flow(WorkspaceRunSubmission::Skipped(
                        reason,
                    )));
                }
                crate::app_facade::WorkspaceRunPreflight::Blocked { blocked, .. } => {
                    return Ok(StudioRunSubmission::Flow(WorkspaceRunSubmission::Blocked(
                        crate::WorkspaceRunBlock::Preflight(blocked),
                    )));
                }
                crate::app_facade::WorkspaceRunPreflight::Ready(_) => {}
            }
            return Ok(StudioRunSubmission::Busy(
                self.activity.as_ref().expect("occupied slot").id.clone(),
            ));
        }
        let submission = self.track_flow_submission(app, now, |flow, app| {
            flow.submit_cached_typed(app, root, index, command, now)
        });
        // Preparation can fail before a run ID exists, leaving the same input pending.
        if command.trigger == crate::WorkspaceSolveTrigger::Automatic && submission.is_err() {
            self.record_automatic_attempt(app);
        }
        submission
    }

    /// A manual local solve shares the same slot, history and cancellation
    /// machinery as a cached flow solve. The caller validates the selected source.
    pub(crate) fn submit_local_flow(
        &mut self,
        app: &mut AppState,
        request: crate::StudioSolveRequest,
        provider: impl rf_property_package::PropertyPackageProvider + Send + 'static,
        now: SystemTime,
    ) -> Result<StudioRunSubmission, FlowSubmissionError> {
        if let Some(blocked) = self.submission_block() {
            return Ok(blocked);
        }
        if let Some(activity) = &self.activity {
            return Ok(StudioRunSubmission::Busy(activity.id.clone()));
        }
        self.track_flow_submission(app, now, |flow, app| {
            flow.submit_local_typed(app, request, provider, now)
        })
    }

    pub(crate) fn resume_flow(
        &mut self,
        app: &mut AppState,
        root: PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
        package_id: &str,
        now: SystemTime,
    ) -> Result<StudioRunSubmission, FlowSubmissionError> {
        if let Some(blocked) = self.submission_block() {
            return Ok(blocked);
        }
        if let Some(activity) = &self.activity {
            return Ok(StudioRunSubmission::Busy(activity.id.clone()));
        }
        self.track_flow_submission(app, now, |flow, app| {
            flow.submit_selected_cached(
                app,
                root,
                index,
                package_id.to_owned(),
                crate::workspace_run_owner::CachedFlowStart::Resume,
                now,
            )
        })
    }

    fn track_flow_submission(
        &mut self,
        app: &mut AppState,
        now: SystemTime,
        submit: impl FnOnce(
            &mut WorkspaceRunOwner,
            &mut AppState,
        ) -> Result<WorkspaceRunSubmission, FlowSubmissionError>,
    ) -> Result<StudioRunSubmission, FlowSubmissionError> {
        let result = submit(&mut self.flow, app);
        if let Err(FlowSubmissionError::WorkerStart {
            id,
            disposition,
            error,
        }) = &result
        {
            let activity = self.next_activity(
                StudioRunId::Flow(id.clone()),
                app.workspace.document.metadata.title.clone(),
                now,
            );
            self.record_start_failure(
                activity,
                *disposition == rf_ui::FlowRunDisposition::Applied,
                error.context().diagnostic_code().map(str::to_owned),
            );
        }
        let submission = result?;
        if let WorkspaceRunSubmission::Accepted(id) = &submission {
            self.activity = Some(self.next_activity(
                StudioRunId::Flow(id.clone()),
                app.workspace.document.metadata.title.clone(),
                now,
            ));
        }
        match &submission {
            WorkspaceRunSubmission::Busy(_) => {}
            WorkspaceRunSubmission::Blocked(crate::WorkspaceRunBlock::Preflight(blocked))
                if matches!(
                    blocked.reason,
                    crate::StudioWorkspaceRunBlockedReason::PendingInspectorDrafts
                        | crate::StudioWorkspaceRunBlockedReason::PendingFlowPlanDrafts
                ) =>
            {
                // Discarding a draft can reopen preflight without changing the input revision.
                self.waiting_for_flow_drafts = true;
            }
            _ => self.record_automatic_attempt(app),
        }
        Ok(StudioRunSubmission::Flow(submission))
    }
    pub fn submit_equipment(
        &mut self,
        app: &mut AppState,
        command: &EquipmentEditorCommand,
        now: SystemTime,
    ) -> RfResult<StudioRunSubmission> {
        self.submit_equipment_typed(app, command, now)
            .map_err(crate::run_actions::EquipmentRunError::legacy_error)
    }
    pub fn submit_equipment_typed(
        &mut self,
        app: &mut AppState,
        command: &EquipmentEditorCommand,
        now: SystemTime,
    ) -> Result<StudioRunSubmission, crate::run_actions::EquipmentRunError> {
        self.submit_equipment_with(app, command, now, EquipmentRun::spawn)
    }
    fn submit_equipment_with(
        &mut self,
        app: &mut AppState,
        command: &EquipmentEditorCommand,
        now: SystemTime,
        spawn: impl FnOnce(rf_ui::engineering::CalculationRequest) -> std::io::Result<EquipmentRun>,
    ) -> Result<StudioRunSubmission, crate::run_actions::EquipmentRunError> {
        use crate::run_actions::EquipmentRunError;
        use rf_ui::engineering::editor::EquipmentEditError;
        if let Some(blocked) = self.submission_block() {
            return Ok(blocked);
        }
        let workspace = &app.workspace;
        let pending_drafts = match command {
            EquipmentEditorCommand::Calculate(task) => workspace
                .equipment_editor
                .pending_for_task(task, &workspace.engineering),
            EquipmentEditorCommand::CalculateRating(member) => workspace
                .equipment_editor
                .pending_for_case(member, &workspace.engineering),
            _ => {
                return Err(EquipmentRunError::Rejected(
                    EquipmentEditError::UnsupportedEditorAction,
                ));
            }
        };
        if pending_drafts {
            return Err(EquipmentRunError::Rejected(
                EquipmentEditError::PendingDrafts,
            ));
        }
        if let Some(activity) = self.activity() {
            let same = self.equipment.as_ref().is_some_and(|run| {
                run.cancel_reason.is_none()
                    && app
                        .workspace
                        .engineering
                        .calculation_is_current(&run.qualification)
                    && match command {
                        EquipmentEditorCommand::Calculate(id) => {
                            run.qualification.member().task_id == *id
                        }
                        EquipmentEditorCommand::CalculateRating(member) => {
                            run.qualification.member() == member
                        }
                        _ => false,
                    }
            });
            return Ok(if same {
                StudioRunSubmission::AlreadyRunning(activity.id)
            } else {
                StudioRunSubmission::Busy(activity.id)
            });
        }
        let workspace = &mut app.workspace;
        let request = workspace
            .equipment_editor
            .prepare_calculation(&mut workspace.engineering, command)
            .map_err(EquipmentRunError::Rejected)?;
        let qualification = request.qualification();
        let id = StudioRunId::Equipment(qualification.id().clone());
        let target = format!(
            "{} · {} {} / {}",
            workspace.document.metadata.title,
            request.task().tag(),
            qualification.member().task_id.as_str(),
            qualification.member().case_id.as_str()
        );
        let activity = self.next_activity(id.clone(), target, now);
        match spawn(request) {
            Ok(run) => {
                self.equipment = Some(run);
                self.activity = Some(activity);
            }
            Err(error) => {
                workspace.engineering.revoke_calculation(&qualification);
                let error =
                    RfError::invalid_input(format!("Could not start equipment worker: {error}"))
                        .with_diagnostic_code("equipment.worker_start_failed");
                self.record_start_failure(
                    activity,
                    false,
                    error.context().diagnostic_code().map(str::to_owned),
                );
                return Err(EquipmentRunError::StartFailed { id, error });
            }
        }
        Ok(StudioRunSubmission::Accepted(id))
    }
    pub(crate) fn arm_new_temperature_condition(
        &self,
        id: &StudioRunId,
        condition: crate::outlet_temperature::TemperatureCondition,
    ) {
        let StudioRunId::Flow(id) = id else {
            unreachable!("accepted manual flow")
        };
        self.flow.arm_new_temperature_condition(id, condition);
    }

    pub(crate) fn control_units(
        &mut self,
        app: &mut AppState,
        id: &StudioRunId,
        command: crate::UnitRunCommand,
        now: SystemTime,
    ) -> crate::UnitControlReply {
        match id {
            StudioRunId::Flow(id) => self.flow.control_units(app, id, command, now),
            _ => crate::UnitControlReply::Unsupported,
        }
    }
    pub fn cancel(
        &mut self,
        app: &mut AppState,
        id: &StudioRunId,
    ) -> crate::WorkspaceRunCancelReply {
        use crate::WorkspaceRunCancelReply as Reply;
        if let Some(activity) = &mut self.activity
            && &activity.id == id
        {
            activity
                .cancel_requested_at
                .get_or_insert_with(SystemTime::now);
        }
        match id {
            StudioRunId::Flow(id) => self.flow.cancel(app, id),
            StudioRunId::Material(id) => {
                if let Some(run) = &mut self.material
                    && run.receipt.qualification().run_id() == id
                {
                    if run.cancel_reason.is_some() {
                        return Reply::AlreadyRequested;
                    }
                    run.cancel(Some(app), crate::WorkspaceRunCancelReason::UserRequested);
                    Reply::Requested
                } else if self
                    .history
                    .iter()
                    .any(|summary| summary.activity.id == StudioRunId::Material(id.clone()))
                {
                    Reply::AlreadyFinished
                } else {
                    Reply::UnknownRun
                }
            }
            StudioRunId::Equipment(id) => {
                if let Some(run) = &mut self.equipment
                    && run.qualification.id() == id
                {
                    if run.cancel_reason.is_some() {
                        return Reply::AlreadyRequested;
                    }
                    run.cancel(Some(app), crate::WorkspaceRunCancelReason::UserRequested);
                    Reply::Requested
                } else if self
                    .history
                    .iter()
                    .any(|summary| summary.activity.id == StudioRunId::Equipment(id.clone()))
                {
                    Reply::AlreadyFinished
                } else {
                    Reply::UnknownRun
                }
            }
        }
    }
    pub fn detach(&mut self, app: &mut AppState) {
        if let Some(run) = &mut self.material {
            run.cancel(Some(app), crate::WorkspaceRunCancelReason::Detached);
        }
        self.flow.detach(app);
        if let Some(run) = &mut self.equipment {
            run.cancel(Some(app), crate::WorkspaceRunCancelReason::Detached);
        }
        self.record_automatic_attempt(app);
        if let Some(activity) = &mut self.activity {
            activity
                .cancel_requested_at
                .get_or_insert_with(SystemTime::now);
        }
    }
    pub fn begin_shutdown(&mut self, app: &mut AppState) {
        self.accepting = false;
        self.record_automatic_attempt(app);
        if let Some(activity) = &mut self.activity {
            activity
                .cancel_requested_at
                .get_or_insert_with(SystemTime::now);
        }
        if let Some(run) = &mut self.equipment {
            run.cancel(Some(app), crate::WorkspaceRunCancelReason::Closing);
        }
        if let Some(run) = &mut self.material {
            run.cancel(Some(app), crate::WorkspaceRunCancelReason::Closing);
        }
        self.flow.begin_shutdown(Some(app));
    }
    pub fn resume_submissions(&mut self) {
        self.accepting = true;
        self.flow.resume_submissions();
    }
    pub fn poll(&mut self, mut app: Option<&mut AppState>, now: SystemTime) -> bool {
        let flow = match app.as_deref_mut() {
            Some(app) => self.flow.poll(app, now),
            None => self.flow.poll_detached(now),
        };
        let terminal = if let Some(summary) = flow {
            Some(StudioRunTerminal {
                outcome: match summary.outcome {
                    WorkspaceExecutionOutcome::Succeeded => StudioRunOutcome::Succeeded,
                    WorkspaceExecutionOutcome::Cancelled => StudioRunOutcome::Cancelled,
                    WorkspaceExecutionOutcome::Failed => StudioRunOutcome::Failed,
                    WorkspaceExecutionOutcome::InfrastructureFailed => {
                        StudioRunOutcome::InfrastructureFailed
                    }
                },
                applied: matches!(summary.disposition, rf_ui::FlowRunDisposition::Applied),
                cancellation: summary.cancellation,
                diagnostic_code: summary.diagnostic_code,
            })
        } else if self
            .material
            .as_mut()
            .is_some_and(|run| run.poll(app.as_deref_mut()))
        {
            Some(
                self.material
                    .take()
                    .expect("finished worker")
                    .finish(app.as_deref_mut()),
            )
        } else if self
            .equipment
            .as_mut()
            .is_some_and(|run| run.poll(app.as_deref_mut()))
        {
            Some(
                self.equipment
                    .take()
                    .expect("finished worker")
                    .finish(app.as_deref_mut()),
            )
        } else {
            None
        };
        if self
            .activity()
            .is_some_and(|activity| activity.phase == WorkspaceRunPhase::CancelRequested)
            && let Some(activity) = &mut self.activity
        {
            activity.cancel_requested_at.get_or_insert(now);
        }
        if let Some(terminal) = terminal {
            let StudioRunTerminal {
                outcome,
                applied,
                cancellation,
                diagnostic_code,
            } = terminal;
            let mut activity = self.activity.take().expect("terminal has activity");
            activity.phase = if cancellation.is_some() {
                WorkspaceRunPhase::CancelRequested
            } else {
                WorkspaceRunPhase::Running
            };
            if cancellation.is_some() {
                activity.cancel_requested_at.get_or_insert(now);
            }
            if let Some(app) = app
                && matches!(activity.id, StudioRunId::Equipment(_))
                && applied
            {
                app.push_log(
                    rf_ui::AppLogLevel::Info,
                    format!("Equipment {}: {outcome:?}", activity.target),
                );
            }
            self.record_terminal(StudioRunSummary {
                activity,
                outcome,
                applied,
                finished_at: now,
                cancellation,
                diagnostic_code,
            });
            true
        } else {
            false
        }
    }
    fn record_terminal(&mut self, summary: StudioRunSummary) {
        if self.history.len() == crate::workspace_run_owner::HISTORY_LIMIT {
            let evicted = self.history.pop_front().expect("full run history");
            if let StudioRunId::Flow(id) = evicted.activity.id {
                self.flow.forget_summary(&id);
            }
        }
        self.history.push_back(summary);
    }
    pub(crate) fn workspace_reactivated(&mut self) {
        // An explicit Hold -> Active transition requests a check even at the same revision.
        self.last_auto_attempt = None;
    }

    fn record_automatic_attempt(&mut self, app: &AppState) {
        self.waiting_for_flow_drafts = false;
        self.last_auto_attempt = Some((
            app.flow_run_qualification(),
            app.workspace.solve_session.pending_reason,
        ));
    }

    pub fn should_attempt_automatic(&self, app: &AppState) -> bool {
        self.accepting
            && self.is_idle()
            && crate::WorkspaceSolveService::new()
                .skip_reason(app, crate::WorkspaceSolveTrigger::Automatic)
                .is_none()
            && matches!(
                app.workspace.solve_session.pending_reason,
                Some(
                    rf_ui::SolvePendingReason::DocumentRevisionAdvanced
                        | rf_ui::SolvePendingReason::ModeActivated
                )
            )
            && self.last_auto_attempt.as_ref()
                != Some(&(
                    app.flow_run_qualification(),
                    app.workspace.solve_session.pending_reason,
                ))
            && (!self.waiting_for_flow_drafts
                || !crate::app_facade::workspace_flow_drafts_block_run(app))
    }
    pub fn equipment_target_busy(
        &self,
        app: &AppState,
        task: &rf_types::EquipmentTaskId,
        case: Option<&rf_types::EngineeringCaseId>,
    ) -> bool {
        self.equipment.as_ref().is_some_and(|run| {
            let member = run.qualification.member();
            app.workspace
                .engineering
                .calculation_belongs_to_session(&run.qualification)
                && &member.task_id == task
                && case.is_none_or(|case| &member.case_id == case)
        })
    }
    pub fn flow_diagnostic(
        &self,
        id: &rf_ui::FlowRunId,
    ) -> Option<&rf_solver::simultaneous::ModularFailure> {
        self.flow
            .history()
            .iter()
            .find(|s| &s.run_id == id)
            .and_then(|s| s.simultaneous_diagnostic.as_deref())
    }
    pub fn mixed_diagnostic(
        &self,
        id: &rf_ui::FlowRunId,
    ) -> Option<&rf_solver::mixed::MixedFailure> {
        self.flow
            .history()
            .iter()
            .find(|s| &s.run_id == id)
            .and_then(|s| s.mixed_diagnostic.as_deref())
    }
    pub fn equation_diagnostic(
        &self,
        id: &rf_ui::FlowRunId,
    ) -> Option<&rf_solver::equation_oriented::EquationFailure> {
        self.flow
            .history()
            .iter()
            .find(|s| &s.run_id == id)
            .and_then(|s| s.equation_diagnostic.as_deref())
    }
    pub fn flow_progress(&self) -> Option<crate::WorkspaceRunProgress> {
        self.flow.state()?.progress
    }
    pub fn try_close(self) -> Result<(), Box<Self>> {
        if self.is_idle() {
            Ok(())
        } else {
            Err(Box::new(self))
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct BackgroundRunSession {
    pub owner: SharedStudioRunOwner,
    pub root: PropertyPackageCacheRoot,
}

#[derive(Debug, Clone)]
pub enum StudioBackgroundRunAction {
    Design(crate::design_specifications::desktop::Request),
    AdoptEquationCandidate {
        access: crate::flow_actions::FlowEditAccess,
        preview: crate::equation_actions::EquationAdoptionPreview,
    },
    ConfigureFlowPlan {
        expected: rf_ui::flow_plan::FlowPlanEditContext,
        access: crate::flow_actions::FlowEditAccess,
        command: rf_ui::flow_plan::FlowPlanCommand,
    },
    FlowPlanDraft {
        access: crate::flow_actions::FlowEditAccess,
        draft: Option<rf_ui::flow_plan::FlowPlanDraft>,
    },
    EditFlow {
        access: crate::flow_actions::FlowEditAccess,
        request: crate::flow_actions::FlowActionRequest,
    },
    EditPr76Specification {
        access: crate::flow_actions::FlowEditAccess,
        expected: Box<rf_ui::ProjectDepartureCheckpoint>,
        unit: rf_types::UnitId,
        spec: Box<rf_ui::pr76_edit::Specification>,
    },
    EditPr76Basis {
        access: crate::flow_actions::FlowEditAccess,
        edit: Box<crate::flow_actions::pr76_basis::Pr76BasisEdit>,
    },
    ConfigureMaterial {
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
        plan: Box<rf_solver::component_balance::MaterialBalancePlan>,
    },
    RunMaterial {
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
    },
    Install(SharedStudioRunOwner),
    Poll {
        attached: bool,
    },
    StartWithTemperatureCondition {
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
        condition: crate::outlet_temperature::TemperatureCondition,
    },
    StartAtFirstUnit {
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
    },
    ControlUnits {
        id: StudioRunId,
        command: crate::UnitRunCommand,
    },
    Cancel(StudioRunId),
    Detach,
    BeginShutdown,
    ResumeSubmissions,
}

#[cfg(test)]
impl StudioRunOwner {
    pub(crate) fn with_failing_flow_spawner() -> Self {
        Self {
            flow: WorkspaceRunOwner::with_failing_spawner(),
            ..Self::default()
        }
    }
    pub(crate) fn queue_flow_result(&mut self, now: SystemTime) {
        self.flow.wait_for_unaccepted_worker_result(now);
    }
}

#[cfg(test)]
mod tests;

/// State refresh and a control receipt travel independently through host adapters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StudioBackgroundRunReply {
    pub unit_control: Option<crate::UnitControlReply>,
    pub changed: bool,
    pub cancellation: Option<crate::WorkspaceRunCancelReply>,
    pub submission: Option<crate::run_actions::StudioRunReply>,
}
