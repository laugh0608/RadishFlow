use super::super::worker::CheckpointObserver;
use super::*;
use crate::WorkspaceSolveProgress;
use rf_solver::{
    equation_oriented::{EquationFailureKind, EquationStage},
    mixed::{MixedFailureKind, MixedProgress, MixedStage},
    partitioned::EvaluationPhase,
};
use rf_ui::result_query::FlowResultView;
use std::sync::Mutex;

struct CheckpointSpawner(Mutex<Option<CheckpointObserver>>);

impl WorkerSpawner for CheckpointSpawner {
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) -> std::io::Result<thread::JoinHandle<()>> {
        ThreadSpawner.spawn(job)
    }

    fn checkpoint_observer(&self) -> Option<CheckpointObserver> {
        self.0.lock().unwrap().take()
    }
}

fn current(app: &AppState) -> &rf_ui::FlowResultRecord {
    let FlowResultView::Current { snapshot, .. } = app.workspace.flow_result() else {
        panic!("expected a current flow result");
    };
    snapshot
}

fn submit_local(owner: &mut WorkspaceRunOwner, app: &mut AppState) -> WorkspaceRunSubmission {
    owner
        .submit_local(
            app,
            request(app),
            build_official_binary_hydrocarbon_in_memory_provider(PACKAGE),
            now(),
        )
        .unwrap()
}

fn cancel_at(
    mut app: AppState,
    matches_checkpoint: impl Fn(&WorkspaceSolveProgress) -> bool + Send + 'static,
) -> (WorkspaceSolveProgress, WorkspaceRunSummary) {
    let mut owner = WorkspaceRunOwner::new();
    assert!(matches!(
        submit_local(&mut owner, &mut app),
        WorkspaceRunSubmission::Accepted(_)
    ));
    let baseline = drain(&mut owner, &mut app);
    assert_eq!(baseline.outcome, WorkspaceExecutionOutcome::Succeeded);
    let previous = current(&app).clone();

    let (entered, reached) = mpsc::sync_channel(1);
    let (release, released) = mpsc::sync_channel(1);
    let mut gate = Some((entered, released));
    let spawner = CheckpointSpawner(Mutex::new(Some(Box::new(move |checkpoint| {
        if matches_checkpoint(checkpoint)
            && let Some((entered, released)) = gate.take()
        {
            entered.send(checkpoint.clone()).unwrap();
            released.recv_timeout(Duration::from_secs(10)).unwrap();
        }
    }))));
    let id = spawn(&mut owner, &mut app, load(), &spawner);
    let mut checkpoint = None;
    until(|| {
        assert!(
            owner.poll(&mut app, now()).is_none(),
            "worker returned before reaching the selected checkpoint"
        );
        checkpoint = reached.try_recv().ok();
        checkpoint.is_some()
    });
    assert_eq!(owner.state().unwrap().phase, WorkspaceRunPhase::Running);
    assert_eq!(
        owner.cancel(&mut app, &id),
        WorkspaceRunCancelReply::Requested
    );
    assert_eq!(
        owner.state().unwrap().phase,
        WorkspaceRunPhase::CancelRequested
    );
    assert!(owner.poll(&mut app, now()).is_none());
    assert_eq!(owner.history().back().unwrap().run_id, baseline.run_id);
    assert_eq!(
        submit_local(&mut owner, &mut app),
        WorkspaceRunSubmission::Busy(id.clone())
    );
    assert_eq!(current(&app), &previous);

    release.send(()).unwrap();
    let summary = drain(&mut owner, &mut app);
    assert_eq!(summary.run_id, id);
    assert_eq!(
        summary.cancellation,
        Some(WorkspaceRunCancelReason::UserRequested)
    );
    assert_eq!(summary.outcome, WorkspaceExecutionOutcome::Cancelled);
    assert_eq!(
        summary.disposition,
        FlowRunDisposition::Discarded(FlowRunDiscardReason::AcceptanceRevoked)
    );
    assert_eq!(current(&app), &previous);

    let WorkspaceRunSubmission::Accepted(rerun) = submit_local(&mut owner, &mut app) else {
        panic!("explicit run must be accepted after joining the cancelled worker");
    };
    assert_ne!(rerun, id);
    let rerun_summary = drain(&mut owner, &mut app);
    assert_eq!(rerun_summary.outcome, WorkspaceExecutionOutcome::Succeeded);
    assert_eq!(rerun_summary.disposition, FlowRunDisposition::Applied);
    let latest = current(&app);
    assert_eq!(latest.sequence, previous.sequence + 1);
    assert_eq!(latest.streams, previous.streams);
    (checkpoint.unwrap(), summary)
}

#[test]
fn equation_worker_honors_cancellation_at_each_declared_stage() {
    for stage in [
        EquationStage::Assemble,
        EquationStage::StructuralAnalysis,
        EquationStage::LinearEvaluation,
        EquationStage::BracketEndpoint,
        EquationStage::IntervalEvaluation,
        EquationStage::Factorization,
        EquationStage::ConditionSolve,
        EquationStage::FullJacobianCheck,
        EquationStage::FinalUnitVerification,
        EquationStage::GlobalVerification,
        EquationStage::Completing,
    ] {
        let app = crate::qs3_test_support::case(true);
        let (reached, summary) = cancel_at(
            app,
            move |checkpoint| matches!(checkpoint, WorkspaceSolveProgress::EquationOriented(p) if p.stage == stage),
        );
        let WorkspaceSolveProgress::EquationOriented(progress) = reached else {
            panic!("expected equation checkpoint");
        };
        let diagnostic = summary.equation_diagnostic.unwrap();
        assert_eq!(diagnostic.kind, EquationFailureKind::Cancelled);
        assert_eq!(diagnostic.progress, progress);
    }
}

#[test]
fn sensible_recycle_worker_discards_cancelled_iterations_and_final_verification() {
    use rf_solver::partitioned::{EvaluationPhase::*, PartitionedStage::*};
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json");
    let crate::StudioProjectOpen::Editable(app) = crate::read_studio_project_with_support(
        &case,
        rf_store::project_v4::FlowPlanSupport::SinglePhaseRecycle,
    )
    .unwrap() else {
        panic!("expected an editable sensible recycle project");
    };
    for (stage, phase, evaluation, unit) in [
        (AssemblyStarted, None, None, None),
        (AssemblyCompleted, None, None, None),
        (Initializing, None, None, None),
        (IterationStarted, Some(Iteration), Some(2), None),
        (UnitCompleted, Some(Iteration), Some(2), Some("heater")),
        (IterationCompleted, Some(Iteration), Some(2), None),
        (VerificationStarted, Some(Verification), Some(1), None),
        (UnitStarted, Some(Verification), Some(1), Some("heater")),
        (UnitCompleted, Some(Verification), Some(1), Some("split")),
        (VerificationCompleted, Some(Verification), Some(1), None),
        (Completing, Some(Verification), Some(1), None),
    ] {
        let (_, summary) = cancel_at((*app).clone(), move |progress| {
            matches!(progress, WorkspaceSolveProgress::Partitioned(p)
                if p.stage == stage && p.phase == phase && p.evaluation == evaluation
                    && p.unit.as_ref().map(|id| id.as_str()) == unit)
        });
        assert_eq!(
            summary.diagnostic_code.as_deref(),
            Some("workspace.run.cancelled")
        );
    }
}

fn cancel_mixed_at(
    app: AppState,
    matches_checkpoint: impl Fn(&MixedProgress) -> bool + Send + 'static,
) {
    let (reached, summary) = cancel_at(
        app,
        move |checkpoint| matches!(checkpoint, WorkspaceSolveProgress::Mixed(p) if matches_checkpoint(p)),
    );
    let WorkspaceSolveProgress::Mixed(progress) = reached else {
        panic!("expected mixed checkpoint");
    };
    let diagnostic = summary.mixed_diagnostic.unwrap();
    assert_eq!(diagnostic.kind, MixedFailureKind::Cancelled);
    assert_eq!(diagnostic.progress, progress);
    if let Some(equation) = progress.equation {
        let nested = diagnostic
            .equation_failure
            .as_ref()
            .expect("nested cancellation evidence");
        assert_eq!(nested.kind, EquationFailureKind::Cancelled);
        assert_eq!(nested.progress, equation);
    }
}

#[test]
fn mixed_dag_worker_honors_cancellation_at_block_and_nested_equation_checkpoints() {
    for stage in [
        MixedStage::Assembly,
        MixedStage::BlockStarted,
        MixedStage::Boundary,
        MixedStage::BlockCompleted,
        MixedStage::GlobalVerification,
        MixedStage::Completing,
    ] {
        cancel_mixed_at(crate::qs4_test_support::case(), move |p| p.stage == stage);
    }
    for stage in [
        EquationStage::Factorization,
        EquationStage::FinalUnitVerification,
    ] {
        cancel_mixed_at(crate::qs4_test_support::case(), move |p| {
            p.stage == MixedStage::Equation
                && p.equation
                    .as_ref()
                    .is_some_and(|nested| nested.stage == stage)
        });
    }
}

#[test]
fn mixed_recycle_worker_honors_cancellation_at_sweep_and_serial_region_checkpoints() {
    for phase in [EvaluationPhase::Iteration, EvaluationPhase::Verification] {
        cancel_mixed_at(crate::qs4_test_support::recycle_case(500), move |p| {
            p.stage == MixedStage::BlockStarted
                && p.block.is_none()
                && p.recycle.is_some_and(|recycle| recycle.phase == phase)
        });
    }
    for region in ["equations-a", "equations-b"] {
        cancel_mixed_at(crate::qs4_test_support::serial_case(500), move |p| {
            p.stage == MixedStage::RegionVerification
                && p.recycle_region
                    .as_ref()
                    .is_some_and(|id| id.as_str() == region)
        });
    }
    cancel_mixed_at(crate::qs4_test_support::serial_case(500), |p| {
        p.stage == MixedStage::Boundary
            && p.block
                .as_ref()
                .is_some_and(|id| id.as_str() == "mixer-makeup-b")
    });
}
