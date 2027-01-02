use super::*;
use crate::{
    build_workspace_solve_request,
    material_balance_actions::tests::app as material_app,
    run_actions::{StudioRunReply, StudioRunStartFailure},
    test_support::build_official_binary_hydrocarbon_in_memory_provider as provider,
};

#[test]
fn trial_excludes_formal_submissions_without_consuming_the_pending_automatic_run() {
    let (root, index) = cache();
    let mut app = app();
    let mut owner = StudioRunOwner::default();
    app.set_simulation_mode(SimulationMode::Active);
    let qualification = app.flow_run_qualification();
    assert!(owner.should_attempt_automatic(&app));
    let token = owner.reserve_design().unwrap();
    assert!(!owner.is_idle());
    assert!(!owner.should_attempt_automatic(&app));
    assert_eq!(owner.reserve_design().unwrap_err(), design_busy_error());

    let now = SystemTime::now();
    for run in [
        WorkspaceRunCommand::manual(PACKAGE),
        WorkspaceRunCommand::automatic_preferred(),
    ] {
        assert_eq!(
            owner
                .submit_flow(&mut app, root.clone(), &index, &run, now)
                .unwrap(),
            StudioRunSubmission::DesignBusy
        );
    }
    let request = build_workspace_solve_request(&app, PACKAGE).unwrap();
    assert_eq!(
        owner
            .submit_local_flow(&mut app, request, provider(PACKAGE), now)
            .unwrap(),
        StudioRunSubmission::DesignBusy
    );
    assert_eq!(
        owner
            .resume_flow(&mut app, root, &index, PACKAGE, now)
            .unwrap(),
        StudioRunSubmission::DesignBusy
    );
    assert_eq!(
        owner.submit_equipment(&mut app, &command(), now).unwrap(),
        StudioRunSubmission::DesignBusy
    );
    let reply = owner
        .submit_material_balance(&mut material_app(), now)
        .unwrap();
    assert!(matches!(
        reply,
        StudioRunReply::StartFailed {
            id: None,
            error: StudioRunStartFailure::Infrastructure(error),
        } if error.context().diagnostic_code() == Some("studio.design_specifications.trial_busy")
    ));
    assert!(owner.activity().is_none());
    assert!(owner.history().is_empty());
    assert_eq!(app.flow_run_qualification(), qualification);
    drop(token);
    assert!(owner.is_idle());
    assert!(owner.should_attempt_automatic(&app));
}

#[test]
fn trial_reservation_survives_detach_and_shutdown_until_the_last_token_drops() {
    let mut app = app();
    let mut owner = StudioRunOwner::default();
    let token = owner.reserve_design().unwrap();
    assert!(owner.owns_design(&token));
    assert!(!owner.owns_design(&Rc::new(())));
    let retained = token.clone();
    drop(token);
    owner.detach(&mut app);
    assert!(owner.owns_design(&retained));
    owner.begin_shutdown(&mut app);
    assert_eq!(
        owner
            .submit_equipment(&mut app, &command(), SystemTime::now())
            .unwrap(),
        StudioRunSubmission::Closing
    );
    let mut owner = *owner.try_close().unwrap_err();
    assert!(owner.owns_design(&retained));
    drop(retained);
    assert!(owner.is_idle());
    assert_eq!(
        owner
            .reserve_design()
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("studio.design_specifications.closing")
    );
    owner.resume_submissions();
    let token = owner.reserve_design().unwrap();
    assert!(owner.owns_design(&token));
    drop(token);
    owner.try_close().unwrap();
}

#[test]
fn trial_must_wait_until_a_formal_worker_has_been_collected() {
    let mut app = app();
    let mut owner = StudioRunOwner::default();
    let id = equipment(&mut owner, &mut app);
    assert_eq!(
        owner
            .reserve_design()
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("studio.design_specifications.busy")
    );
    assert_eq!(owner.activity().unwrap().id, id);
    drain(&mut owner, &mut app);
    let token = owner.reserve_design().unwrap();
    assert!(owner.owns_design(&token));
    assert_eq!(owner.history().back().unwrap().activity.id, id);
}
