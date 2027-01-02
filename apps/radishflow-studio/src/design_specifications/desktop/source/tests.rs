use super::*;
use crate::{
    design_specifications::{
        Field, Reason,
        tests::{configured, example, host},
    },
    test_support::{
        OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID as ID,
        write_official_binary_hydrocarbon_cached_package,
    },
};
use rf_store::{StoredCredentialReference, write_auth_cache_index};
use std::time::{Duration, UNIX_EPOCH};

fn cache() -> (PropertyPackageCacheRoot, StoredAuthCacheIndex) {
    let root = PropertyPackageCacheRoot::temporary("design-source").unwrap();
    let mut index = StoredAuthCacheIndex::new(
        "https://design.invalid",
        "local-subject",
        StoredCredentialReference::new("studio", "test"),
    );
    write_official_binary_hydrocarbon_cached_package(
        root.path(),
        &mut index,
        ID,
        UNIX_EPOCH + Duration::from_secs(60),
        None,
    );
    write_auth_cache_index(index.index_path_under(root.path()), &index).unwrap();
    (root, index)
}

#[test]
fn same_source_can_be_rebound_but_never_reuses_the_checked_identity() {
    let app = example("cross-recycle");
    let task = configured(&app);
    let (root, index) = cache();
    let source = Source::capture(&app, &root, &index).unwrap();
    let basis = source.bind().unwrap().join().unwrap();
    let checked = task.preflight(host(&app, &basis)).into_checked().unwrap();
    let again = Source::capture(&app, &root, &index).unwrap();
    assert_eq!(source, again);
    let rebound = again.bind().unwrap().join().unwrap();
    assert_eq!(basis.descriptor(), rebound.descriptor());
    assert_eq!(basis.provenance(), rebound.provenance());
    let issue = checked.recheck(&task, host(&app, &rebound)).unwrap_err();
    assert_eq!(
        (issue.field, issue.reason),
        (Field::Package, Reason::Changed)
    );

    let (second, index) = cache();
    assert_ne!(source, Source::capture(&app, &second, &index).unwrap());
}

#[test]
fn worker_rereads_the_index_and_never_falls_back_to_a_stale_record() {
    let app = example("product-composition");
    let (root, index) = cache();
    let path = index.index_path_under(root.path());
    let source = Source::capture(&app, &root, &index).unwrap();
    let _basis = source.bind().unwrap().join().unwrap();
    let mut changed = index.clone();
    changed.property_packages[0].downloaded_at += Duration::from_secs(1);
    write_auth_cache_index(&path, &changed).unwrap();
    assert_ne!(source, Source::capture(&app, &root, &changed).unwrap());
    assert_eq!(
        source.load_package(ID, SystemTime::now()).unwrap_err().kind,
        PackageFailureKind::MetadataMismatch
    );

    changed.property_packages.clear();
    write_auth_cache_index(&path, &changed).unwrap();
    assert!(Source::capture(&app, &root, &changed).is_err());
    let error = source.bind().unwrap().join().unwrap_err();
    assert_eq!(
        error.context().diagnostic_code(),
        Some("property_package.missing")
    );
    std::fs::write(path, b"malformed").unwrap();
    assert_eq!(
        source.load_package(ID, SystemTime::now()).unwrap_err().kind,
        PackageFailureKind::ResourceUnavailable
    );
}

#[test]
fn selection_is_explicit_and_each_worker_reads_the_payload_under_its_own_lease() {
    let mut app = example("cross-recycle");
    let (root, index) = cache();
    let source = Source::capture(&app, &root, &index).unwrap();
    assert!(source.load_package("other", SystemTime::now()).is_err());
    app.set_flowsheet_property_package_id(None, UNIX_EPOCH)
        .unwrap();
    let issue = Source::capture(&app, &root, &index).unwrap_err();
    assert_eq!(
        issue.context().diagnostic_code(),
        Some(WORKSPACE_RUN_DIAGNOSTIC_EXPLICIT_PACKAGE_SELECTION_REQUIRED)
    );
    let path = index.property_packages[0]
        .payload_path_under(root.path())
        .unwrap();
    let worker = source.bind().unwrap();
    drop(root);
    let _basis = worker.join().unwrap();
    std::fs::write(path, b"malformed").unwrap();
    let error = source.bind().unwrap().join().unwrap_err();
    assert_eq!(
        error.context().diagnostic_code(),
        Some("property_package.invalid_data")
    );
}
