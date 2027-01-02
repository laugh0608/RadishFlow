use super::*;
use serde_json::{Value, json};
use std::sync::OnceLock;

#[cfg(not(unix))]
mod portable;
#[cfg(unix)]
use super::{
    encode as fixture_encode, import_record as fixture_import, inspect as fixture_inspect,
};
#[cfg(not(unix))]
use portable::{fixture_encode, fixture_history, fixture_import, fixture_inspect};

#[cfg(unix)]
fn fixture_history(
    record: &Record,
    initial: &[u8],
    head: &[u8],
) -> Result<HistoryView, Diagnostic> {
    let lease = PropertyPackageCacheRoot::temporary("pr76-history").unwrap();
    let dir = lease.path();
    write_new(&dir.join(V0), initial).unwrap();
    if record.target(dir) == dir.join(V0) {
        assert_eq!(head, initial);
    } else {
        write_new(&record.target(dir), head).unwrap();
    }
    let initial = record.initial(dir).unwrap();
    record.history(dir, head, &initial, RECEIVER)
}

const EXPORT: &str = "26.12.4";
const INITIAL: &str = "26.12.2";

fn sample() -> (CaseEntry, CaseVersion) {
    let record = Record::new("案例身份", INITIAL).unwrap();
    let entry = record.entry(saved::INITIAL, INITIAL, "authorization".into());
    let version = CaseVersion {
        snapshot_id: "b".repeat(32),
        number: 0,
        parent_snapshot_id: None,
        name: "私密标题".into(),
        note: "私密备注".into(),
        created_at_ms: 1,
        software_version: Some(INITIAL.into()),
        written_with_version: None,
        sha256: sha256_hex(saved::INITIAL),
        inputs: VersionInputs::read(saved::INITIAL).unwrap(),
        can_export_v1: true,
    };
    (entry, version)
}

fn export(entry: &CaseEntry, version: &CaseVersion, disclose: bool) -> Vec<u8> {
    let (raw, report) = fixture_encode(
        entry,
        version,
        &compatibility::requirements(),
        saved::INITIAL,
        EXPORT,
        disclose,
    )
    .unwrap();
    assert_eq!(report, fixture_inspect(&raw, EXPORT).unwrap());
    raw
}

fn vector() -> &'static [u8] {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let (entry, version) = sample();
        export(&entry, &version, false)
    })
}

fn envelope(edit: impl FnOnce(&mut Envelope)) -> Vec<u8> {
    let mut file: Envelope = serde_json::from_slice(vector()).unwrap();
    edit(&mut file);
    serde_json::to_vec(&file).unwrap()
}

fn edit_manifest(file: &mut Envelope, edit: impl FnOnce(&mut Value)) {
    let mut value = serde_json::from_str(&file.manifest_utf8).unwrap();
    edit(&mut value);
    file.manifest_utf8 = value.to_string();
    file.manifest_sha256 = sha256_hex(file.manifest_utf8.as_bytes());
}

fn manifest(edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    envelope(|file| edit_manifest(file, edit))
}

fn replace_body(file: &mut Envelope, text: String) {
    edit_manifest(file, |m| {
        m["projectBytes"] = json!(text.len());
        m["projectSha256"] = json!(sha256_hex(text.as_bytes()));
    });
    file.project_utf8 = text;
}

fn project(edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    envelope(|file| {
        let mut body = serde_json::from_str(&file.project_utf8).unwrap();
        edit(&mut body);
        replace_body(file, body.to_string());
    })
}

fn reject(bytes: &[u8], suffix: &str) {
    let err = fixture_inspect(bytes, EXPORT).unwrap_err();
    assert_eq!(err.code, format!("studio.delivery.{suffix}"));
    assert!(!err.message.contains("sensitive"));
}

#[test]
fn interoperability_vector_preserves_original_text_and_hashes_at_every_layer() {
    let file: Envelope = serde_json::from_slice(vector()).unwrap();
    let report = fixture_inspect(vector(), EXPORT).unwrap();
    assert_eq!(file.project_utf8.as_bytes(), saved::INITIAL);
    assert_eq!(file.project_utf8.len(), 6234);
    assert_eq!(
        report.project_sha256,
        "6dfb133fae0f4f132465ef6c897c64da4d083d01825f13e167bdd75c15585cde"
    );
    assert_eq!(file.manifest_utf8.len(), 680);
    assert_eq!(
        file.manifest_sha256,
        "fde4dc0c703f7f83896db585a3a0bd502bd182c17e77832397f1078aad7892a4"
    );
    assert_eq!(vector().len(), 7993);
    assert_eq!(
        report.file_sha256,
        "3f78ccc77d5d25e40cc69c703dba72fc141a052c0e772b8206a95bdc07c06b4a"
    );
    assert!(report.compatible);
    assert_eq!(report.inputs.unwrap().property_package_id, None);
    assert_eq!(report.written_with_version, None);
    reject(
        &envelope(|f| {
            assert_eq!(f.project_utf8.pop(), Some('\n'));
        }),
        "integrity",
    );
    reject(
        &envelope(|f| f.project_utf8 = f.project_utf8.replace('\n', " ")),
        "integrity",
    );
    reject(
        &envelope(|f| f.manifest_utf8 = f.manifest_utf8.replace(EXPORT, "26.12.5")),
        "manifest_digest",
    );
}

#[test]
fn direct_disclosure_is_scoped_and_history_versions_are_independent() {
    let (mut entry, mut version) = sample();
    entry.origin = Some(CaseOrigin {
        case_id: "d".repeat(32),
        case_name: "更早来源".into(),
        snapshot_id: "e".repeat(32),
        number: 99,
        sha256: "f".repeat(64),
        software_version: Some("ancestor".into()),
        written_with_version: None,
    });
    entry.last_saved_with_version = Some("working".into());
    version.number = 1;
    version.parent_snapshot_id = Some("c".repeat(32));
    version.software_version = Some("26.12.3".into());
    version.written_with_version = Some(INITIAL.into());
    for disclose in [true, false] {
        let raw = export(&entry, &version, disclose);
        let text = std::str::from_utf8(&raw).unwrap();
        let source = if disclose {
            json!({"mode":"direct","caseId":entry.case_id,"caseName":entry.name,"snapshotId":version.snapshot_id,"number":1})
        } else {
            for hidden in [&entry.name, &entry.case_id, &version.snapshot_id] {
                assert!(!text.contains(hidden));
            }
            json!({"mode":"hidden"})
        };
        for private in [
            "私密标题",
            "私密备注",
            "更早来源",
            "ancestor",
            "authorization",
            "working",
            &"c".repeat(32),
        ] {
            assert!(!text.contains(private));
        }
        for receiver in ["26.11.1", "26.12.6-dev"] {
            let report = fixture_inspect(&raw, receiver).unwrap();
            assert!(report.compatible);
            assert_eq!(json!(report.source), source);
            assert_eq!(report.case_software_version.as_deref(), Some(INITIAL));
            assert_eq!(report.written_with_version.as_deref(), Some(INITIAL));
            assert_eq!(report.snapshot_software_version.as_deref(), Some("26.12.3"));
            assert_eq!(report.exported_with_version, EXPORT);
            assert!(
                report.checks[..4]
                    .iter()
                    .all(|c| c.status == CheckStatus::Notice && c.detail.contains(receiver))
            );
        }
    }
    let unknown = fixture_inspect(
        &manifest(|m| {
            m["caseSoftwareVersion"] = Value::Null;
            m["snapshotSoftwareVersion"] = Value::Null;
        }),
        EXPORT,
    )
    .unwrap();
    assert!(unknown.compatible);
    assert!(
        unknown.checks[..3]
            .iter()
            .all(|c| c.detail.contains("未知"))
    );
}

#[test]
fn strict_json_rejects_duplicates_wrong_shapes_and_overdeep_input_per_layer() {
    let nested = |n| format!(r#"{{"x":{}0{}}}"#, "[".repeat(n), "]".repeat(n));
    assert!(strict_object(nested(63).as_bytes()));
    assert!(!strict_object(nested(64).as_bytes()));
    assert!(strict_object(
        json!({"x":"\\\"".to_owned()+&"[".repeat(128)})
            .to_string()
            .as_bytes()
    ));
    reject(&[b'{', b'"', 0xff, b'"', b'}'], "envelope");
    for bad in [
        r#"{"x":0,"\u0078":1}"#,
        r#"{"x":"\uDEAD"}"#,
        r#"{"x":1e999}"#,
        "{} trailing",
        "\u{feff}{}",
        "/*sensitive*/{}",
        "[]",
        &nested(64),
    ] {
        assert!(!strict_object(bad.as_bytes()));
        reject(bad.as_bytes(), "envelope");
        reject(
            &envelope(|f| {
                f.manifest_utf8 = bad.into();
                f.manifest_sha256 = sha256_hex(bad.as_bytes());
            }),
            "manifest",
        );
        reject(&envelope(|f| replace_body(f, bad.into())), "project");
    }
    let text = std::str::from_utf8(vector()).unwrap();
    for change in [
        r#""sco\u0070e":"snapshot","scope":"snapshot""#,
        r#""scope":"snapshot","attachment":null"#,
        r#""scope":"case""#,
        r#""scope":0"#,
    ] {
        reject(
            text.replacen(r#""scope":"snapshot""#, change, 1).as_bytes(),
            "envelope",
        );
    }
    for n in ["-0", "1.0", "1e0", r#""1""#, "2", "null"] {
        reject(
            text.replacen(
                r#""schemaVersion":1"#,
                &format!(r#""schemaVersion":{n}"#),
                1,
            )
            .as_bytes(),
            "envelope",
        );
    }
}

#[test]
fn missing_nullable_keys_and_extra_or_invalid_records_never_default() {
    for key in [
        "caseSoftwareVersion",
        "snapshotSoftwareVersion",
        "writtenWithVersion",
        "exportedWithVersion",
        "source",
        "requirements",
    ] {
        reject(
            &manifest(|m| {
                m.as_object_mut().unwrap().remove(key);
            }),
            "manifest",
        );
    }
    for (pointer, value) in [
        ("/source", json!({"mode":"hidden","caseName":null})),
        ("/source", json!({"mode":"hidden","snapshotId":"sensitive"})),
        ("/source", json!({"mode":"direct","number":0})),
        ("/source", json!(["hidden"])),
        ("/source", json!({"mode":"redacted"})),
        ("/exportedWithVersion", Value::Null),
        ("/caseSoftwareVersion", json!("")),
        ("/writtenWithVersion", json!("sensitive/path")),
        ("/snapshotSoftwareVersion", json!("a".repeat(81))),
        ("/projectBytes", json!(6234.0)),
        ("/requirements/payloadFingerprint", json!("sha256:invalid")),
        (
            "/requirements/requiredCapabilities/0",
            json!(["radishflow.flow-plan", 1]),
        ),
        (
            "/requirements/requiredCapabilities/0",
            json!({"id":"radishflow.flow-plan","version":1,"extra":null}),
        ),
    ] {
        reject(
            &manifest(|m| *m.pointer_mut(pointer).unwrap() = value),
            "manifest",
        );
    }
    reject(&manifest(|m| m["origin"] = Value::Null), "manifest");
    reject(
        &manifest(|m| m["requirements"]["attachment"] = Value::Null),
        "manifest",
    );
    let direct = json!({"mode":"direct","number":0,"caseId":"a".repeat(32),"caseName":"名称","snapshotId":"b".repeat(32)});
    for (key, value) in [
        ("caseId", json!("b".repeat(32))),
        ("snapshotId", json!("B".repeat(32))),
        ("caseId", json!("a".repeat(31))),
        ("caseName", json!("名称 ")),
        ("caseName", json!("甲\n乙")),
        ("caseName", json!("sensitive/path")),
        ("caseName", json!("案".repeat(61))),
        ("number", json!(-1)),
        ("number", json!(0.0)),
        ("number", json!(u64::from(u32::MAX) + 1)),
        ("origin", Value::Null),
    ] {
        reject(
            &manifest(|m| {
                m["source"] = direct.clone();
                m["source"][key] = value;
            }),
            "manifest",
        );
    }
    reject(
        &manifest(|m| {
            m["source"] = direct.clone();
            m["snapshotSoftwareVersion"] = json!("other");
        }),
        "manifest",
    );
    let at_limits = manifest(|m| {
        m["source"] = direct;
        m["source"]["number"] = json!(u32::MAX);
        m["source"]["caseName"] = json!("案".repeat(60));
        m["writtenWithVersion"] = json!("a".repeat(80));
    });
    assert!(fixture_inspect(&at_limits, EXPORT).unwrap().compatible);
}

#[test]
fn decoded_and_raw_byte_limits_are_inclusive_and_bound_to_original_bytes() {
    fn padded(extra_manifest: usize, extra_project: usize) -> Vec<u8> {
        envelope(|f| {
            let mut text = f.project_utf8.clone();
            text.push_str(&" ".repeat(saved::MAX_BYTES as usize + extra_project - text.len()));
            replace_body(f, text);
            f.manifest_utf8
                .push_str(&" ".repeat(MAX_MANIFEST_BYTES + extra_manifest - f.manifest_utf8.len()));
            f.manifest_sha256 = sha256_hex(f.manifest_utf8.as_bytes());
        })
    }
    reject(&padded(1, 0), "manifest_size");
    reject(&padded(0, 1), "project_size");
    let mut raw = padded(0, 0);
    let digest = sha256_hex(&raw);
    raw.resize(MAX_FILE_BYTES, b' ');
    let report = fixture_inspect(&raw, EXPORT).unwrap();
    assert!(report.compatible, "{:?}", report.checks);
    assert_ne!(report.file_sha256, digest);
    assert_eq!(report.file_sha256, sha256_hex(&raw));
    raw.push(b' ');
    reject(&raw, "size");
}

#[test]
fn failed_requirements_or_unavailable_resources_block_without_exposing_inputs() {
    let blocked = |raw: Vec<u8>, label: &str| {
        let report = inspect_with(&raw, EXPORT, |_| {
            panic!("failed prerequisites must stop before staging")
        })
        .unwrap()
        .report;
        assert!(!report.compatible);
        assert!(report.inputs.is_none());
        let blocked = report
            .checks
            .iter()
            .position(|c| c.status == CheckStatus::Blocked)
            .unwrap();
        assert_eq!(report.checks[blocked].label, label);
        assert!(
            report.checks[blocked + 1..]
                .iter()
                .all(|c| c.status == CheckStatus::Unknown)
        );
        assert!(!json!(report).to_string().contains("sensitive"));
    };
    for (key, value, label) in [
        ("schemaVersion", json!(5), "工程格式"),
        ("requiredCapabilities", json!([]), "必需能力"),
        ("methodVersion", json!(2), "物性方法"),
        ("packageId", json!("sensitive/path"), "物性包声明"),
        (
            "payloadFingerprint",
            json!(format!("sha256:{}", "1".repeat(64))),
            "物性包声明",
        ),
        (
            "componentIds",
            json!(["comp-a", "comp-c", "comp-d"]),
            "组分与引用",
        ),
        (
            "componentIds",
            json!(["comp-b", "comp-a", "comp-c", "comp-d"]),
            "组分与引用",
        ),
    ] {
        blocked(manifest(|m| m["requirements"][key] = value), label);
    }
    blocked(
        project(|p| p["requiredCapabilities"][0]["id"] = json!("sensitive/path")),
        "必需能力",
    );
    blocked(
        project(|p| p["simulation"]["steadyStatePlan"]["method"]["version"] = json!(2)),
        "物性方法",
    );
    blocked(
        project(|p| p["document"]["flowsheet"]["thermo"] = json!({"property_package_id":"other"})),
        "物性包声明",
    );
    blocked(
        project(|p| {
            let fractions =
                &mut p["document"]["flowsheet"]["streams"]["s-feed"]["overall_mole_fractions"];
            fractions.as_object_mut().unwrap().remove("comp-a");
        }),
        "组分与引用",
    );
    blocked(
        project(|p| p["attachment"] = json!("sensitive/path")),
        "字段与单位",
    );
    blocked(
        project(|p| {
            let pr = &mut p["simulation"]["steadyStatePlan"]["pr76"];
            pr["heatDutiesKW"] = pr["heatDutiesW"].take();
        }),
        "字段与单位",
    );
    let missing = inspect_with(vector(), EXPORT, |bytes| {
        assert_eq!(bytes, saved::INITIAL);
        Err(Diagnostic::new(
            "property_package.resource_unavailable",
            "sensitive/path",
        ))
    })
    .unwrap()
    .report;
    assert!(!missing.compatible);
    assert!(missing.inputs.is_none());
    assert_eq!(missing.checks.last().unwrap().status, CheckStatus::Blocked);
    assert!(!json!(missing).to_string().contains("sensitive"));
}

#[test]
fn sender_refuses_snapshot_or_requirement_drift() {
    let (entry, mut version) = sample();
    let mut requirements = compatibility::requirements();
    let send = |v: &CaseVersion, r: &compatibility::Requirements| {
        fixture_encode(&entry, v, r, saved::INITIAL, EXPORT, false)
    };
    let mut other = version.clone();
    other.sha256 = "0".repeat(64);
    assert_eq!(
        send(&other, &requirements).unwrap_err().code,
        "studio.delivery.integrity"
    );
    requirements.package_version = "other".into();
    assert!(send(&version, &requirements).is_err());
    version.inputs.heater_duty_w += 1.0;
    assert!(send(&version, &compatibility::requirements()).is_err());
}

#[test]
fn managed_feed_cannot_be_disguised_as_a_v1_snapshot_with_fresh_digests() {
    let raw = project(|p| {
        p["document"]["flowsheet"]["streams"]["s-feed"]["total_molar_flow_mol_s"] = json!(9.0);
    });
    let (_, _, bytes) = verify_contents(&raw).unwrap();
    let requirements = compatibility::requirements();
    let (entry, mut version) = sample();
    version.sha256 = sha256_hex(&bytes);
    version.inputs = VersionInputs::read(&bytes).unwrap();
    // A stale preview must not override actual inspection of the body.
    assert!(version.can_export_v1);
    assert_eq!(
        fixture_encode(&entry, &version, &requirements, &bytes, EXPORT, false)
            .unwrap_err()
            .code,
        "studio.delivery.incompatible"
    );
    let report = inspect_with(&raw, EXPORT, |_| panic!("invalid v1 body was staged"))
        .unwrap()
        .report;
    assert!(!report.compatible && report.inputs.is_none());
    let Err(error) = fixture_import(&raw, RECEIVER, "不兼容") else {
        panic!("extended feed was imported as v1");
    };
    assert_eq!(error.code, "studio.delivery.incompatible");
}

const RECEIVER: &str = "26.11.1";

fn imported(raw: &[u8]) -> (Record, Value) {
    let (record, body) = fixture_import(raw, RECEIVER, "本机副本").unwrap();
    let envelope: Envelope = serde_json::from_slice(raw).unwrap();
    assert_eq!(body, envelope.project_utf8.as_bytes());
    let encoded = record.encode().unwrap();
    let decoded = Record::decode(&encoded, &record.case_id).unwrap();
    assert_eq!(decoded.external_origin(), record.external_origin());
    (decoded, serde_json::from_slice(&encoded).unwrap())
}

#[test]
fn imported_initial_body_stays_strict_while_its_local_descendants_can_edit_the_feed() {
    let (mut record, mut initial) = imported(vector());
    let mut edited: Value = serde_json::from_slice(saved::INITIAL).unwrap();
    edited["document"]["flowsheet"]["streams"]["s-feed"]["total_molar_flow_mol_s"] = json!(9.0);
    let bytes = serde_json::to_vec(&edited).unwrap();
    let digest = sha256_hex(&bytes);
    record.check_inputs(&bytes, RECEIVER).unwrap();
    let writer = Some(RECEIVER.to_owned());
    record
        .freeze(digest.clone(), writer.clone(), RECEIVER, "", "")
        .unwrap();
    record.advance(digest.clone(), writer).unwrap();
    let history = fixture_history(&record, saved::INITIAL, &bytes).unwrap();
    assert!(history.versions[0].can_export_v1);
    assert!(!history.versions[1].can_export_v1);
    assert_eq!(history.saved.total_molar_flow_mol_s, 9.0);
    assert_eq!(json!(record)["externalOrigin"], initial["externalOrigin"]);

    // A locally valid snapshot cannot replace the receipt's original V0.
    for path in [
        "/v0/sha256",
        "/working/sha256",
        "/externalOrigin/projectSha256",
    ] {
        *initial.pointer_mut(path).unwrap() = json!(digest);
    }
    let replaced = Record::decode(&serde_json::to_vec(&initial).unwrap(), &record.case_id).unwrap();
    assert!(fixture_history(&replaced, &bytes, &bytes).is_err());
}

fn reject_record(value: &Value) {
    let id = value["caseId"].as_str().unwrap();
    let bytes = serde_json::to_vec(value).unwrap();
    let Err(error) = Record::decode(&bytes, id) else {
        panic!("unexpected valid record: {value}");
    };
    assert_eq!(error.code, "studio.case.invalid");
}

fn freeze_edited_body(record: &mut Record, v0: &[u8]) -> Value {
    let mut body: Value = serde_json::from_slice(v0).unwrap();
    body["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"] = json!(40000.0);
    let bytes = serde_json::to_vec(&body).unwrap();
    let digest = sha256_hex(&bytes);
    let writer = Some(RECEIVER.into());
    record
        .freeze(digest.clone(), writer.clone(), RECEIVER, "", "")
        .unwrap();
    record.advance(digest, writer).unwrap();
    let saved = record.encode().unwrap();
    let reopened = Record::decode(&saved, &record.case_id).unwrap();
    let history = fixture_history(&reopened, v0, &bytes).unwrap();
    assert_eq!(history.versions.len(), 2);
    assert_eq!(history.versions[0].inputs.heater_duty_w, 35000.0);
    assert_eq!(history.versions[1].inputs.heater_duty_w, 40000.0);
    assert_eq!(history.versions[0].written_with_version, None);
    assert_eq!(
        history.versions[0].software_version.as_deref(),
        Some(RECEIVER)
    );
    serde_json::from_slice(&saved).unwrap()
}

#[test]
fn import_retains_exact_digests_and_unknown_writer_after_local_freeze() {
    // Valid whitespace on each layer changes all three digests. None can be
    // recomputed from a normalized JSON representation.
    let mut raw = envelope(|f| {
        let body = format!("{} \r\n", f.project_utf8);
        replace_body(f, body);
        f.manifest_utf8.push_str(" \n");
        f.manifest_sha256 = sha256_hex(f.manifest_utf8.as_bytes());
    });
    raw.push(b' ');
    let envelope: Envelope = serde_json::from_slice(&raw).unwrap();
    let (mut record, initial) = imported(&raw);
    let (other, second) = imported(&raw);
    assert_ne!(other.case_id, record.case_id);
    assert_ne!(initial["v0"]["snapshotId"], second["v0"]["snapshotId"]);
    let receipt = &initial["externalOrigin"];
    assert_eq!(
        *receipt,
        json!({
            "fileSha256": sha256_hex(&raw),
            "manifestSha256": sha256_hex(envelope.manifest_utf8.as_bytes()),
            "projectSha256": sha256_hex(envelope.project_utf8.as_bytes()),
            "caseSoftwareVersion": INITIAL,
            "snapshotSoftwareVersion": INITIAL,
            "writtenWithVersion": null,
            "exportedWithVersion": EXPORT,
            "source": {"mode":"hidden"}
        })
    );
    assert_eq!(initial["softwareVersion"], RECEIVER);
    assert_eq!(initial["v0"]["sha256"], receipt["projectSha256"]);
    assert_eq!(initial["v0"].get("writtenWithVersion"), Some(&Value::Null));
    assert_eq!(
        initial["working"].get("lastSavedWithVersion"),
        Some(&Value::Null)
    );
    assert_eq!(
        initial["requirements"],
        json!(compatibility::requirements())
    );
    assert!(initial.get("origin").is_none() && initial.get("versions").is_none());

    let saved = freeze_edited_body(&mut record, envelope.project_utf8.as_bytes());
    assert_eq!(saved["schemaVersion"], 4);
    assert_eq!(saved["externalOrigin"], *receipt);
    assert_eq!(saved["v0"], initial["v0"]);
    assert_eq!(saved["working"]["lastSavedWithVersion"], RECEIVER);
    assert_eq!(
        saved["versions"][0]["parentSnapshotId"],
        initial["v0"]["snapshotId"]
    );
}

#[test]
fn import_rechecks_manifest_requirements_and_project_before_issuing_a_record() {
    for (raw, code) in [
        (envelope(|f| f.manifest_utf8.push(' ')), "manifest_digest"),
        (envelope(|f| f.project_utf8.push(' ')), "integrity"),
        (
            manifest(|m| m["source"]["caseName"] = Value::Null),
            "manifest",
        ),
        (
            manifest(|m| m["requirements"]["methodVersion"] = json!(2)),
            "incompatible",
        ),
        (project(|p| p["schemaVersion"] = json!(3)), "incompatible"),
    ] {
        let Err(error) = fixture_import(&raw, RECEIVER, "本机副本") else {
            panic!("unexpected import for {code}");
        };
        assert_eq!(error.code, format!("studio.delivery.{code}"));
    }
}

#[test]
fn receipt_is_required_only_for_imports_and_cannot_mask_a_local_origin() {
    let (_, initial) = imported(vector());
    let mut missing = initial.clone();
    missing.as_object_mut().unwrap().remove("externalOrigin");
    reject_record(&missing);
    for (parent, key) in [
        ("externalOrigin", "caseSoftwareVersion"),
        ("externalOrigin", "snapshotSoftwareVersion"),
        ("externalOrigin", "writtenWithVersion"),
        ("v0", "writtenWithVersion"),
        ("working", "lastSavedWithVersion"),
    ] {
        let mut changed = initial.clone();
        changed[parent].as_object_mut().unwrap().remove(key);
        reject_record(&changed);
    }
    for (pointer, value) in [
        ("/schemaVersion", json!(1)),
        ("/schemaVersion", json!(3)),
        ("/externalOrigin", Value::Null),
        ("/externalOrigin/fileSha256", json!("A".repeat(64))),
        ("/externalOrigin/manifestSha256", json!("0".repeat(63))),
        ("/externalOrigin/projectSha256", json!("f".repeat(64))),
        (
            "/externalOrigin/source",
            json!({"mode":"hidden","caseId":null}),
        ),
        ("/externalOrigin/source", json!(["hidden"])),
        ("/externalOrigin/exportedWithVersion", json!("")),
        ("/externalOrigin/caseSoftwareVersion", json!("not/safe")),
        ("/externalOrigin/snapshotSoftwareVersion", json!("")),
        ("/externalOrigin/writtenWithVersion", json!(RECEIVER)),
        ("/v0/writtenWithVersion", json!(RECEIVER)),
        ("/working/lastSavedWithVersion", json!(RECEIVER)),
        ("/softwareVersion", Value::Null),
    ] {
        let mut changed = initial.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        reject_record(&changed);
    }
    let mut changed = initial.clone();
    changed["origin"] = Value::Null;
    reject_record(&changed);
    let mut changed = initial.clone();
    changed["externalOrigin"]["path"] = json!("private");
    reject_record(&changed);
    let mut template = json!(Record::new("本机案例", RECEIVER).unwrap());
    template["externalOrigin"] = Value::Null;
    reject_record(&template);
}

#[test]
fn direct_source_ids_are_disjoint_from_local_history_and_not_inherited_by_forks() {
    let (entry, version) = sample();
    let (mut record, initial) = imported(&export(&entry, &version, true));
    let source = &initial["externalOrigin"]["source"];
    assert_eq!(source["caseId"], entry.case_id);
    assert_eq!(source["snapshotId"], version.snapshot_id);
    let mut changed = initial.clone();
    changed["externalOrigin"]["snapshotSoftwareVersion"] = json!("other");
    reject_record(&changed);

    let saved = freeze_edited_body(&mut record, saved::INITIAL);
    for key in ["caseId", "snapshotId"] {
        for id in [
            &saved["caseId"],
            &saved["v0"]["snapshotId"],
            &saved["versions"][0]["snapshotId"],
        ] {
            let mut changed = saved.clone();
            changed["externalOrigin"]["source"][key] = id.clone();
            reject_record(&changed);
        }
    }
    let origin = CaseOrigin {
        case_id: record.case_id.clone(),
        case_name: record.name.clone(),
        snapshot_id: initial["v0"]["snapshotId"].as_str().unwrap().into(),
        number: 0,
        sha256: version.sha256,
        software_version: Some(RECEIVER.into()),
        written_with_version: None,
    };
    let fork = Record::from_source("独立复刻", EXPORT, origin.clone()).unwrap();
    let mut local: Value = serde_json::from_slice(&fork.encode().unwrap()).unwrap();
    assert_eq!(local["schemaVersion"], 3);
    assert_eq!(local["origin"], json!(origin));
    assert!(local.get("externalOrigin").is_none());
    local["externalOrigin"] = initial["externalOrigin"].clone();
    reject_record(&local);
    local["schemaVersion"] = json!(4);
    reject_record(&local);
}
