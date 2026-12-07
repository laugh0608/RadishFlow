use super::*;
use crate::run_actions::*;
use rf_ui::engineering::editor::{EquipmentActionContext, EquipmentEditError};

fn request(app: &AppState) -> StudioRunRequest {
    StudioRunRequest::Equipment {
        expected: EquipmentActionContext::capture(&app.workspace.engineering),
        target: EquipmentCalculationTarget::Rating(member()),
    }
}
fn facade(owner: &SharedStudioRunOwner, root: &PropertyPackageCacheRoot) -> crate::StudioAppFacade {
    let mut facade = crate::StudioAppFacade::default();
    facade.background = Some(BackgroundRunSession {
        owner: owner.clone(),
        root: root.clone(),
    });
    facade
}

#[test]
fn inline_and_background_share_terminal_but_never_confuse_acceptance_with_completion() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let mut inline = app();
    let mut background = inline.clone();
    let req = request(&inline);
    let reply = crate::StudioAppFacade::default().execute_run_action(
        &mut inline,
        &context,
        StudioRunAccess::Allowed,
        req.clone(),
    );
    let StudioRunReply::Completed(completed) = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(completed.outcome, StudioRunOutcome::Succeeded);
    assert!(completed.applied);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let reply = facade.execute_run_action(
        &mut background,
        &context,
        StudioRunAccess::Allowed,
        req.clone(),
    );
    let StudioRunReply::Accepted(id) = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(
        facade.execute_run_action(&mut background, &context, StudioRunAccess::Allowed, req),
        StudioRunReply::AlreadyRunning(id.clone())
    );
    drain(&mut owner.borrow_mut(), &mut background);
    let terminal = owner.borrow().history().back().unwrap().completion();
    assert_eq!(terminal.id, id);
    assert_eq!(terminal.outcome, completed.outcome);
    assert_eq!(terminal.applied, completed.applied);
    assert_eq!(
        inline.workspace.engineering.current_rating(&member()),
        background.workspace.engineering.current_rating(&member())
    );
}

fn resume_from_panel(
    facade: &crate::StudioAppFacade,
    app: &mut AppState,
    context: &crate::StudioAppAuthCacheContext<'_>,
) -> StudioRunReply {
    let outcome = crate::dispatch_run_panel_intent_with_auth_cache(
        facade,
        app,
        context,
        &rf_ui::RunPanelIntent::Resume(rf_ui::RunPanelPackageSelection::Preferred),
    )
    .unwrap();
    let crate::StudioAppResultDispatch::WorkspaceRun(run) = outcome.dispatch else {
        panic!("expected workspace run dispatch");
    };
    *run.formal_receipt.expect("background run receipt")
}

fn expired_offline_grant(now: SystemTime) -> rf_ui::EntitlementSnapshot {
    rf_ui::EntitlementSnapshot {
        schema_version: 1,
        subject_id: "user".into(),
        tenant_id: None,
        issued_at: UNIX_EPOCH,
        expires_at: now + Duration::from_secs(3600),
        offline_lease_expires_at: Some(UNIX_EPOCH),
        features: Default::default(),
        allowed_package_ids: [PACKAGE.into()].into_iter().collect(),
    }
}

#[test]
fn resume_preserves_hold_on_expired_lease_and_runs_once_after_renewal() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let mut app = app();
    let now = SystemTime::now();
    let mut grant = expired_offline_grant(now);
    app.update_entitlement(grant.clone(), vec![], now);
    let session = app.workspace.solve_session.clone();
    let qualification = app.flow_run_qualification();
    assert_eq!(
        resume_from_panel(&facade, &mut app, &context),
        StudioRunReply::Blocked(StudioRunRejection::Flow(
            crate::WorkspaceRunBlock::Authorization(crate::RunAuthorizationRefusal::Expired)
        ))
    );
    assert_eq!(
        app.workspace.run_panel.notice.as_ref().unwrap().title,
        "Authorization expired"
    );
    assert_eq!(app.workspace.solve_session, session);
    assert_eq!(app.flow_run_qualification(), qualification);
    assert!(app.workspace.pending_flow_run().is_none());
    assert!(owner.borrow().is_idle());
    assert!(owner.borrow().history().is_empty());

    grant.offline_lease_expires_at = Some(grant.expires_at);
    app.update_entitlement(grant, vec![], now);
    assert!(!owner.borrow().should_attempt_automatic(&app));
    let StudioRunReply::Accepted(id) = resume_from_panel(&facade, &mut app, &context) else {
        panic!("expected an accepted flow after renewal");
    };
    drain(&mut owner.borrow_mut(), &mut app);
    assert_eq!(app.workspace.solve_session.mode, SimulationMode::Active);
    let owner = owner.borrow();
    assert_eq!(owner.history().len(), 1);
    let completion = owner.history()[0].completion();
    assert_eq!(completion.id, id);
    assert_eq!(completion.outcome, StudioRunOutcome::Succeeded);
    assert!(completion.applied);
    assert_eq!(app.workspace.snapshot_history.len(), 1);
    assert!(!owner.should_attempt_automatic(&app));
}

#[test]
fn manual_only_plan_checks_the_lease_at_explicit_run_after_resume() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let mut app = crate::qs4_test_support::serial_case(500);
    let now = SystemTime::now();
    app.update_entitlement(expired_offline_grant(now), vec![], now);
    assert_eq!(
        resume_from_panel(&facade, &mut app, &context),
        StudioRunReply::Skipped(crate::WorkspaceSolveSkipReason::ExplicitRunRequired)
    );
    assert_eq!(app.workspace.solve_session.mode, SimulationMode::Active);
    let request = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    assert_eq!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, request),
        StudioRunReply::Blocked(StudioRunRejection::Flow(
            crate::WorkspaceRunBlock::Authorization(crate::RunAuthorizationRefusal::Expired)
        ))
    );
    assert!(owner.borrow().is_idle());
    assert!(owner.borrow().history().is_empty());
    assert!(app.workspace.pending_flow_run().is_none());
}

#[test]
fn resume_while_equipment_is_running_or_closing_preserves_the_flow_session() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let mut app = app();
    let session = app.workspace.solve_session.clone();
    let id = equipment(&mut owner.borrow_mut(), &mut app);
    assert_eq!(
        resume_from_panel(&facade, &mut app, &context),
        StudioRunReply::Busy(id.clone())
    );
    assert_eq!(app.workspace.solve_session, session);
    owner.borrow_mut().begin_shutdown(&mut app);
    drain(&mut owner.borrow_mut(), &mut app);
    assert_eq!(
        resume_from_panel(&facade, &mut app, &context),
        StudioRunReply::Closing
    );
    assert_eq!(app.workspace.solve_session, session);
    assert_eq!(owner.borrow().history().len(), 1);
    assert_eq!(owner.borrow().history()[0].activity.id, id);
    assert!(app.workspace.snapshot_history.is_empty());
}

#[test]
fn typed_run_rechecks_access_and_context_without_claiming_a_slot() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let mut app = app();
    let req = request(&app);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    assert_eq!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::ReadOnly, req.clone()),
        StudioRunReply::Blocked(StudioRunRejection::ReadOnly)
    );
    app.workspace.engineering = EngineeringSession::from_inputs(
        "project".into(),
        app.workspace.engineering.inputs().clone(),
    )
    .unwrap();
    assert!(matches!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req),
        StudioRunReply::Blocked(StudioRunRejection::EquipmentContext(_))
    ));
    assert!(owner.borrow().is_idle());
    assert!(owner.borrow().history().is_empty());
}

#[test]
fn exact_cancel_reports_requested_repeat_finished_and_unknown_without_cancelling_new_run() {
    use crate::WorkspaceRunCancelReply as Reply;
    let mut app = app();
    let mut owner = StudioRunOwner::default();
    let id = equipment(&mut owner, &mut app);
    assert_eq!(owner.cancel(&mut app, &id), Reply::Requested);
    assert_eq!(owner.cancel(&mut app, &id), Reply::AlreadyRequested);
    drain(&mut owner, &mut app);
    let next = equipment(&mut owner, &mut app);
    assert_eq!(owner.cancel(&mut app, &id), Reply::AlreadyFinished);
    assert_eq!(owner.activity().unwrap().id, next);
    assert_eq!(owner.activity().unwrap().cancel_requested_at, None);
    let unknown = StudioRunId::Equipment(
        app.workspace
            .engineering
            .begin_rating(&member())
            .unwrap()
            .qualification()
            .id()
            .clone(),
    );
    assert_eq!(owner.cancel(&mut app, &unknown), Reply::UnknownRun);
    drain(&mut owner, &mut app);
}

#[test]
fn startup_failure_returns_reserved_id_and_revokes_pending_publication() {
    let mut app = app();
    app.workspace
        .engineering
        .calculate_rating(&member())
        .unwrap();
    let previous = app
        .workspace
        .engineering
        .case_calculation_id(&member())
        .unwrap()
        .clone();
    let mut owner = StudioRunOwner::default();
    let reply = owner.submit_equipment_with(&mut app, &command(), SystemTime::now(), |_| {
        Err(std::io::Error::other("test thread refusal"))
    });
    let Err(EquipmentRunError::StartFailed {
        id: StudioRunId::Equipment(id),
        error,
    }) = reply
    else {
        panic!("{reply:?}")
    };
    assert_ne!(id, previous);
    assert!(error.message().contains("test thread refusal"));
    assert!(owner.is_idle());
    let failed = StudioRunId::Equipment(id);
    let summary = owner.history().back().expect("reserved run recorded");
    assert_eq!(summary.activity.id, failed);
    assert_eq!(summary.outcome, StudioRunOutcome::InfrastructureFailed);
    assert!(!summary.applied);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("equipment.worker_start_failed")
    );
    assert_eq!(
        summary.diagnostic_code.as_deref(),
        error.context().diagnostic_code()
    );
    let failed_number = summary.activity.number;
    assert!(
        !app.workspace
            .engineering
            .case_calculation_pending(&member())
    );
    assert_ne!(
        app.workspace.engineering.case_result_status(&member()),
        EquipmentResultStatus::Current
    );
    let retry = equipment(&mut owner, &mut app);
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
}

#[test]
fn unsupported_and_missing_target_remain_typed() {
    let mut app = app();
    let mut owner = StudioRunOwner::default();
    assert_eq!(
        owner.submit_equipment_typed(
            &mut app,
            &EquipmentEditorCommand::CreateTask,
            SystemTime::now()
        ),
        Err(EquipmentRunError::Rejected(
            EquipmentEditError::UnsupportedEditorAction
        ))
    );
    assert!(matches!(
        owner.submit_equipment_typed(
            &mut app,
            &EquipmentEditorCommand::Calculate("missing".into()),
            SystemTime::now()
        ),
        Err(EquipmentRunError::Rejected(EquipmentEditError::Domain(_)))
    ));
    assert!(owner.is_idle());
}

#[test]
fn flow_inline_returns_terminal_and_background_returns_same_domain_identity() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let mut app = app();
    let req = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    let reply = crate::StudioAppFacade::default().execute_run_action(
        &mut app,
        &context,
        StudioRunAccess::Allowed,
        req.clone(),
    );
    let StudioRunReply::Completed(terminal) = reply else {
        panic!("{reply:?}")
    };
    assert!(matches!(terminal.id, StudioRunId::Flow(_)));
    assert_eq!(terminal.outcome, StudioRunOutcome::Succeeded);
    assert!(terminal.applied);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let reply =
        facade(&owner, &root).execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req);
    let StudioRunReply::Accepted(id) = reply else {
        panic!("{reply:?}")
    };
    drain(&mut owner.borrow_mut(), &mut app);
    assert_eq!(owner.borrow().history().back().unwrap().completion().id, id);
}

#[test]
fn flow_thread_start_failure_returns_reserved_id_from_run_action() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner {
        flow: WorkspaceRunOwner::with_failing_spawner(),
        ..StudioRunOwner::default()
    }));
    let mut app = app();
    let request = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    let reply = facade(&owner, &root).execute_run_action(
        &mut app,
        &context,
        StudioRunAccess::Allowed,
        request,
    );
    assert_flow_start_failure(&mut owner.borrow_mut(), &mut app, reply);
}

#[test]
fn flow_thread_start_failure_returns_reserved_id_from_resume_panel() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner {
        flow: WorkspaceRunOwner::with_failing_spawner(),
        ..StudioRunOwner::default()
    }));
    let mut app = app();
    let reply = resume_from_panel(&facade(&owner, &root), &mut app, &context);
    assert_flow_start_failure(&mut owner.borrow_mut(), &mut app, reply);
    assert!(
        app.workspace
            .run_panel
            .notice
            .as_ref()
            .unwrap()
            .message
            .contains("injected spawn failure")
    );
}

fn assert_flow_start_failure(
    owner: &mut StudioRunOwner,
    app: &mut AppState,
    reply: StudioRunReply,
) {
    let StudioRunReply::StartFailed {
        id: Some(id @ StudioRunId::Flow(_)),
        error: StudioRunStartFailure::Infrastructure(error),
    } = reply
    else {
        panic!("{reply:?}")
    };
    let code = Some("workspace.run.spawn_failed");
    assert_eq!(error.context().diagnostic_code(), code);
    assert_eq!(
        crate::run_actions::flow_execution_id(app).as_ref(),
        Some(&id)
    );
    assert!(owner.is_idle());
    assert_eq!(owner.history().len(), 1);
    let completion = owner.history()[0].completion();
    assert_eq!(completion.id, id);
    assert_eq!(completion.outcome, StudioRunOutcome::InfrastructureFailed);
    assert_eq!(completion.diagnostic_code.as_deref(), code);
    assert!(completion.applied);
    assert_eq!(
        owner.cancel(app, &id),
        crate::WorkspaceRunCancelReply::AlreadyFinished
    );
    assert!(app.workspace.pending_flow_run().is_none());
    assert!(app.workspace.snapshot_history.is_empty());
}

#[test]
fn background_request_error_before_reservation_preserves_previous_run() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let mut app = app();
    let request = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    let StudioRunReply::Accepted(previous) = facade.execute_run_action(
        &mut app,
        &context,
        StudioRunAccess::Allowed,
        request.clone(),
    ) else {
        panic!("expected first run")
    };
    drain(&mut owner.borrow_mut(), &mut app);
    app.set_simulation_mode(SimulationMode::Hold);
    app.workspace.snapshot_history.back_mut().unwrap().sequence = u64::MAX;
    let session = app.workspace.solve_session.clone();
    let snapshots = app.workspace.snapshot_history.clone();
    let code = Some("workspace.run.snapshot_sequence_exhausted");
    assert!(matches!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, request),
        StudioRunReply::StartFailed { id: None, error: StudioRunStartFailure::Infrastructure(error) }
            if error.context().diagnostic_code() == code
    ));
    let error = facade
        .resume_workspace_from_auth_cache(
            &mut app,
            &context,
            &crate::WorkspaceRunPackageSelection::Preferred,
        )
        .unwrap_err();
    assert_eq!(error.context().diagnostic_code(), code);
    assert_eq!(app.workspace.solve_session, session);
    assert_eq!(app.workspace.snapshot_history, snapshots);
    assert_eq!(owner.borrow().history().len(), 1);
    assert_eq!(owner.borrow().history()[0].activity.id, previous);
    assert!(!owner.borrow().should_attempt_automatic(&app));
}

#[test]
fn cache_start_failure_cannot_borrow_a_previous_success_identity() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let mut app = app();
    let req = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    let facade = crate::StudioAppFacade::default();
    assert!(matches!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req.clone()),
        StudioRunReply::Completed(_)
    ));
    let empty = PropertyPackageCacheRoot::temporary("af4b-empty-cache").unwrap();
    let context = crate::StudioAppAuthCacheContext::new(empty.path(), &index);
    assert!(matches!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req),
        StudioRunReply::StartFailed { id: None, .. }
    ));
}

#[test]
fn cross_domain_busy_retains_the_occupying_run_identity() {
    let (root, index) = cache();
    let context = crate::StudioAppAuthCacheContext::new(root.path(), &index);
    let mut app = app();
    let owner = Rc::new(RefCell::new(StudioRunOwner::default()));
    let facade = facade(&owner, &root);
    let req = request(&app);
    let StudioRunReply::Accepted(id) =
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req)
    else {
        panic!()
    };
    let req = StudioRunRequest::Flow {
        expected: crate::flow_actions::FlowEditContext::capture(&app.workspace),
        command: WorkspaceRunCommand::manual(PACKAGE),
    };
    assert_eq!(
        facade.execute_run_action(&mut app, &context, StudioRunAccess::Allowed, req),
        StudioRunReply::Busy(id)
    );
    drain(&mut owner.borrow_mut(), &mut app);
}

#[test]
fn independent_equipment_entry_needs_no_cache_and_preserves_context_and_run_identity() {
    let mut app = app();
    let facade = crate::StudioAppFacade::default();
    let expected = EquipmentActionContext::capture(&app.workspace.engineering);
    let target = EquipmentCalculationTarget::Rating(member());
    assert_eq!(
        facade.execute_equipment_run_action(
            &mut app,
            StudioRunAccess::ReadOnly,
            expected.clone(),
            target.clone()
        ),
        StudioRunReply::Blocked(StudioRunRejection::ReadOnly)
    );
    let StudioRunReply::Completed(first) = facade.execute_equipment_run_action(
        &mut app,
        StudioRunAccess::Allowed,
        expected.clone(),
        target.clone(),
    ) else {
        panic!()
    };
    let value = app
        .workspace
        .engineering
        .current_rating(&member())
        .unwrap()
        .clone();
    let StudioRunReply::Completed(second) = facade.execute_equipment_run_action(
        &mut app,
        StudioRunAccess::Allowed,
        expected.clone(),
        target.clone(),
    ) else {
        panic!()
    };
    assert_ne!(first.id, second.id);
    assert!(second.applied);
    assert_eq!(
        app.workspace.engineering.current_rating(&member()),
        Some(&value)
    );
    app.workspace.engineering = EngineeringSession::from_inputs(
        "project".into(),
        app.workspace.engineering.inputs().clone(),
    )
    .unwrap();
    assert!(matches!(
        facade.execute_equipment_run_action(&mut app, StudioRunAccess::Allowed, expected, target),
        StudioRunReply::Blocked(StudioRunRejection::EquipmentContext(_))
    ));
}
