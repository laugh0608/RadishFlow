//! An exit after rename loses the receipt. Re-inspection must find the
//! published copy, while even a complete unpublished V0 stays quarantined.
use super::super::delivery::{
    OUTPUT, export,
    import::{confirmation, proposal},
};
use super::*;

const NAME: &str = "接收工况";

fn verify_import(c: &Client) {
    let entry = active(c);
    assert_eq!(entry.name, NAME);
    assert!(entry.origin.is_none());
    let origin = entry.external_origin.as_ref().unwrap();
    assert_eq!(origin.source, DeliverySource::Hidden {});
    assert_eq!(origin.project_sha256, history(c).versions[0].sha256);
    assert_eq!(
        (entry.generation, entry.version_count, entry.base_version),
        (0, 1, 0)
    );
    assert_eq!(history(c).saved.heater_duty_w, 40_000.);
    assert_eq!(history(c).saved, history(c).current);
    assert!(c.view.controls.reviewing_saved && !c.view.controls.dirty);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.result.is_none() && c.view.package.bound.is_none());
}

fn import_child(fault: &str) {
    let base = env::current_dir().unwrap();
    assert_eq!(base, env::temp_dir().canonicalize().unwrap());
    let root = PropertyPackageCacheRoot::persistent(base.join("recipient"));
    let mut c = Client::library(root, "26.12.2");
    let command = confirmation(&mut c, &base.join("outside").join(OUTPUT), NAME);
    c.ok(command.clone());
    if fault == "fail:after_case" {
        c.finish(Outcome::Accepted);
        verify_import(&c);
        assert!(
            c.library_view()
                .recovery
                .as_deref()
                .unwrap()
                .contains("同步失败")
        );
    } else {
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.storage"
        );
        assert!(c.library_view().active.is_none() && c.w.project.is_none());
    }
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
    c.reject(command);
}

#[test]
fn import_interruptions() {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        return import_child(&fault);
    }
    for phase in NEW_CASE {
        for mode in ["fail", "exit"] {
            eprintln!("import {mode}:{phase}");
            exercise_import(mode, phase);
        }
    }
}

fn shipment_with_foreign_pending(outside: &Path) -> PathBuf {
    fs::create_dir(outside).unwrap();
    let path = outside.join(OUTPUT);
    let mut sender = fresh();
    sender.create("C");
    sender.heat("40");
    sender.ok(freeze(&sender));
    sender.finish(Outcome::Accepted);
    export(&mut sender, &path, 1, false);
    let foreign = outside.join(format!(".pending-{}", "a".repeat(32)));
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("case.json"), b"keep").unwrap();
    path
}

fn exercise_import(mode: &str, phase: &str) {
    let lease = PropertyPackageCacheRoot::temporary("import-fault").unwrap();
    let base = lease.path().canonicalize().unwrap();
    let app = base.join("recipient");
    let outside = base.join("outside");
    fs::create_dir(&app).unwrap();
    let path = shipment_with_foreign_pending(&outside);
    let shipment = files(&outside);

    let root = PropertyPackageCacheRoot::persistent(&app);
    let cases = app.join("cases");
    let mut c = Client::library(root.clone(), "26.12.2");
    c.create("原有案例");
    let prior = index(&root, &active(&c).case_id);
    let original = files(&cases);
    drop(c);
    run_writer(&base, mode, &format!("{mode}:{phase}"));
    assert_eq!(files(&outside), shipment);
    let interrupted = files(&cases);
    let published = phase == "after_case";
    let isolated = mode == "exit" && !published;
    if isolated {
        let staged = if phase == "v0_partial" { 1 } else { 2 };
        assert_eq!(interrupted.len(), original.len() + staged);
    } else if !published {
        assert_eq!(interrupted, original);
    }
    let mut c = Client::library(root, "26.12.2");
    let first = c.library_view().entries.clone();
    assert_eq!(first.len(), 1 + usize::from(published));
    assert_eq!(c.library_view().recovery.is_some(), isolated);
    assert_eq!(cases.join(".recovery").is_dir(), isolated);
    assert_eq!(
        fs::read_dir(&cases).unwrap().count(),
        first.len() + usize::from(isolated)
    );
    let recovered = files(&cases);
    assert_eq!(hashes(&interrupted), hashes(&recovered));
    c.list();
    assert_eq!(c.library_view().entries, first);
    assert!(c.library_view().recovery.is_none());
    assert_eq!(files(&cases), recovered);

    if published {
        let copy = first.iter().find(|entry| entry.name == NAME).unwrap();
        let proposal = proposal(&mut c, &path);
        assert_eq!(proposal.existing.len(), 1);
        assert_eq!(proposal.existing[0].case_id, copy.case_id);
        assert_eq!(proposal.existing[0].name, NAME);
        c.reject(PrepareImport {
            inspection_id: proposal.inspection_id,
            name: proposal.suggested_name,
            another: false,
        });
        c.ok(DismissDelivery);
        c.ok(open(copy));
    } else {
        let command = confirmation(&mut c, &path, NAME);
        c.ok(command);
    }
    c.finish(Outcome::Accepted);
    verify_import(&c);
    let manifest = index(&c.root, &active(&c).case_id);
    let v0 = manifest.with_file_name("v0.rfproj.json");
    assert_eq!(
        fs::read(&v0).unwrap(),
        json(&path)["projectUtf8"].as_str().unwrap().as_bytes()
    );
    let mut after = files(&cases);
    if !published {
        // An explicit retry may add only the new V0 and its manifest.
        assert!(after.remove(&manifest).is_some());
        assert!(after.remove(&v0).is_some());
    }
    assert_eq!(after, recovered);
    assert_eq!(files(prior.parent().unwrap()), original);
    assert_eq!(files(&outside), shipment);
}
