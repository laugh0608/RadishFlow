use super::*;
use std::os::unix::fs::symlink;

fn active(base: &PropertyPackageCacheRoot) -> Client {
    let mut c = launch(base, "sample-1");
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.save();
    c
}

#[test]
fn reopening_requires_a_persistent_grant_clean_inputs_and_an_idle_slot() {
    let mut single = Client::open();
    assert!(!single.view.controls.can_open_saved);
    assert_eq!(single.reject(OpenSavedCopy), "studio.workbench.busy");
    let base = PropertyPackageCacheRoot::temporary("slots").unwrap();
    let mut c = active(&base);
    c.update(Heat, "1e-");
    assert!(!c.view.controls.can_open_saved);
    assert_eq!(c.reject(OpenSavedCopy), "studio.workbench.busy");
    c.ok(DiscardDraft {
        draft_id: c.draft(Heat).draft_id.clone(),
    });
    c.heat("40");
    assert_eq!(c.reject(OpenSavedCopy), "studio.workbench.busy");
    c.settle();
    assert!(c.view.controls.dirty && !c.view.controls.can_open_saved);
    assert_eq!(c.reject(OpenSavedCopy), "studio.workbench.busy");
    c.save();
    let ticket = c.saved_dialog();
    for blocked in [OpenSavedCopy, OpenSampleCopy, SelectPackage, PauseAuto] {
        assert_eq!(c.reject(blocked), "studio.workbench.busy");
    }
    let r = c.w.finish_saved_picker(ticket, Ok(None)).unwrap();
    c.accept(r, Outcome::Cancelled);
    c.readings(5.071318);
}

#[test]
fn cancelled_invalid_and_expired_pickers_keep_the_working_project() {
    let base = PropertyPackageCacheRoot::temporary("choices").unwrap();
    let mut c = active(&base);
    let id = c.session.clone();
    let result = c.readings(4.878461);
    let source = c.w.package_directory().join(PROJECT);
    let t = c.saved_dialog();
    let r = c.w.finish_saved_picker(t, Err("请选择工程文件。")).unwrap();
    let error = c.accept(r, Outcome::Rejected).unwrap();
    assert_eq!(error.code, "studio.pr76.sample_access");
    let t = c.saved_dialog();
    c.reattach();
    let r =
        c.w.finish_saved_picker(t, Ok(Some(source.clone())))
            .unwrap();
    assert!(r.request_id.is_none());
    c.accept(r, Outcome::Cancelled);
    let t = c.saved_dialog();
    let r = c.w.finish_picker(t, Some(c.files())).unwrap();
    c.accept(r, Outcome::Rejected);
    assert_eq!(c.session, id);
    assert_eq!(c.readings(4.878461), result);
    assert!(c.view.controls.can_open_saved);
    assert_eq!(c.w.package_directory().join(PROJECT), source);
}

#[test]
fn stale_success_rolls_back_only_the_new_directory_even_after_close_and_return() {
    for close in [false, true] {
        let base = PropertyPackageCacheRoot::temporary("late").unwrap();
        let mut c = active(&base);
        let id = c.session.clone();
        let result = c.readings(4.878461);
        let source = c.w.package_directory().to_owned();
        let original = bytes(&source);
        c.begin_import(&source);
        assert_eq!(c.reject(OpenSavedCopy), "studio.workbench.busy");
        if close {
            c.close();
            c.resolve(CloseChoice::Discard);
            c.resolve(CloseChoice::Return);
        } else {
            c.reattach();
        }
        c.finish(Outcome::Cancelled);
        assert_eq!(c.session, id);
        assert_eq!(c.readings(4.878461), result);
        assert_eq!(c.w.package_directory(), source);
        assert_eq!(bytes(&source), original);
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 1);
    }
}

#[test]
fn invalid_source_or_pair_preserves_old_binding_results_and_unrelated_files() {
    let base = PropertyPackageCacheRoot::temporary("invalid").unwrap();
    let mut c = active(&base);
    let session = c.session.clone();
    let result = c.readings(4.878461);
    let active = c.w.package_directory().to_owned();
    let original = bytes(&active);
    let mut reject = |dir: &Path, code: &str| {
        let count = fs::read_dir(base.path()).unwrap().count();
        c.begin_import(dir);
        let e = c.finish(Outcome::Rejected).unwrap();
        assert_eq!(e.code, code, "{e:?}");
        assert_eq!(c.session, session);
        assert_eq!(c.w.package_directory(), active);
        assert_eq!(c.readings(4.878461), result);
        assert!(c.view.package.bound.is_some());
        assert_eq!(bytes(&active), original);
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), count);
    };
    let denied = "studio.pr76.sample_access";
    reject(&fixture().canonicalize().unwrap(), denied);
    let external = PropertyPackageCacheRoot::temporary("outside").unwrap();
    reject(&stage(external.path(), &active, "sample-7"), denied);
    reject(&stage(base.path(), &active, "not-a-copy"), denied);
    let dir = stage(base.path(), &active, "sample-2");
    fs::write(dir.join("extra.json"), "unrelated").unwrap();
    reject(&dir, denied);
    assert_eq!(fs::read(dir.join("extra.json")).unwrap(), b"unrelated");
    let alias = dir.with_file_name("sample-3");
    symlink(&active, &alias).unwrap();
    reject(&alias, denied);
    let missing = stage(base.path(), &active, "sample-4");
    fs::remove_file(missing.join(FILES[2])).unwrap();
    reject(&missing, "property_package.resource_unavailable");
    let bad = stage(base.path(), &active, "sample-5");
    fs::write(bad.join(FILES[2]), b"{}").unwrap();
    let expected = Files {
        manifest: bad.join(FILES[1]),
        payload: bad.join(FILES[2]),
    }
    .load()
    .unwrap_err();
    reject(&bad, &files::load_error(expected).code);
    let linked = stage(base.path(), &active, "sample-6");
    fs::remove_file(linked.join(PROJECT)).unwrap();
    symlink(active.join(PROJECT), linked.join(PROJECT)).unwrap();
    reject(&linked, denied);
    let hard = stage(base.path(), &active, "sample-7");
    fs::remove_file(hard.join(PROJECT)).unwrap();
    fs::hard_link(linked.join(FILES[1]), hard.join(PROJECT)).unwrap();
    reject(&hard, denied);
}

#[test]
fn fixed_sample_fields_are_checked_in_addition_to_v4_editability() {
    let base = PropertyPackageCacheRoot::temporary("scope").unwrap();
    let mut c = active(&base);
    let session = c.session.clone();
    let dir = stage(base.path(), c.w.package_directory(), "sample-2");
    let saved: Value = serde_json::from_slice(&bytes(&dir)[0]).unwrap();
    for (field, change) in [
        ("/document/metadata/documentId", json!("other")),
        (
            "/document/flowsheet/streams/s-feed/temperature_k",
            json!(320.0),
        ),
        ("/document/flowsheet/streams/s-feed/pressure_pa", json!(1e6)),
        (
            "/document/flowsheet/units/u-feed/ports/0/stream_id",
            Value::Null,
        ),
        ("/document/flowsheet/components/comp-a/name", json!("Other")),
        (
            "/document/flowsheet/thermo/property_package_id",
            json!("another"),
        ),
        (
            "/simulation/steadyStatePlan/method/id",
            json!("radishflow.recycle-pr76"),
        ),
        (
            "/simulation/steadyStatePlan/pr76/heatDutiesW",
            json!({"u-other":40000.0}),
        ),
    ] {
        let mut invalid = saved.clone();
        *invalid
            .pointer_mut(field)
            .unwrap_or_else(|| panic!("{field}")) = change;
        let bytes = serde_json::to_vec(&invalid).unwrap();
        fs::write(dir.join(PROJECT), &bytes).unwrap();
        c.begin_import(&dir);
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.pr76.saved_copy_mismatch"
        );
        assert_eq!(fs::read(dir.join(PROJECT)).unwrap(), bytes);
        assert_eq!(c.session, session);
        c.readings(4.878461);
    }
}

#[test]
fn selecting_again_during_review_requires_confirmation_before_first_resume() {
    let base = PropertyPackageCacheRoot::temporary("reconfirm").unwrap();
    let mut c = active(&base);
    let source = c.w.package_directory().to_owned();
    c.reopen(&source);
    c.confirm_again();
    let candidate_id = c.candidate();
    assert!(c.view.package.bound.is_some() && c.view.package.candidate.is_some());
    assert!(!c.view.controls.can_resume);
    assert_eq!(c.reject(ResumeAuto), "studio.workbench.busy");
    c.assert_held();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.assert_held();
    c.resume_once();
    c.readings(4.878461);
}

#[test]
fn old_package_paths_modified_candidates_and_external_writes_never_gain_authority() {
    let base = PropertyPackageCacheRoot::temporary("external").unwrap();
    let mut c = active(&base);
    let original = c.w.package_directory().to_owned();
    let old_pair = c.files();
    let before = bytes(&original);
    c.reopen(&original);
    c.ok(SelectPackage);
    let t = c.w.take_picker().unwrap();
    assert!(!t.is_saved_copy());
    let r = c.w.finish_picker(t, Some(old_pair)).unwrap();
    c.accept(r, Outcome::Accepted);
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.pr76.sample_access"
    );
    let candidate_id = c.candidate();
    let payload = c.files().payload;
    fs::write(&payload, b"changed").unwrap();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Rejected);
    c.assert_held();
    assert!(!c.view.controls.can_resume && c.view.package.bound.is_none());
    fs::write(&payload, &before[2]).unwrap();
    c.confirm_again();
    c.heat("40");
    let target = c.w.package_directory().join(PROJECT);
    fs::write(&target, b"external").unwrap();
    c.ok(SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "store.project.save_target_changed"
    );
    assert!(c.view.controls.dirty);
    assert_eq!(fs::read(&target).unwrap(), b"external");
    assert_eq!(bytes(&original), before);
}

#[test]
fn discarding_a_second_preview_restores_review_without_implicitly_resuming() {
    let base = PropertyPackageCacheRoot::temporary("discard-preview").unwrap();
    let mut c = active(&base);
    let source = c.w.package_directory().to_owned();
    c.reopen(&source);
    let candidate_id = c.candidate();
    let component_ids = c
        .view
        .package
        .candidate
        .as_ref()
        .unwrap()
        .component_ids
        .clone();
    c.ok(ConfirmComponents {
        candidate_id,
        component_ids,
    });
    c.finish(Outcome::Accepted);
    c.assert_held();
    let before = c.view.clone();
    let candidate_id = c.candidate();
    assert!(!c.view.controls.can_resume);
    c.send(DiscardPackage { candidate_id }, Outcome::Cancelled);
    assert_eq!(c.view, before);
    c.assert_held();
    c.resume_once();
    c.readings(4.878461);
}
