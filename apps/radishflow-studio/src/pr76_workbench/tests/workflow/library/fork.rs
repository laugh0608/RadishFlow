//! Exercise both the wire authority and the published files. Keeping the source
//! open in a second host catches accidental writes to the original session.
use super::*;
use std::{collections::BTreeMap, os::unix::fs::MetadataExt};

fn active(c: &Client) -> &CaseEntry {
    c.library_view().active.as_ref().unwrap()
}

fn history(c: &Client) -> &HistoryView {
    c.library_view().history.as_deref().unwrap()
}

fn seal(c: &mut Client) {
    c.ok(SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "源方案".into(),
        note: "仅在此案例保留的备注".into(),
    });
    c.finish(Outcome::Accepted);
}

fn contents(manifest: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::read_dir(manifest.parent().unwrap())
        .unwrap()
        .map(|file| {
            let file = file.unwrap();
            assert!(file.file_type().unwrap().is_file());
            assert_eq!(file.metadata().unwrap().nlink(), 1);
            (
                PathBuf::from(file.file_name()),
                fs::read(file.path()).unwrap(),
            )
        })
        .collect()
}

fn preview(c: &mut Client, name: &str) {
    let source = c
        .library_view()
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap()
        .clone();
    let preview_id = source.preview_id.unwrap();
    c.ok(PreviewFork {
        case_id: source.case_id.clone(),
        preview_id: preview_id.clone(),
    });
    assert_eq!(c.view.controls.phase, Phase::Opening);
    assert!(c.library_view().fork.is_none());
    c.finish(Outcome::Accepted);
    let fork = c.library_view().fork.as_ref().unwrap();
    assert_eq!(fork.case_id, source.case_id);
    assert_eq!(fork.preview_id, preview_id);
    assert_eq!(fork.history.versions.len(), source.version_count as usize);
    assert!(!fork.fork_id.is_empty());
    assert!(c.library_view().active.is_none() && c.view.graph.is_none());
}

fn confirm(c: &Client, version: usize, name: &str) -> Command {
    let preview = c.library_view().fork.as_ref().unwrap();
    ForkCase {
        fork_id: preview.fork_id.clone(),
        snapshot_id: preview.history.versions[version].snapshot_id.clone(),
        name: name.into(),
    }
}

fn fork(c: &mut Client, version: usize, name: &str) -> PathBuf {
    let before = c.session.clone();
    c.ok(confirm(c, version, name));
    assert_eq!(c.view.controls.phase, Phase::Opening);
    c.finish(Outcome::Accepted);
    assert_ne!(c.session, before);
    assert!(c.library_view().fork.is_none());
    let entry = active(c);
    assert_eq!(entry.name, name);
    assert_eq!(
        (entry.generation, entry.base_version, entry.version_count),
        (0, 0, 1)
    );
    assert!(!entry.differs_from_base && !entry.differs_from_v0);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.controls.reviewing_saved && !c.view.controls.dirty);
    assert!(!c.view.controls.can_resume && c.view.controls.history_id.is_none());
    assert!(c.view.result.is_none() && c.view.controls.run_id.is_none());
    assert_eq!(c.view.package, PackageView::default());
    let path = index(&c.root, &entry.case_id);
    let raw = json(&path);
    assert_eq!(raw["schemaVersion"], 3);
    assert!(raw.get("versions").is_none());
    assert_eq!(raw["working"]["baseSnapshotId"], raw["v0"]["snapshotId"]);
    assert_eq!(raw["working"]["sha256"], raw["v0"]["sha256"]);
    assert_eq!(
        raw["origin"],
        serde_json::to_value(entry.origin.as_ref().unwrap()).unwrap()
    );
    assert_eq!(contents(&path).len(), 2);
    path
}

fn deny(c: &mut Client, action: Command) {
    let before = c.library_view().clone();
    let request = c.request(action);
    let reply = c.w.dispatch(request);
    if reply.outcome == Outcome::Accepted {
        c.accept(reply, Outcome::Accepted);
        assert_eq!(c.view.controls.phase, Phase::Opening);
        c.finish(Outcome::Rejected).unwrap();
    } else {
        c.accept(reply, Outcome::Rejected).unwrap();
    }
    assert_eq!(c.library_view(), &before);
    assert!(c.view.graph.is_none());
    assert_eq!(
        fs::read_dir(c.root.path().join("cases")).unwrap().count(),
        before.entries.len()
    );
}

#[test]
fn selected_snapshot_not_head_or_latest_becomes_an_independent_v0() {
    let mut a = fresh();
    a.create("C");
    let source = index(&a.root, &active(&a).case_id);
    let candidate_id = a.candidate();
    a.ok(ConfirmPackage { candidate_id });
    a.finish(Outcome::Accepted);
    a.settle();
    a.heat("40");
    a.settle();
    let original_result = a.readings(5.071318);
    a.save_managed();
    let root = a.root.clone();
    drop(a);

    // Deliberately distinguish the original writer, the host that froze V1
    // without changing its bytes, and the host creating the new case.
    let mut a = Client::library(root.clone(), "26.12.3");
    a.open_entry();
    seal(&mut a);
    let v1 = history(&a).versions[1].clone();
    let original = source.with_file_name(format!("work-{}.rfproj.json", v1.sha256));
    a.heat("45");
    seal(&mut a);
    a.heat("42");
    a.save_managed();
    let before = contents(&source);

    let mut b = Client::library(root, "26.12.4");
    preview(&mut b, "C");
    let h = &b.library_view().fork.as_ref().unwrap().history;
    assert_eq!(h.versions[1], v1);
    assert_eq!(h.versions[2].inputs.heater_duty_w, 45000.);
    assert_eq!(h.saved.heater_duty_w, 42000.);
    assert_eq!(contents(&source), before);
    let path = fork(&mut b, 1, "C_Copy");
    let body = path.with_file_name("v0.rfproj.json");
    assert_eq!(fs::read(&body).unwrap(), fs::read(&original).unwrap());
    assert_ne!(
        fs::metadata(&body).unwrap().ino(),
        fs::metadata(&original).unwrap().ino()
    );
    let id = &active(&b).case_id;
    assert_ne!(*id, active(&a).case_id);
    let raw = json(&path);
    assert_eq!(raw["caseId"], *id);
    assert_eq!(raw["softwareVersion"], "26.12.4");
    assert_eq!(raw["v0"]["writtenWithVersion"], "26.12.2");
    assert_eq!(raw["working"]["lastSavedWithVersion"], "26.12.2");
    assert_eq!(raw["v0"]["sha256"], v1.sha256);
    assert_eq!(
        raw["origin"],
        json!({
            "caseId": active(&a).case_id,
            "caseName": "C",
            "snapshotId": v1.snapshot_id,
            "number": 1,
            "sha256": v1.sha256,
            "softwareVersion": "26.12.3",
            "writtenWithVersion": "26.12.2",
        })
    );
    assert!(!raw.to_string().contains("仅在此案例保留的备注"));
    let h = history(&b);
    assert_eq!(h.versions.len(), 1);
    assert_eq!(h.versions[0].parent_snapshot_id, None);
    assert_eq!(h.versions[0].inputs, v1.inputs);
    assert_eq!(h.current, v1.inputs);
    assert_eq!(h.saved, v1.inputs);
    assert!(
        history(&a)
            .versions
            .iter()
            .all(|v| v.snapshot_id != h.base_snapshot_id)
    );
    let candidate_id = b.candidate();
    b.ok(ConfirmPackage { candidate_id });
    b.finish(Outcome::Accepted);
    assert!(b.view.result.is_none() && b.view.controls.can_resume);
    b.ok(ResumeAuto);
    b.settle();
    assert_ne!(original_result, b.readings(5.071318));
    assert_eq!(contents(&source), before);
}

#[test]
fn independent_saves_and_branches_survive_restart_and_loss_of_source() {
    let mut a = fresh();
    a.create("C");
    a.heat("40");
    seal(&mut a);
    let source = index(&a.root, &active(&a).case_id);
    let before = contents(&source);
    let mut b = Client::library(a.root.clone(), "26.12.4");
    preview(&mut b, "C");
    let path = fork(&mut b, 1, "C_Copy");
    let initial = json(&path);
    let original = fs::read(path.with_file_name("v0.rfproj.json")).unwrap();
    b.heat("38");
    b.save_managed();
    assert!(active(&b).differs_from_v0 && active(&b).differs_from_base);
    seal(&mut b);
    assert_eq!(active(&b).base_version, 1);
    assert!(active(&b).differs_from_v0 && !active(&b).differs_from_base);
    assert_eq!(json(&path)["schemaVersion"], 3);
    assert_eq!(json(&path)["origin"], initial["origin"]);
    assert_eq!(json(&path)["v0"], initial["v0"]);
    assert_eq!(contents(&source), before);
    let snapshot = contents(&path);
    let root = b.root.clone();
    drop(b);

    a.heat("47");
    a.save_managed();
    seal(&mut a);
    assert_eq!(contents(&path), snapshot);
    drop(a);
    fs::rename(source.parent().unwrap(), root.path().join("archived")).unwrap();

    let mut b = Client::library(root, "26.11.1");
    assert_eq!(b.library_view().entries.len(), 1);
    let listed = &b.library_view().entries[0];
    assert_eq!(listed.origin.as_ref().unwrap().case_name, "C");
    assert_eq!(listed.case_id, initial["caseId"]);
    b.open_entry();
    assert_eq!(history(&b).current.heater_duty_w, 38000.);
    let copied_v0 = history(&b).versions[0].clone();
    b.ok(ContinueVersion {
        save_id: b.view.controls.save_id.clone().unwrap(),
        snapshot_id: copied_v0.snapshot_id.clone(),
        choice: BranchChoice::Continue,
    });
    b.finish(Outcome::Accepted);
    assert_eq!(history(&b).current.heater_duty_w, 40000.);
    assert!(!active(&b).differs_from_v0);
    assert_eq!(history(&b).versions.len(), 2);
    assert_eq!(
        fs::read(path.with_file_name("v0.rfproj.json")).unwrap(),
        original
    );
    b.ok(CloseCase);
    b.list();
    let before = contents(&path);
    preview(&mut b, "C_Copy");
    let nested = fork(&mut b, 0, "独立试算");
    let origin = active(&b).origin.as_ref().unwrap();
    assert_eq!(origin.case_id, initial["caseId"]);
    assert_eq!(origin.snapshot_id, copied_v0.snapshot_id);
    assert_eq!(origin.number, 0);
    assert_eq!(origin.software_version.as_deref(), Some("26.12.4"));
    assert_eq!(origin.written_with_version.as_deref(), Some("26.12.2"));
    assert_eq!(
        fs::read(nested.with_file_name("v0.rfproj.json")).unwrap(),
        original
    );
    b.heat("39");
    b.save_managed();
    assert_eq!(contents(&path), before);
}

fn source_and_reader() -> (Client, Client, PathBuf) {
    let mut source = fresh();
    source.create("C");
    source.heat("40");
    seal(&mut source);
    let manifest = index(&source.root, &active(&source).case_id);
    let mut reader = Client::library(source.root.clone(), "26.12.4");
    preview(&mut reader, "C");
    (source, reader, manifest)
}

#[test]
fn only_the_current_preview_and_its_snapshot_ids_can_authorize_a_fork() {
    let (_source, mut c, path) = source_and_reader();
    let before = contents(&path);
    let stale = confirm(&c, 0, "C_Copy");
    preview(&mut c, "C");
    let wrong = ForkCase {
        fork_id: c.library_view().fork.as_ref().unwrap().fork_id.clone(),
        snapshot_id: json(&path)["caseId"].as_str().unwrap().into(),
        name: "C_Copy".into(),
    };
    deny(&mut c, stale);
    deny(&mut c, wrong);
    let old = confirm(&c, 1, "C_Copy");
    c.list();
    deny(&mut c, old);
    assert_eq!(contents(&path), before);
}

#[test]
fn invalid_duplicate_and_locked_destinations_allow_retry_without_partial_publication() {
    let (_source, mut c, path) = source_and_reader();
    let before = contents(&path);
    for name in ["", "../C", " c ", &"长".repeat(61)] {
        let action = confirm(&c, 0, name);
        deny(&mut c, action);
    }
    let action = confirm(&c, 0, "C_Copy");
    let lock = fs::File::open(c.root.path().join("cases")).unwrap();
    lock.try_lock().unwrap();
    deny(&mut c, action);
    lock.unlock().unwrap();
    drop(lock);

    // A different writer reserved this exact name after the earlier preview.
    let mut other = Client::library(c.root.clone(), "26.12.4");
    preview(&mut other, "C");
    fork(&mut c, 0, "C_Copy");
    let action = confirm(&other, 1, "C_Copy");
    other.ok(action);
    assert_eq!(
        other.finish(Outcome::Rejected).unwrap().code,
        "studio.case.duplicate"
    );
    let copy = fork(&mut other, 1, "C_Copy_2");
    assert_ne!(json(&copy)["caseId"], active(&c).case_id);
    assert_eq!(contents(&path), before);
    assert_eq!(
        fs::read_dir(c.root.path().join("cases")).unwrap().count(),
        3
    );
}

#[test]
fn changed_source_generation_or_damaged_snapshot_invalidate_the_original_selection() {
    let (mut source, mut c, path) = source_and_reader();
    let action = confirm(&c, 1, "C_Copy");
    source.heat("43");
    source.save_managed();
    let changed = contents(&path);
    deny(&mut c, action);
    assert_eq!(contents(&path), changed);
    c.list();
    preview(&mut c, "C");
    let approved = confirm(&c, 1, "C_Copy");
    let body = path.with_file_name(format!(
        "work-{}.rfproj.json",
        history(&source).versions[1].sha256
    ));
    fs::write(body, b"corrupt").unwrap();
    let damaged = contents(&path);
    deny(&mut c, approved);
    c.list();
    assert!(c.library_view().entries[0].preview_id.is_none());
    assert_eq!(contents(&path), damaged);
}

fn wait_for_stage(c: &Client) -> PathBuf {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    fs::read_dir(c.root.path().join("cases"))
        .unwrap()
        .map(|item| item.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".pending-")
        })
        .unwrap()
}

#[test]
fn revoked_view_cannot_finalize_a_staged_copy_or_reuse_its_fork_id() {
    let (_source, mut c, path) = source_and_reader();
    let before = contents(&path);
    let action = confirm(&c, 1, "C_Copy");
    c.ok(action.clone());
    let stage = wait_for_stage(&c);
    c.reattach();
    c.finish(Outcome::Cancelled);
    assert!(!stage.exists());
    assert!(c.library_view().fork.is_none());
    deny(&mut c, action);
    assert_eq!(contents(&path), before);
}

#[test]
fn external_changes_after_staging_cannot_publish_either_modified_input() {
    for change_source in [true, false] {
        let (_source, mut c, path) = source_and_reader();
        c.ok(confirm(&c, 1, "C_Copy"));
        let stage = wait_for_stage(&c);
        if change_source {
            let mut changed = json(&path);
            changed["name"] = json!("另一个名称");
            fs::write(&path, changed.to_string()).unwrap();
        } else {
            fs::write(stage.join("v0.rfproj.json"), b"corrupt").unwrap();
        }
        let before = contents(&path);
        c.finish(Outcome::Rejected).unwrap();
        assert!(c.view.graph.is_none() && c.library_view().active.is_none());
        assert_eq!(contents(&path), before);
        assert!(!stage.exists());
        assert_eq!(
            fs::read_dir(c.root.path().join("cases")).unwrap().count(),
            1
        );
    }
}

#[test]
fn origin_must_be_consistent_with_the_immutable_v0_even_after_the_head_changes() {
    let (_source, mut c, source) = source_and_reader();
    let before = contents(&source);
    let path = fork(&mut c, 1, "C_Copy");
    c.heat("48");
    c.save_managed();
    c.ok(CloseCase);
    let original = json(&path);
    for (field, value) in [
        ("caseId", original["caseId"].clone()),
        ("snapshotId", original["v0"]["snapshotId"].clone()),
        ("sha256", original["working"]["sha256"].clone()),
        ("caseName", json!("../C")),
        ("writtenWithVersion", json!("26.12.4")),
    ] {
        let mut changed = original.clone();
        changed["origin"][field] = value;
        fs::write(&path, changed.to_string()).unwrap();
        c.list();
        let entries = &c.library_view().entries;
        let copy = entries
            .iter()
            .find(|e| e.case_id == original["caseId"])
            .unwrap();
        assert!(copy.preview_id.is_none(), "accepted origin.{field}");
        assert_eq!(entries.iter().filter(|e| e.preview_id.is_some()).count(), 1);
        assert_eq!(json(&path), changed);
    }
    fs::write(&path, original.to_string()).unwrap();
    fs::write(path.with_file_name("v0.rfproj.json"), b"corrupt").unwrap();
    c.list();
    assert_eq!(
        c.library_view()
            .entries
            .iter()
            .filter(|e| e.preview_id.is_some())
            .count(),
        1
    );
    assert_eq!(contents(&source), before);
}

#[test]
fn returning_after_approved_exit_requires_a_fresh_fork_review() {
    let (_source, mut c, path) = source_and_reader();
    let before = contents(&path);
    let action = confirm(&c, 1, "C_Copy");
    c.ok(action.clone());
    let stage = wait_for_stage(&c);
    c.close();
    c.resolve(CloseChoice::Discard);
    c.resolve(CloseChoice::Return);
    c.finish(Outcome::Cancelled);
    assert!(!stage.exists());
    assert!(c.library_view().fork.is_none());
    deny(&mut c, action);
    assert_eq!(contents(&path), before);
    preview(&mut c, "C");
    fork(&mut c, 1, "C_Copy");
}
