//! Listing may isolate only provably unreferenced entries in a locked library.
use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn fixture() -> (Client, PathBuf, PathBuf) {
    let mut c = fresh();
    c.create("C");
    c.heat("40");
    c.save_managed();
    let dir = index(&c.root, &c.library_view().active.as_ref().unwrap().case_id)
        .parent()
        .unwrap()
        .to_path_buf();
    let root = dir.parent().unwrap().to_owned();
    c.ok(CloseCase);
    assert!(c.view.close.is_none() && c.library_view().active.is_none());
    c.list();
    (c, root, dir)
}

fn residue(dir: &Path, prefix: &str, token: char) -> PathBuf {
    dir.join(format!(".{prefix}-{}", token.to_string().repeat(32)))
}

#[test]
fn second_reader_defers_maintenance_until_writer_releases_the_library() {
    let (mut c, root, dir) = fixture();
    let original = c.library_view().entries.clone();
    let lock = fs::File::open(&root).unwrap();
    lock.try_lock().unwrap();
    let next = residue(&dir, "next", '1');
    fs::write(&next, b"{").unwrap();
    let pending = residue(&root, "pending", '2');
    fs::create_dir(&pending).unwrap();
    c.list();
    assert_eq!(c.library_view().entries, original);
    assert!(c.library_view().recovery.as_ref().unwrap().contains("暂缓"));
    assert!(pending.is_dir() && next.is_file());
    assert!(!root.join(".recovery").exists());
    lock.unlock().unwrap();
    drop(lock);
    c.list();
    assert!(c.library_view().recovery.as_ref().unwrap().contains("2 项"));
    assert!(!next.exists() && !pending.exists());
    c.list();
    assert!(c.library_view().recovery.is_none());
    assert_eq!(c.library_view().entries, original);
    c.open_entry();
}

#[test]
fn missing_or_damaged_manifest_never_promotes_a_complete_candidate() {
    let (mut c, root, dir) = fixture();
    let next = residue(&dir, "next", 'f');
    let manifest = dir.join("case.json");
    let raw = fs::read(&manifest).unwrap();
    fs::rename(&manifest, &next).unwrap();
    for bytes in [None, Some("{")] {
        if let Some(text) = bytes {
            fs::write(&manifest, text).unwrap();
        }
        c.list();
        assert!(c.library_view().entries[0].preview_id.is_none());
        assert_eq!(fs::read(&next).unwrap(), raw);
        assert_eq!(manifest.exists(), bytes.is_some());
        assert!(!root.join(".recovery").exists());
    }
    fs::write(&manifest, &raw).unwrap();
    let head = dir.join(format!(
        "work-{}.rfproj.json",
        json(&manifest)["working"]["sha256"].as_str().unwrap()
    ));
    let body = fs::read(&head).unwrap();
    fs::write(&head, b"truncated").unwrap();
    c.list();
    assert!(c.library_view().entries[0].preview_id.is_none());
    assert_eq!(fs::read(&next).unwrap(), raw);
    fs::write(&head, &body).unwrap();
    c.list();
    assert!(!next.exists());
    assert_eq!(fs::read(&manifest).unwrap(), raw);
    assert_eq!(fs::read(&head).unwrap(), body);
    c.open_entry();
}

#[test]
fn suspicious_paths_and_foreign_files_remain_in_place() {
    let (mut c, root, dir) = fixture();
    let unknown = dir.join(".next-not-an-id");
    let outside = c.root.path().join("sentinel");
    let link = residue(&dir, "next", 'a');
    let hard = residue(&dir, "body", 'b');
    let protected = residue(&dir, "next", 'c');
    let bad = dir.join(format!("work-{}.rfproj.json", "d".repeat(64)));
    let bytes = b"not a project";
    let nonproject = dir.join(format!("work-{}.rfproj.json", rf_store::sha256_hex(bytes)));
    let pending = residue(&root, "pending", 'd');
    fs::create_dir(&pending).unwrap();
    let nested = pending.join("notes");
    let locked = residue(&root, "pending", 'e');
    fs::create_dir(&locked).unwrap();
    let alias = locked.join("case.json");
    symlink(&outside, &alias).unwrap();
    let files = [
        unknown,
        outside.clone(),
        protected.clone(),
        bad,
        nonproject,
        nested,
    ];
    for path in &files {
        fs::write(path, bytes).unwrap();
    }
    symlink(&outside, &link).unwrap();
    fs::hard_link(&outside, &hard).unwrap();
    fs::set_permissions(&protected, fs::Permissions::from_mode(0o400)).unwrap();
    c.list();
    assert!(
        c.library_view()
            .recovery
            .as_ref()
            .unwrap()
            .contains("无法安全隔离")
    );
    assert!(!root.join(".recovery").exists());
    for path in files {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert!(link.is_symlink() && hard.is_file() && alias.is_symlink());
    c.open_entry();
}

#[test]
fn archive_obstruction_is_visible_retryable_and_cannot_redirect_writes() {
    let (mut c, root, dir) = fixture();
    let scratch = residue(&dir, "body", '9');
    let archive = root.join(".recovery");
    let external = c.root.path().join("unrelated");
    fs::create_dir(&external).unwrap();
    fs::write(&scratch, b"partial").unwrap();
    symlink(&external, &archive).unwrap();
    c.list();
    assert!(
        c.library_view()
            .recovery
            .as_ref()
            .unwrap()
            .contains("无法安全隔离")
    );
    assert_eq!(fs::read(&scratch).unwrap(), b"partial");
    assert_eq!(fs::read_dir(&external).unwrap().count(), 0);
    fs::remove_file(&archive).unwrap();
    c.list();
    let batch = fs::read_dir(&archive)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let archived = batch.join(scratch.file_name().unwrap());
    assert_eq!(fs::read(&archived).unwrap(), b"partial");
    fs::write(&scratch, b"another").unwrap();
    c.list();
    assert_eq!(fs::read(&archived).unwrap(), b"partial");
    assert_eq!(fs::read_dir(&archive).unwrap().count(), 2);
    assert!(!scratch.exists());
}

#[test]
fn interrupted_recovery_resumes_without_moving_the_same_item_twice() {
    if std::env::var("RF_CASE_FAULT").as_deref() == Ok("exit:after_isolate") {
        let base = std::env::current_dir().unwrap();
        assert_eq!(base, std::env::temp_dir().canonicalize().unwrap());
        Client::library(PropertyPackageCacheRoot::persistent(base), "26.12.2");
        panic!("recovery failed to reach its first rename");
    }
    let (mut c, root, dir) = fixture();
    let entries = c.library_view().entries.clone();
    let paths = [residue(&dir, "body", 'a'), residue(&dir, "next", 'b')];
    for path in &paths {
        fs::write(path, path.file_name().unwrap().as_encoded_bytes()).unwrap();
    }
    interruption::run_writer(
        &c.root.path().canonicalize().unwrap(),
        "exit",
        "exit:after_isolate",
    );
    assert_eq!(paths.iter().filter(|p| p.exists()).count(), 1);
    c.list();
    assert!(c.library_view().recovery.as_ref().unwrap().contains("1 项"));
    c.list();
    assert_eq!(c.library_view().entries, entries);
    assert!(c.library_view().recovery.is_none());
    let batches: Vec<_> = fs::read_dir(root.join(".recovery"))
        .unwrap()
        .map(|b| b.unwrap().path())
        .collect();
    assert_eq!(batches.len(), 2);
    for path in paths {
        assert!(!path.exists());
        let name = path.file_name().unwrap();
        let matches: Vec<_> = batches
            .iter()
            .map(|b| b.join(name))
            .filter(|p| p.exists())
            .collect();
        assert_eq!(matches.len(), 1);
        assert_eq!(fs::read(&matches[0]).unwrap(), name.as_encoded_bytes());
    }
}
