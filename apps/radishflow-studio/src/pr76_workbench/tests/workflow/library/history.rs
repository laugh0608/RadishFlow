//! Exercise version operations through the same wire client as the desktop.
//! Branches use the selected parent ID even when document revisions coincide.
use super::*;
use BranchChoice::{Continue, Discard, Keep};

fn created() -> Client {
    let mut c = fresh();
    c.create("分支试算");
    c
}

impl Client {
    fn versions(&self) -> &HistoryView {
        self.library_view().history.as_deref().unwrap()
    }

    fn active_entry(&self) -> &CaseEntry {
        self.library_view().active.as_ref().unwrap()
    }

    fn manifest(&self) -> PathBuf {
        index(&self.root, &self.active_entry().case_id)
    }

    fn freeze_action(&self) -> Command {
        SaveVersion {
            save_id: self.view.controls.save_id.clone().unwrap(),
            name: "试算方案".into(),
            note: "保留正式输入\n供后续比较".into(),
        }
    }

    fn continue_action(&self, number: usize, choice: BranchChoice) -> Command {
        ContinueVersion {
            save_id: self.view.controls.save_id.clone().unwrap(),
            snapshot_id: self.versions().versions[number].snapshot_id.clone(),
            choice,
        }
    }

    fn freeze(&mut self) {
        let session = self.session.clone();
        let prior = self.versions().clone();
        let action = self.freeze_action();
        self.ok(action);
        assert_eq!(self.view.controls.phase, Phase::Saving);
        self.finish(Outcome::Accepted);
        assert_eq!(self.session, session);
        assert!(!self.view.controls.dirty);
        assert!(!self.active_entry().differs_from_base);
        assert_eq!(
            self.active_entry().version_count as usize,
            prior.versions.len() + 1
        );
        let history = self.versions();
        let (new, previous) = history.versions.split_last().unwrap();
        assert_eq!(previous, prior.versions);
        assert_eq!(new.number as usize, previous.len());
        assert_eq!(new.name, "试算方案");
        assert_eq!(new.note, "保留正式输入\n供后续比较");
        assert_eq!(
            new.parent_snapshot_id.as_ref(),
            Some(&prior.base_snapshot_id)
        );
        assert_eq!(new.inputs, prior.current);
        assert_eq!(history.saved, new.inputs);
        assert_eq!(history.base_snapshot_id, new.snapshot_id);
        assert_eq!(self.view.controls.saved_sha256.as_ref(), Some(&new.sha256));
    }

    fn branch(&mut self, number: usize, choice: BranchChoice) {
        let target = self.versions().versions[number].clone();
        let id = self.active_entry().case_id.clone();
        let prior_session = self.session.clone();
        self.ok(self.continue_action(number, choice));
        assert_eq!(self.view.controls.phase, Phase::Saving);
        self.finish(Outcome::Accepted);
        assert_ne!(self.session, prior_session);
        let mut old = self.request(GetSnapshot);
        old.session_id = prior_session;
        assert!(self.w.dispatch(old).data.is_none());
        assert_eq!(self.active_entry().case_id, id);
        assert_eq!(self.active_entry().base_version as usize, number);
        assert_eq!(self.versions().base_snapshot_id, target.snapshot_id);
        assert_eq!(self.versions().current, target.inputs);
        assert_eq!(self.versions().saved, target.inputs);
        assert_eq!(
            self.view.controls.saved_sha256.as_ref(),
            Some(&target.sha256)
        );
        assert!(self.view.controls.reviewing_saved);
        assert_eq!(self.view.controls.mode, RunMode::Paused);
        assert!(self.view.controls.history_id.is_none() && self.view.result.is_none());
        assert_eq!(self.view.package, PackageView::default());
        assert!(!self.view.controls.dirty && !self.view.controls.can_resume);
    }

    // A guard may be evaluated on dispatch or during the worker's disk checks.
    // In either case require rejection and preservation of the entire project.
    fn denied_version(&mut self, action: Command) -> Diagnostic {
        let before = self.view.clone();
        let session = self.session.clone();
        let path = self.manifest();
        let bytes = fs::read(&path).unwrap();
        let request = self.request(action);
        let reply = self.w.dispatch(request);
        let error = if reply.outcome == Outcome::Accepted {
            self.accept(reply, Outcome::Accepted);
            assert_eq!(self.view.controls.phase, Phase::Saving);
            self.finish(Outcome::Rejected)
        } else {
            self.accept(reply, Outcome::Rejected)
        };
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(self.session, session);
        assert_eq!(self.view, before);
        error.unwrap()
    }

    fn check_tree(&self, expected: &[(Option<usize>, f64)]) {
        let versions = &self.versions().versions;
        assert_eq!(versions.len(), expected.len());
        assert_eq!(self.active_entry().version_count as usize, expected.len());
        for (i, (v, &(parent, duty))) in versions.iter().zip(expected).enumerate() {
            assert_eq!(v.number as usize, i);
            assert_eq!(v.inputs.heater_duty_w, duty);
            assert_eq!(
                v.parent_snapshot_id.as_ref(),
                parent.map(|p| &versions[p].snapshot_id)
            );
            assert!(
                versions[..i]
                    .iter()
                    .all(|other| other.snapshot_id != v.snapshot_id)
            );
        }
    }
}

#[test]
fn same_revision_siblings_survive_restart_with_an_older_working_baseline() {
    let mut c = created();
    let initial = json(&c.manifest())["v0"].clone();
    let revision = c.view.graph.as_ref().unwrap().revision;
    c.heat("40");
    c.freeze();
    c.branch(0, Continue);
    c.heat("45");
    c.freeze();
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision);
    c.check_tree(&[(None, 35000.), (Some(0), 40000.), (Some(0), 45000.)]);
    assert_ne!(
        c.versions().versions[1].sha256,
        c.versions().versions[2].sha256
    );
    c.branch(1, Continue);
    let tree = c.versions().clone();
    let case = c.active_entry().case_id.clone();
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.4");
    assert!(c.library_view().history.is_none());
    let entry = &c.library_view().entries[0];
    assert_eq!(entry.case_id, case);
    assert_eq!((entry.base_version, entry.version_count), (1, 3));
    assert!(!entry.differs_from_base && entry.differs_from_v0);
    c.open_entry();
    assert_eq!(c.versions(), &tree);
    assert_eq!(c.versions().current.heater_duty_w, 40000.);
    assert_eq!(json(&c.manifest())["v0"], initial);
    c.heat("41");
    c.freeze();
    let latest = &c.versions().versions[3];
    assert_eq!(latest.software_version.as_deref(), Some("26.12.4"));
    assert_eq!(latest.written_with_version.as_deref(), Some("26.12.4"));
    assert_eq!(
        c.active_entry().software_version.as_deref(),
        Some("26.12.2")
    );
}

#[test]
fn preview_and_freeze_preserve_current_result_but_switch_requires_fresh_authority() {
    let mut c = created();
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.heat("40");
    c.settle();
    let active = c.readings(5.071318);
    let before = c.view.clone();
    let raw = fs::read(c.manifest()).unwrap();
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
    assert_eq!(fs::read(c.manifest()).unwrap(), raw);
    let p = c.versions();
    assert!(p.versions[0].inputs.property_package_id.is_none());
    assert_eq!(
        p.current.property_package_id.as_deref(),
        Some("synthetic-quaternary-v17")
    );
    c.freeze();
    assert_eq!(c.readings(5.071318), active);
    assert!(c.view.controls.history_id.is_some());
    c.branch(0, Continue);
    c.branch(1, Continue);
    assert_eq!(c.view.graph, before.graph);
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    assert!(c.view.controls.can_resume && c.view.result.is_none());
    c.ok(ResumeAuto);
    c.settle();
    assert_ne!(c.readings(5.071318), active);
}

#[test]
fn package_and_explicit_temperature_survive_switches_at_the_same_duty() {
    let mut c = created();
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.freeze();
    c.update(Feed, "331");
    c.apply(Feed);
    c.settle();
    c.freeze();
    c.check_tree(&[(None, 35000.), (Some(0), 35000.), (Some(1), 35000.)]);
    let mut expected = c.versions().versions[0].inputs.clone();
    assert_eq!(expected.feed_temperature_k, 330.);
    assert!(!expected.temperature_specified);
    expected.property_package_id = Some("synthetic-quaternary-v17".into());
    c.branch(1, Continue);
    assert_eq!(c.versions().current, expected);
    expected.feed_temperature_k = 331.;
    expected.temperature_specified = true;
    c.branch(2, Continue);
    assert_eq!(c.versions().current, expected);
}

#[test]
fn saved_unversioned_input_requires_a_choice_even_after_reopening_in_another_build() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    c.heat("42");
    c.save_managed();
    let saved = c.view.controls.saved_sha256.clone().unwrap();
    assert!(c.active_entry().differs_from_base && !c.view.controls.dirty);
    assert_eq!(c.active_entry().version_count, 2);
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.4");
    c.open_entry();
    c.denied_version(c.continue_action(0, Continue));
    c.branch(0, Keep);
    let retained = &c.versions().versions[2];
    assert_eq!(retained.sha256, saved);
    assert_eq!(retained.software_version.as_deref(), Some("26.12.4"));
    assert_eq!(retained.written_with_version.as_deref(), Some("26.12.2"));
    c.heat("45");
    c.freeze();
    c.check_tree(&[
        (None, 35000.),
        (Some(0), 40000.),
        (Some(1), 42000.),
        (Some(0), 45000.),
    ]);
    c.branch(2, Continue);
    assert_eq!(c.versions().current.heater_duty_w, 42000.);
}

#[test]
fn keep_protects_both_saved_and_dirty_inputs_and_reuses_existing_content() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    c.heat("42");
    c.save_managed();
    c.heat("43");
    assert!(c.view.controls.dirty && c.active_entry().differs_from_base);
    assert_eq!(c.versions().current.heater_duty_w, 43000.);
    assert_eq!(c.versions().saved.heater_duty_w, 42000.);
    c.denied_version(c.continue_action(0, Continue));
    c.branch(0, Keep);
    c.check_tree(&[
        (None, 35000.),
        (Some(0), 40000.),
        (Some(1), 42000.),
        (Some(2), 43000.),
    ]);
    let versions = c.versions().versions.clone();
    c.heat("42");
    c.denied_version(c.freeze_action());
    c.branch(1, Keep);
    assert_eq!(c.versions().versions, versions);
    c.heat("44");
    c.save_managed();
    c.heat("46");
    c.branch(0, Discard);
    assert_eq!(c.versions().versions, versions);
    c.branch(3, Continue);
    assert_eq!(c.versions().current.heater_duty_w, 43000.);
}

#[test]
fn drafts_candidates_and_in_flight_tasks_do_not_grant_version_actions() {
    let mut c = created();
    c.update(Heat, "1e-");
    assert_eq!(c.versions().current.heater_duty_w, 35000.);
    c.denied_version(c.freeze_action());
    c.denied_version(c.continue_action(0, Discard));
    c.ok(DiscardDraft {
        draft_id: c.draft(Heat).draft_id.clone(),
    });
    let candidate_id = c.candidate();
    c.denied_version(c.freeze_action());
    c.denied_version(c.continue_action(0, Continue));
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    assert_eq!(c.view.controls.phase, Phase::Solving);
    assert!(c.view.controls.save_id.is_none());
    // Force the current token so an unrelated stale-token check cannot pass this test.
    let save_id = c.w.project.as_ref().unwrap().save_id.clone();
    assert_eq!(
        c.reject(SaveVersion {
            save_id: save_id.clone(),
            name: "试算".into(),
            note: String::new(),
        }),
        busy().code
    );
    c.finish(Outcome::Accepted);
    assert_eq!(c.view.controls.phase, Phase::Verifying);
    assert_eq!(
        c.reject(ContinueVersion {
            save_id,
            snapshot_id: c.versions().versions[0].snapshot_id.clone(),
            choice: Discard,
        }),
        busy().code
    );
    c.finish(Outcome::Accepted);
    c.readings(4.878461);
    assert_eq!(c.active_entry().version_count, 1);
}

#[test]
fn previous_save_ids_and_unknown_snapshot_ids_cannot_authorize_a_switch() {
    let mut c = created();
    c.heat("40");
    let older = c.freeze_action();
    let stale_switch = c.continue_action(0, Discard);
    c.heat("41");
    c.denied_version(older);
    c.denied_version(stale_switch);
    c.freeze();
    c.denied_version(c.freeze_action());
    c.denied_version(ContinueVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        snapshot_id: "../case.json".into(),
        choice: Continue,
    });
    c.heat("45");
    c.denied_version(SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "长".repeat(61),
        note: String::new(),
    });
}

#[test]
fn competing_owner_cannot_publish_a_late_branch_or_overwrite_a_new_version() {
    let mut first = created();
    first.heat("40");
    first.freeze();
    let mut other = Client::library(first.root.clone(), "26.12.4");
    other.open_entry();
    other.heat("42");
    other.save_managed();
    first.heat("45");
    for action in [first.freeze_action(), first.continue_action(0, Keep)] {
        let error = first.denied_version(action);
        assert_eq!(error.code, "studio.case.changed");
    }
    other.freeze();
    assert_eq!(other.active_entry().version_count, 3);
    other.branch(1, Continue);
    assert_eq!(other.versions().current.heater_duty_w, 40000.);
}

#[test]
fn branch_preparation_failure_preserves_both_inputs_and_does_not_allocate_a_version() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    c.heat("42");
    c.save_managed();
    c.heat("43");
    let lock = fs::File::open(c.root.path().join("cases")).unwrap();
    lock.try_lock().unwrap();
    c.denied_version(c.continue_action(0, Keep));
    assert!(c.view.controls.dirty);
    lock.unlock().unwrap();
    drop(lock);
    c.branch(0, Keep);
    assert_eq!(c.active_entry().version_count, 4);
}

#[test]
fn damaged_history_blocks_open_even_with_a_valid_working_copy() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    c.heat("42");
    c.freeze();
    let path = c.manifest();
    let manifest = fs::read(&path).unwrap();
    let digest = &c.versions().versions[1].sha256;
    let earlier = path.with_file_name(format!("work-{digest}.rfproj.json"));
    c.ok(CloseCase);

    let mut cyclic = json(&path);
    cyclic["versions"][0]["parentSnapshotId"] = cyclic["versions"][1]["snapshotId"].clone();
    fs::write(&path, serde_json::to_vec(&cyclic).unwrap()).unwrap();
    c.list();
    assert!(c.library_view().entries[0].preview_id.is_none());
    assert_eq!(json(&path), cyclic);

    fs::write(&path, &manifest).unwrap();
    fs::write(&earlier, b"damaged").unwrap();
    c.list();
    assert!(c.library_view().entries[0].preview_id.is_none());
    assert_eq!(fs::read(path).unwrap(), manifest);
    assert_eq!(fs::read(earlier).unwrap(), b"damaged");
}

#[test]
fn reload_and_native_close_wait_for_committed_switch_and_prompt_for_the_new_session() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    let old = c.session.clone();
    c.ok(c.continue_action(0, Continue));
    assert!(c.w.request_close().is_none());
    c.reattach();
    assert!(c.view.close.is_none());
    c.finish(Outcome::Accepted);
    assert_ne!(old, c.session);
    assert!(c.view.controls.reviewing_saved);
    assert_eq!(c.active_entry().base_version, 0);
    let close = c.view.close.as_ref().unwrap();
    assert!(!close.return_to_library);
    c.send(
        ResolveClose {
            close_id: close.close_id.clone(),
            choice: CloseChoice::Return,
        },
        Outcome::Cancelled,
    );
    assert!(!c.w.is_closed());
    c.branch(1, Continue);
}

#[test]
fn read_only_history_is_previewable_but_cannot_become_an_unopenable_head() {
    let mut c = created();
    c.heat("40");
    c.freeze();
    let snapshot = c.manifest().with_file_name(format!(
        "work-{}.rfproj.json",
        c.versions().versions[1].sha256
    ));
    c.branch(0, Continue);
    let original = fs::metadata(&snapshot).unwrap().permissions();
    let mut protected = original.clone();
    protected.set_readonly(true);
    fs::set_permissions(&snapshot, protected).unwrap();
    c.heat("43");
    c.denied_version(c.continue_action(1, Keep));
    assert!(c.view.controls.dirty);
    assert_eq!(c.active_entry().base_version, 0);
    fs::set_permissions(&snapshot, original).unwrap();
    c.branch(1, Keep);
    assert_eq!(c.active_entry().version_count, 3);
}

#[test]
fn legacy_envelope_is_read_only_until_publication_and_broken_tree_ids_are_rejected() {
    let mut c = created();
    c.heat("40");
    c.save_managed();
    let path = c.manifest();
    let v1 = fs::read(&path).unwrap();
    assert_eq!(json(&path)["schemaVersion"], 1);
    assert!(json(&path).get("versions").is_none());
    c.ok(CloseCase);
    c.list();
    c.open_entry();
    assert_eq!(fs::read(&path).unwrap(), v1);
    c.freeze();
    c.heat("42");
    c.freeze();
    c.ok(CloseCase);
    let original = json(&path);
    assert_eq!(original["schemaVersion"], 2);
    for (field, bad) in [
        ("number", 1.into()),
        ("snapshotId", original["v0"]["snapshotId"].clone()),
        ("parentSnapshotId", original["caseId"].clone()),
        ("sha256", original["versions"][0]["sha256"].clone()),
        ("sha256", "../other".into()),
    ] {
        let mut changed = original.clone();
        changed["versions"][1][field] = bad;
        fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
        c.list();
        assert!(c.library_view().entries[0].preview_id.is_none(), "{field}");
        assert_eq!(json(&path), changed);
    }
}
