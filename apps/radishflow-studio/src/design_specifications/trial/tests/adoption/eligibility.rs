use super::*;
use rf_property_package::{
    InMemoryPropertyPackageProvider, LoadedPropertyPackage, PackageListing, PackageResult,
    PropertyPackageProvider,
};
use rf_ui::flow_plan::{FlowPlanConfiguration, FlowPlanDraft};
use std::time::{Duration, SystemTime};

#[test]
fn preview_and_confirmation_each_reload_the_actual_package_before_acceptance() {
    let b = basis();
    let mut app = case(false);
    let t = configured(&app);
    let before = app.workspace.clone();
    let mut s = TrialSession::default();
    for confirm in [false, true] {
        for missing in [false, true] {
            let id = candidate(&mut s, &t, &app, &b);
            let source = if missing {
                InMemoryPropertyPackageProvider::default()
            } else {
                qualification::replacement_package()
            };
            let worker = if confirm {
                let p = preview(&mut s, &t, &mut app, &b, &id);
                s.request_confirmation(&t, host(&app, &b), &p, source)
            } else {
                s.request_preview(&t, host(&app, &b), &id, source)
            }
            .unwrap();
            let result = s.collect_adoption(&t, writable(&mut app, &b), worker.join());
            if missing {
                assert!(
                    matches!(result, Err(AdoptionError::Package(e)) if e.kind == rf_property_package::PackageFailureKind::Missing)
                );
            } else {
                assert!(matches!(result, Err(AdoptionError::PackageChanged)));
            }
            assert!(s.pending().is_none());
            assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
            assert_eq!(app.workspace, before);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Moment {
    Open,
    PreviewQueued,
    Confirm,
    ConfirmQueued,
}

#[test]
fn task_and_package_identity_are_required_at_all_four_boundaries() {
    let b = basis();
    let mut app = case(false);
    let before = app.workspace.clone();
    let mut s = TrialSession::default();
    for moment in [
        Moment::Open,
        Moment::PreviewQueued,
        Moment::Confirm,
        Moment::ConfirmQueued,
    ] {
        for rebind in [false, true] {
            let mut t = configured(&app);
            let id = candidate(&mut s, &t, &app, &b);
            let dialog = matches!(moment, Moment::Confirm | Moment::ConfirmQueued)
                .then(|| preview(&mut s, &t, &mut app, &b, &id));
            let h = host(&app, &b);
            let queued = match moment {
                Moment::PreviewQueued => {
                    Some(s.request_preview(&t, h, &id, provider(ID)).unwrap().join())
                }
                Moment::ConfirmQueued => Some(
                    s.request_confirmation(&t, h, dialog.as_ref().unwrap(), provider(ID))
                        .unwrap()
                        .join(),
                ),
                _ => None,
            };
            let rebound = basis();
            let live = if rebind {
                &rebound
            } else {
                t.edit(|v| v.release.max_iterations = 63);
                t.edit(|v| v.release.max_iterations = 64);
                &b
            };
            let error = if let Some(done) = queued {
                s.collect_adoption(&t, writable(&mut app, live), done)
                    .unwrap_err()
            } else if let Some(p) = dialog {
                s.request_confirmation(&t, host(&app, live), &p, provider(ID))
                    .err()
                    .unwrap()
            } else {
                s.request_preview(&t, host(&app, live), &id, provider(ID))
                    .err()
                    .unwrap()
            };
            assert!(
                matches!(
                    error,
                    AdoptionError::Ineligible(Issue {
                        reason: Reason::Changed,
                        ..
                    })
                ),
                "{moment:?}: {error:?}"
            );
            assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
            assert!(s.pending().is_none());
            assert_eq!(app.workspace, before);
        }
    }
}

#[test]
fn a_queued_confirmation_never_overwrites_live_work_or_uses_a_stale_result() {
    let b = basis();
    for change in 0..11 {
        let mut app = example("cross-recycle");
        let t = configured(&app);
        let mut s = TrialSession::default();
        let id = candidate(&mut s, &t, &app, &b);
        let p = preview(&mut s, &t, &mut app, &b, &id);
        let done = s
            .request_confirmation(&t, host(&app, &b), &p, provider(ID))
            .unwrap()
            .join();
        match change {
            0 => {
                change_alpha(&mut app);
                app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
            }
            1 => app = example("cross-recycle"),
            2 => run(&mut app),
            3 => {
                let original = app.workspace.flow_plan.current().clone();
                select(
                    &mut app,
                    FlowPlanConfiguration::EquationOriented(crate::qs3_test_support::options(
                        false,
                    )),
                );
                select(&mut app, original);
            }
            4 => {
                app.workspace.drafts.fields.insert(
                    "x".into(),
                    rf_ui::DraftValue::Text(rf_ui::FieldDraft::new(String::new())),
                );
            }
            5 => {
                let draft = FlowPlanDraft::new(&app.workspace, FlowPlanConfiguration::Acyclic);
                app.workspace.flow_plan.set_draft(draft);
            }
            6 => {
                app.begin_canvas_place_unit("feed");
            }
            7 => {
                let _run = app.prepare_flow_run();
            }
            8 => app.auth_session.authority_url = Some("other".into()),
            _ => {}
        }
        let before = app.workspace.clone();
        let mut h = writable(&mut app, &b);
        if change == 9 {
            h.worker_busy = true;
        }
        if change == 10 {
            h.access = FlowEditAccess::ReadOnly;
        }
        assert!(
            matches!(
                s.collect_adoption(&t, h, done),
                Err(AdoptionError::Ineligible(_) | AdoptionError::StalePreview)
            ),
            "case {change}"
        );
        assert!(s.pending().is_none());
        assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
        assert_eq!(app.workspace, before);
    }
}

fn leased_app() -> (AppState, SystemTime) {
    let mut app = case(false);
    let end = UNIX_EPOCH + Duration::from_secs(120);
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
    (app, end)
}

#[test]
fn elapsed_lease_keeps_the_numerical_review_but_never_authorizes_adoption() {
    let b = basis();
    let (mut app, end) = leased_app();
    let t = configured(&app);
    let before = app.workspace.clone();
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    for confirm in [false, true] {
        let worker = if confirm {
            let p = preview(&mut s, &t, &mut app, &b, &id);
            s.request_confirmation(&t, host(&app, &b), &p, provider(ID))
        } else {
            s.request_preview(&t, host(&app, &b), &id, provider(ID))
        }
        .unwrap();
        let expired = Host {
            now: end,
            ..writable(&mut app, &b)
        };
        assert!(matches!(
            s.collect_adoption(&t, expired, worker.join()),
            Err(AdoptionError::Ineligible(Issue {
                field: Field::Authorization,
                reason: Reason::Expired,
                ..
            }))
        ));
        let h = Host {
            now: end,
            ..host(&app, &b)
        };
        assert!(s.review(&t, h).unwrap().unwrap().outcome().is_ok());
        assert!(matches!(
            s.request_preview(&t, h, &id, provider(ID)),
            Err(AdoptionError::Ineligible(Issue {
                reason: Reason::Expired,
                ..
            }))
        ));
        assert_eq!(app.workspace, before);
    }
}

struct BrokenSource;
impl PropertyPackageProvider for BrokenSource {
    fn list_packages(&self, _: SystemTime) -> PackageResult<Vec<PackageListing>> {
        unreachable!()
    }

    fn load_package(&self, _: &str, _: SystemTime) -> PackageResult<LoadedPropertyPackage> {
        panic!("injected provider panic")
    }
}

#[test]
fn cancellation_and_worker_failure_still_observe_revocation_on_collection() {
    let b = basis();
    for cancel in [false, true] {
        for revoke in [false, true] {
            let (mut app, _) = leased_app();
            let t = configured(&app);
            let before = app.workspace.clone();
            let mut s = TrialSession::default();
            let id = candidate(&mut s, &t, &app, &b);
            let p = preview(&mut s, &t, &mut app, &b, &id);
            let done = if cancel {
                let worker = s
                    .request_confirmation(&t, host(&app, &b), &p, provider(ID))
                    .unwrap();
                assert!(s.cancel(worker.step().run_id()));
                worker.join()
            } else {
                s.request_confirmation(&t, host(&app, &b), &p, BrokenSource)
                    .unwrap()
                    .join()
            };
            if revoke {
                app.entitlement
                    .snapshot
                    .as_mut()
                    .unwrap()
                    .allowed_package_ids
                    .clear();
            }
            let result = s.collect_adoption(&t, writable(&mut app, &b), done);
            if revoke {
                assert!(matches!(
                    result,
                    Err(AdoptionError::Ineligible(Issue {
                        reason: Reason::AccessDenied,
                        ..
                    }))
                ));
                app.entitlement
                    .snapshot
                    .as_mut()
                    .unwrap()
                    .allowed_package_ids
                    .insert(ID.into());
            } else if cancel {
                assert!(matches!(result, Ok(AdoptionOutcome::Discarded)));
            } else {
                assert!(matches!(result, Err(AdoptionError::Worker(_))));
            }
            assert!(s.pending().is_none());
            assert_eq!(s.review(&t, host(&app, &b)).unwrap().is_none(), revoke);
            assert!(matches!(
                s.request_confirmation(&t, host(&app, &b), &p, provider(ID)),
                Err(AdoptionError::StalePreview)
            ));
            assert_eq!(app.workspace, before);
        }
    }
}
