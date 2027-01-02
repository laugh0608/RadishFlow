use super::*;
use rf_property_package::{InMemoryPropertyPackageProvider, PropertyPackageProvider};
use std::time::UNIX_EPOCH;

pub(super) fn replacement_package() -> InMemoryPropertyPackageProvider {
    let original = provider(ID).load_package(ID, UNIX_EPOCH).unwrap();
    let mut system = original.system().clone();
    system.components[0].antoine.as_mut().unwrap().a += 0.001;
    InMemoryPropertyPackageProvider::try_new(vec![(original.manifest().clone(), system)]).unwrap()
}

#[test]
fn both_loads_reject_missing_or_changed_bytes_with_the_same_id_and_version() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let t = configured(&app);
    let mut s = TrialSession::default();
    let original = provider(ID).load_package(ID, UNIX_EPOCH).unwrap();
    let replacement = replacement_package();
    let changed = replacement.load_package(ID, UNIX_EPOCH).unwrap();
    assert_eq!(original.manifest().version, changed.manifest().version);
    assert_ne!(
        original.provenance().payload_fingerprint,
        changed.provenance().payload_fingerprint
    );
    for phase in [TrialPhase::Load, TrialPhase::VerifyPackage] {
        let job = advance(&mut s, &t, h, phase);
        let done = job.execute(&replacement, |_| panic!("unexpected solve"));
        let report = settle(&mut s, &t, h, done);
        assert_eq!(report.step().phase(), phase);
        assert!(matches!(
            report.outcome(),
            Err(TrialFailure::PackageChanged)
        ));
        let job = advance(&mut s, &t, h, phase);
        let done = job.execute(&InMemoryPropertyPackageProvider::default(), |_| {
            panic!("unexpected solve")
        });
        let report = settle(&mut s, &t, h, done);
        assert!(
            matches!(report.outcome(),Err(TrialFailure::Package(e)) if e.kind==rf_property_package::PackageFailureKind::Missing)
        );
    }
}

#[test]
fn changes_to_the_task_even_if_reverted_invalidate_checked_pending_and_settled_work() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let mut t = configured(&app);
    let mut s = TrialSession::default();
    let edit = |t: &mut DesignTask| {
        t.edit(|v| v.release.max_iterations = 63);
        t.edit(|v| v.release.max_iterations = 64);
    };
    let ready = t.preflight(h).into_checked().unwrap();
    edit(&mut t);
    assert!(s.start(&t, h, ready).is_err());
    for phase in [
        TrialPhase::Load,
        TrialPhase::Solve,
        TrialPhase::VerifyPackage,
    ] {
        let job = advance(&mut s, &t, h, phase);
        let done = execute(job);
        edit(&mut t);
        assert!(matches!(
            s.collect(&t, h, done),
            Err(Issue {
                reason: Reason::Changed,
                ..
            })
        ));
        assert!(s.pending().is_none());
        assert!(s.review(&t, h).unwrap().is_none());
    }
    run_trial(&mut s, &t, h).outcome().unwrap();
    edit(&mut t);
    assert!(s.review(&t, h).is_err());
    assert!(s.review(&t, h).unwrap().is_none());
}

#[test]
fn edits_undo_reopen_rebind_and_new_formal_results_revoke_queued_success() {
    let b = basis();
    let mut s = TrialSession::default();
    for change in 0..6 {
        let mut app = example("cross-recycle");
        let task = configured(&app);
        let job = advance(&mut s, &task, host(&app, &b), TrialPhase::VerifyPackage);
        let done = execute(job);
        let rebound = basis();
        match change {
            0 => {
                change_alpha(&mut app);
                app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
            }
            1 => app = example("cross-recycle"),
            2 => {}
            3 => run(&mut app),
            4 => {
                let original = app.workspace.flow_plan.current().clone();
                select(
                    &mut app,
                    rf_ui::flow_plan::FlowPlanConfiguration::EquationOriented(
                        crate::qs3_test_support::options(false),
                    ),
                );
                select(&mut app, original);
            }
            _ => app.auth_session.authority_url = Some("offline-authority".into()),
        }
        let h = host(&app, if change == 2 { &rebound } else { &b });
        let before = app.workspace.clone();
        assert!(s.collect(&task, h, done).is_err());
        assert!(s.review(&task, h).unwrap().is_none());
        assert_eq!(app.workspace, before);
    }
}

#[test]
fn transient_conflicts_are_terminal_if_seen_before_collection_or_review() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let t = configured(&app);
    let mut s = TrialSession::default();
    let job = advance(&mut s, &t, h, TrialPhase::VerifyPackage);
    let done = execute(job);
    let busy = Host {
        worker_busy: true,
        ..h
    };
    assert_eq!(s.sync(&t, busy).unwrap_err().reason, Reason::Busy);
    assert!(s.cancelling());
    assert!(matches!(s.collect(&t, h, done), Ok(Collection::Discarded)));
    run_trial(&mut s, &t, h).outcome().unwrap();
    let read_only = Host {
        access: crate::flow_actions::FlowEditAccess::ReadOnly,
        ..h
    };
    assert_eq!(
        s.review(&t, read_only).unwrap_err().reason,
        Reason::ReadOnly
    );
    assert!(s.review(&t, h).unwrap().is_none());
}

#[test]
fn authorization_is_checked_after_loading_and_at_reception_before_exposing_results() {
    let mut app = case(false);
    let b = basis();
    let task = configured(&app);
    let mut s = TrialSession::default();
    let end = UNIX_EPOCH + std::time::Duration::from_secs(120);
    app.entitlement.snapshot = Some(rf_ui::EntitlementSnapshot {
        schema_version: 1,
        subject_id: "test".into(),
        tenant_id: None,
        issued_at: UNIX_EPOCH,
        expires_at: end,
        offline_lease_expires_at: None,
        features: Default::default(),
        allowed_package_ids: [ID.to_string()].into(),
    });
    for phase in [TrialPhase::Load, TrialPhase::VerifyPackage] {
        let job = advance(&mut s, &task, host(&app, &b), phase);
        let done = execute(job);
        let expired = Host {
            now: end,
            ..host(&app, &b)
        };
        if phase == TrialPhase::Load {
            assert!(matches!(
                s.collect(&task, expired, done),
                Err(Issue {
                    field: Field::Authorization,
                    reason: Reason::Expired,
                    ..
                })
            ));
        } else {
            // Elapsed lease time does not reclassify an authorized solve.
            // Starting or authorizing a new operation still requires a live lease.
            let report = settle(&mut s, &task, expired, done);
            assert!(report.outcome().is_ok());
            assert_eq!(
                report.checked().recheck(&task, expired).unwrap_err().reason,
                Reason::Expired
            );
        }
        let job = advance(&mut s, &task, host(&app, &b), phase);
        app.entitlement
            .snapshot
            .as_mut()
            .unwrap()
            .allowed_package_ids
            .clear();
        assert!(matches!(
            s.collect(&task, host(&app, &b), execute(job)),
            Err(Issue {
                reason: Reason::AccessDenied,
                ..
            })
        ));
        app.entitlement
            .snapshot
            .as_mut()
            .unwrap()
            .allowed_package_ids
            .insert(ID.into());
        assert!(s.review(&task, host(&app, &b)).unwrap().is_none());
    }
}

#[test]
fn corrupted_success_is_a_diagnostic_and_never_a_candidate() {
    use rf_solver::equation_oriented::{VerifiedCompositionTarget, VerifiedTarget};
    let app = example("product-composition");
    let b = basis();
    let t = DesignTask::new(&app);
    let h = host(&app, &b);
    let before = app.workspace.clone();
    let reject = |change: fn(&mut EquationResult), expected| {
        let mut s = TrialSession::default();
        let job = advance(&mut s, &t, h, TrialPhase::VerifyPackage);
        let reply = s.active.as_mut().unwrap().computed.as_mut().unwrap();
        change(reply.as_mut().unwrap());
        let outcome = settle(&mut s, &t, h, execute(job)).outcome();
        assert!(
            matches!(outcome, Err(TrialFailure::Evidence(error)) if *error==expected),
            "expected {expected:?}, got {outcome:?}"
        );
    };
    fn target(r: &mut EquationResult) -> &mut VerifiedCompositionTarget {
        let Some(VerifiedTarget::MoleFraction(v)) = &mut r.evidence.verified_target else {
            panic!()
        };
        v
    }
    use EvidenceError::*;
    reject(|r| r.backend = "wrong", Contract);
    reject(|r| r.acceptance_contract_version = 1, Contract);
    reject(
        |r| r.evidence.definition.as_mut().unwrap().variable_scales_si[0] *= 2.0,
        Definition,
    );
    reject(
        |r| r.evidence.solved_parameter.as_mut().unwrap().value = 0.51,
        Release,
    );
    reject(
        |r| r.evidence.solved_parameter.as_mut().unwrap().binding.unit = "splitter-2".into(),
        Release,
    );
    reject(
        |r| r.evidence.solved_parameter.as_mut().unwrap().stored_value = None,
        Release,
    );
    reject(
        |r| r.evidence.verified_residuals_mol_s.as_mut().unwrap()[0] = f64::NAN,
        Equations,
    );
    reject(|r| r.evidence.full_jacobian = None, Equations);
    reject(
        |r| {
            r.streams
                .get_mut(&"s-pb".into())
                .unwrap()
                .total_molar_flow_mol_s = 0.0
        },
        Producer,
    );
    reject(
        |r| {
            r.evidence
                .final_units
                .iter_mut()
                .find(|u| u.unit_id.as_str() == "splitter-2")
                .unwrap()
                .produced_streams
                .clear()
        },
        Producer,
    );
    reject(|r| target(r).target.value_mol_mol = 0.36, Composition);
    reject(
        |r| target(r).composition.residual_mol_mol = 1e-6,
        Composition,
    );
    reject(|r| target(r).residual_mol_s = f64::INFINITY, Composition);
    reject(|r| target(r).scaled_residual = 0.1, Composition);
    reject(
        |r| {
            r.evidence
                .global_material
                .as_mut()
                .unwrap()
                .total_residual_mol_s = 1.0
        },
        MaterialBalance,
    );
    assert_eq!(app.workspace, before);
}
