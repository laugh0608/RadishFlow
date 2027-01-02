//! Drive the native picker boundary through the same serialized commands as the
//! workbench. Every output directory is outside the application data directory.
use super::*;
use std::{
    collections::BTreeMap,
    env,
    os::unix::fs::{PermissionsExt, symlink},
};

pub(super) mod import;

pub(super) const OUTPUT: &str = "selected.rfcase.json";
const HIDDEN: &str = "RadishFlow.rfcase.json";

fn external() -> (PropertyPackageCacheRoot, PathBuf) {
    let root = PropertyPackageCacheRoot::temporary("recipient").unwrap();
    let path = root.path().canonicalize().unwrap().join(OUTPUT);
    (root, path)
}

fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            result.extend(files(&entry.path()));
        } else {
            result.insert(entry.path(), fs::read(entry.path()).unwrap());
        }
    }
    result
}

fn home() -> Client {
    let mut c = fresh();
    c.create("C");
    c.ok(CloseCase);
    c.list();
    c
}

fn entry(c: &Client) -> &CaseEntry {
    let library = c.library_view();
    library
        .active
        .as_ref()
        .unwrap_or_else(|| &library.entries[0])
}

fn delivery(c: &Client) -> &DeliveryView {
    c.library_view().delivery.as_deref().unwrap()
}

fn preview(c: &mut Client) {
    let e = entry(c).clone();
    c.ok(PreviewExport {
        case_id: e.case_id.clone(),
        preview_id: e.preview_id.unwrap(),
    });
    c.finish(Outcome::Accepted);
    let DeliveryView::Preview {
        case_id, history, ..
    } = delivery(c)
    else {
        panic!("preview missing");
    };
    assert_eq!(case_id, &e.case_id);
    assert_eq!(history.versions.len(), e.version_count as usize);
    assert_eq!(
        history.base_snapshot_id,
        history.versions[e.base_version as usize].snapshot_id
    );
}

fn choose(c: &mut Client, number: usize, disclose: bool) -> Picker {
    let DeliveryView::Preview {
        export_id, history, ..
    } = delivery(c)
    else {
        panic!("preview missing");
    };
    c.ok(ChooseExport {
        export_id: export_id.clone(),
        snapshot_id: history.versions[number].snapshot_id.clone(),
        disclose,
    });
    let ticket = c.w.take_picker().unwrap();
    assert!(!ticket.is_inspection());
    assert!(c.w.take_picker().is_none());
    if !disclose {
        assert_eq!(ticket.export_name(), Some(HIDDEN));
    }
    ticket
}

fn select(c: &mut Client, ticket: Picker, path: &Path) {
    let reply =
        c.w.finish_delivery_picker(ticket.clone(), Ok(Some(path.into())))
            .unwrap();
    check_wire(&reply, path.parent().unwrap());
    c.accept(reply, Outcome::Accepted);
    assert!(c.w.finish_delivery_picker(ticket, Ok(None)).is_none());
}

fn destination(c: &mut Client, path: &Path, number: usize, disclose: bool) -> Command {
    preview(c);
    let ticket = choose(c, number, disclose);
    select(c, ticket, path);
    c.finish(Outcome::Accepted);
    let DeliveryView::Destination {
        confirmation_id,
        number: selected,
        file_name,
        overwrite,
        report,
    } = delivery(c)
    else {
        panic!("confirmation missing");
    };
    assert!(report.compatible);
    assert_eq!(*selected as usize, number);
    assert_eq!(file_name, path.file_name().unwrap().to_str().unwrap());
    assert_eq!(*overwrite, path.exists());
    ConfirmExport {
        confirmation_id: confirmation_id.clone(),
    }
}

pub(super) fn export(c: &mut Client, path: &Path, number: usize, disclose: bool) -> Value {
    let prior = fs::read(path).ok();
    let confirm = destination(c, path, number, disclose);
    assert_eq!(fs::read(path).ok(), prior);
    c.ok(confirm);
    c.finish(Outcome::Accepted);
    let DeliveryView::Exported { file_name, warning } = delivery(c) else {
        panic!("publication receipt missing");
    };
    assert_eq!(file_name, OUTPUT);
    assert!(warning.is_none());
    c.ok(DismissDelivery);
    let envelope = json(path);
    serde_json::from_str(envelope["manifestUtf8"].as_str().unwrap()).unwrap()
}

fn inspect(c: &mut Client, path: &Path, compatible: bool) -> Value {
    let view = c.view.clone();
    let session = c.session.clone();
    let before = files(c.root.path());
    let bytes = fs::read(path).unwrap();
    c.ok(InspectDelivery);
    let ticket = c.w.take_picker().unwrap();
    assert!(ticket.is_inspection() && ticket.export_name().is_none());
    select(c, ticket, path);
    c.finish(Outcome::Accepted);
    let DeliveryView::Inspection { report, import } = delivery(c) else {
        panic!("compatibility report missing");
    };
    assert_eq!(report.compatible, compatible);
    assert!(import.is_none());
    assert_eq!(report.inputs.is_some(), compatible);
    assert_eq!(
        report
            .checks
            .iter()
            .any(|x| x.status == CheckStatus::Blocked),
        !compatible
    );
    let wire = serde_json::to_string(report).unwrap();
    assert!(!wire.contains(path.parent().unwrap().to_str().unwrap()));
    assert!(!wire.contains("projectUtf8") && !wire.contains("manifestUtf8"));
    let report: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(report["fileSha256"], rf_store::sha256_hex(&bytes));
    c.ok(DismissDelivery);
    assert_eq!(c.view, view);
    assert_eq!(c.session, session);
    assert_eq!(files(c.root.path()), before);
    assert_eq!(fs::read(path).unwrap(), bytes);
    report
}

fn freeze(c: &mut Client) {
    c.ok(SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "PrivateTitle".into(),
        note: "PrivateNote".into(),
    });
    c.finish(Outcome::Accepted);
}

fn branch(c: &mut Client, number: usize) {
    let history = c.library_view().history.as_ref().unwrap();
    c.ok(ContinueVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        snapshot_id: history.versions[number].snapshot_id.clone(),
        choice: BranchChoice::Continue,
    });
    c.finish(Outcome::Accepted);
}

#[test]
fn active_exports_exactly_one_selected_snapshot_without_touching_the_live_session() {
    let mut c = fresh();
    c.create("PrivateCase");
    c.heat("40");
    freeze(&mut c);
    branch(&mut c, 0);
    c.heat("45");
    freeze(&mut c);
    branch(&mut c, 1);
    c.heat("42");
    c.save_managed();
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.ok(ResumeAuto);
    c.settle();
    c.heat("43");
    c.settle();
    let history_id = c.view.controls.history_id.clone().unwrap();
    c.update(Feed, "1e-");
    assert!(c.view.result.is_some() && c.view.controls.dirty);
    assert_eq!(c.view.controls.pending_drafts, 1);
    let view = c.view.clone();
    let session = c.session.clone();
    let document = |c: &Client| {
        c.w.project
            .as_ref()
            .unwrap()
            .app
            .workspace
            .document_path
            .clone()
    };
    let original = document(&c);
    let case_id = entry(&c).case_id.clone();
    let idx = index(&c.root, &case_id);
    let before = files(idx.parent().unwrap());
    let h = view.library.as_ref().unwrap().history.as_ref().unwrap();
    assert_eq!(h.saved.heater_duty_w, 42_000.);
    assert_eq!(h.current.heater_duty_w, 43_000.);
    let (_lease, path) = external();
    let mut receiver = fresh();
    for (n, v) in h.versions.iter().enumerate() {
        let manifest = export(&mut c, &path, n, false);
        let file = if n == 0 {
            "v0.rfproj.json".to_owned()
        } else {
            format!("work-{}.rfproj.json", v.sha256)
        };
        let body = json(&path)["projectUtf8"]
            .as_str()
            .unwrap()
            .as_bytes()
            .to_vec();
        assert_eq!(body, before[&idx.with_file_name(file)]);
        assert_eq!(manifest["projectSha256"], v.sha256);
        assert_eq!(manifest["source"], json!({"mode":"hidden"}));
        assert!(manifest.get("number").is_none());
        let wire = fs::read_to_string(&path).unwrap();
        for secret in [
            "PrivateCase",
            "PrivateTitle",
            "PrivateNote",
            &case_id,
            &v.snapshot_id,
        ] {
            assert!(!wire.contains(secret));
        }
        let report = inspect(&mut receiver, &path, true);
        assert_eq!(report["projectSha256"], v.sha256);
        assert_eq!(report["source"], manifest["source"]);
        assert!(report.get("number").is_none());
        assert_eq!(c.view, view);
        assert_eq!(c.session, session);
        assert_eq!(document(&c), original);
        assert_eq!(files(idx.parent().unwrap()), before);
    }
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    assert_eq!(c.view.controls.history_id.as_ref(), Some(&history_id));
    c.ok(PauseAuto);
    c.ok(Undo { history_id });
    assert_eq!(
        c.library_view()
            .history
            .as_ref()
            .unwrap()
            .current
            .heater_duty_w,
        42_000.
    );
}

#[test]
fn home_export_preserves_all_software_stamps_and_discloses_only_the_selected_source() {
    let mut c = fresh();
    c.create("C");
    c.heat("40");
    c.save_managed();
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root.clone(), "26.12.3");
    c.open_entry();
    freeze(&mut c);
    let v1 = c.library_view().history.as_ref().unwrap().versions[1].clone();
    drop(c);
    let mut c = Client::library(root, "26.12.4");
    let (_lease, path) = external();
    let manifest = export(&mut c, &path, 1, true);
    assert_eq!(
        manifest["source"],
        json!({
            "mode":"direct", "caseName":"C", "caseId":entry(&c).case_id,
            "snapshotId":v1.snapshot_id, "number":1
        })
    );
    assert_eq!(manifest["writtenWithVersion"], "26.12.2");
    assert_eq!(manifest["caseSoftwareVersion"], "26.12.2");
    assert_eq!(manifest["snapshotSoftwareVersion"], "26.12.3");
    assert_eq!(manifest["exportedWithVersion"], "26.12.4");
    assert!(!fs::read_to_string(&path).unwrap().contains("Private"));
    assert!(c.w.project.is_none());
    for build in ["26.11.1", "26.12.5"] {
        let mut receiver = Client::library(
            PropertyPackageCacheRoot::temporary("receiver").unwrap(),
            build,
        );
        let report = inspect(&mut receiver, &path, true);
        for key in [
            "source",
            "writtenWithVersion",
            "caseSoftwareVersion",
            "snapshotSoftwareVersion",
            "exportedWithVersion",
        ] {
            assert_eq!(report[key], manifest[key]);
        }
        let confirm = import::confirmation(&mut receiver, &path, "C_Copy");
        import::receive(&mut receiver, &path, confirm);
    }
}

#[test]
fn a_fork_discloses_only_itself_and_never_the_local_ancestor() {
    let mut c = fresh();
    c.create("AncestorMarker");
    let ancestor = entry(&c).case_id.clone();
    c.ok(CloseCase);
    c.list();
    c.ok(PreviewFork {
        case_id: ancestor.clone(),
        preview_id: entry(&c).preview_id.clone().unwrap(),
    });
    c.finish(Outcome::Accepted);
    let fork = c.library_view().fork.as_ref().unwrap();
    let snapshot_id = fork.history.versions[0].snapshot_id.clone();
    c.ok(ForkCase {
        fork_id: fork.fork_id.clone(),
        snapshot_id: snapshot_id.clone(),
        name: "LocalCopy".into(),
    });
    c.finish(Outcome::Accepted);
    let (_lease, path) = external();
    for disclose in [true, false] {
        let manifest = export(&mut c, &path, 0, disclose);
        let raw = fs::read_to_string(&path).unwrap();
        for secret in ["AncestorMarker", &ancestor, &snapshot_id] {
            assert!(!raw.contains(secret));
        }
        if disclose {
            assert_eq!(manifest["source"]["caseId"], entry(&c).case_id);
            assert_eq!(manifest["source"]["caseName"], "LocalCopy");
        } else {
            assert!(!raw.contains("LocalCopy") && !raw.contains(&entry(&c).case_id));
        }
    }
}

#[test]
fn commands_do_not_accept_paths_or_page_supplied_authority() {
    for command in [
        PreviewExport {
            case_id: "C".into(),
            preview_id: "1".into(),
        },
        ChooseExport {
            export_id: "1".into(),
            snapshot_id: "s".into(),
            disclose: false,
        },
        ConfirmExport {
            confirmation_id: "2".into(),
        },
        InspectDelivery,
        InspectImport,
        PrepareImport {
            inspection_id: "3".into(),
            name: "C_Copy".into(),
            another: false,
        },
        ConfirmImport {
            confirmation_id: "4".into(),
        },
        DismissDelivery,
    ] {
        for field in [
            "path",
            "projectUtf8",
            "source",
            "softwareVersion",
            "overwrite",
            "scope",
        ] {
            let mut value = serde_json::to_value(&command).unwrap();
            value["payload"][field] = json!("override");
            assert!(
                serde_json::from_value::<Command>(value.clone()).is_err(),
                "{value}"
            );
        }
    }
}

#[test]
fn disclosure_and_destination_do_not_survive_cancellation_reselection_or_replay() {
    let mut c = home();
    let (_lease, path) = external();
    let prior = destination(&mut c, &path.with_file_name("C_V0.rfcase.json"), 0, true);
    preview(&mut c);
    c.reject(prior);
    let DeliveryView::Preview {
        export_id, history, ..
    } = delivery(&c)
    else {
        panic!("preview missing");
    };
    let version = &history.versions[0];
    let invalid = [
        (export_id.clone(), "not-frozen".into()),
        ("stale".into(), version.snapshot_id.clone()),
    ];
    for (export_id, snapshot_id) in invalid {
        c.reject(ChooseExport {
            export_id,
            snapshot_id,
            disclose: true,
        });
        assert!(c.w.take_picker().is_none());
    }
    let ticket = choose(&mut c, 0, true);
    assert_eq!(ticket.export_name(), Some("C_V0.rfcase.json"));
    let reply =
        c.w.finish_delivery_picker(ticket.clone(), Ok(None))
            .unwrap();
    c.accept(reply, Outcome::Cancelled);
    let hidden = choose(&mut c, 0, false);
    assert!(
        c.w.finish_delivery_picker(ticket, Ok(Some(path.clone())))
            .is_none()
    );
    select(&mut c, hidden, &path);
    c.finish(Outcome::Accepted);
    let DeliveryView::Destination {
        confirmation_id,
        report,
        ..
    } = delivery(&c)
    else {
        panic!("confirmation missing");
    };
    assert_eq!(report.source, DeliverySource::Hidden {});
    let stale = ConfirmExport {
        confirmation_id: confirmation_id.clone(),
    };
    c.ok(DismissDelivery);
    assert!(c.library_view().delivery.is_none());
    c.reject(stale.clone());
    let confirm = destination(&mut c, &path, 0, true);
    c.reject(stale);
    assert!(!path.exists());
    c.ok(confirm.clone());
    c.finish(Outcome::Accepted);
    let bytes = fs::read(&path).unwrap();
    c.reject(confirm);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(files(path.parent().unwrap()).len(), 1);
}

#[test]
fn extension_is_applied_before_overwrite_review_and_consent_is_bound_to_the_view() {
    let mut c = home();
    let (_lease, path) = external();
    fs::write(&path, b"prior").unwrap();
    preview(&mut c);
    let ticket = choose(&mut c, 0, true);
    select(&mut c, ticket, &path.with_file_name("selected"));
    c.finish(Outcome::Accepted);
    let DeliveryView::Destination {
        confirmation_id,
        file_name,
        overwrite,
        ..
    } = delivery(&c)
    else {
        panic!("confirmation missing");
    };
    assert!(*overwrite);
    assert_eq!(file_name, OUTPUT);
    let confirm = ConfirmExport {
        confirmation_id: confirmation_id.clone(),
    };
    c.reattach();
    assert!(c.library_view().delivery.is_none());
    c.reject(confirm);
    assert_eq!(fs::read(&path).unwrap(), b"prior");
    assert_eq!(files(path.parent().unwrap()).len(), 1);
    c.list();
    preview(&mut c);
    let ticket = choose(&mut c, 0, false);
    c.reattach();
    let reply =
        c.w.finish_delivery_picker(ticket, Ok(Some(path.clone())))
            .unwrap();
    assert!(reply.request_id.is_none());
    c.accept(reply, Outcome::Cancelled);
    assert!(c.w.take_picker().is_none());
    assert_eq!(fs::read(&path).unwrap(), b"prior");
}

#[test]
fn application_directories_symlinks_and_file_aliases_are_not_export_destinations() {
    for kind in [
        "managed",
        "application",
        "package",
        "symlink",
        "hardlink",
        "linked_parent",
        "directory",
        "read_only",
    ] {
        let mut c = home();
        if kind == "package" {
            c.open_entry();
        }
        let (_lease, mut path) = external();
        let outside = path.parent().unwrap().to_owned();
        let case = index(&c.root, &entry(&c).case_id);
        let cases = c.root.path().join("cases");
        let source = files(&cases);
        preview(&mut c);
        let ticket = choose(&mut c, 0, false);
        match kind {
            "managed" => path = case.with_file_name(OUTPUT),
            "application" => path = c.root.path().join(OUTPUT),
            "package" => path = c.w.package_directory().join(OUTPUT),
            "symlink" => symlink(&case, &path).unwrap(),
            "hardlink" => fs::hard_link(&case, &path).unwrap(),
            "linked_parent" => {
                symlink(&outside, outside.join("alias")).unwrap();
                path = outside.join("alias").join(OUTPUT);
            }
            "directory" => fs::create_dir(&path).unwrap(),
            "read_only" => {
                fs::write(&path, b"immutable").unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
            }
            _ => unreachable!(),
        }
        let count = fs::read_dir(&outside).unwrap().count();
        select(&mut c, ticket, &path);
        c.finish(Outcome::Rejected);
        assert!(!matches!(
            c.library_view().delivery.as_deref(),
            Some(DeliveryView::Destination { .. })
        ));
        assert_eq!(files(&cases), source);
        assert_eq!(fs::read_dir(&outside).unwrap().count(), count);
        if matches!(
            kind,
            "application" | "managed" | "package" | "linked_parent"
        ) {
            assert!(!path.exists());
        } else if kind == "read_only" {
            assert_eq!(fs::read(&path).unwrap(), b"immutable");
        }
    }
}

fn wait_for_stage(c: &Client, path: &Path) -> PathBuf {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let pending: Vec<_> = files(path.parent().unwrap())
        .into_keys()
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".rfcase-")
        })
        .collect();
    assert_eq!(pending.len(), 1);
    pending.into_iter().next().unwrap()
}

#[test]
fn identical_bytes_in_replaced_directories_need_a_fresh_preview() {
    for replace_source in [true, false] {
        let mut c = home();
        let (_lease, outside) = external();
        let folder = outside.with_file_name("output");
        fs::create_dir(&folder).unwrap();
        let path = folder.join(OUTPUT);
        let source = index(&c.root, &entry(&c).case_id);
        let confirm = destination(&mut c, &path, 0, false);
        let target = if replace_source {
            source.parent().unwrap()
        } else {
            &folder
        };
        let initial = files(target);
        let moved = outside.with_file_name("moved");
        fs::rename(target, &moved).unwrap();
        fs::create_dir(target).unwrap();
        for (name, bytes) in &initial {
            fs::write(name, bytes).unwrap();
        }
        c.ok(confirm);
        c.finish(Outcome::Rejected);
        assert_eq!(files(target), initial);
        assert!(!path.exists());
        assert!(!moved.join(OUTPUT).exists());
    }
}

#[test]
fn publication_rechecks_source_target_and_staged_bytes_after_the_worker_finishes() {
    for mutation in [
        "appeared",
        "gone",
        "modified",
        "replaced",
        "manifest",
        "snapshot",
        "temp",
        "other_temp",
    ] {
        let mut c = home();
        let (_lease, path) = external();
        if mutation != "appeared" {
            fs::write(&path, b"prior").unwrap();
        }
        let case = index(&c.root, &entry(&c).case_id);
        let confirm = destination(&mut c, &path, 0, false);
        c.ok(confirm.clone());
        let pending = wait_for_stage(&c, &path);
        match mutation {
            "appeared" | "modified" => fs::write(&path, b"external").unwrap(),
            "gone" => fs::remove_file(&path).unwrap(),
            "replaced" => {
                fs::rename(&path, path.with_file_name("old")).unwrap();
                fs::write(&path, b"prior").unwrap();
            }
            "manifest" => {
                let mut record = json(&case);
                record["name"] = json!("source_changed");
                fs::write(&case, serde_json::to_vec(&record).unwrap()).unwrap();
            }
            "snapshot" => fs::write(case.with_file_name("v0.rfproj.json"), b"changed").unwrap(),
            "temp" => fs::write(&pending, b"damaged").unwrap(),
            "other_temp" => {
                fs::rename(&pending, path.with_file_name("moved")).unwrap();
                fs::write(&pending, b"someone else's file").unwrap();
            }
            _ => unreachable!(),
        }
        let mut expected = files(path.parent().unwrap());
        if mutation != "other_temp" {
            expected.remove(&pending);
        }
        c.finish(Outcome::Rejected);
        c.reject(confirm);
        assert_eq!(files(path.parent().unwrap()), expected, "{mutation}");
    }
}

#[test]
fn unsupported_dependency_returns_a_read_only_report_without_exposing_inputs() {
    let mut c = home();
    let (_lease, path) = external();
    let mut manifest = export(&mut c, &path, 0, false);
    manifest["requirements"]["packageId"] = json!("untrusted/path");
    let manifest = manifest.to_string();
    let mut envelope = json(&path);
    envelope["manifestSha256"] = json!(rf_store::sha256_hex(manifest.as_bytes()));
    envelope["manifestUtf8"] = json!(manifest);
    fs::write(&path, envelope.to_string()).unwrap();
    let report = inspect(&mut c, &path, false);
    assert!(!report.to_string().contains("untrusted/path"));
    assert_eq!(
        report["checks"].as_array().unwrap().last().unwrap()["status"],
        "unknown"
    );
}

#[test]
fn cancelled_linked_or_damaged_files_never_open_or_modify_a_case() {
    let mut c = home();
    let (_lease, path) = external();
    fs::write(&path, b"private-invalid-payload").unwrap();
    let before = files(c.root.path());
    c.ok(InspectDelivery);
    let ticket = c.w.take_picker().unwrap();
    let reply = c.w.finish_delivery_picker(ticket, Ok(None)).unwrap();
    c.accept(reply, Outcome::Cancelled);
    assert!(c.library_view().delivery.is_none());
    for linked in [false, true] {
        let input = if linked {
            let alias = path.with_file_name("alias.rfcase.json");
            symlink(&path, &alias).unwrap();
            alias
        } else {
            path.clone()
        };
        c.ok(InspectDelivery);
        let ticket = c.w.take_picker().unwrap();
        select(&mut c, ticket, &input);
        let diagnostic = c.finish(Outcome::Rejected).unwrap();
        assert_eq!(
            diagnostic.code,
            if linked {
                "studio.delivery.access"
            } else {
                "studio.delivery.envelope"
            }
        );
        let wire = serde_json::to_string(&diagnostic).unwrap();
        assert!(!wire.contains("private-invalid-payload"));
        assert!(!wire.contains(path.parent().unwrap().to_str().unwrap()));
        assert!(c.w.project.is_none() && c.library_view().active.is_none());
        assert_eq!(files(c.root.path()), before);
    }
}

#[test]
fn dismissal_reload_or_native_close_and_return_revokes_even_a_completed_worker() {
    for action in ["close", "dismiss", "reload"] {
        let mut c = home();
        let (_lease, path) = external();
        fs::write(&path, b"prior").unwrap();
        let confirm = destination(&mut c, &path, 0, true);
        c.ok(confirm.clone());
        let pending = wait_for_stage(&c, &path);
        if action == "close" {
            let close_id = c.close();
            c.send(
                ResolveClose {
                    close_id,
                    choice: CloseChoice::Return,
                },
                Outcome::Cancelled,
            );
        } else if action == "dismiss" {
            c.ok(DismissDelivery);
        } else {
            c.reattach();
        }
        c.finish(Outcome::Cancelled);
        assert!(c.library_view().delivery.is_none());
        assert!(!pending.exists());
        c.reject(confirm);
        assert_eq!(fs::read(&path).unwrap(), b"prior");
    }
}

fn interrupt_child(fault: &str) {
    let base = env::current_dir().unwrap();
    assert_eq!(base, env::temp_dir().canonicalize().unwrap());
    let root = PropertyPackageCacheRoot::persistent(base.join("application"));
    let mut c = Client::library(root, "26.12.2");
    let path = base.join("outside").join(OUTPUT);
    let confirm = destination(&mut c, &path, 0, false);
    c.ok(confirm);
    if fault == "fail:after_export" {
        c.finish(Outcome::Accepted);
        let DeliveryView::Exported { warning, .. } = delivery(&c) else {
            panic!("publication receipt missing");
        };
        assert!(warning.as_ref().is_some_and(|message| !message.is_empty()));
    } else {
        c.finish(Outcome::Rejected);
    }
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
}

#[test]
fn export_interruptions_preserve_old_or_complete_new_file_and_leave_foreign_files_alone() {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        interrupt_child(&fault);
        return;
    }
    for mode in ["fail", "exit"] {
        for checkpoint in ["export_partial", "before_export", "after_export"] {
            let lease = PropertyPackageCacheRoot::temporary("export-fault").unwrap();
            let base = lease.path().canonicalize().unwrap();
            let app = base.join("application");
            let outside = base.join("outside");
            fs::create_dir(&app).unwrap();
            fs::create_dir(&outside).unwrap();
            let root = PropertyPackageCacheRoot::persistent(&app);
            let mut c = Client::library(root.clone(), "26.12.2");
            c.create("C");
            let id = entry(&c).case_id.clone();
            let v0 = index(&root, &id).with_file_name("v0.rfproj.json");
            let cases = app.join("cases");
            let original = files(&cases);
            drop(c);
            let path = outside.join(OUTPUT);
            let foreign = outside.join(format!(".rfcase-{}.tmp", "a".repeat(32)));
            fs::write(&path, b"prior").unwrap();
            fs::write(&foreign, b"keep").unwrap();
            interruption::run_writer(&base, mode, &format!("{mode}:{checkpoint}"));
            let published = checkpoint == "after_export";
            let interrupted = files(&outside);
            assert_eq!(interrupted[&foreign], b"keep");
            assert_eq!(
                interrupted.len(),
                2 + usize::from(mode == "exit" && !published)
            );
            assert_eq!(files(&cases), original);
            let mut c = Client::library(root, "26.12.2");
            c.list();
            assert_eq!(c.library_view().entries.len(), 1);
            assert_eq!(entry(&c).case_id, id);
            assert!(c.library_view().recovery.is_none());
            if published {
                assert_eq!(
                    json(&path)["projectUtf8"].as_str().unwrap().as_bytes(),
                    original[&v0]
                );
                inspect(&mut c, &path, true);
            } else {
                assert_eq!(interrupted[&path], b"prior");
            }
            assert_eq!(files(&outside), interrupted);
            assert_eq!(files(&cases), original);
        }
    }
}

#[test]
fn export_lock_conflict_keeps_destination_and_releases_source() {
    let mut c = home();
    let (_lease, path) = external();
    fs::write(&path, b"prior").unwrap();
    let confirm = destination(&mut c, &path, 0, false);
    let other = fs::File::open(path.parent().unwrap()).unwrap();
    other.try_lock().unwrap();
    c.ok(confirm);
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.delivery.locked"
    );
    assert_eq!(fs::read(&path).unwrap(), b"prior");
    assert_eq!(files(path.parent().unwrap()).len(), 1);
    other.unlock().unwrap();
    export(&mut c, &path, 0, false);
}
