//! Solve state transitions for a single open document. Run acceptance and
//! scheduling are separate from recording an accepted outcome.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimulationMode {
    Active,
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunStatus {
    Idle,
    Dirty,
    Checking,
    Runnable,
    Solving,
    Converged,
    UnderSpecified,
    OverSpecified,
    Unconverged,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SolvePendingReason {
    CandidateAdopted,
    PlanChanged,
    DocumentRevisionAdvanced,
    ModeActivated,
    ManualRunRequested,
    SnapshotMissing,
}

/// Only these fields of an accepted result enter the solve session. The host
/// owns the snapshot history, result origin and full solver payload.
pub trait SolveSnapshotMetadata {
    type Id: Clone + std::fmt::Debug + PartialEq;
    type Diagnostic: Clone + std::fmt::Debug + PartialEq;
    fn id(&self) -> &Self::Id;
    fn document_revision(&self) -> u64;
    fn status(&self) -> RunStatus;
    fn summary(&self) -> &Self::Diagnostic;
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolveSessionState<S: SolveSnapshotMetadata> {
    pub mode: SimulationMode,
    pub status: RunStatus,
    pub observed_revision: u64,
    pub pending_reason: Option<SolvePendingReason>,
    pub latest_snapshot: Option<S::Id>,
    pub latest_diagnostic: Option<S::Diagnostic>,
}

impl<S: SolveSnapshotMetadata> SolveSessionState<S> {
    pub fn new(observed_revision: u64) -> Self {
        Self {
            mode: SimulationMode::Hold,
            status: RunStatus::Idle,
            observed_revision,
            pending_reason: Some(SolvePendingReason::SnapshotMissing),
            latest_snapshot: None,
            latest_diagnostic: None,
        }
    }

    pub fn mark_document_revision_advanced(&mut self, revision: u64) {
        self.observed_revision = revision;
        self.invalidate(SolvePendingReason::DocumentRevisionAdvanced);
    }

    pub fn mark_plan_changed(&mut self) {
        self.invalidate(SolvePendingReason::PlanChanged);
    }

    fn invalidate(&mut self, reason: SolvePendingReason) {
        self.status = RunStatus::Dirty;
        self.pending_reason = Some(reason);
        self.latest_snapshot = None;
        self.latest_diagnostic = None;
    }

    /// Adoption has already committed its inputs. Keep the resulting revision
    /// and dirty status while recording why a new solve is pending.
    pub fn mark_candidate_adopted(&mut self) {
        self.pending_reason = Some(SolvePendingReason::CandidateAdopted);
    }

    /// Clearing published results is independent of the user's scheduling mode.
    pub fn clear_results(&mut self) {
        self.status = RunStatus::Idle;
        self.latest_snapshot = None;
        self.latest_diagnostic = None;
        self.pending_reason = Some(SolvePendingReason::SnapshotMissing);
    }

    pub fn hold(&mut self) {
        self.mode = SimulationMode::Hold;
    }

    pub fn activate(&mut self) {
        self.mode = SimulationMode::Active;
        self.pending_reason = Some(SolvePendingReason::ModeActivated);
    }

    pub fn request_manual_run(&mut self) {
        self.pending_reason = Some(SolvePendingReason::ManualRunRequested);
        if matches!(self.status, RunStatus::Idle | RunStatus::Converged) {
            self.status = RunStatus::Dirty;
        }
    }

    pub fn begin_checking(&mut self, revision: u64) {
        self.observed_revision = revision;
        self.status = RunStatus::Checking;
    }

    pub fn mark_runnable(&mut self) {
        self.status = RunStatus::Runnable;
    }

    pub fn begin_solving(&mut self) {
        self.status = RunStatus::Solving;
    }

    pub fn complete_with_snapshot(&mut self, snapshot: &S) {
        self.observed_revision = snapshot.document_revision();
        self.latest_snapshot = Some(snapshot.id().clone());
        self.latest_diagnostic = Some(snapshot.summary().clone());
        self.status = snapshot.status();
        self.pending_reason = None;
    }

    pub fn hold_with_failure(&mut self, revision: u64, status: RunStatus, summary: S::Diagnostic) {
        self.observed_revision = revision;
        self.status = status;
        self.latest_snapshot = None;
        self.latest_diagnostic = Some(summary);
        self.pending_reason = None;
        self.mode = SimulationMode::Hold;
    }
}
