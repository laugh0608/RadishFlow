use super::*;
use serde_json::{Value, json};

#[test]
fn manifests_select_one_profile_and_cannot_downgrade() {
    let id = record::new_id().unwrap();
    let body = authoring::blank(&id, "本机").unwrap();
    let blank = Record::new_blank("本机", "1", id, &body).unwrap();
    let value: Value = serde_json::from_slice(&blank.encode().unwrap()).unwrap();
    let template = Record::new("示例", "1").unwrap();
    let old: Value = serde_json::from_slice(&template.encode().unwrap()).unwrap();
    assert_eq!(value["schemaVersion"], 5);
    assert_eq!(value["requirements"]["schemaVersion"], 4);
    assert_eq!(value["requirements"].as_object().unwrap().len(), 4);
    assert_eq!(value["documentId"], json!(blank.document_id));
    assert_ne!(value["documentId"], value["caseId"]);
    assert_ne!(value["documentId"], value["v0"]["snapshotId"]);
    assert!(old.get("documentId").is_none());
    for (pointer, replacement) in [
        ("/schemaVersion", json!(1)),
        ("/schemaVersion", json!(6)),
        ("/documentId", Value::Null),
        ("/documentId", value["caseId"].clone()),
        ("/documentId", value["v0"]["snapshotId"].clone()),
        ("/v0/writtenWithVersion", json!("2")),
        ("/working/lastSavedWithVersion", Value::Null),
        ("/working/baseSnapshotId", value["caseId"].clone()),
        ("/requirements", old["requirements"].clone()),
        ("/requirements/methodVersion", json!(2)),
        ("/requirements/requiredCapabilities/1/version", json!(2)),
        (
            "/requirements/requiredCapabilities/0",
            json!([value["requirements"]["requiredCapabilities"][0]["id"], 1]),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            Record::decode(&serde_json::to_vec(&changed).unwrap(), &blank.case_id).is_err(),
            "{pointer}"
        );
    }
    for (field, inserted) in [
        ("origin", Value::Null),
        ("externalOrigin", Value::Null),
        ("versions", json!([])),
        ("path", json!("v0.rfproj.json")),
    ] {
        let mut changed = value.clone();
        changed[field] = inserted;
        assert!(Record::decode(&serde_json::to_vec(&changed).unwrap(), &blank.case_id).is_err());
    }
    for (field, inserted) in [
        ("schemaVersion", json!(5)),
        ("documentId", Value::Null),
        ("documentId", value["documentId"].clone()),
        ("requirements", value["requirements"].clone()),
    ] {
        let mut changed = old.clone();
        changed[field] = inserted;
        assert!(Record::decode(&serde_json::to_vec(&changed).unwrap(), &template.case_id).is_err());
    }
}

#[test]
fn foreign_project_even_with_matching_digest_is_neither_opened_nor_quarantined() {
    let root = PropertyPackageCacheRoot::temporary("model-profile").unwrap();
    let library = Library::grant(&root.path().canonicalize().unwrap(), "1").unwrap();
    let mut a = library.clone().create_blank("甲").unwrap();
    a.activate().unwrap();
    let entry = &a.managed.entry;
    let dir = library.root.case(&entry.case_id);
    let raw = checked_read(&dir.join(INDEX)).unwrap();
    let mut manifest = Record::decode(&raw, &entry.case_id).unwrap();
    let foreign = authoring::blank(&record::new_id().unwrap(), "甲").unwrap();
    let digest = sha256_hex(&foreign);
    let body = manifest.body_path(&dir, &digest);
    write_new(&body, &foreign).unwrap();
    let listing = library.list().unwrap();
    assert!(listing.recovery.is_some());
    assert_eq!(listing.entries[0], *entry);
    assert_eq!(checked_read(&body).unwrap(), foreign);
    manifest.advance(digest, Some("1".into())).unwrap();
    let raw = manifest.encode().unwrap();
    fs::write(dir.join(INDEX), &raw).unwrap();
    assert!(library.list().unwrap().entries[0].preview_id.is_none());
    assert!(library.open(&entry.case_id, &sha256_hex(&raw)).is_err());
    assert_eq!(checked_read(&body).unwrap(), foreign);
}
