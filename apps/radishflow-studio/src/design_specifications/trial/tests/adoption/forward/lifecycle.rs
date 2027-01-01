use super::*;
use rf_property_package::InMemoryPropertyPackageProvider;

fn ready(app: &mut AppState, b: &DesignBasis) -> ForwardCheck {
    let t = configured(app);
    let mut check = adopt(app, &t, b);
    check.restore(&t, writable(app, b)).unwrap();
    check
}

#[test]
fn same_value_with_an_old_current_still_requires_an_independent_success() {
    let mut app = example("cross-recycle");
    let b = basis();
    run(&mut app);
    let old = crate::FlowResultReview::capture(&app.workspace);
    let mut t = configured(&app);
    t.edit(|v| {
        v.target = CompositionInput::MolPerMol(13.0 / 35.0);
        v.release.lower = 0.6;
    });
    let mut check = adopt(&mut app, &t, &b);
    check.restore(&t, writable(&mut app, &b)).unwrap();
    assert_eq!(old, crate::FlowResultReview::capture(&app.workspace));
    assert_eq!(old.status, ResultStatus::Current);
    assert!(matches!(
        check.review(host(&app, &b)),
        Err(ForwardError::WrongStage)
    ));
    let mut owner = StudioRunOwner::default();
    let id = check
        .start(writable(&mut app, &b), &mut owner, provider(ID))
        .unwrap();
    let mut foreign = StudioRunOwner::default();
    assert!(matches!(
        check.poll(writable(&mut app, &b), &mut foreign),
        Err(ForwardError::WrongRun)
    ));
    owner.queue_flow_result(UNIX_EPOCH);
    assert_eq!(
        owner.cancel(&mut app, &StudioRunId::Flow(id.clone())),
        crate::WorkspaceRunCancelReply::Requested
    );
    drain(&mut check, &mut app, &b, &mut owner).unwrap();
    let reviewed = check.review(host(&app, &b)).unwrap();
    assert_eq!(reviewed.summary.run_id, id);
    assert_eq!(
        reviewed.summary.cancellation,
        Some(WorkspaceRunCancelReason::UserRequested)
    );
    assert!(!reviewed.converged());
    assert_eq!(reviewed.meets_target(), None);
    assert_eq!(old, crate::FlowResultReview::capture(&app.workspace));
    solve(&mut check, &mut app, &b);
    assert_ne!(check.review(host(&app, &b)).unwrap().summary.run_id, id);
    assert_ne!(old, crate::FlowResultReview::capture(&app.workspace));
    run(&mut app);
    assert!(check.review(host(&app, &b)).is_err());
}

#[test]
fn each_formal_execution_must_load_the_accepted_package_and_cannot_fall_back() {
    for missing in [false, true] {
        let mut app = example("product-composition");
        let b = basis();
        let mut check = ready(&mut app, &b);
        let mut owner = StudioRunOwner::default();
        let (source, expected) = if missing {
            (
                InMemoryPropertyPackageProvider::default(),
                crate::solver_bridge::WORKSPACE_RUN_DIAGNOSTIC_PROPERTY_PACKAGE_MISSING,
            )
        } else {
            (
                qualification::replacement_package(),
                crate::solver_bridge::WORKSPACE_RUN_DIAGNOSTIC_LOCAL_CACHE_UNAVAILABLE,
            )
        };
        let before = app.workspace.clone();
        let id = check
            .start(writable(&mut app, &b), &mut owner, source)
            .unwrap();
        drain(&mut check, &mut app, &b, &mut owner).unwrap();
        let review = check.review(host(&app, &b)).unwrap();
        assert_eq!(review.summary.run_id, id);
        assert_eq!(review.summary.diagnostic_code.as_deref(), Some(expected));
        assert!(!review.converged());
        assert_eq!(review.meets_target(), None);
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Failed);
        assert_eq!(app.workspace.document, before.document);
        assert_eq!(app.workspace.flow_plan, before.flow_plan);
        assert_paused(&app);
        solve(&mut check, &mut app, &b);
    }
}

#[test]
fn thread_start_failure_retains_its_execution_identity_and_allows_an_explicit_retry() {
    let mut app = case(false);
    let b = basis();
    let mut check = ready(&mut app, &b);
    let mut owner = StudioRunOwner::with_failing_flow_spawner();
    assert!(matches!(
        check.start(writable(&mut app, &b), &mut owner, provider(ID)),
        Err(ForwardError::Execution(_))
    ));
    let review = check.review(host(&app, &b)).unwrap();
    assert_eq!(
        review.summary.outcome,
        WorkspaceExecutionOutcome::InfrastructureFailed
    );
    assert_eq!(
        review.summary.diagnostic_code.as_deref(),
        Some("workspace.run.spawn_failed")
    );
    assert_eq!(
        owner.flow_run_summary(&review.summary.run_id),
        Some(review.summary)
    );
    assert_eq!(review.meets_target(), None);
    assert!(owner.is_idle());
    assert_paused(&app);
    solve(&mut check, &mut app, &b);
}

#[test]
fn queued_success_is_revoked_on_rebind_drafts_or_undo_before_publication() {
    for change in 0..5 {
        let b = basis();
        let rebound = basis();
        let mut app = example("cross-recycle");
        let mut check = ready(&mut app, &b);
        let mut owner = StudioRunOwner::default();
        let id = check
            .start(writable(&mut app, &b), &mut owner, provider(ID))
            .unwrap();
        owner.queue_flow_result(UNIX_EPOCH);
        match change {
            0 => {
                app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
                app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
            }
            1 => {
                app.begin_canvas_place_unit("feed");
                assert_eq!(
                    check.sync(host(&app, &b)).unwrap_err().reason,
                    Reason::PendingCanvas
                );
                app.cancel_canvas_pending_edit();
            }
            2 => {
                let draft = FlowPlanDraft::new(&app.workspace, FlowPlanConfiguration::Acyclic);
                app.workspace.flow_plan.set_draft(draft);
                app.workspace.flow_plan.discard_draft();
            }
            3 => app.auth_session.authority_url = Some("other".into()),
            _ => {}
        }
        let live = if change == 4 { &rebound } else { &b };
        let before = app.workspace.clone();
        assert!(matches!(
            drain(&mut check, &mut app, live, &mut owner),
            Err(ForwardError::Ineligible(_))
        ));
        assert!(owner.is_idle());
        let summary = owner.flow_run_summary(&id).unwrap();
        assert!(matches!(
            summary.disposition,
            FlowRunDisposition::Discarded(_)
        ));
        assert!(summary.cancellation.is_some());
        assert_eq!(app.workspace.snapshot_history, before.snapshot_history);
        assert_eq!(app.workspace.document, before.document);
        assert_eq!(app.workspace.flow_plan, before.flow_plan);
        assert!(check.review(host(&app, &b)).is_err());
        assert!(
            check
                .start(writable(&mut app, &b), &mut owner, provider(ID))
                .is_err()
        );
        assert!(owner.is_idle());
    }
}
