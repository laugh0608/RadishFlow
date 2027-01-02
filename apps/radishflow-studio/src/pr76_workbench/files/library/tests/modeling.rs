//! Admission, byte preservation and cold recovery of the v5 → v6 transition.
use super::*;
use crate::flow_actions::{FlowEditAccess, pr76_basis::Pr76BasisEdit};
use rf_property_package::load_pr76_property_package_files;
use rf_ui::BuiltinUnitKind;
use serde_json::{Value, json};
use std::{env, process, time::SystemTime};

fn library() -> (PropertyPackageCacheRoot, Library) {
    let root = PropertyPackageCacheRoot::temporary("v6").unwrap();
    let library = Library::grant(&root.path().canonicalize().unwrap(), "26.12.4").unwrap();
    (root, library)
}

fn placed(lib: &Library) -> Prepared {
    let mut p = lib.clone().create_blank("带组分的半图").unwrap();
    p.activate().unwrap();
    p.app
        .create_builtin_unit(BuiltinUnitKind::Feed, SystemTime::now())
        .unwrap();
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    assert_eq!(p.managed.schema_version, 5);
    p
}

fn select(p: &mut Prepared, ids: &[&str]) {
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/automation/pr76-v17-synthetic");
    let now = SystemTime::now();
    let package =
        load_pr76_property_package_files(sample.join(MANIFEST), sample.join(PAYLOAD), now).unwrap();
    let access = FlowEditAccess::Editable;
    let ids = ids.iter().map(|id| (*id).into()).collect();
    let edit = Pr76BasisEdit::prepare(&p.app, access, package.descriptor(), &ids, now).unwrap();
    assert!(edit.commit(&mut p.app, access, now).unwrap());
}

fn only_case(lib: &Library) -> Prepared {
    let listing = lib.list().unwrap();
    assert_eq!(listing.entries.len(), 1);
    let case = &listing.entries[0];
    let mut p = lib
        .clone()
        .open(&case.case_id, case.preview_id.as_ref().unwrap())
        .unwrap();
    p.activate().unwrap();
    p
}

#[test]
fn model_upgrade_retains_the_full_v5_and_never_downgrades_on_undo() {
    let (_root, lib) = library();
    let mut p = placed(&lib);
    let dir = lib.root.case(&p.managed.entry.case_id);
    let previous = fs::read_dir(&dir)
        .unwrap()
        .map(|item| {
            let file = item.unwrap();
            (file.file_name(), checked_read(&file.path()).unwrap())
        })
        .collect::<Vec<_>>();
    assert_eq!(previous.len(), 4);
    select(&mut p, &[]);
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    assert_eq!(p.managed.schema_version, 6);
    let snapshot = only_case(&lib);
    let flow = &snapshot.app.workspace.document.flowsheet;
    assert_eq!(flow.property_package_id(), Some(PACKAGE_ID));
    assert!(flow.components.is_empty());
    let archive = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| {
            let e = entry.unwrap();
            e.file_name()
                .to_str()
                .unwrap()
                .starts_with("v5-")
                .then(|| e.path())
        })
        .collect::<Vec<_>>();
    assert_eq!(archive.len(), 1);
    for (name, bytes) in previous {
        assert_eq!(checked_read(&archive[0].join(name)).unwrap(), bytes);
    }
    p.app
        .undo_document_command(SystemTime::now())
        .unwrap()
        .unwrap();
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    let cleared = only_case(&lib);
    assert_eq!(cleared.managed.schema_version, 6);
    assert!(
        cleared
            .app
            .workspace
            .document
            .flowsheet
            .property_package_id()
            .is_none()
    );
    let manifest: Value = serde_json::from_slice(&checked_read(&dir.join(INDEX)).unwrap()).unwrap();
    assert_eq!(manifest["requirements"].get("package"), Some(&Value::Null));
    assert_eq!(manifest["working"]["reviewStreams"], json!([]));
}

#[test]
fn reject_claims_that_disagree_with_the_working_project_and_do_not_infer_a_profile() {
    let (_root, lib) = library();
    let mut p = placed(&lib);
    let dir = lib.root.case(&p.managed.entry.case_id);
    let id = p.managed.entry.case_id.clone();
    let mut old = Record::decode(&checked_read(&dir.join(INDEX)).unwrap(), &id).unwrap();
    select(&mut p, &["comp-a", "comp-c"]);
    p.managed.save(&mut p.app, &p.copy, None).unwrap();
    let raw = checked_read(&dir.join(INDEX)).unwrap();
    let current: Value = serde_json::from_slice(&raw).unwrap();
    let package = &current["requirements"]["package"];
    assert_eq!(package["componentIds"], json!(["comp-a", "comp-c"]));
    assert_eq!(package["payloadFingerprint"], PAYLOAD_FINGERPRINT);
    let record = Record::decode(&raw, &id).unwrap();
    let bytes = checked_read(&record.target(&dir)).unwrap();
    old.advance(sha256_hex(&bytes), Some("26.12.4".into()))
        .unwrap();
    assert!(old.check_inputs(&bytes, "26.12.4").is_err());
    assert!(authoring::check(&bytes, record.document_id.as_ref().unwrap(), true).is_err());
    for (key, value) in [
        ("/schemaVersion", json!(5)),
        ("/requirements/package", Value::Null),
        ("/requirements/package/packageId", json!("other")),
        ("/requirements/package/packageVersion", json!("100")),
        ("/requirements/package/payloadFingerprint", json!("wrong")),
        (
            "/requirements/package/componentIds",
            json!(["comp-a", "comp-a"]),
        ),
        ("/requirements/package/componentIds", json!(["comp-a"])),
        ("/working/reviewStreams", json!(["nonexistent"])),
        ("/working/reviewStreams", Value::Null),
    ] {
        let mut changed = current.clone();
        *changed.pointer_mut(key).unwrap() = value;
        let blob = serde_json::to_vec(&changed).unwrap();
        fs::write(dir.join(INDEX), &blob).unwrap();
        assert!(lib.list().unwrap().entries[0].preview_id.is_none(), "{key}");
        assert!(lib.clone().open(&id, &sha256_hex(&blob)).is_err(), "{key}");
        assert_eq!(checked_read(&record.target(&dir)).unwrap(), bytes);
    }
}

fn interrupted_writer(fault: &str) {
    let base = env::current_dir().unwrap();
    assert_eq!(base, env::temp_dir().canonicalize().unwrap());
    let lib = Library::grant(&base, "26.12.4").unwrap();
    let mut p = only_case(&lib);
    select(&mut p, &["comp-d"]);
    let result = p.managed.save(&mut p.app, &p.copy, None);
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
    if fault.ends_with("after_manifest") {
        result.unwrap();
        assert!(p.managed.warning.is_some());
        assert_eq!(p.managed.schema_version, 6);
    } else {
        result.unwrap_err();
        assert_eq!(p.managed.schema_version, 5);
    }
}

#[test]
fn interrupted_upgrade_uses_only_the_published_head_and_can_be_retried() {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        return interrupted_writer(&fault);
    }
    for point in [
        "backup_partial",
        "backup_ready",
        "body_ready",
        "layout_ready",
        "before_manifest",
        "after_manifest",
    ] {
        for mode in ["exit", "fail"] {
            let (root, lib) = library();
            let initial = placed(&lib);
            let dir = lib.root.case(&initial.managed.entry.case_id);
            let old = checked_read(&dir.join(INDEX)).unwrap();
            let v0 = checked_read(&dir.join(V0)).unwrap();
            let base = root.path().canonicalize().unwrap();
            let output = process::Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .current_dir(&base)
                .env("TMPDIR", &base)
                .env("RF_CASE_FAULT", format!("{mode}:{point}"))
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(if mode == "exit" { 86 } else { 0 }),
                "{mode}:{point}: {output:?}"
            );
            let committed = point == "after_manifest";
            let mut cold = only_case(&lib);
            assert!(lib.list().unwrap().recovery.is_none(), "{mode}:{point}");
            assert_eq!(checked_read(&dir.join(V0)).unwrap(), v0);
            if !committed {
                assert_eq!(cold.managed.schema_version, 5);
                assert_eq!(checked_read(&dir.join(INDEX)).unwrap(), old);
                select(&mut cold, &["comp-d"]);
                cold.managed.save(&mut cold.app, &cold.copy, None).unwrap();
            }
            let next = only_case(&lib);
            assert_eq!(next.managed.schema_version, 6);
            assert_eq!(next.managed.entry.generation, 2);
            assert_eq!(next.app.workspace.document.flowsheet.components.len(), 1);
        }
    }
}
