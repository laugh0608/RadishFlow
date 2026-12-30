use super::*;

#[test]
fn replayed_and_cross_session_actions_cannot_read_or_change_the_current_view() {
    let mut c = Client::open();
    let request = c.request(GetSnapshot);
    let reply = c.w.dispatch(request.clone());
    c.accept(reply, Outcome::Accepted);
    let replay = c.w.dispatch(request);
    assert_eq!(replay.outcome, Outcome::Rejected);
    assert!(replay.data.is_none());
    let first = c.request(SelectPackage);
    c.ok(OpenSampleCopy);
    c.finish(Outcome::Accepted);
    assert_ne!(first.session_id, c.session);
    assert!(c.w.dispatch(first).data.is_none());
    let old = c.request(PauseAuto);
    c.reattach();
    assert!(c.w.dispatch(old).data.is_none());
    assert!(!c.view.controls.can_pause);
    assert_eq!(c.reject(PauseAuto), "studio.workbench.busy");
    assert_eq!(c.view.controls.mode, RunMode::Review);
}

#[test]
fn cancellation_and_wrong_files_keep_binding_but_reconfirming_requires_a_fresh_check() {
    let mut c = Client::confirmed();
    let old = c.readings(4.878461);
    c.ok(SelectPackage);
    let picker = c.w.take_picker().unwrap();
    let r = c.w.finish_picker(picker, None).unwrap();
    c.accept(r, Outcome::Cancelled);
    c.ok(SelectPackage);
    let picker = c.w.take_picker().unwrap();
    let mut wrong = c.files();
    wrong.manifest = c.root.path().join("acyclic.rfproj.json");
    let r = c.w.finish_picker(picker, Some(wrong)).unwrap();
    c.accept(r, Outcome::Accepted);
    c.finish(Outcome::Rejected);
    assert_eq!(c.readings(4.878461), old);
    let earlier = c.candidate();
    let current = c.candidate();
    assert_eq!(
        c.reject(ConfirmPackage {
            candidate_id: earlier
        }),
        "studio.workbench.stale"
    );
    c.ok(ConfirmPackage {
        candidate_id: current,
    });
    c.finish(Outcome::Accepted);
    assert!(c.view.result.is_none());
    c.settle();
    assert_ne!(c.readings(4.878461), old);
    let candidate_id = c.candidate();
    fs::write(c.files().payload, "changed").unwrap();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Rejected);
    assert!(c.view.package.bound.is_none() && c.view.package.candidate.is_none());
    assert!(c.view.result.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
}

#[test]
fn reload_discards_old_callbacks_while_the_solver_reaps_without_a_page() {
    let mut c = Client::confirmed();
    c.ok(SelectPackage);
    let picker = c.w.take_picker().unwrap();
    c.reattach();
    let r = c.w.finish_picker(picker, Some(c.files())).unwrap();
    assert!(r.request_id.is_none());
    c.accept(r, Outcome::Cancelled);
    assert!(c.view.package.candidate.is_none());
    c.heat("40");
    assert!(c.w.disconnect(&c.page));
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.w.worker.is_some() {
        if let Some(r) = c.w.poll() {
            assert!(r.data.is_none())
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let r = c.w.dispatch(Request {
        protocol_version: 1,
        request_id: "1".into(),
        view_id: String::new(),
        session_id: String::new(),
        action: AttachWorkbench,
    });
    c.page = r.view_id.clone();
    c.sequence = 0;
    c.accept(r, Outcome::Accepted);
    c.readings(5.071318);
}

#[test]
fn old_fields_submissions_and_save_ids_are_inert_even_with_the_same_raw_value() {
    let mut c = Client::confirmed();
    let save_id = c.view.controls.save_id.clone().unwrap();
    c.update(Feed, "299");
    let original = c.draft(Feed).clone();
    let submit = ApplyDraft {
        submission_id: original.submission_id.unwrap(),
        intent: ApplyIntent::Apply,
    };
    c.update(Feed, "301");
    c.update(Feed, "299");
    assert_eq!(c.reject(submit), "studio.pr76.stale_specification");
    assert_eq!(
        c.reject(DiscardDraft {
            draft_id: original.draft_id
        }),
        "studio.pr76.stale_specification"
    );
    let submit = ApplyDraft {
        submission_id: c.draft(Feed).submission_id.clone().unwrap(),
        intent: ApplyIntent::Apply,
    };
    c.save();
    assert_eq!(c.draft(Feed).text, "299");
    assert_eq!(c.reject(submit), "studio.pr76.stale_specification");
    assert_eq!(c.reject(SaveCopy { save_id }), "studio.workbench.stale");
    let discard = DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    };
    c.reattach();
    assert_eq!(c.reject(discard), "studio.pr76.stale_specification");
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    assert!(!c.draft(Feed).dirty);
    c.readings(4.878461);
}

#[test]
fn changed_files_during_verification_only_revoke_an_active_run() {
    for cancel in [false, true] {
        let mut c = Client::confirmed();
        c.heat("40");
        // Wait for the solve's read, but don't let the host launch verification yet.
        let limit = Instant::now() + Duration::from_secs(10);
        while !c.w.worker.as_ref().unwrap().finished() {
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(1));
        }
        fs::write(c.files().payload, "changed").unwrap();
        c.finish(Outcome::Accepted);
        if cancel {
            c.ok(CancelRun {
                run_id: c.view.controls.run_id.clone().unwrap(),
            });
            c.finish(Outcome::Cancelled);
        } else {
            c.finish(Outcome::Rejected);
        }
        assert_eq!(c.view.package.bound.is_some(), cancel);
        assert!(c.view.result.is_none());
        assert_eq!(c.view.controls.mode, RunMode::Paused);
    }
}

#[test]
fn a_view_query_is_read_only_and_a_field_update_does_not_resend_results() {
    let mut c = Client::confirmed();
    let old = c.view.clone();
    c.ok(GetSnapshot);
    assert_eq!(old, c.view);
    let request = c.request(UpdateDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
        field: Feed,
        text: "320".into(),
    });
    let r = c.w.dispatch(request);
    let Some(Update::Changes(items)) = &r.data else {
        panic!("expected a delta")
    };
    assert!(
        items
            .iter()
            .all(|item| matches!(item, Change::Drafts(_) | Change::Controls(_)))
    );
    c.accept(r, Outcome::Accepted);
    let old = c.view.clone();
    c.ok(GetSnapshot);
    assert_eq!(old, c.view);
    assert_eq!(c.reject(OpenSampleCopy), "studio.workbench.busy");
    c.readings(4.878461);
}

#[test]
fn component_confirmation_matches_the_prepared_basis_and_cancellation_retires_the_candidate() {
    let mut c = Client::open();
    let graph = c.view.graph.clone();
    let first = c.candidate();
    let mut ids = c
        .view
        .package
        .candidate
        .as_ref()
        .unwrap()
        .component_ids
        .clone();
    assert_eq!(ids, ["comp-c", "comp-a", "comp-d", "comp-b"]);
    let confirm = |id: &str, selected| ConfirmComponents {
        candidate_id: id.to_owned(),
        component_ids: selected,
    };
    let mut duplicate = ids.clone();
    duplicate[0] = duplicate[1].clone();
    let mut unknown = ids.clone();
    unknown[0] = "other".into();
    for invalid in [
        vec![],
        ids[1..].to_vec(),
        duplicate,
        unknown,
        [ids.clone(), ids.clone()].concat(),
    ] {
        assert_eq!(
            c.reject(confirm(&first, invalid)),
            "studio.pr76.incompatible_components"
        );
        assert_eq!(c.view.graph, graph);
        assert!(c.view.result.is_none() && c.view.package.bound.is_none());
        assert_eq!(c.view.package.candidate_id.as_ref(), Some(&first));
    }
    let discard = |id: &str| DiscardPackage {
        candidate_id: id.to_owned(),
    };
    c.send(discard(&first), Outcome::Cancelled);
    assert!(c.view.package.candidate.is_none() && !c.view.controls.dirty);
    let next = c.candidate();
    assert_eq!(c.reject(discard(&first)), "studio.workbench.stale");
    assert_eq!(
        c.reject(confirm(&first, ids.clone())),
        "studio.workbench.stale"
    );
    ids.reverse();
    c.ok(confirm(&next, ids.clone()));
    c.finish(Outcome::Accepted);
    c.settle();
    let result = c.readings(4.878461);
    let before = c.view.clone();
    let retry = c.candidate();
    c.send(discard(&retry), Outcome::Cancelled);
    assert_eq!(c.view, before);
    assert_eq!(c.readings(4.878461), result);
    let changed = c.candidate();
    fs::write(c.files().payload, b"changed").unwrap();
    c.ok(confirm(&changed, ids));
    c.finish(Outcome::Rejected);
    assert!(c.view.package.bound.is_none() && c.view.result.is_none());
}
