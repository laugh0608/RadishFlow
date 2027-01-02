mod authoring;
mod basis;
mod canvas;
mod equipment;
mod model_history;
mod profiles;
mod topology;
use super::*;
use serde_json::Value;

impl Client {
    fn library(root: PropertyPackageCacheRoot, software: &str) -> Self {
        let base = root.path().canonicalize().unwrap();
        let w = Workbench::with_library(base, software).unwrap();
        let mut c = Self::connected(root, w);
        assert!(!c.library_view().loaded);
        c.list();
        c
    }

    fn library_view(&self) -> &LibraryView {
        self.view.library.as_ref().unwrap()
    }
    fn list(&mut self) {
        self.ok(ListCases);
        self.finish(Outcome::Accepted);
        assert!(self.library_view().loaded && self.view.graph.is_none());
    }
    fn create(&mut self, name: &str) {
        self.ok(CreateCase { name: name.into() });
        self.finish(Outcome::Accepted);
        assert!(self.library_view().active.is_some());
        assert_eq!(self.view.controls.mode, RunMode::Review);
        assert!(!self.view.controls.dirty);
    }
    fn open_entry(&mut self) {
        self.ok(open(&self.library_view().entries[0]));
        self.finish(Outcome::Accepted);
        assert!(self.view.controls.reviewing_saved);
        assert_eq!(self.view.controls.mode, RunMode::Paused);
        assert!(self.view.result.is_none() && self.view.package.bound.is_none());
        assert!(self.view.controls.history_id.is_none());
    }
    fn leave(&mut self, choice: CloseChoice) -> Outcome {
        self.ok(CloseCase);
        let close = self.view.close.as_ref().unwrap();
        assert!(close.return_to_library);
        let command = ResolveClose {
            close_id: close.close_id.clone(),
            choice,
        };
        if choice == CloseChoice::Return {
            self.send(command, Outcome::Cancelled);
            Outcome::Cancelled
        } else {
            self.ok(command);
            Outcome::Accepted
        }
    }
    fn save_managed(&mut self) {
        self.ok(SaveCopy {
            save_id: self.view.controls.save_id.clone().unwrap(),
        });
        self.finish(Outcome::Accepted);
        assert!(!self.view.controls.dirty);
    }
}

fn open(entry: &CaseEntry) -> Command {
    OpenCase {
        case_id: entry.case_id.clone(),
        preview_id: entry.preview_id.clone().unwrap(),
    }
}

fn index(root: &PropertyPackageCacheRoot, id: &str) -> PathBuf {
    root.path()
        .join("cases")
        .join(format!("case-{id}"))
        .join("case.json")
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn fresh() -> Client {
    Client::library(
        PropertyPackageCacheRoot::temporary("cases").unwrap(),
        "26.12.2",
    )
}

#[test]
fn v0_first_save_restart_and_manual_resume_across_software_versions() {
    let mut c = fresh();
    assert!(c.library_view().entries.is_empty());
    assert_eq!(c.reject(OpenSampleCopy), busy().code);
    c.create("  方案一  ");
    let entry = c.library_view().active.clone().unwrap();
    assert_eq!(entry.name, "方案一");
    assert_eq!(entry.generation, 0);
    assert!(!entry.differs_from_v0);
    let index = index(&c.root, &entry.case_id);
    let initial = json(&index);
    assert_ne!(initial["v0"]["snapshotId"], initial["caseId"]);
    let v0 = index.with_file_name("v0.rfproj.json");
    let original = fs::read(&v0).unwrap();
    c.save_managed();
    assert!(!c.library_view().active.as_ref().unwrap().differs_from_v0);
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.heat("40");
    c.settle();
    let before = c.readings(5.071318);
    c.save_managed();
    assert_eq!(before, c.readings(5.071318));
    let active = c.library_view().active.as_ref().unwrap();
    assert!(active.differs_from_v0);
    assert_eq!(active.generation, 2);
    let raw = fs::read(&index).unwrap();
    c.ok(CloseCase);
    assert!(!c.w.is_closed());
    assert!(c.view.graph.is_none() && c.view.result.is_none());
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.11.1");
    assert_eq!(c.library_view().entries.len(), 1);
    let listed = &c.library_view().entries[0];
    assert_eq!(listed.case_id, entry.case_id);
    assert_eq!(
        listed
            .checks
            .iter()
            .filter(|r| r.status == CheckStatus::Notice)
            .count(),
        2
    );
    c.open_entry();
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    assert!(c.view.result.is_none() && c.view.controls.can_resume);
    c.ok(ResumeAuto);
    c.settle();
    assert_ne!(before, c.readings(5.071318));
    assert_eq!(fs::read(&index).unwrap(), raw);
    c.heat("35");
    c.settle();
    c.leave(CloseChoice::Save);
    c.finish(Outcome::Accepted);
    assert!(c.view.graph.is_none() && !c.w.is_closed());
    let saved = json(&index);
    assert_eq!(saved["v0"], initial["v0"]);
    assert_eq!(fs::read(v0).unwrap(), original);
    assert_eq!(saved["working"]["generation"], 3);
    assert_eq!(saved["softwareVersion"], "26.12.2");
    assert_eq!(saved["working"]["lastSavedWithVersion"], "26.11.1");
    c.list();
    c.open_entry();
    assert_eq!(
        c.view.controls.saved_sha256.unwrap(),
        saved["working"]["sha256"]
    );
}

#[test]
fn invalid_names_revoked_create_duplicate_and_independent_identity() {
    let mut c = fresh();
    for name in ["", "  ", "../case", "abc\\c", "x\ny", &"长".repeat(61)] {
        c.ok(CreateCase { name: name.into() });
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.name"
        );
    }
    c.ok(CreateCase { name: "C".into() });
    c.reattach();
    c.finish(Outcome::Cancelled);
    assert_eq!(
        fs::read_dir(c.root.path().join("cases")).unwrap().count(),
        0
    );
    c.create("C");
    let id = c.library_view().active.clone().unwrap().case_id;
    c.ok(CloseCase);
    c.ok(CreateCase { name: " c ".into() });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.duplicate"
    );
    c.create("C2");
    assert_ne!(id, c.library_view().active.as_ref().unwrap().case_id);
    c.ok(CloseCase);
    c.list();
    assert_eq!(c.library_view().entries.len(), 2);
    assert_eq!(
        c.reject(OpenCase {
            case_id: "../C".into(),
            preview_id: "0".into()
        }),
        stale().code
    );
}

#[test]
fn pending_drafts_dirty_close_return_discard_and_native_exit_are_distinct() {
    let mut c = fresh();
    c.create("试算");
    c.update(Heat, "-");
    c.ok(CloseCase);
    let close = c.view.close.as_ref().unwrap();
    assert!(!close.can_save);
    let close_id = close.close_id.clone();
    assert_eq!(
        c.reject(ResolveClose {
            close_id: close_id.clone(),
            choice: CloseChoice::Save
        }),
        "studio.workbench.close_drafts"
    );
    c.send(
        ResolveClose {
            close_id,
            choice: CloseChoice::Return,
        },
        Outcome::Cancelled,
    );
    assert_eq!(c.view.controls.pending_drafts, 1);
    c.leave(CloseChoice::Discard);
    c.list();
    c.open_entry();
    c.heat("40");
    c.leave(CloseChoice::Return);
    assert!(c.view.controls.dirty);
    c.leave(CloseChoice::Discard);
    c.list();
    assert_eq!(c.library_view().entries[0].generation, 0);
    let close_id = c.close();
    assert!(!c.view.close.as_ref().unwrap().return_to_library);
    c.ok(ResolveClose {
        close_id,
        choice: CloseChoice::Discard,
    });
    assert!(c.w.is_closed());
}

#[test]
fn optimistic_open_and_save_refuse_stale_preview_and_other_writer() {
    let mut first = fresh();
    first.create("共享");
    let mut second = Client::library(first.root.clone(), "26.12.4");
    let mut stale_list = Client::library(first.root.clone(), "26.12.2");
    second.open_entry();
    let path = index(
        &first.root,
        &second.library_view().active.clone().unwrap().case_id,
    );
    first.save_managed();
    let current = fs::read(&path).unwrap();
    stale_list.ok(open(&stale_list.library_view().entries[0]));
    assert_eq!(
        stale_list.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    second.heat("40");
    second.leave(CloseChoice::Save);
    assert_eq!(
        second.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    assert!(second.view.controls.dirty && second.view.close.is_none());
    assert_eq!(fs::read(path).unwrap(), current);
}

#[test]
fn broken_record_package_mismatch_and_links_are_isolated_and_never_repaired() {
    let mut c = fresh();
    c.create("正常");
    c.ok(CloseCase);
    c.create("缺包");
    let path = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id);
    c.ok(CloseCase);
    let mut changed = json(&path);
    changed["requirements"]["payloadFingerprint"] = json!("changed");
    fs::write(&path, changed.to_string()).unwrap();
    c.list();
    assert_eq!(
        c.library_view()
            .entries
            .iter()
            .filter(|e| e.preview_id.is_some())
            .count(),
        1
    );
    let bad = c
        .library_view()
        .entries
        .iter()
        .find(|e| e.name == "缺包")
        .unwrap();
    assert!(
        bad.checks
            .iter()
            .any(|r| r.status == CheckStatus::Blocked && r.detail.contains("指纹"))
    );
    assert!(bad.checks.iter().any(|r| r.status == CheckStatus::Unknown));
    assert_eq!(json(&path), changed);
    for body in ["{", "{}", r#"{"schemaVersion":1,"schemaVersion":2}"#] {
        fs::write(&path, body).unwrap();
        c.list();
        assert!(
            c.library_view()
                .entries
                .last()
                .unwrap()
                .preview_id
                .is_none()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
    }
    let other = path.with_file_name("other");
    fs::rename(&path, &other).unwrap();
    std::os::unix::fs::symlink(&other, &path).unwrap();
    c.list();
    assert!(
        c.library_view()
            .entries
            .last()
            .unwrap()
            .preview_id
            .is_none()
    );
    assert_eq!(c.library_view().entries.len(), 2);
}

#[test]
fn writer_lock_and_pending_bytes_are_checked_before_publishing_v0() {
    let mut c = fresh();
    let base = c.root.path().join("cases");
    let other = fs::File::open(&base).unwrap();
    other.try_lock().unwrap();
    c.ok(CreateCase {
        name: "锁定".into(),
    });
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.locked"
    );
    other.unlock().unwrap();
    drop(other);
    c.ok(CreateCase {
        name: "待确认".into(),
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let pending = fs::read_dir(&base).unwrap().next().unwrap().unwrap().path();
    assert!(
        pending
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with(".pending-")
    );
    fs::write(pending.join("v0.rfproj.json"), b"damaged").unwrap();
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.changed"
    );
    c.list();
    assert!(c.library_view().entries.is_empty());
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn broken_head_or_v0_blocks_writes_and_lost_root_requires_refresh() {
    let mut c = fresh();
    c.create("方案");
    c.save_managed();
    let path = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id);
    let raw = fs::read(&path).unwrap();
    let record = json(&path);
    let work = path.with_file_name(format!(
        "work-{}.rfproj.json",
        record["working"]["sha256"].as_str().unwrap()
    ));
    c.heat("40");
    for file in [work, path.with_file_name("v0.rfproj.json")] {
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, b"changed").unwrap();
        c.ok(SaveCopy {
            save_id: c.view.controls.save_id.clone().unwrap(),
        });
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.changed"
        );
        assert_eq!(fs::read(&path).unwrap(), raw);
        assert!(c.view.controls.dirty);
        fs::write(&file, bytes).unwrap();
    }
    c.save_managed();
    c.ok(CloseCase);
    c.list();
    let root = c.root.path().join("cases");
    let moved = c.root.path().join("moved");
    fs::rename(&root, &moved).unwrap();
    c.ok(ListCases);
    c.finish(Outcome::Rejected);
    assert!(!c.library_view().loaded);
    fs::rename(moved, root).unwrap();
    c.list();
    c.open_entry();
    assert_eq!(c.library_view().active.as_ref().unwrap().generation, 2);
}

#[test]
fn read_only_manifest_directory_or_head_can_only_be_previewed() {
    use std::os::unix::fs::PermissionsExt;
    let mut c = fresh();
    c.create("只读");
    c.save_managed();
    let path = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id);
    let raw = fs::read(&path).unwrap();
    let head =
        c.w.project
            .as_ref()
            .unwrap()
            .app
            .workspace
            .document_path
            .clone()
            .unwrap();
    c.heat("40");
    let mut other = Client::library(c.root.clone(), "26.12.4");
    for file in [&path, path.parent().unwrap(), &head] {
        let permission = fs::metadata(file).unwrap().permissions();
        fs::set_permissions(file, fs::Permissions::from_mode(permission.mode() & !0o222)).unwrap();
        other.list();
        let item = &other.library_view().entries[0];
        assert!(item.preview_id.is_none());
        assert!(
            item.checks
                .iter()
                .any(|c| c.status == CheckStatus::Blocked && c.detail.contains("只读"))
        );
        c.ok(SaveCopy {
            save_id: c.view.controls.save_id.clone().unwrap(),
        });
        c.finish(Outcome::Rejected);
        assert!(c.view.controls.dirty);
        assert_eq!(fs::read(&path).unwrap(), raw);
        fs::set_permissions(file, permission).unwrap();
    }
    other.list();
    other.open_entry();
    c.save_managed();
}

mod delivery;
mod feed;
mod fork;
mod history;
mod interruption;
mod recovery;

mod modeling;
