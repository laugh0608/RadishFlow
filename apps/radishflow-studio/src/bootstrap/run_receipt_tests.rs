use super::*;
use crate::run_actions::{StudioEquipmentDispatch, StudioRunRejection, StudioRunReply};
use crate::{StudioBackgroundRunAction, StudioRunOwner, WorkspaceRunCancelReply};
use rf_ui::engineering::{
    EquipmentCaseKey,
    editor::{EquipmentEditError, EquipmentEditorCommand},
};
use std::{cell::RefCell, rc::Rc};

fn runtime() -> StudioRuntime {
    StudioRuntime::new(&StudioBootstrapConfig {
        project_path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/rf-store/tests/fixtures/project-v3-rating.json"),
        ..Default::default()
    })
    .unwrap()
}
fn calculate() -> StudioBootstrapTrigger {
    StudioBootstrapTrigger::Equipment(EquipmentEditorCommand::CalculateRating(EquipmentCaseKey {
        task_id: "rating-1".into(),
        case_id: "rating-case-1".into(),
    }))
}
fn dispatch(report: StudioBootstrapReport) -> StudioEquipmentDispatch {
    let StudioBootstrapDispatch::Equipment(dispatch) = report.dispatch else {
        panic!()
    };
    *dispatch
}

#[test]
fn runtime_preserves_accepted_duplicate_cancel_and_closing_receipts() {
    let mut runtime = runtime();
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    runtime
        .background_run_action(StudioBackgroundRunAction::Install(owner.clone()))
        .unwrap();
    let first = dispatch(runtime.dispatch_trigger(&calculate()).unwrap());
    let StudioEquipmentDispatch::Run(StudioRunReply::Accepted(id)) = first else {
        panic!("{first:?}")
    };
    assert_eq!(
        dispatch(runtime.dispatch_trigger(&calculate()).unwrap()),
        StudioEquipmentDispatch::Run(StudioRunReply::AlreadyRunning(id.clone()))
    );
    assert_eq!(
        runtime
            .background_run_action(StudioBackgroundRunAction::Cancel(id.clone()))
            .unwrap()
            .cancellation,
        Some(WorkspaceRunCancelReply::Requested)
    );
    assert_eq!(
        runtime
            .background_run_action(StudioBackgroundRunAction::Cancel(id))
            .unwrap()
            .cancellation,
        Some(WorkspaceRunCancelReply::AlreadyRequested)
    );
    runtime
        .background_run_action(StudioBackgroundRunAction::BeginShutdown)
        .unwrap();
    assert_eq!(
        dispatch(runtime.dispatch_trigger(&calculate()).unwrap()),
        StudioEquipmentDispatch::Run(StudioRunReply::Closing)
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !owner.borrow().is_idle() {
        assert!(std::time::Instant::now() < deadline);
        runtime
            .background_run_action(StudioBackgroundRunAction::Poll { attached: true })
            .unwrap();
        std::thread::yield_now();
    }
}

#[test]
fn runtime_keeps_domain_rejection_typed_and_inline_reports_terminal() {
    let mut runtime = runtime();
    let result = dispatch(
        runtime
            .dispatch_trigger(&StudioBootstrapTrigger::Equipment(
                EquipmentEditorCommand::Calculate("absent".into()),
            ))
            .unwrap(),
    );
    assert!(matches!(
        result,
        StudioEquipmentDispatch::Run(StudioRunReply::Blocked(StudioRunRejection::Equipment(
            EquipmentEditError::Domain(_)
        )))
    ));
    let result = dispatch(runtime.dispatch_trigger(&calculate()).unwrap());
    assert!(
        matches!(result, StudioEquipmentDispatch::Run(StudioRunReply::Completed(completed)) if completed.applied)
    );
}

#[test]
fn automatic_preparation_failure_is_reported_once_per_activation() {
    use crate::run_actions::StudioRunStartFailure;
    use rf_ui::RunPanelActionId::{RunManual, SetActive, SetHold};

    let mut session = BootstrapSession::new(&StudioBootstrapConfig::default()).unwrap();
    session
        .run_trigger(&StudioBootstrapTrigger::WidgetAction(RunManual))
        .unwrap();
    let snapshots = &mut session.app_state.workspace.snapshot_history;
    snapshots.back_mut().unwrap().sequence = u64::MAX;
    let previous = snapshots.clone();
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    session
        .background_run_action(StudioBackgroundRunAction::Install(owner.clone()))
        .unwrap();

    let poll = |session: &mut BootstrapSession| {
        session
            .background_run_action(StudioBackgroundRunAction::Poll { attached: true })
            .unwrap()
    };
    for _ in 0..2 {
        session
            .run_trigger(&StudioBootstrapTrigger::WidgetAction(SetActive))
            .unwrap();
        assert!(matches!(
            poll(&mut session).submission,
            Some(StudioRunReply::StartFailed { id: None, error: StudioRunStartFailure::Infrastructure(error) })
                if error.context().diagnostic_code() == Some("workspace.run.snapshot_sequence_exhausted")
        ));
        assert_eq!(
            session.app_state.workspace.solve_session.mode,
            rf_ui::SimulationMode::Active
        );
        for _ in 0..3 {
            let reply = poll(&mut session);
            assert!(
                reply.submission.is_none(),
                "duplicate automatic receipt: {:?}",
                reply.submission
            );
            assert!(!reply.changed);
        }
        assert_eq!(session.app_state.workspace.snapshot_history, previous);
        assert!(session.app_state.workspace.pending_flow_run().is_none());
        assert!(owner.borrow().is_idle());
        assert!(owner.borrow().history().is_empty());
        session
            .run_trigger(&StudioBootstrapTrigger::WidgetAction(SetHold))
            .unwrap();
    }
}
