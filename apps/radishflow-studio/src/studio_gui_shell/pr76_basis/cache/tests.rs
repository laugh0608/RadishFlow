use super::*;
use radishflow_studio::PropertyPackageCacheRoot;

fn setup() -> (PropertyPackageCacheRoot, Cache, PathBuf) {
    let root = PropertyPackageCacheRoot::temporary("pr76-records").unwrap();
    let cache = Cache::new(&root.path().join("preferences.json"));
    let project = root.path().join("工程.rfproj.json");
    assert!(
        cache
            .record_path(&project)
            .unwrap()
            .starts_with(root.path())
    );
    (root, cache, project)
}

#[test]
fn load_and_forget_do_not_create_files_and_save_as_preserves_prior_record() {
    let (root, cache, a) = setup();
    let b = root.path().join("副本.rfproj.json");
    assert_eq!(cache.read::<String>(&a).unwrap(), None);
    cache.forget(&a).unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    cache.write(&a, &"first").unwrap();
    cache.write(&b, &"copy").unwrap();
    cache.write(&a, &"second").unwrap();
    let reopened = Cache::new(&root.path().join("preferences.json"));
    assert_eq!(
        reopened.read::<String>(&a).unwrap().as_deref(),
        Some("second")
    );
    assert_eq!(
        reopened.read::<String>(&b).unwrap().as_deref(),
        Some("copy")
    );
    reopened.forget(&b).unwrap();
    reopened.forget(&b).unwrap();
    assert_eq!(cache.read::<String>(&b).unwrap(), None);
    assert_eq!(cache.read::<String>(&a).unwrap().as_deref(), Some("second"));
    assert!(!root.path().join("preferences.json").exists());
    assert!(!a.exists());
    assert!(!b.exists());
}

#[test]
fn editing_or_copying_a_record_never_restores_it_into_another_profile_or_project() {
    let (root, cache, a) = setup();
    let other = Cache::new(&root.path().join("different.json"));
    let b = root.path().join("other.rfproj.json");
    cache.write(&a, &"confirmed").unwrap();
    assert_eq!(other.read::<String>(&a).unwrap(), None);
    assert_eq!(cache.read::<String>(&b).unwrap(), None);
    other.write(&a, &"separate").unwrap();
    let file = cache.record_path(&a).unwrap();
    fs::copy(&file, other.record_path(&a).unwrap()).unwrap();
    assert!(other.read::<String>(&a).is_err());
    fs::copy(&file, cache.record_path(&b).unwrap()).unwrap();
    assert!(cache.read::<String>(&b).is_err());

    let text = fs::read_to_string(&file).unwrap();
    for corrupt in [
        "{".to_owned(),
        text.replace("confirmed", "different"),
        text.replace("\"version\":1", "\"version\":2"),
        text.replacen('{', "{\"version\":1,", 1),
    ] {
        fs::write(&file, corrupt).unwrap();
        assert!(cache.read::<String>(&a).is_err());
    }
    cache.forget(&a).unwrap();
    assert!(!file.exists());
}

#[test]
fn copied_profile_at_same_path_loses_local_identity_but_can_be_forgotten() {
    let (_root, cache, project) = setup();
    cache.write(&project, &"confirmed").unwrap();
    let file = cache.record_path(&project).unwrap();
    let profile = file.parent().unwrap();
    let archived = profile.with_file_name("old-profile");
    fs::rename(profile, &archived).unwrap();
    fs::create_dir(profile).unwrap();
    fs::copy(archived.join(file.file_name().unwrap()), &file).unwrap();
    assert!(cache.read::<String>(&project).is_err());
    cache.forget(&project).unwrap();
    assert!(!file.exists());
    assert!(cache.write(Path::new("relative"), &"sample").is_err());
}

#[test]
fn unusable_destination_does_not_replace_its_existing_contents() {
    let (_root, cache, project) = setup();
    let file = cache.record_path(&project).unwrap();
    fs::create_dir_all(&file).unwrap();
    let marker = file.join("marker");
    fs::write(&marker, "retained").unwrap();
    assert!(cache.write(&project, &"new").is_err());
    assert!(cache.read::<String>(&project).is_err());
    assert!(cache.forget(&project).is_err());
    assert_eq!(fs::read_to_string(marker).unwrap(), "retained");
}

#[cfg(unix)]
#[test]
fn symlinked_record_and_profile_do_not_redirect_io() {
    use std::os::unix::fs::symlink;
    let (root, cache, project) = setup();
    let file = cache.record_path(&project).unwrap();
    let profile = file.parent().unwrap();
    let target = root.path().join("unrelated");
    fs::create_dir_all(profile).unwrap();
    fs::write(&target, "unrelated").unwrap();
    symlink(&target, &file).unwrap();
    assert!(cache.read::<String>(&project).is_err());
    assert!(cache.write(&project, &"new").is_err());
    cache.forget(&project).unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), "unrelated");

    let original = profile.with_file_name("untouched");
    cache.write(&project, &"confirmed").unwrap();
    fs::rename(profile, &original).unwrap();
    symlink(&original, profile).unwrap();
    assert!(cache.write(&project, &"new").is_err());
    assert!(cache.read::<String>(&project).is_err());
    assert!(cache.forget(&project).is_err());
    assert!(original.join(file.file_name().unwrap()).is_file());
}
