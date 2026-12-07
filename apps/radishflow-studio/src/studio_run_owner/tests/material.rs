use super::*;
use crate::{material_balance_actions::tests::app as material_app, run_actions::StudioRunReply};
use rf_ui::material_balance::MaterialBalanceResultView;
fn submit(owner: &mut StudioRunOwner, app: &mut AppState) -> StudioRunId {
    match owner
        .submit_material_balance(app, SystemTime::now())
        .unwrap()
    {
        StudioRunReply::Accepted(id) => id,
        other => panic!("{other:?}"),
    }
}
#[test]
fn actual_background_material_matches_inline_and_participates_in_the_single_worker_quota() {
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    let id = submit(&mut owner, &mut app);
    assert!(
        matches!(owner.submit_material_balance(&mut app,SystemTime::now()).unwrap(),StudioRunReply::AlreadyRunning(same) if same==id)
    );
    // A different domain cannot acquire the numeric slot before this worker exits.
    let (root, index) = cache();
    let flow_command = WorkspaceRunCommand::new(
        crate::WorkspaceSolveTrigger::Manual,
        crate::WorkspaceRunPackageSelection::Preferred,
    );
    assert!(
        matches!(owner.submit_flow(&mut app,root,&index,&flow_command,SystemTime::now()).unwrap(),StudioRunSubmission::Busy(same) if same==id)
    );
    drain(&mut owner, &mut app);
    assert!(owner.history().back().unwrap().applied);
    let MaterialBalanceResultView::Current { solution, .. } =
        app.workspace.material_balance_result()
    else {
        panic!("current")
    };
    assert!((solution.values.mole_fractions[&"methane".into()] - 0.44).abs() < 1e-12);
    assert!(matches!(
        owner.cancel(&mut app, &id),
        crate::WorkspaceRunCancelReply::AlreadyFinished
    ));
}
#[test]
fn material_progress_coalesces_between_polls_and_keeps_the_terminal_result() {
    use crate::studio_run_owner::material::MaterialRun;
    use rf_solver::component_balance::{MaterialBalanceProgress, MaterialBalanceStage};
    use std::sync::mpsc;

    const ROWS: usize = 10_000;
    let timeout = Duration::from_secs(5);
    let mut app = material_app();
    let mut owner = StudioRunOwner::default();
    let (advance, advance_rx) = mpsc::channel();
    let (published, published_rx) = mpsc::channel();
    let reply = owner
        .submit_material_with(&mut app, SystemTime::now(), move |input, receipt| {
            MaterialRun::spawn_with(input, receipt, move |input, control| {
                advance_rx.recv_timeout(timeout).unwrap();
                for completed_rows in 1..=ROWS {
                    assert!(
                        control
                            .checkpoint(MaterialBalanceProgress {
                                stage: MaterialBalanceStage::Solving,
                                completed_rows,
                                total_rows: ROWS,
                            })
                            .is_continue()
                    );
                }
                published.send(()).unwrap();
                advance_rx.recv_timeout(timeout).unwrap();
                let outcome = input.execute(control);
                published.send(()).unwrap();
                outcome
            })
        })
        .unwrap();
    let StudioRunReply::Accepted(StudioRunId::Material(id)) = reply else {
        panic!("{reply:?}")
    };

    // Publish the entire burst between two polls, then let the real solver finish.
    owner.poll(Some(&mut app), SystemTime::now());
    advance.send(()).unwrap();
    published_rx.recv_timeout(timeout).unwrap();
    owner.poll(Some(&mut app), SystemTime::now());
    let latest = owner.material_progress().unwrap();

    advance.send(()).unwrap();
    published_rx.recv_timeout(timeout).unwrap();
    drain(&mut owner, &mut app);
    assert_eq!(latest.completed_rows, ROWS);
    assert!(owner.material_progress().is_none());
    let summary = owner.history().back().unwrap();
    assert_eq!(summary.outcome, StudioRunOutcome::Succeeded);
    assert!(summary.applied);
    let MaterialBalanceResultView::Current { solution, origin } =
        app.workspace.material_balance_result()
    else {
        panic!("expected the submitted material result")
    };
    assert_eq!(origin.qualification().run_id(), &id);
    assert_eq!(summary.activity.id, StudioRunId::Material(id));
    assert!((solution.values.total_molar_flow_mol_s - 5.0).abs() < 1e-12);
}

#[test]
fn cancel_before_handshake_prevents_start_and_late_cancel_cannot_stop_a_new_task() {
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    let first = submit(&mut owner, &mut app);
    assert_eq!(
        owner.cancel(&mut app, &first),
        crate::WorkspaceRunCancelReply::Requested
    );
    assert_eq!(
        owner.cancel(&mut app, &first),
        crate::WorkspaceRunCancelReply::AlreadyRequested
    );
    drain(&mut owner, &mut app);
    let summary = owner.history().back().unwrap();
    assert_eq!(summary.outcome, StudioRunOutcome::Cancelled);
    assert!(!summary.applied);
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Missing
    ));
    let second = submit(&mut owner, &mut app);
    assert_ne!(first, second);
    assert_eq!(
        owner.cancel(&mut app, &first),
        crate::WorkspaceRunCancelReply::AlreadyFinished
    );
    drain(&mut owner, &mut app);
    assert!(owner.history().back().unwrap().applied);
}
#[test]
fn plan_change_back_before_ready_revokes_old_worker_and_allows_a_fresh_calculation() {
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    submit(&mut owner, &mut app);
    let old = app.workspace.material_balance_plan().unwrap().clone();
    let mut changed = old.clone();
    changed.options.scaled_tolerance = 1e-8;
    app.workspace.set_material_balance_plan(changed).unwrap();
    app.workspace.set_material_balance_plan(old).unwrap();
    drain(&mut owner, &mut app);
    let summary = owner.history().back().unwrap();
    assert!(!summary.applied);
    assert_eq!(
        summary.cancellation,
        Some(crate::WorkspaceRunCancelReason::QualificationChanged)
    );
    submit(&mut owner, &mut app);
    drain(&mut owner, &mut app);
    assert!(owner.history().back().unwrap().applied);
}
#[test]
fn shutdown_and_detached_poll_reap_workers_without_publishing_into_replacement_documents() {
    let mut owner = StudioRunOwner::default();
    let mut old = material_app();
    submit(&mut owner, &mut old);
    owner.begin_shutdown(&mut old);
    assert!(matches!(
        owner
            .submit_material_balance(&mut old, SystemTime::now())
            .unwrap(),
        StudioRunReply::Closing
    ));
    let mut replacement = material_app();
    drain(&mut owner, &mut replacement);
    assert!(!owner.history().back().unwrap().applied);
    assert!(owner.try_close().is_ok());
    let mut owner = StudioRunOwner::default();
    submit(&mut owner, &mut old);
    owner.detach(&mut old);
    until(|| {
        owner.poll(None, SystemTime::now());
        owner.is_idle()
    });
    assert!(!owner.history().back().unwrap().applied);
}

#[test]
fn running_cancel_keeps_the_slot_until_join_and_rejects_a_completed_late_result() {
    use crate::studio_run_owner::material::MaterialRun;
    use rf_solver::component_balance::{MaterialBalanceControl, MaterialBalanceProgress};
    use std::sync::mpsc;
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let reply = owner
        .submit_material_with(&mut app, SystemTime::now(), move |input, receipt| {
            MaterialRun::spawn_with(input, receipt, move |input, _| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                struct Continue;
                impl MaterialBalanceControl for Continue {
                    fn checkpoint(
                        &mut self,
                        _: MaterialBalanceProgress,
                    ) -> std::ops::ControlFlow<()> {
                        std::ops::ControlFlow::Continue(())
                    }
                }
                input.execute(&mut Continue)
            })
        })
        .unwrap();
    let StudioRunReply::Accepted(id) = reply else {
        panic!("accepted")
    };
    owner.poll(Some(&mut app), SystemTime::now());
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        owner.cancel(&mut app, &id),
        crate::WorkspaceRunCancelReply::Requested
    );
    owner.poll(Some(&mut app), SystemTime::now());
    assert!(!owner.is_idle());
    assert!(matches!(
        owner
            .submit_material_balance(&mut app, SystemTime::now())
            .unwrap(),
        StudioRunReply::Busy(_)
    ));
    release_tx.send(()).unwrap();
    drain(&mut owner, &mut app);
    let summary = owner.history().back().unwrap();
    assert_eq!(summary.outcome, StudioRunOutcome::Succeeded);
    assert!(!summary.applied);
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Missing
    ));
}

#[test]
fn thread_start_failure_records_material_failure_and_allows_retry() {
    use rf_ui::material_balance::MaterialBalanceFailure;
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    let reply = owner
        .submit_material_with(&mut app, SystemTime::now(), |_, receipt| {
            Err((
                Box::new(receipt),
                std::io::Error::other("injected start failure"),
            ))
        })
        .unwrap();
    let StudioRunReply::StartFailed {
        id: Some(failed @ StudioRunId::Material(_)),
        error: crate::run_actions::StudioRunStartFailure::Infrastructure(error),
    } = reply
    else {
        panic!("{reply:?}");
    };
    assert!(owner.is_idle());
    let summary = owner.history().back().expect("reserved run recorded");
    assert_eq!(summary.activity.id, failed);
    assert_eq!(summary.outcome, StudioRunOutcome::InfrastructureFailed);
    assert!(summary.applied);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("material.worker_start_failed")
    );
    assert_eq!(
        summary.diagnostic_code.as_deref(),
        error.context().diagnostic_code()
    );
    let failed_number = summary.activity.number;
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Failed {
            failure: MaterialBalanceFailure::Infrastructure(recorded),
            ..
        } if recorded == &error
    ));
    let retry = submit(&mut owner, &mut app);
    assert_ne!(retry, failed);
    assert_eq!(
        owner.cancel(&mut app, &failed),
        crate::WorkspaceRunCancelReply::AlreadyFinished
    );
    drain(&mut owner, &mut app);
    let summary = owner.history().back().unwrap();
    assert_eq!(summary.activity.id, retry);
    assert_eq!(summary.activity.number, failed_number + 1);
    assert_eq!(summary.outcome, StudioRunOutcome::Succeeded);
    assert!(summary.applied);
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Current { .. }
    ));
}

#[test]
fn actual_worker_panic_publishes_current_material_infrastructure_failure() {
    use crate::studio_run_owner::material::MaterialRun;
    let mut owner = StudioRunOwner::default();
    let mut app = material_app();
    owner
        .submit_material_with(&mut app, SystemTime::now(), |input, receipt| {
            MaterialRun::spawn_with(input, receipt, |_, _| panic!("injected material panic"))
        })
        .unwrap();
    drain(&mut owner, &mut app);
    let summary = owner.history().back().unwrap();
    assert_eq!(summary.outcome, StudioRunOutcome::InfrastructureFailed);
    assert!(summary.applied);
    assert_eq!(
        summary.diagnostic_code.as_deref(),
        Some("material.worker_panicked")
    );
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Failed { .. }
    ));
}

#[test]
fn occupied_equipment_rejects_material_without_allocating_a_second_receipt() {
    let mut owner = StudioRunOwner::default();
    let mut app = app();
    equipment(&mut owner, &mut app);
    let plan = material_app()
        .workspace
        .material_balance_plan()
        .unwrap()
        .clone();
    app.workspace.set_material_balance_plan(plan).unwrap();
    assert!(matches!(
        owner
            .submit_material_balance(&mut app, SystemTime::now())
            .unwrap(),
        StudioRunReply::Busy(StudioRunId::Equipment(_))
    ));
    assert!(matches!(
        app.workspace.material_balance_result(),
        MaterialBalanceResultView::Missing
    ));
    drain(&mut owner, &mut app);
}
