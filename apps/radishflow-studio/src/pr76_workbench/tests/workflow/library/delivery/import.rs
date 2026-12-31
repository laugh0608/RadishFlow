//! Receive an external snapshot through the picker, the review screen and the
//! final confirmation. Check the published files independently of the view.
use super::*;
use std::os::unix::fs::MetadataExt;

mod consent;

pub(in super::super) fn proposal(c: &mut Client, path: &Path) -> ImportProposal {
    let before = files(c.root.path());
    c.ok(InspectImport);
    let picker = c.w.take_picker().unwrap();
    assert!(picker.is_inspection());
    select(c, picker, path);
    c.finish(Outcome::Accepted);
    let DeliveryView::Inspection {
        report,
        import: Some(import),
    } = delivery(c)
    else {
        panic!("expected an importable delivery");
    };
    assert!(report.compatible && report.inputs.is_some());
    assert_eq!(
        report.file_sha256,
        rf_store::sha256_hex(&fs::read(path).unwrap())
    );
    assert!(!import.inspection_id.is_empty());
    assert!(c.view.graph.is_none() && c.view.result.is_none());
    assert_eq!(files(c.root.path()), before);
    import.as_ref().clone()
}

fn prepare(c: &mut Client, p: &ImportProposal, name: &str, another: bool) -> Command {
    let DeliveryView::Inspection { report, .. } = delivery(c) else {
        panic!("inspection missing");
    };
    let expected = report.clone();
    let before = files(c.root.path());
    c.ok(PrepareImport {
        inspection_id: p.inspection_id.clone(),
        name: name.into(),
        another,
    });
    let DeliveryView::ImportConfirmation {
        report,
        confirmation_id,
        name: proposed,
        another: repeat,
    } = delivery(c)
    else {
        panic!("final import review missing");
    };
    assert_eq!(report, &expected);
    assert_eq!(proposed, name);
    assert_eq!(*repeat, another);
    assert_ne!(confirmation_id, &p.inspection_id);
    assert!(c.library_view().active.is_none());
    assert_eq!(files(c.root.path()), before);
    ConfirmImport {
        confirmation_id: confirmation_id.clone(),
    }
}

pub(in super::super) fn confirmation(c: &mut Client, path: &Path, name: &str) -> Command {
    let p = proposal(c, path);
    assert!(p.existing.is_empty());
    prepare(c, &p, name, false)
}

fn paused(c: &Client) {
    assert_eq!(c.view.controls.phase, Phase::Idle);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.controls.reviewing_saved && !c.view.controls.dirty);
    assert!(!c.view.controls.can_resume && c.view.controls.history_id.is_none());
    assert!(c.view.result.is_none() && c.view.controls.run_id.is_none());
    assert_eq!(c.view.package, PackageView::default());
    assert!(c.library_view().delivery.is_none());
}

fn history(c: &Client) -> &HistoryView {
    c.library_view().history.as_deref().unwrap()
}

pub(super) fn receive(c: &mut Client, path: &Path, confirm: Command) -> PathBuf {
    let session = c.session.clone();
    let bytes = fs::read(path).unwrap();
    let envelope = json(path);
    let m: Value = serde_json::from_str(envelope["manifestUtf8"].as_str().unwrap()).unwrap();
    c.ok(confirm);
    c.finish(Outcome::Accepted);
    paused(c);
    assert_ne!(c.session, session);
    assert_eq!(fs::read(path).unwrap(), bytes);
    let e = c.library_view().active.as_ref().unwrap();
    let h = history(c);
    assert_eq!((e.generation, e.base_version, e.version_count), (0, 0, 1));
    assert!(!e.differs_from_base && !e.differs_from_v0 && e.origin.is_none());
    assert_eq!(h.versions.len(), 1);
    let v0 = &h.versions[0];
    let software = &c.library_view().software_version;
    assert_eq!(v0.software_version.as_ref(), Some(software));
    assert_eq!(v0.parent_snapshot_id, None);
    assert_eq!(v0.number, 0);
    assert_eq!(v0.inputs, h.current);
    assert_eq!(v0.inputs, h.saved);
    assert_eq!(v0.snapshot_id, h.base_snapshot_id);
    assert_ne!(e.case_id, v0.snapshot_id);
    for id in [&e.case_id, &v0.snapshot_id] {
        assert_ne!(m["source"]["caseId"], *id);
        assert_ne!(m["source"]["snapshotId"], *id);
    }
    let idx = index(&c.root, &e.case_id);
    let body = idx.with_file_name("v0.rfproj.json");
    assert_eq!(files(idx.parent().unwrap()).len(), 2);
    assert_eq!(fs::metadata(&body).unwrap().nlink(), 1);
    assert_eq!(fs::read_to_string(body).unwrap(), envelope["projectUtf8"]);
    let record = json(&idx);
    assert_eq!(record["schemaVersion"], 4);
    assert_eq!(record["caseId"], e.case_id);
    assert_eq!(record["name"], e.name);
    assert_eq!(record["softwareVersion"], *software);
    assert!(record.get("origin").is_none() && record.get("versions").is_none());
    assert_eq!(record["requirements"], m["requirements"]);
    assert_eq!(record["v0"]["snapshotId"], v0.snapshot_id);
    assert_eq!(record["v0"]["sha256"], m["projectSha256"]);
    assert_eq!(record["v0"]["writtenWithVersion"], m["writtenWithVersion"]);
    assert_eq!(record["working"]["generation"], 0);
    assert_eq!(record["working"]["baseSnapshotId"], v0.snapshot_id);
    assert_eq!(record["working"]["sha256"], m["projectSha256"]);
    assert_eq!(
        record["working"]["lastSavedWithVersion"],
        m["writtenWithVersion"]
    );
    assert_eq!(record["working"]["savedAtMs"], record["createdAtMs"]);
    assert_eq!(
        record["externalOrigin"],
        json!({
            "fileSha256": rf_store::sha256_hex(&bytes),
            "manifestSha256": envelope["manifestSha256"],
            "projectSha256": m["projectSha256"],
            "source": m["source"],
            "caseSoftwareVersion": m["caseSoftwareVersion"],
            "snapshotSoftwareVersion": m["snapshotSoftwareVersion"],
            "writtenWithVersion": m["writtenWithVersion"],
            "exportedWithVersion": m["exportedWithVersion"],
        })
    );
    assert_eq!(
        serde_json::to_value(e.external_origin.as_ref().unwrap()).unwrap(),
        record["externalOrigin"]
    );
    idx
}

fn resume(c: &mut Client, expected: &AcceptedResult) -> String {
    paused(c);
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    assert!(c.view.result.is_none() && c.view.controls.can_resume);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    c.ok(ResumeAuto);
    c.settle();
    let id = c.readings(5.071318);
    assert_ne!(id, expected.result_id);
    assert_eq!(
        c.view.result.as_ref().unwrap().readings.streams,
        expected.readings.streams
    );
    id
}

fn sender(path: &Path) -> (Client, AcceptedResult) {
    let mut a = fresh();
    a.create("C");
    let candidate_id = a.candidate();
    a.ok(ConfirmPackage { candidate_id });
    a.finish(Outcome::Accepted);
    a.settle();
    a.heat("40");
    a.settle();
    let result = a.view.result.clone().unwrap();
    a.ok(PauseAuto);
    freeze(&mut a);
    branch(&mut a, 0);
    a.heat("45");
    freeze(&mut a);
    branch(&mut a, 1);
    a.heat("42");
    a.save_managed();
    assert_eq!(history(&a).saved.heater_duty_w, 42_000.);
    export(&mut a, path, 1, true);
    (a, result)
}

fn open_copy(c: &mut Client, record: &Value) {
    let listed = c
        .library_view()
        .entries
        .iter()
        .find(|e| record["caseId"] == e.case_id)
        .unwrap();
    assert_eq!(
        serde_json::to_value(&listed.external_origin).unwrap(),
        record["externalOrigin"]
    );
    c.ok(open(listed));
    c.finish(Outcome::Accepted);
    paused(c);
    assert_eq!(entry(c).case_id, record["caseId"]);
    assert_eq!(history(c).current.heater_duty_w, 40_000.);
}

#[test]
fn independent_imports_reopen_solve_and_branch_without_the_sender_or_delivery() {
    let (_lease, path) = external();
    let (mut a, expected) = sender(&path);
    let source = a.root.path().join("cases");
    let source_before = files(&source);
    let mut b = fresh();
    b.create("C_Copy");
    let local = index(&b.root, &entry(&b).case_id);
    let untouched = files(local.parent().unwrap());
    b.ok(CloseCase);
    b.list();

    let p = proposal(&mut b, &path);
    assert!(p.existing.is_empty());
    assert_eq!(p.suggested_name, "C_Copy_2");
    let confirm = prepare(&mut b, &p, &p.suggested_name, false);
    let first = receive(&mut b, &path, confirm.clone());
    assert_eq!(entry(&b).name, "C_Copy_2");
    assert_eq!(history(&b).current, history(&a).versions[1].inputs);
    let original = json(&first);
    let old_result = resume(&mut b, &expected);
    let old_save = SaveCopy {
        save_id: b.view.controls.save_id.clone().unwrap(),
    };
    let delayed_request = b.request(old_save.clone());
    b.ok(CloseCase);
    b.list();
    b.reject(confirm);
    assert_eq!(b.library_view().entries.len(), 2);

    let p = proposal(&mut b, &path);
    assert_eq!(p.existing.len(), 1);
    assert_eq!(p.existing[0].case_id, original["caseId"]);
    assert_eq!(p.existing[0].name, "C_Copy_2");
    b.reject(PrepareImport {
        inspection_id: p.inspection_id.clone(),
        name: "另一份".into(),
        another: false,
    });
    let confirm = prepare(&mut b, &p, "另一份", true);
    let second = receive(&mut b, &path, confirm);
    let delayed_reply = b.w.dispatch(delayed_request);
    assert_eq!(delayed_reply.outcome, Outcome::Rejected);
    assert!(delayed_reply.data.is_none());
    b.reject(old_save);
    paused(&b);
    let other = json(&second);
    assert_eq!(other["name"], "另一份");
    assert_eq!(original["externalOrigin"], other["externalOrigin"]);
    assert_ne!(original["caseId"], other["caseId"]);
    assert_ne!(original["v0"]["snapshotId"], other["v0"]["snapshotId"]);
    assert_ne!(
        fs::metadata(first.with_file_name("v0.rfproj.json"))
            .unwrap()
            .ino(),
        fs::metadata(second.with_file_name("v0.rfproj.json"))
            .unwrap()
            .ino()
    );
    assert_eq!(files(&source), source_before);
    let copies = files(b.root.path());
    a.heat("47");
    a.save_managed();
    assert_eq!(files(b.root.path()), copies);
    let root = b.root.clone();
    drop(b);
    let sender_root = a.root.clone();
    drop(a);
    fs::rename(&source, sender_root.path().join("archived")).unwrap();
    fs::rename(&path, path.with_file_name("moved")).unwrap();

    let mut b = Client::library(root, "26.12.5");
    let before = files(second.parent().unwrap());
    open_copy(&mut b, &original);
    let run = resume(&mut b, &expected);
    assert_ne!(run, old_result);
    b.ok(PauseAuto);
    b.heat("38");
    b.save_managed();
    freeze(&mut b);
    branch(&mut b, 0);
    b.heat("41");
    freeze(&mut b);
    let h = history(&b);
    assert_eq!(h.versions.len(), 3);
    for v in &h.versions[1..] {
        assert_eq!(
            v.parent_snapshot_id.as_ref(),
            Some(&h.versions[0].snapshot_id)
        );
    }
    assert_eq!(json(&first)["schemaVersion"], 4);
    assert_eq!(json(&first)["externalOrigin"], original["externalOrigin"]);
    assert_eq!(json(&first)["v0"], original["v0"]);
    assert_eq!(files(second.parent().unwrap()), before);
    b.ok(CloseCase);
    b.list();
    let before = files(first.parent().unwrap());
    open_copy(&mut b, &other);
    assert_ne!(resume(&mut b, &expected), run);
    b.ok(PauseAuto);
    b.heat("39");
    b.save_managed();
    assert_eq!(json(&second)["working"]["generation"], 1);
    assert_eq!(json(&second)["externalOrigin"], other["externalOrigin"]);
    assert_eq!(files(first.parent().unwrap()), before);
    assert_eq!(files(local.parent().unwrap()), untouched);
}

fn rewrite_manifest(path: &Path, manifest: &Value) {
    let mut envelope = json(path);
    let text = manifest.to_string();
    envelope["manifestSha256"] = json!(rf_store::sha256_hex(text.as_bytes()));
    envelope["manifestUtf8"] = json!(text);
    fs::write(path, envelope.to_string()).unwrap();
}

#[test]
fn sender_ids_and_equal_project_bytes_neither_match_nor_authorize_a_local_case() {
    let (_lease, path) = external();
    let mut manifest = export(&mut home(), &path, 0, true);
    let mut b = fresh();
    let confirm = confirmation(&mut b, &path, "B");
    let idx = receive(&mut b, &path, confirm);
    let before = files(idx.parent().unwrap());
    let id = entry(&b).case_id.clone();
    manifest["source"]["caseId"] = json!(id);
    manifest["source"]["snapshotId"] = json!(history(&b).base_snapshot_id);
    b.ok(CloseCase);
    b.list();
    let moved = path.with_file_name("renamed.rfcase.json");
    fs::rename(&path, &moved).unwrap();
    let p = proposal(&mut b, &moved);
    assert_eq!(p.existing.len(), 1);
    assert_eq!(p.existing[0].case_id, id);
    b.ok(DismissDelivery);

    rewrite_manifest(&moved, &manifest);
    let p = proposal(&mut b, &moved);
    assert!(p.existing.is_empty());
    b.ok(DismissDelivery);
    assert_eq!(
        b.reject(OpenCase {
            case_id: id.clone(),
            preview_id: p.inspection_id
        }),
        stale().code
    );
    let confirm = confirmation(&mut b, &moved, "B2");
    receive(&mut b, &moved, confirm);
    b.heat("38");
    b.save_managed();
    assert_eq!(files(idx.parent().unwrap()), before);
}

#[test]
fn hidden_template_keeps_unknown_versions_and_undeclared_package() {
    let (_lease, path) = external();
    let mut a = home();
    let mut manifest = export(&mut a, &path, 0, false);
    for field in [
        "caseSoftwareVersion",
        "snapshotSoftwareVersion",
        "writtenWithVersion",
    ] {
        manifest[field] = Value::Null;
    }
    rewrite_manifest(&path, &manifest);
    let mut b = fresh();
    let p = proposal(&mut b, &path);
    assert_eq!(p.suggested_name, "外部副本");
    let DeliveryView::Inspection { report, .. } = delivery(&b) else {
        unreachable!()
    };
    assert!(
        report.checks[..3]
            .iter()
            .all(|row| row.status == CheckStatus::Notice && row.detail.contains("未知"))
    );
    let confirm = prepare(&mut b, &p, &p.suggested_name, false);
    let idx = receive(&mut b, &path, confirm);
    assert_eq!(entry(&b).name, "外部副本");
    let raw = json(&idx);
    assert_eq!(raw["externalOrigin"]["source"], json!({"mode":"hidden"}));
    let body = json(&idx.with_file_name("v0.rfproj.json"));
    assert!(body["document"]["flowsheet"].get("thermo").is_none());
    assert!(!raw.to_string().contains(&entry(&a).case_id));
    b.ok(CloseCase);
    b.list();
    b.open_entry();
    paused(&b);
    assert_eq!(history(&b).versions[0].written_with_version, None);
    assert_eq!(entry(&b).last_saved_with_version, None);
    assert!(b.view.graph.as_ref().unwrap().property_package_id.is_none());
    let candidate_id = b.candidate();
    b.ok(ConfirmPackage { candidate_id });
    b.finish(Outcome::Accepted);
    assert!(b.view.result.is_none() && b.view.controls.can_resume);
}

#[test]
fn reexport_and_local_fork_stop_at_the_receiving_case() {
    let (_lease, path) = external();
    let mut a = fresh();
    a.create("ExternalAncestor");
    a.heat("40");
    freeze(&mut a);
    let manifest = export(&mut a, &path, 1, true);
    let mut b = fresh();
    let confirm = confirmation(&mut b, &path, "ReceivingCase");
    let idx = receive(&mut b, &path, confirm);
    let local = entry(&b).case_id.clone();
    let v0 = history(&b).base_snapshot_id.clone();
    let prior = json(&idx);
    let secrets = [
        "ExternalAncestor",
        "PrivateTitle",
        "PrivateNote",
        &entry(&a).case_id,
        manifest["source"]["snapshotId"].as_str().unwrap(),
        prior["externalOrigin"]["fileSha256"].as_str().unwrap(),
        prior["externalOrigin"]["manifestSha256"].as_str().unwrap(),
    ];
    let (_other, next) = external();
    for disclose in [true, false] {
        let sent = export(&mut b, &next, 0, disclose);
        let text = fs::read_to_string(&next).unwrap();
        for secret in secrets {
            assert!(!text.contains(secret));
        }
        if disclose {
            assert_eq!(
                sent["source"],
                json!({
                    "mode":"direct", "caseName":"ReceivingCase", "caseId":local,
                    "snapshotId":v0, "number":0
                })
            );
        } else {
            assert_eq!(sent["source"], json!({"mode":"hidden"}));
            for private in ["ReceivingCase", &local, &v0] {
                assert!(!text.contains(private));
            }
        }
    }
    b.ok(CloseCase);
    b.list();
    b.ok(PreviewFork {
        case_id: local.clone(),
        preview_id: entry(&b).preview_id.clone().unwrap(),
    });
    b.finish(Outcome::Accepted);
    b.ok(ForkCase {
        fork_id: b.library_view().fork.as_ref().unwrap().fork_id.clone(),
        snapshot_id: v0.clone(),
        name: "LocalFork".into(),
    });
    b.finish(Outcome::Accepted);
    let fork = json(&index(&b.root, &entry(&b).case_id));
    assert_eq!(fork["schemaVersion"], 3);
    assert_eq!(fork["origin"]["caseId"], local);
    assert_eq!(fork["origin"]["snapshotId"], v0);
    assert!(fork.get("externalOrigin").is_none() && entry(&b).external_origin.is_none());
    for secret in secrets {
        assert!(!fork.to_string().contains(secret));
    }
}
