use super::*;
use crate::PropertyPackageCacheRoot;
use std::os::unix::fs::symlink;

fn originals() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/automation/pr76-v17-synthetic")
        .canonicalize()
        .unwrap()
}

fn copy() -> PropertyPackageCacheRoot {
    let root = PropertyPackageCacheRoot::temporary("pr76-sample").unwrap();
    for name in [PROJECT, MANIFEST, PAYLOAD] {
        fs::copy(originals().join(name), root.path().join(name)).unwrap();
    }
    root
}

fn files(root: &Path) -> Files {
    Files {
        manifest: root.join(MANIFEST),
        payload: root.join(PAYLOAD),
    }
}

#[test]
fn only_an_independent_copy_of_the_initial_project_can_open() {
    assert!(SampleCopy::open(&originals()).is_err());
    let root = copy();
    let path = root.path().join(PROJECT);
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b' ');
    fs::write(&path, bytes).unwrap();
    let error = SampleCopy::open(root.path()).unwrap_err();
    assert_eq!(error.code, "studio.pr76.sample_mismatch");
    assert!(!error.message.contains(&root.path().display().to_string()));
}

#[test]
fn a_linked_root_or_linked_file_cannot_authorize_access() {
    let root = copy();
    let owner = PropertyPackageCacheRoot::temporary("pr76-links").unwrap();
    let alias = owner.path().join("alias");
    symlink(root.path(), &alias).unwrap();
    assert!(SampleCopy::open(&alias).is_err());
    for name in [PROJECT, MANIFEST, PAYLOAD] {
        let target = root.path().join(name);
        let original = owner.path().join(name);
        fs::rename(&target, &original).unwrap();
        symlink(&original, &target).unwrap();
        assert!(SampleCopy::open(root.path()).is_err());
        fs::remove_file(&target).unwrap();
        fs::hard_link(&original, &target).unwrap();
        assert!(SampleCopy::open(root.path()).is_err());
        fs::remove_file(&original).unwrap();
        assert!(SampleCopy::open(root.path()).is_ok());
    }
}

#[test]
fn the_package_pair_must_be_selected_in_this_copy_and_rechecked() {
    let root = copy();
    let (copy, _) = SampleCopy::open(root.path()).unwrap();
    let files_here = files(root.path());
    let package = copy.package(files_here.clone()).unwrap();
    assert_eq!(package.identity().fingerprint(), PAYLOAD_FINGERPRINT);
    assert!(copy.package(files(&originals())).is_err());
    let mut swapped = files_here.clone();
    std::mem::swap(&mut swapped.manifest, &mut swapped.payload);
    assert!(copy.package(swapped).is_err());
    fs::write(&files_here.payload, b"{}").unwrap();
    let error = copy.package(files_here.clone()).unwrap_err();
    assert!(error.code.starts_with("property_package."));
    assert!(!error.message.contains(&root.path().display().to_string()));
    fs::rename(&files_here.payload, root.path().join("old")).unwrap();
    fs::copy(originals().join(PAYLOAD), &files_here.payload).unwrap();
    assert!(copy.check_package_files().is_err());
    assert!(copy.package(files_here).is_err());
}

#[test]
fn saves_follow_our_own_staged_replacements_but_never_a_different_session_or_target() {
    let root = copy();
    let (copy, mut app) = SampleCopy::open(root.path()).unwrap();
    let (_, mut another) = SampleCopy::open(root.path()).unwrap();
    assert!(copy.save(&mut another).is_err());
    let cloned = copy.clone();
    for handle in [copy, cloned] {
        let digest = handle.save(&mut app).unwrap();
        let bytes = fs::read(root.path().join(PROJECT)).unwrap();
        assert_eq!(digest, rf_store::sha256_hex(&bytes));
        assert_eq!(app.workspace.last_saved_file_sha256, Some(digest));
        for name in [MANIFEST, PAYLOAD] {
            let path = root.path().join(name);
            let mut redirected = app.clone();
            redirected.workspace.document_path = Some(path.clone());
            assert!(handle.save(&mut redirected).is_err());
            assert_eq!(
                fs::read(path).unwrap(),
                fs::read(originals().join(name)).unwrap()
            );
        }
    }
}

#[test]
fn altered_deleted_and_replaced_targets_do_not_advance_the_saved_checkpoint() {
    let root = copy();
    let path = root.path().join(PROJECT);
    let (copy, mut app) = SampleCopy::open(root.path()).unwrap();
    let before = app.workspace.project_departure_checkpoint();
    fs::write(&path, b"damaged").unwrap();
    assert_eq!(
        copy.save(&mut app).unwrap_err().code,
        "store.project.save_target_changed"
    );
    assert_eq!(fs::read(&path).unwrap(), b"damaged");
    fs::rename(&path, root.path().join("old")).unwrap();
    assert_eq!(
        copy.save(&mut app).unwrap_err().code,
        "store.project.save_target_changed"
    );
    assert!(!path.exists());
    fs::copy(originals().join(PROJECT), &path).unwrap();
    assert_eq!(
        copy.save(&mut app).unwrap_err().code,
        "store.project.save_target_changed"
    );
    assert_eq!(before, app.workspace.project_departure_checkpoint());
}

#[test]
fn replacing_the_entire_directory_revokes_every_path() {
    let root = copy();
    let (copy, mut app) = SampleCopy::open(root.path()).unwrap();
    let holder = PropertyPackageCacheRoot::temporary("pr76-replaced").unwrap();
    let old = holder.path().join("previous");
    fs::rename(root.path(), &old).unwrap();
    fs::create_dir(root.path()).unwrap();
    for name in [PROJECT, MANIFEST, PAYLOAD] {
        fs::rename(old.join(name), root.path().join(name)).unwrap();
    }
    assert!(copy.check_package_files().is_err());
    assert!(copy.save(&mut app).is_err());
}
