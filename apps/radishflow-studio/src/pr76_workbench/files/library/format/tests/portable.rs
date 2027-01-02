//! Exercise the delivery format without granting access to an unsupported
//! case store. The normal host entry points must still reject this vector.
use super::*;

fn load_fixture(body: &[u8]) -> Result<(), Diagnostic> {
    let root = PropertyPackageCacheRoot::temporary("pr76-delivery-test").unwrap();
    let path = root.path().join(PROJECT);
    fs::write(&path, body).unwrap();
    let (opened, digest) = open_studio_project_for_editing(&path).unwrap();
    assert!(matches!(opened, StudioProjectOpen::Editable(_)));
    assert_eq!(digest, Some(sha256_hex(body)));
    crate::pr76_workbench::files::fixture_package().map(drop)
}

pub(super) fn fixture_encode(
    entry: &CaseEntry,
    version: &CaseVersion,
    requirements: &compatibility::Requirements,
    body: &[u8],
    software: &str,
    disclose: bool,
) -> Result<(Vec<u8>, DeliveryReport), Diagnostic> {
    encode_with(
        entry,
        version,
        requirements,
        body,
        software,
        disclose,
        load_fixture,
    )
}

pub(super) fn fixture_inspect(raw: &[u8], software: &str) -> Result<DeliveryReport, Diagnostic> {
    Ok(inspect_with(raw, software, load_fixture)?.report)
}

pub(super) fn fixture_import(
    raw: &[u8],
    software: &str,
    name: &str,
) -> Result<(Record, Vec<u8>), Diagnostic> {
    import_record_with(raw, software, name, load_fixture)
}

pub(super) fn fixture_history(
    record: &Record,
    initial: &[u8],
    head: &[u8],
) -> Result<HistoryView, Diagnostic> {
    let initial = record.verify_initial(initial.to_vec())?;
    record.history_with(head, &initial, RECEIVER, |digest| {
        assert_eq!(digest, sha256_hex(head));
        Ok(head.to_vec())
    })
}

#[test]
fn valid_delivery_cannot_grant_access_without_file_identity() {
    let (entry, version) = sample();
    let raw = vector();
    assert!(fixture_inspect(raw, RECEIVER).unwrap().compatible);
    let report = inspect(raw, RECEIVER).unwrap();
    assert!(!report.compatible);
    assert!(report.inputs.is_none());
    assert_eq!(report.checks.last().unwrap().status, CheckStatus::Blocked);
    let Err(error) = import_record(raw, RECEIVER, "禁止导入") else {
        panic!("a valid delivery cannot authorize local storage");
    };
    assert_eq!(error.code, "studio.delivery.incompatible");
    let error = encode(
        &entry,
        &version,
        &compatibility::requirements(),
        saved::INITIAL,
        EXPORT,
        false,
    )
    .unwrap_err();
    assert_eq!(error.code, "studio.delivery.incompatible");
    let Err(error) = Bundle::load(None) else {
        panic!("a valid payload cannot authorize a local bundle");
    };
    assert_eq!(error.code, "studio.pr76.bundled");
}
