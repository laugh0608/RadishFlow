//! A valid report is only a proposal. Exercise command replay and changes
//! between the two reviews, the worker, and the publishing poll.
use super::*;

fn shipment() -> (PropertyPackageCacheRoot, PathBuf) {
    let (lease, path) = external();
    export(&mut home(), &path, 0, true);
    (lease, path)
}

fn wait_staged(c: &Client) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let base = c.root.path().join("cases");
    let pending = fs::read_dir(base).unwrap().next().unwrap().unwrap().path();
    assert!(
        pending
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with(".pending-")
    );
    assert!(pending.join("v0.rfproj.json").is_file());
    assert!(c.library_view().active.is_none() && c.view.graph.is_none());
}

fn empty(c: &Client) {
    assert!(c.library_view().active.is_none() && c.view.graph.is_none());
    assert!(c.library_view().delivery.is_none() && c.w.project.is_none());
    assert_eq!(
        fs::read_dir(c.root.path().join("cases")).unwrap().count(),
        0
    );
}

#[test]
fn invalid_names_stale_review_ids_and_forged_repeat_consent_never_select_a_target() {
    let (_lease, path) = shipment();
    let mut c = home();
    let original = files(c.root.path());
    let p = proposal(&mut c, &path);
    assert_eq!(p.suggested_name, "C_Copy");
    let command = |name: &str, another| PrepareImport {
        inspection_id: p.inspection_id.clone(),
        name: name.into(),
        another,
    };
    for bad in ["", "  ", "a/b", "a\\b", "c\nd", &"长".repeat(61)] {
        assert_eq!(c.reject(command(bad, false)), "studio.case.name");
    }
    assert_eq!(c.reject(command(" c ", false)), "studio.case.duplicate");
    c.reject(command("重复", true));
    c.reject(ConfirmImport {
        confirmation_id: p.inspection_id.clone(),
    });
    let old = prepare(&mut c, &p, "旧目标", false);
    c.reject(command("新目标", false));
    c.ok(DismissDelivery);
    let current = proposal(&mut c, &path);
    assert_ne!(current.inspection_id, p.inspection_id);
    c.reject(command("新目标", false));
    let confirm = prepare(&mut c, &current, "新目标", false);
    c.reject(old);
    assert_eq!(files(c.root.path()), original);
    let idx = receive(&mut c, &path, confirm);
    assert_eq!(json(&idx)["name"], "新目标");
}

#[test]
fn dismissal_disconnect_or_close_revokes_both_review_and_staged_copy() {
    let (_lease, path) = shipment();
    let bytes = fs::read(&path).unwrap();
    for staged in [false, true] {
        for action in ["dismiss", "disconnect", "close"] {
            let mut c = fresh();
            let confirm = confirmation(&mut c, &path, "B");
            if staged {
                c.ok(confirm.clone());
                wait_staged(&c);
            }
            match action {
                "dismiss" => c.ok(DismissDelivery),
                "disconnect" => c.reattach(),
                "close" => {
                    let close_id = c.close();
                    c.send(
                        ResolveClose {
                            close_id,
                            choice: CloseChoice::Return,
                        },
                        Outcome::Cancelled,
                    );
                }
                _ => unreachable!(),
            }
            if staged {
                c.finish(Outcome::Cancelled);
            }
            c.reject(confirm);
            empty(&c);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}

#[test]
fn a_changed_source_or_identical_replacement_invalidates_consent_until_publication() {
    for staged in [false, true] {
        for replacement in [false, true] {
            let (_lease, path) = shipment();
            let mut c = fresh();
            let confirm = confirmation(&mut c, &path, "B");
            if staged {
                c.ok(confirm.clone());
                wait_staged(&c);
            }
            if replacement {
                let old = path.with_file_name("old");
                fs::rename(&path, &old).unwrap();
                fs::copy(old, &path).unwrap();
            } else {
                let mut m: Value =
                    serde_json::from_str(json(&path)["manifestUtf8"].as_str().unwrap()).unwrap();
                m["source"]["caseName"] = json!("another sender");
                rewrite_manifest(&path, &m);
            }
            let changed = files(path.parent().unwrap());
            if !staged {
                c.ok(confirm.clone());
            }
            assert_eq!(
                c.finish(Outcome::Rejected).unwrap().code,
                "studio.delivery.changed"
            );
            empty(&c);
            c.reject(confirm);
            assert_eq!(files(path.parent().unwrap()), changed);
            inspect(&mut c, &path, true);
        }
    }
}

#[test]
fn a_locked_writer_requires_new_consent_and_double_submit_publishes_once() {
    let (_lease, path) = shipment();
    let mut c = fresh();
    let confirm = confirmation(&mut c, &path, "B");
    let lock = fs::File::open(c.root.path().join("cases")).unwrap();
    lock.try_lock().unwrap();
    c.ok(confirm.clone());
    assert_eq!(
        c.finish(Outcome::Rejected).unwrap().code,
        "studio.case.locked"
    );
    lock.unlock().unwrap();
    drop(lock);
    c.reject(confirm);
    empty(&c);
    let retry = confirmation(&mut c, &path, "B");
    c.ok(retry.clone());
    assert_eq!(c.reject(retry.clone()), busy().code);
    c.finish(Outcome::Accepted);
    paused(&c);
    c.ok(CloseCase);
    c.list();
    c.reject(retry);
    assert_eq!(c.library_view().entries.len(), 1);
    assert_eq!(entry(&c).name, "B");
}

#[test]
fn two_receivers_sharing_a_library_cannot_claim_the_same_name_or_skip_repeat_consent() {
    let (_lease, path) = shipment();
    for same_delivery in [false, true] {
        let mut c = fresh();
        let mut other = Client::library(c.root.clone(), "26.12.3");
        let pending = confirmation(&mut c, &path, "B");
        let expected = if same_delivery {
            let winner = confirmation(&mut other, &path, "另一案");
            receive(&mut other, &path, winner);
            "studio.delivery.copies_changed"
        } else {
            other.create("b");
            "studio.case.duplicate"
        };
        let prior = files(c.root.path());
        c.ok(pending.clone());
        assert_eq!(c.finish(Outcome::Rejected).unwrap().code, expected);
        c.reject(pending);
        assert_eq!(files(c.root.path()), prior);
        c.list();
        assert_eq!(c.library_view().entries.len(), 1);
        assert_eq!(entry(&c).case_id, entry(&other).case_id);
        let p = proposal(&mut c, &path);
        assert_eq!(p.existing.len(), usize::from(same_delivery));
    }
}

#[test]
fn read_only_inspection_cannot_prepare_or_confirm_even_the_same_compatible_file() {
    let (_lease, path) = shipment();
    let mut c = fresh();
    let p = proposal(&mut c, &path);
    let old = prepare(&mut c, &p, "B", false);
    c.ok(InspectDelivery);
    let picker = c.w.take_picker().unwrap();
    select(&mut c, picker, &path);
    c.finish(Outcome::Accepted);
    let DeliveryView::Inspection {
        report,
        import: None,
    } = delivery(&c)
    else {
        panic!("read-only inspection offered import");
    };
    assert!(report.compatible && report.inputs.is_some());
    for inspection_id in [p.inspection_id, report.file_sha256.clone()] {
        c.reject(PrepareImport {
            inspection_id,
            name: "B".into(),
            another: false,
        });
    }
    c.reject(old);
    c.ok(DismissDelivery);
    empty(&c);
}

#[test]
fn dependency_and_capability_failures_cannot_reuse_a_prior_successful_inspection() {
    let (_lease, path) = shipment();
    let mut c = fresh();
    let p = proposal(&mut c, &path);
    let original: Value =
        serde_json::from_str(json(&path)["manifestUtf8"].as_str().unwrap()).unwrap();
    for (field, unsupported) in [
        ("requiredCapabilities", json!([{"id":"other","version":1}])),
        ("methodVersion", json!(2)),
        (
            "payloadFingerprint",
            json!(format!("sha256:{}", "a".repeat(64))),
        ),
        ("componentIds", json!(["comp-a", "comp-b", "comp-c"])),
    ] {
        let mut manifest = original.clone();
        manifest["requirements"][field] = unsupported;
        rewrite_manifest(&path, &manifest);
        let bytes = fs::read(&path).unwrap();
        c.ok(InspectImport);
        let picker = c.w.take_picker().unwrap();
        select(&mut c, picker, &path);
        c.finish(Outcome::Accepted);
        let DeliveryView::Inspection {
            report,
            import: None,
        } = delivery(&c)
        else {
            panic!("unsupported {field} offered import");
        };
        assert!(!report.compatible && report.inputs.is_none());
        assert!(
            report
                .checks
                .iter()
                .any(|r| r.status == CheckStatus::Blocked)
        );
        assert_eq!(report.checks.last().unwrap().status, CheckStatus::Unknown);
        c.reject(PrepareImport {
            inspection_id: p.inspection_id.clone(),
            name: "B".into(),
            another: false,
        });
        c.ok(DismissDelivery);
        empty(&c);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
