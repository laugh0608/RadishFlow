use super::*;

#[test]
fn preflight_expires_on_rebind_undo_plan_round_trip_and_reopen() {
    let mut app = example("cross-recycle");
    let task = configured(&app);
    let b = basis();
    let checked = task.preflight(host(&app, &b)).into_checked().unwrap();
    let rebound = basis();
    assert_eq!(b.provenance(), rebound.provenance());
    assert_eq!(
        checked
            .recheck(&task, host(&app, &rebound))
            .unwrap_err()
            .field,
        Field::Package
    );
    let reopened = example("cross-recycle");
    blocked(&task, host(&reopened, &b), Field::Plan, Reason::Changed);
    change_alpha(&mut app);
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert!(checked.recheck(&task, host(&app, &b)).is_err());
    let checked = task.preflight(host(&app, &b)).into_checked().unwrap();
    assert_eq!(checked.original_alpha(), 0.6);
    select(
        &mut app,
        FlowPlanConfiguration::EquationOriented(crate::qs3_test_support::options(false)),
    );
    select(&mut app, checked.original().clone());
    assert!(checked.recheck(&task, host(&app, &b)).is_err());
    blocked(&task, host(&app, &b), Field::Plan, Reason::Changed);
}

#[test]
fn host_conflicts_and_pending_drafts_do_not_mutate_the_task() {
    let mut app = case(false);
    let b = basis();
    let task = configured(&app);
    let before = task.settings().clone();
    let h = host(&app, &b);
    let checked = task.preflight(h).into_checked().unwrap();
    blocked(
        &task,
        Host {
            worker_busy: true,
            ..h
        },
        Field::Workspace,
        Reason::Busy,
    );
    blocked(
        &task,
        Host {
            access: FlowEditAccess::ReadOnly,
            ..h
        },
        Field::Workspace,
        Reason::ReadOnly,
    );
    blocked(
        &task,
        Host { basis: None, ..h },
        Field::Package,
        Reason::MissingPackage,
    );
    app.workspace.drafts.fields.insert(
        "x".into(),
        rf_ui::DraftValue::Text(rf_ui::FieldDraft::new(String::new())),
    );
    blocked(
        &task,
        host(&app, &b),
        Field::Workspace,
        Reason::PendingInputs,
    );
    app.workspace.drafts.clear();
    app.begin_canvas_place_unit("feed");
    blocked(
        &task,
        host(&app, &b),
        Field::Workspace,
        Reason::PendingCanvas,
    );
    app.cancel_canvas_pending_edit();
    let draft = FlowPlanDraft::new(&app.workspace, FlowPlanConfiguration::Acyclic);
    app.workspace.flow_plan.set_draft(draft);
    blocked(&task, host(&app, &b), Field::Plan, Reason::PendingPlan);
    app.workspace.flow_plan.discard_draft();
    assert!(checked.recheck(&task, host(&app, &b)).is_err());
    assert_eq!(task.settings(), &before);
}

#[test]
fn entitlement_manifest_revocation_expiry_and_wrong_binding_block_readiness() {
    let mut app = case(false);
    let b = basis();
    let task = configured(&app);
    let checked = task.preflight(host(&app, &b)).into_checked().unwrap();
    let manifest = rf_ui::PropertyPackageManifest::new(
        "other",
        "1",
        rf_ui::PropertyPackageSource::LocalBundled,
    );
    app.entitlement
        .package_manifests
        .insert("other".into(), manifest);
    blocked(
        &task,
        host(&app, &b),
        Field::Authorization,
        Reason::AccessDenied,
    );
    assert!(checked.recheck(&task, host(&app, &b)).is_err());
    app.entitlement.package_manifests.clear();
    let end = UNIX_EPOCH + Duration::from_secs(10);
    app.entitlement.snapshot = Some(rf_ui::EntitlementSnapshot {
        schema_version: 1,
        subject_id: "user".into(),
        tenant_id: None,
        issued_at: UNIX_EPOCH,
        expires_at: end,
        offline_lease_expires_at: None,
        features: Default::default(),
        allowed_package_ids: [ID.to_string()].into(),
    });
    assert!(checked.recheck(&task, host(&app, &b)).is_err());
    let allowed = task.preflight(host(&app, &b)).into_checked().unwrap();
    blocked(
        &task,
        Host {
            now: end,
            ..host(&app, &b)
        },
        Field::Authorization,
        Reason::Expired,
    );
    app.entitlement
        .snapshot
        .as_mut()
        .unwrap()
        .allowed_package_ids
        .clear();
    assert!(allowed.recheck(&task, host(&app, &b)).is_err());
    blocked(
        &task,
        host(&app, &b),
        Field::Authorization,
        Reason::AccessDenied,
    );
    app.entitlement.snapshot = None;
    app.workspace
        .document
        .flowsheet
        .set_property_package_id(Some("another".into()))
        .unwrap();
    blocked(
        &task,
        host(&app, &b),
        Field::Package,
        Reason::IncompatiblePackage,
    );
}

#[test]
fn package_version_and_expiry_are_checked_against_the_actual_binding() {
    let mut app = example("cross-recycle");
    run(&mut app);
    let original = provider(ID).load_package(ID, UNIX_EPOCH).unwrap();
    let mut manifest = original.manifest().clone();
    manifest.version.push_str("-other");
    let end = UNIX_EPOCH + Duration::from_secs(60);
    manifest.expires_at = Some(end);
    let loaded = rf_property_package::LoadedPropertyPackage::from_runtime(
        manifest,
        original.system().clone(),
        UNIX_EPOCH,
    )
    .unwrap();
    let different = DesignBasis::from_context(&prepare_local_context(loaded).unwrap());
    let h = host(&app, &different);
    assert_eq!(
        DesignTask::from_forward_result(h).unwrap_err().reason,
        Reason::Changed
    );
    let task = configured(&app);
    let ready = task.preflight(h).into_checked().unwrap();
    let expired = Host { now: end, ..h };
    blocked(&task, expired, Field::Package, Reason::Expired);
    assert_eq!(
        ready.recheck(&task, expired).unwrap_err().reason,
        Reason::Expired
    );
}
