use super::*;
use rf_ui::BuiltinUnitKind;
use serde_json::{Value, json};
use std::{
    env,
    os::unix::fs::{PermissionsExt, symlink},
    process,
    time::SystemTime,
};

const POINT: CanvasPoint = CanvasPoint {
    x: 386.5,
    y: -97.25,
};
const MOVED: CanvasPoint = CanvasPoint { x: -54., y: 619. };
const MANUAL: CanvasViewport = CanvasViewport {
    x: 0.,
    y: -22.,
    zoom: 1.5,
};

fn fixture() -> (PropertyPackageCacheRoot, Library, Prepared, PathBuf) {
    let root = PropertyPackageCacheRoot::temporary("layout-model").unwrap();
    let library = Library::grant(&root.path().canonicalize().unwrap(), "26.12").unwrap();
    let mut p = library.clone().create_blank("布局测试").unwrap();
    assert!(!p.activate().unwrap());
    let id = p
        .app
        .create_builtin_unit(BuiltinUnitKind::Feed, SystemTime::now())
        .unwrap()
        .unit_id;
    assert_eq!(id.as_str(), "feed-1");
    let layout = p.managed.layout.as_mut().unwrap();
    layout.positions.insert(id.to_string(), POINT);
    layout.viewport = Some(MANUAL);
    layout.refresh_dirty();
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    let record = p.managed.current().unwrap().record;
    let file = path(&library.root.case(&record.case_id), &record);
    (root, library, p, file)
}

fn open(library: &Library) -> Prepared {
    let entry = &library.list().unwrap().entries[0];
    let mut p = library
        .clone()
        .open(&entry.case_id, entry.preview_id.as_ref().unwrap())
        .unwrap();
    assert!(p.activate().unwrap());
    p
}

fn move_symbol(p: &mut Prepared, position: CanvasPoint) {
    let layout = p.managed.layout.as_mut().unwrap();
    *layout.positions.get_mut("feed-1").unwrap() = position;
    layout.refresh_dirty();
}

#[test]
fn layout_save_replaces_only_the_sidecar_and_excludes_removed_ids() {
    let (_root, library, mut p, file) = fixture();
    let dir = file.parent().unwrap();
    let raw = checked_read(&dir.join(INDEX)).unwrap();
    let before = p.managed.entry.clone();
    let doc = p.managed.current().unwrap().record.target(dir);
    let original = identity(&doc, false);
    let prior = identity(&file, false);
    move_symbol(&mut p, MOVED);
    assert!(p.managed.layout.as_ref().unwrap().dirty);
    move_symbol(&mut p, POINT);
    assert!(!p.managed.layout.as_ref().unwrap().dirty);
    assert!(p.managed.save(&mut p.app, &p.copy, None).is_err());
    move_symbol(&mut p, MOVED);
    p.managed.layout.as_mut().unwrap().viewport = None;
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    assert_eq!(p.managed.entry, before);
    assert_eq!(checked_read(&dir.join(INDEX)).unwrap(), raw);
    assert_eq!(identity(&doc, false), original);
    assert_ne!(identity(&file, false), prior);
    let mut reopened = open(&library);
    let layout = reopened.managed.layout.as_ref().unwrap();
    assert_eq!(layout.positions["feed-1"], MOVED);
    assert_eq!(layout.viewport, None);
    assert!(layout.warning.is_none() && !layout.dirty);

    reopened
        .app
        .delete_unit_with_plan(&"feed-1".into(), SystemTime::now())
        .unwrap();
    reopened
        .managed
        .save(&mut reopened.app, &reopened.copy, None)
        .unwrap();
    assert!(!file.exists());
    let mut cold = open(&library);
    assert!(cold.managed.layout.as_ref().unwrap().positions.is_empty());
    let new = cold
        .app
        .create_builtin_unit(BuiltinUnitKind::Feed, SystemTime::now())
        .unwrap();
    assert_eq!(new.unit_id.as_str(), "feed-1");
    cold.managed.save(&mut cold.app, &cold.copy, None).unwrap();
    let current = open(&library);
    assert_ne!(current.managed.layout.unwrap().positions["feed-1"], MOVED);
}

#[test]
fn malformed_and_foreign_layouts_fall_back_without_mutating_the_original() {
    let (_root, library, _p, file) = fixture();
    let original = checked_read(&file).unwrap();
    let value: Value = serde_json::from_slice(&original).unwrap();
    for (pointer, replacement) in [
        ("/kind", json!("foreign")),
        ("/schemaVersion", json!(2)),
        ("/documentId", json!(record::new_id().unwrap())),
        ("/caseId", json!(record::new_id().unwrap())),
        ("/generation", json!(0)),
        ("/projectSha256", json!("0".repeat(64))),
        ("/positions/feed-1", json!({"x": 8, "y": 0, "z": 1})),
        ("/positions/feed-1", json!([1, 2])),
        ("/positions/feed-1/x", json!(1_000_001)),
        ("/viewport", json!([0, 0, 1])),
        ("/viewport/zoom", json!(0)),
        ("/viewport/zoom", json!(3.5)),
    ] {
        let mut bad = value.clone();
        *bad.pointer_mut(pointer).unwrap() = replacement;
        let bytes = serde_json::to_vec(&bad).unwrap();
        fs::write(&file, &bytes).unwrap();
        let p = open(&library);
        let layout = p.managed.layout.unwrap();
        assert!(layout.warning.is_some() && !layout.dirty, "{pointer}");
        assert_ne!(layout.positions["feed-1"], POINT);
        assert_eq!(layout.viewport, None);
        assert_eq!(checked_read(&file).unwrap(), bytes);
    }
    let duplicate = String::from_utf8(original)
        .unwrap()
        .replacen('{', r#"{"generation":1,"#, 1);
    fs::write(&file, &duplicate).unwrap();
    let mut p = open(&library);
    assert!(p.managed.layout.as_ref().unwrap().warning.is_some());
    move_symbol(&mut p, MOVED);
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    let repaired = open(&library).managed.layout.unwrap();
    assert!(repaired.warning.is_none());
    assert_eq!(repaired.positions["feed-1"], MOVED);
    let backup = fs::read_dir(file.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("layout-backup-")
        })
        .unwrap();
    assert_eq!(checked_read(&backup).unwrap(), duplicate.as_bytes());
}

#[test]
fn recovery_cannot_claim_a_layout_with_unproven_ownership() {
    let (_root, library, p, file) = fixture();
    let read = p.managed.current().unwrap();
    let current = checked_read(&file).unwrap();
    let mut candidate: Value = serde_json::from_slice(&current).unwrap();
    let generation = read.record.working.generation + 1;
    candidate["generation"] = json!(generation);
    let path = file.with_file_name(format!(
        "layout-{generation}-{}.json",
        read.record.working.sha256
    ));
    for (field, value) in [
        ("positions", json!({"valve-1": POINT})),
        ("documentId", json!(record::new_id().unwrap())),
    ] {
        let mut other = candidate.clone();
        other[field] = value;
        let bytes = serde_json::to_vec(&other).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(library.list().unwrap().recovery.is_some());
        assert_eq!(checked_read(&path).unwrap(), bytes);
    }
    fs::write(&path, serde_json::to_vec(&candidate).unwrap()).unwrap();
    assert!(library.list().unwrap().recovery.is_some());
    assert!(!path.exists());
    assert_eq!(checked_read(&file).unwrap(), current);
    assert!(library.list().unwrap().recovery.is_none());
}

#[test]
fn missing_layout_preserves_input_and_checks_absence_before_replacement() {
    let (_root, library, _p, file) = fixture();
    let bytes = checked_read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    let mut p = open(&library);
    let layout = p.managed.layout.as_ref().unwrap();
    assert!(layout.warning.is_some() && !layout.dirty);
    assert_eq!(
        layout.positions,
        open(&library).managed.layout.unwrap().positions
    );
    assert!(!file.exists());
    move_symbol(&mut p, MOVED);
    fs::write(&file, &bytes).unwrap();
    assert_eq!(
        p.managed.save(&mut p.app, &p.copy, None).unwrap_err().code,
        "studio.case.layout_changed"
    );
    assert_eq!(checked_read(&file).unwrap(), bytes);
}

#[test]
fn stale_layout_cannot_publish_either_kind_of_save() {
    let (_root, library, mut p, file) = fixture();
    let mut concurrent = open(&library);
    let pending = &p.managed.entry;
    let mut preparing = library
        .clone()
        .open(&pending.case_id, pending.preview_id.as_ref().unwrap())
        .unwrap();
    move_symbol(&mut p, MOVED);
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    let bytes = checked_read(&file).unwrap();
    assert!(preparing.activate().is_err());
    move_symbol(&mut concurrent, CanvasPoint { x: 8., y: 4. });
    for add in [false, true] {
        if add {
            concurrent
                .app
                .create_builtin_unit(BuiltinUnitKind::Valve, SystemTime::now())
                .unwrap();
        }
        assert_eq!(
            concurrent
                .managed
                .save(&mut concurrent.app, &concurrent.copy, None)
                .unwrap_err()
                .code,
            "studio.case.layout_changed"
        );
        assert_eq!(checked_read(&file).unwrap(), bytes);
        assert!(concurrent.managed.layout.as_ref().unwrap().dirty);
        assert_eq!(library.list().unwrap().entries[0], p.managed.entry);
    }
}

#[test]
fn read_only_and_linked_files_do_not_become_writable_targets() {
    let (_root, library, _p, file) = fixture();
    let other = file.with_file_name("unrelated");
    let bytes = checked_read(&file).unwrap();
    fs::rename(&file, &other).unwrap();
    for mode in ["symlink", "hardlink", "readonly"] {
        match mode {
            "symlink" => symlink(&other, &file).unwrap(),
            "hardlink" => fs::hard_link(&other, &file).unwrap(),
            _ => {
                fs::write(&file, &bytes).unwrap();
                fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
            }
        }
        let mut p = open(&library);
        move_symbol(&mut p, MOVED);
        assert!(p.managed.save(&mut p.app, &p.copy, None).is_err());
        assert_eq!(fs::read(&other).unwrap(), bytes);
        assert_eq!(fs::read(&file).unwrap(), bytes);
        fs::remove_file(&file).unwrap();
    }
}

fn interrupt_child(fault: &str) {
    let dir = env::current_dir().unwrap();
    assert_eq!(dir, env::temp_dir().canonicalize().unwrap());
    let library = Library::grant(&dir, "26.12").unwrap();
    let mut c = open(&library);
    move_symbol(&mut c, MOVED);
    let saved = c.managed.save(&mut c.app, &c.copy, None);
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
    let committed = fault.ends_with("after_layout");
    if committed {
        saved.unwrap();
        assert!(c.managed.warning.is_some());
    } else {
        assert_eq!(saved.unwrap_err().code, "studio.case.storage");
        assert!(c.managed.warning.is_none());
    }
    assert_eq!(c.managed.layout.unwrap().dirty, !committed);
}

#[test]
fn layout_only_interruptions_preserve_project_and_never_promote_scratch() {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        return interrupt_child(&fault);
    }
    for phase in ["layout_partial", "before_layout", "after_layout"] {
        for mode in ["fail", "exit"] {
            let (root, library, p, file) = fixture();
            let dir = file.parent().unwrap();
            let read = p.managed.current().unwrap();
            let raw = checked_read(&dir.join(INDEX)).unwrap();
            let original = checked_read(&file).unwrap();
            let base = root.path().canonicalize().unwrap();
            drop(p);
            let output = process::Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .current_dir(&base)
                .env("TMPDIR", &base)
                .env("RF_CASE_FAULT", format!("{mode}:{phase}"))
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(if mode == "exit" { 86 } else { 0 }),
                "{output:?}"
            );
            let committed = phase == "after_layout";
            let listing = library.list().unwrap();
            assert_eq!(listing.recovery.is_some(), !committed);
            assert_eq!(listing.entries, std::slice::from_ref(&read.entry));
            assert_eq!(checked_read(&dir.join(INDEX)).unwrap(), raw);
            assert_eq!(checked_read(&read.record.target(dir)).unwrap(), read.bytes);
            assert_eq!(original == checked_read(&file).unwrap(), !committed);
            assert!(library.list().unwrap().recovery.is_none());
            let mut cold = open(&library);
            assert_eq!(
                cold.managed.layout.as_ref().unwrap().positions["feed-1"],
                if committed { MOVED } else { POINT }
            );
            if !committed {
                move_symbol(&mut cold, MOVED);
                cold.managed.save(&mut cold.app, &cold.copy, None).unwrap();
                assert_eq!(cold.managed.entry, read.entry);
            }
        }
    }
}
