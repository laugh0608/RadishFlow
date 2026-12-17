use rf_app::{
    RunStatus, SimulationMode, SolvePendingReason, SolveSessionState, SolveSnapshotMetadata,
};

// The session keeps metadata only. This result deliberately has no Clone implementation.
struct Snapshot {
    id: u32,
    revision: u64,
    summary: String,
}

impl SolveSnapshotMetadata for Snapshot {
    type Id = u32;
    type Diagnostic = String;
    fn id(&self) -> &Self::Id {
        &self.id
    }
    fn document_revision(&self) -> u64 {
        self.revision
    }
    fn status(&self) -> RunStatus {
        RunStatus::Converged
    }
    fn summary(&self) -> &Self::Diagnostic {
        &self.summary
    }
}

fn success() -> Snapshot {
    Snapshot {
        id: 10,
        revision: 5,
        summary: "ok".into(),
    }
}

#[test]
fn requests_keep_the_last_accepted_result_until_a_failure_is_published() {
    let mut session = SolveSessionState::<Snapshot>::new(5);
    assert_eq!(session.mode, SimulationMode::Hold);
    assert_eq!(session.status, RunStatus::Idle);
    session.activate();
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::ModeActivated)
    );
    session.begin_checking(5);
    assert_eq!(session.status, RunStatus::Checking);
    session.mark_runnable();
    assert_eq!(session.status, RunStatus::Runnable);
    session.begin_solving();
    assert_eq!(session.status, RunStatus::Solving);
    session.complete_with_snapshot(&success());
    assert_eq!(session.status, RunStatus::Converged);
    assert_eq!(session.mode, SimulationMode::Active);
    assert_eq!(session.pending_reason, None);
    session.request_manual_run();
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::ManualRunRequested)
    );
    assert_eq!(session.status, RunStatus::Dirty);
    assert_eq!(session.latest_snapshot, Some(10));
    assert_eq!(session.latest_diagnostic.as_deref(), Some("ok"));
    session.hold_with_failure(5, RunStatus::Unconverged, "failed".into());
    assert_eq!(session.status, RunStatus::Unconverged);
    assert_eq!(session.mode, SimulationMode::Hold);
    assert_eq!(session.latest_snapshot, None);
    assert_eq!(session.latest_diagnostic.as_deref(), Some("failed"));
    assert_eq!(session.pending_reason, None);
    session.clear_results();
    assert_eq!(session.latest_diagnostic, None);
    assert_eq!(session.status, RunStatus::Idle);
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::SnapshotMissing)
    );
}

#[test]
fn plan_changes_and_document_changes_invalidate_results_at_distinct_revisions() {
    let mut session = SolveSessionState::<Snapshot>::new(5);
    session.activate();
    session.complete_with_snapshot(&success());
    session.mark_plan_changed();
    assert_eq!(session.observed_revision, 5);
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::PlanChanged)
    );
    assert_eq!(session.latest_snapshot, None);
    assert_eq!(session.latest_diagnostic, None);
    session.complete_with_snapshot(&success());
    session.mark_document_revision_advanced(6);
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::DocumentRevisionAdvanced)
    );
    assert_eq!(session.latest_snapshot, None);
    assert_eq!(session.latest_diagnostic, None);
    session.mark_candidate_adopted();
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::CandidateAdopted)
    );
    assert_eq!(session.observed_revision, 6);
    assert_eq!(session.status, RunStatus::Dirty);
    session.hold();
    assert_eq!(session.mode, SimulationMode::Hold);
    assert_eq!(
        session.pending_reason,
        Some(SolvePendingReason::CandidateAdopted)
    );
}
