//! Cold sessions, concurrent publications and per-version requirements.
use super::*;
use BranchChoice::{Continue, Discard, Keep};
use PlacementKind::{Feed, Heater, Valve};
use std::env;
use topology::{port, wire};

const ALL: [&str; 4] = ["comp-a", "comp-b", "comp-c", "comp-d"];

impl Client {
    pub(super) fn model_versions(&self) -> &ModelHistory {
        self.library_view().model_history.as_deref().unwrap()
    }
    fn model_freeze(&self, confirm_upgrade: bool) -> Command {
        FreezeModelVersion {
            version_id: self.model_versions().version_id.clone().unwrap(),
            name: "方案".into(),
            note: "建模历史".into(),
            confirm_upgrade,
        }
    }
    pub(super) fn freeze_model_version(&mut self) {
        let n = self.model_versions().versions.len();
        let old = self.model_versions().base_snapshot_id.clone();
        let session = self.session.clone();
        let result = self.view.result.clone();
        self.ok(self.model_freeze(n == 1));
        self.finish(Outcome::Accepted);
        let h = self.model_versions();
        assert_eq!(h.versions.len(), n + 1);
        assert_eq!(h.versions[n].parent_snapshot_id.as_ref(), Some(&old));
        assert_eq!(h.versions[n].layout, VersionLayout::Available);
        assert_eq!(h.current_match, Some(n as u32));
        assert_eq!(h.saved_match, h.current_match);
        assert!(h.current_equals_saved);
        assert_eq!(session, self.session);
        assert_eq!(result, self.view.result);
        assert!(!self.view.controls.dirty && !self.layout().dirty);
        assert!(self.view.controls.save_id.is_none());
    }
    fn model_continue(&self, index: usize, choice: BranchChoice) -> Command {
        ContinueModelVersion {
            version_id: self.model_versions().version_id.clone().unwrap(),
            snapshot_id: self.model_versions().versions[index].snapshot_id.clone(),
            choice,
            confirm_upgrade: self.model_versions().versions.len() == 1 && choice == Keep,
        }
    }
    fn switch_model(&mut self, index: usize, choice: BranchChoice) {
        let previous = self.session.clone();
        self.ok(self.model_continue(index, choice));
        self.finish(Outcome::Accepted);
        assert_ne!(self.session, previous);
        assert!(self.view.controls.reviewing_saved);
        assert_eq!(self.view.controls.mode, RunMode::Paused);
        assert!(self.view.result.is_none() && self.view.package.bound.is_none());
        assert!(self.view.controls.history_id.is_none());
        assert!(!self.view.controls.dirty && !self.layout().dirty);
        assert_eq!(self.model_versions().current_match, Some(index as u32));
        assert_eq!(
            self.library_view().active.as_ref().unwrap().base_version,
            index as u32
        );
        assert!(
            !self
                .library_view()
                .active
                .as_ref()
                .unwrap()
                .differs_from_base
        );
    }
    fn compare_pair(&mut self, a: usize, b: usize) -> &[ModelDifference] {
        let h = self.model_versions();
        self.ok(CompareModelVersions {
            left_id: h.versions[a].snapshot_id.clone(),
            right_id: h.versions[b].snapshot_id.clone(),
        });
        &self.model_versions().comparison.as_ref().unwrap().rows
    }
}

fn reopen(c: Client) -> Client {
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.9");
    c.open_entry();
    c
}

#[test]
fn clean_half_graph_upgrade_is_explicit_and_siblings_reserve_both_kinds_of_ids() {
    let mut c = fresh();
    let path = c.create_blank("半图分支");
    let feed = c.place(Feed, 12., 40.);
    c.save_managed();
    let before = fs::read(&path).unwrap();
    let head = json(&path)["working"].clone();
    let stale_cmd = c.model_freeze(false);
    c.ok(stale_cmd.clone());
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.upgrade_required"
    );
    assert_eq!(c.reject(stale_cmd), stale().code);
    assert_eq!(fs::read(&path).unwrap(), before);
    c.freeze_model_version();
    let first = json(&path);
    assert_eq!(first["schemaVersion"], 7);
    assert_eq!(first["versions"][0]["sha256"], head["sha256"]);
    assert!(first["versions"][0]["requirements"]["package"].is_null());
    let backup = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_str().unwrap().starts_with("v5-"))
        .unwrap();
    assert_eq!(fs::read(backup.join("case.json")).unwrap(), before);
    let a = c.place(Heater, 130., 45.);
    let s = c.commit_edit(wire(&feed, &a)).stream_id.unwrap();
    c.freeze_model_version();
    c.switch_model(1, Continue);
    let mut c = reopen(c);
    assert_eq!(c.symbol_x(&feed), 12.);
    let b = c.place(Heater, 174., 84.);
    let other = c.commit_edit(wire(&feed, &b)).stream_id.unwrap();
    assert_ne!(a, b);
    assert_ne!(s, other);
    c.freeze_model_version();
    let h = c.model_versions();
    assert_eq!(
        h.versions[3].parent_snapshot_id,
        h.versions[2].parent_snapshot_id
    );
    let before = fs::read(&path).unwrap();
    let rows = c.compare_pair(2, 3);
    for unit in [&a, &b] {
        assert!(rows.iter().any(|r| r.unit_id.as_ref() == Some(unit)));
    }
    for stream in [&s, &other] {
        assert!(rows.iter().any(|r| r.stream_id.as_ref() == Some(stream)));
    }
    assert_eq!(fs::read(path).unwrap(), before);
    c.switch_model(2, Continue);
    assert_eq!(c.symbol_x(&a), 130.);
    assert_eq!(c.bound(&feed, "outlet"), Some(s.as_str()));
}

#[test]
fn keep_commits_both_saved_and_unsaved_then_selects_the_actual_target() {
    let mut c = fresh();
    let path = c.create_blank("双保留");
    let feed = c.place(Feed, 13., 40.);
    c.freeze_model_version();
    c.select_basis(&["comp-a"]);
    c.ok(c.movement(&feed, 38., 22.));
    c.save_managed();
    let heater = c.place(Heater, 120., 8.);
    c.ok(c.movement(&feed, 55., 22.));
    c.select_basis(&ALL);
    let before = fs::read(&path).unwrap();
    let old_session = c.session.clone();
    c.ok(c.model_continue(0, Continue));
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.branch_choice"
    );
    assert_eq!(c.session, old_session);
    assert_eq!(fs::read(&path).unwrap(), before);
    let lock = fs::File::open(c.root.path().join("cases")).unwrap();
    lock.try_lock().unwrap();
    c.ok(c.model_continue(0, Keep));
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.locked"
    );
    assert_eq!(c.symbol_x(&feed), 55.);
    assert_eq!(fs::read(&path).unwrap(), before);
    lock.unlock().unwrap();
    drop(lock);
    c.switch_model(0, Keep);
    let h = c.model_versions();
    assert_eq!(h.versions.len(), 4);
    assert_eq!(
        h.versions[3].parent_snapshot_id.as_ref(),
        Some(&h.versions[2].snapshot_id)
    );
    assert_eq!(h.versions[2].inputs.component_ids, ["comp-a"]);
    assert_eq!(h.versions[3].inputs.component_ids, ALL);
    assert_eq!(h.versions[2].inputs.unit_count, 1);
    assert_eq!(h.versions[3].inputs.unit_count, 2);
    assert!(h.current.package_id.is_none());
    let mut c = reopen(c);
    c.switch_model(2, Continue);
    assert_eq!(c.symbol_x(&feed), 38.);
    assert_eq!(c.model().components.len(), 1);
    c.switch_model(3, Continue);
    assert_eq!(c.symbol_x(&feed), 55.);
    assert_eq!(c.symbol_x(&heater), 120.);
    assert_eq!(c.model().components.len(), 4);
    c.place(Valve, 0., 0.);
    c.switch_model(1, Discard);
    assert_eq!(c.model_versions().versions.len(), 4);
}

#[test]
fn identical_project_bytes_can_have_distinct_feed_qualification_and_no_implicit_resume() {
    let mut c = fresh();
    let path = c.create_blank("同值复核");
    let from = c.place(Feed, 2., 2.);
    let other = c.place(Feed, 77., 1.);
    let stream = c
        .commit_edit(TopologyEdit::Connect {
            source: port(&from, "outlet"),
            sink: None,
        })
        .stream_id
        .unwrap();
    c.select_basis(&ALL);
    c.specify(&from, "22\t18\t25\t35");
    c.commit_edit(TopologyEdit::DeleteUnit { unit_id: from });
    c.commit_edit(TopologyEdit::Bind {
        stream_id: stream.clone(),
        source: port(&other, "outlet"),
        sink: None,
    });
    c.upgrade();
    c.freeze_model_version();
    let review_id = c.view.controls.basis.as_ref().unwrap().reviews[0]
        .review_id
        .clone()
        .unwrap();
    let previous = c.model_freeze(false);
    c.ok(ConfirmFeedReview { review_id });
    assert!(c.model_versions().version_id.is_none());
    assert_eq!(c.reject(previous.clone()), busy().code);
    c.settle();
    assert!(c.view.result.is_some());
    assert_eq!(c.reject(previous), stale().code);
    c.freeze_model_version();
    let manifest = json(&path);
    assert_eq!(
        manifest["versions"][0]["sha256"],
        manifest["versions"][1]["sha256"]
    );
    assert_eq!(manifest["versions"][0]["reviewStreams"][0], stream);
    assert_eq!(
        manifest["versions"][1]["reviewStreams"],
        serde_json::json!([])
    );
    let rows = c.compare_pair(1, 2);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stream_id.as_ref(), Some(&stream));
    c.switch_model(1, Continue);
    c.select_basis(&ALL);
    assert_eq!(
        c.view.controls.preflight.as_ref().unwrap().status,
        PreflightStatus::Review
    );
    assert!(!c.view.controls.can_resume);
    let review_id = c.view.controls.basis.as_ref().unwrap().reviews[0]
        .review_id
        .clone()
        .unwrap();
    c.ok(ConfirmFeedReview { review_id });
    assert!(c.view.controls.can_resume && c.view.result.is_none());
    assert_eq!(c.model_versions().current_match, Some(2));
    c.switch_model(2, Keep);
    assert_eq!(c.model_versions().versions.len(), 3);
    c.select_basis(&ALL);
    assert!(c.view.controls.can_resume && c.view.result.is_none());
    c.ok(ResumeAuto);
    c.settle();
    assert!(c.view.result.is_some());
}

#[test]
fn no_duplicate_on_layout_only_move_and_no_layout_alias_to_a_frozen_copy() {
    let mut c = fresh();
    let path = c.create_blank("冻结布局");
    let id = c.place(Feed, 31., 62.);
    c.freeze_model_version();
    let digest = json(&path)["versions"][0]["layoutSha256"]
        .as_str()
        .unwrap()
        .to_owned();
    let frozen = path.with_file_name(format!("frozen-{digest}.json"));
    let original = fs::read(&frozen).unwrap();
    let obsolete = c.model_continue(0, Continue);
    c.ok(c.movement(&id, -80., 10.));
    assert_eq!(c.reject(obsolete), stale().code);
    c.ok(c.model_freeze(false));
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.duplicate_version"
    );
    c.switch_model(0, Keep);
    assert_eq!(c.model_versions().versions.len(), 2);
    assert_eq!(fs::read(&frozen).unwrap(), original);
    let backup = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|x| x.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("layout-backup-")
        })
        .unwrap();
    assert_eq!(json(&backup)["positions"][&id]["x"], -80.);
    c.switch_model(1, Continue);
    assert_eq!(c.symbol_x(&id), 31.);
    c.ok(c.movement(&id, 95., 64.));
    c.save_managed();
    let working = &json(&path)["working"];
    let drawing = path.with_file_name(format!(
        "layout-{}-{}.json",
        working["generation"],
        working["sha256"].as_str().unwrap()
    ));
    let saved = fs::read(&drawing).unwrap();
    assert_eq!(json(&drawing)["positions"][&id]["x"], 95.);
    c.switch_model(0, Continue);
    let backup = path.with_file_name(format!(
        "layout-backup-{}.json",
        rf_store::sha256_hex(&saved)
    ));
    assert_eq!(fs::read(backup).unwrap(), saved);
    assert_eq!(fs::read(&frozen).unwrap(), original);
    fs::write(&frozen, b"{}").unwrap();
    let mut c = reopen(c);
    assert_eq!(
        c.model_versions().versions[1].layout,
        VersionLayout::Damaged
    );
    c.switch_model(1, Continue);
    assert!(c.layout().warning.is_some());
    assert_eq!(fs::read(&frozen).unwrap(), b"{}");
    fs::remove_file(&frozen).unwrap();
    let c = reopen(c);
    assert_eq!(
        c.model_versions().versions[1].layout,
        VersionLayout::Missing
    );
}

#[test]
fn corrupt_tree_or_dependencies_are_rejected_but_unavailable_sibling_has_a_preview() {
    let mut c = fresh();
    let path = c.create_blank("依赖隔离");
    c.place(Feed, 0., 0.);
    c.select_basis(&ALL);
    c.freeze_model_version();
    c.switch_model(0, Continue);
    let root = c.root.clone();
    drop(c);
    let original = json(&path);
    let write = |value: &Value| fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
    for (field, value) in [
        (
            "/versions/0/parentSnapshotId",
            original["versions"][0]["snapshotId"].clone(),
        ),
        ("/versions/0/snapshotId", original["documentId"].clone()),
        ("/versions/0/reviewStreams", serde_json::json!(["ghost"])),
        (
            "/versions/0/requirements/package/componentIds",
            serde_json::json!(["comp-a"]),
        ),
        (
            "/versions/0/requirements/methodVersion",
            serde_json::json!(2),
        ),
        ("/versions/0/layoutSha256", serde_json::json!("../file")),
        (
            "/versions/0/requirements/package/payloadFingerprint",
            serde_json::json!("bad"),
        ),
        ("/versions/0/sha256", serde_json::json!("a".repeat(64))),
        ("/versions", serde_json::json!([])),
    ] {
        let mut bad = original.clone();
        *bad.pointer_mut(field).unwrap() = value;
        write(&bad);
        let c = Client::library(root.clone(), "27.1");
        assert!(c.library_view().entries[0].preview_id.is_none(), "{field}");
        assert_eq!(json(&path), bad);
    }
    let mut missing = original.clone();
    let fingerprint = format!("sha256:{}", "a".repeat(64));
    missing["versions"][0]["requirements"]["package"]["payloadFingerprint"] =
        serde_json::json!(fingerprint);
    write(&missing);
    let mut c = Client::library(root, "27.1");
    c.open_entry();
    assert!(!c.model_versions().versions[1].dependency_matches);
    assert_eq!(
        c.model_versions().versions[1]
            .inputs
            .payload_fingerprint
            .as_ref(),
        Some(&fingerprint)
    );
    assert!(
        c.compare_pair(0, 1)
            .iter()
            .any(|r| r.after.as_ref() == Some(&fingerprint))
    );
    c.ok(c.model_continue(1, Continue));
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.basis_mismatch"
    );
    assert_eq!(json(&path), missing);
    c.place(Heater, 42., 17.);
    c.freeze_model_version();
    assert_eq!(c.model_versions().versions.len(), 3);
    assert_eq!(json(&path)["versions"][0], missing["versions"][0]);
}

#[test]
fn version_approval_cannot_cross_drafts_views_or_competing_writers() {
    let mut c = fresh();
    let path = c.create_blank("并发建版");
    let unit = c.place(Valve, 1., 4.);
    c.save_managed();
    let mut other = Client::library(c.root.clone(), "27.1");
    other.open_entry();
    let old = c.model_freeze(true);
    c.replace_equipment(&unit, EquipmentTarget::Pressure, "2 MPa");
    assert_eq!(c.reject(old.clone()), busy().code);
    assert!(c.model_versions().version_id.is_none());
    c.ok(DiscardDraft {
        draft_id: c.device_draft(&unit).draft_id.clone(),
    });
    assert_eq!(c.reject(old), stale().code);
    let old = c.model_freeze(true);
    c.w.disconnect(&c.page);
    let mut c = Client::connected(c.root, c.w);
    assert_eq!(c.reject(old), stale().code);
    c.freeze_model_version();
    let original = fs::read(&path).unwrap();
    other.place(Feed, 2., 3.);
    other.ok(other.model_freeze(true));
    assert_eq!(
        other.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    assert!(other.view.controls.dirty && other.layout().dirty);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn interrupted_version_freeze_never_publishes_a_partial_tree() {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        let base = env::current_dir().unwrap();
        assert_eq!(base, env::temp_dir().canonicalize().unwrap());
        let mut c = Client::library(PropertyPackageCacheRoot::persistent(base), "27.1");
        c.open_entry();
        c.place(Heater, 123., 55.);
        c.ok(c.model_freeze(true));
        if fault == "fail:after_manifest" {
            c.finish(Outcome::Accepted);
            assert!(c.library_view().recovery.is_some());
        } else {
            assert_eq!(
                c.finish(Outcome::Rejected).unwrap().code,
                "studio.case.storage"
            );
            assert!(c.view.controls.dirty);
        }
        assert!(fault.starts_with("fail:"));
        return;
    }
    for phase in [
        "backup_partial",
        "backup_ready",
        "body_ready",
        "frozen_ready",
        "layout_ready",
        "next_partial",
        "before_manifest",
        "after_manifest",
    ] {
        for mode in ["exit", "fail"] {
            let mut c = fresh();
            let path = c.create_blank("冻结中断");
            c.place(Feed, 51., 0.);
            c.save_managed();
            let root = c.root.clone();
            let base = root.path().canonicalize().unwrap();
            let previous = fs::read(&path).unwrap();
            drop(c);
            interruption::run_writer(&base, mode, &format!("{mode}:{phase}"));
            let mut c = Client::library(root, "27.2");
            c.open_entry();
            let committed = phase == "after_manifest";
            assert_eq!(
                c.model_versions().versions.len(),
                if committed { 2 } else { 1 }
            );
            if !committed {
                assert_eq!(fs::read(&path).unwrap(), previous);
                c.place(Heater, 123., 55.);
                c.freeze_model_version();
            }
            assert_eq!(c.model().units.len(), 2);
            assert_eq!(
                c.model_versions().versions[1].layout,
                VersionLayout::Available
            );
            assert_eq!(json(&path)["working"]["generation"], 2);
            let c = reopen(c);
            assert_eq!(c.model_versions().versions.len(), 2);
            assert_eq!(c.layout().positions.len(), 2);
        }
    }
}
