//! A second process owns the writer lock. Exiting that process skips all Rust
//! destructors, including rollback of a not-yet-published case.
use super::*;
use std::{collections::BTreeMap, env, process};

mod authoring;
mod import;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Write {
    Save,
    Freeze,
    Fork,
}

const MANIFEST: &[&str] = &[
    "body_partial",
    "body_ready",
    "next_partial",
    "before_manifest",
    "after_manifest",
];

const NEW_CASE: &[&str] = &["v0_partial", "index_partial", "before_case", "after_case"];

#[test]
fn working_copy_interruptions() {
    exercise(Write::Save, MANIFEST);
}

#[test]
fn version_interruptions() {
    exercise(Write::Freeze, MANIFEST);
}

#[test]
fn fork_interruptions() {
    exercise(Write::Fork, NEW_CASE);
}

fn history(c: &Client) -> &HistoryView {
    c.library_view().history.as_deref().unwrap()
}

fn active(c: &Client) -> &CaseEntry {
    c.library_view().active.as_ref().unwrap()
}

fn freeze(c: &Client) -> Command {
    SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "工况".into(),
        note: "".into(),
    }
}

fn start_fork(c: &mut Client) {
    let source = c
        .library_view()
        .entries
        .iter()
        .find(|e| e.name == "C")
        .unwrap();
    c.ok(PreviewFork {
        case_id: source.case_id.clone(),
        preview_id: source.preview_id.clone().unwrap(),
    });
    c.finish(Outcome::Accepted);
    let fork = c.library_view().fork.as_ref().unwrap();
    c.ok(ForkCase {
        fork_id: fork.fork_id.clone(),
        snapshot_id: fork.history.versions[1].snapshot_id.clone(),
        name: "C_Copy".into(),
    });
}

fn child(write: Write, fault: &str) {
    let base = env::current_dir().unwrap();
    assert_eq!(base, env::temp_dir().canonicalize().unwrap());
    let mut c = Client::library(PropertyPackageCacheRoot::persistent(base), "26.12.2");
    assert!(c.library_view().recovery.is_none());
    if write == Write::Fork {
        start_fork(&mut c);
    } else {
        c.open_entry();
        c.heat("45");
        if write == Write::Freeze {
            c.ok(freeze(&c));
        } else if matches!(fault, "fail:before_manifest" | "fail:after_manifest") {
            let close_id = c.close();
            c.ok(ResolveClose {
                close_id,
                choice: CloseChoice::Save,
            });
        } else {
            c.ok(SaveCopy {
                save_id: c.view.controls.save_id.clone().unwrap(),
            });
        }
    }
    if fault.starts_with("fail:after_") {
        c.finish(Outcome::Accepted);
        assert!(c.library_view().recovery.is_some());
        assert!(!c.view.controls.dirty);
        assert_eq!(history(&c).saved, history(&c).current);
        assert_eq!(
            active(&c).generation,
            if write == Write::Fork { 0 } else { 3 }
        );
    } else {
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.storage"
        );
        if write == Write::Fork {
            assert!(c.library_view().active.is_none() && c.library_view().fork.is_some());
        } else {
            assert!(c.view.controls.dirty);
            assert_eq!(active(&c).generation, 2);
            assert_eq!(history(&c).current.heater_duty_w, 45_000.);
            assert_eq!(history(&c).saved.heater_duty_w, 43_000.);
        }
    }
    assert!(!c.w.is_closed() && c.view.close.is_none());
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
}

pub(super) fn run_writer(base: &Path, mode: &str, fault: &str) {
    // Keep even the child's un-dropped cache leases inside the parent fixture.
    let output = process::Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--nocapture",
        ])
        .current_dir(base)
        .env("TMPDIR", base)
        .env("RF_CASE_FAULT", fault)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(if mode == "exit" { 86 } else { 0 }),
        "{output:?}"
    );
}

fn exercise(write: Write, phases: &[&str]) {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        return child(write, &fault);
    }
    for phase in phases {
        for mode in ["exit", "fail"] {
            let fault = format!("{mode}:{phase}");
            eprintln!("{write:?} {fault}");
            let mut c = fresh();
            c.create("C");
            c.heat("40");
            c.ok(freeze(&c));
            c.finish(Outcome::Accepted);
            c.heat("43");
            c.save_managed();
            let root = c.root.clone();
            let source = index(&root, &active(&c).case_id)
                .parent()
                .unwrap()
                .to_owned();
            let original = files(&source);
            let versions = history(&c).versions.clone();
            drop(c);

            let base = root.path().canonicalize().unwrap();
            run_writer(&base, mode, &fault);
            let cases = base.join("cases");
            let interrupted = files(&cases);
            let committed = phase.starts_with("after_");
            let mut c = Client::library(root, "26.12.2");
            let copies = usize::from(write == Write::Fork && committed);
            assert_eq!(c.library_view().entries.len(), 1 + copies);
            let recovery = cases.join(".recovery").is_dir();
            if mode == "exit" {
                assert_eq!(recovery, copies == 0);
            }
            assert_eq!(c.library_view().recovery.is_some(), recovery);
            assert_eq!(
                fs::read_dir(&cases).unwrap().count(),
                1 + copies + usize::from(recovery)
            );
            // Quarantine may move files, but it cannot discard or modify any bytes.
            let recovered = files(&cases);
            assert_eq!(hashes(&interrupted), hashes(&recovered));
            let first = c.library_view().entries.clone();
            c.list();
            assert_eq!(c.library_view().entries, first);
            assert_eq!(files(&cases), recovered);
            if write == Write::Fork || !committed {
                assert_eq!(files(&source), original);
            }
            if write == Write::Fork {
                verify_fork(&mut c, committed, &versions[1]);
                assert_eq!(files(&source), original);
            } else {
                verify_save(&mut c, write, committed, &versions);
                assert_eq!(files(&source).len(), 4);
            }
        }
    }
}

fn files(dir: &Path) -> BTreeMap<PathBuf, String> {
    let mut result = BTreeMap::new();
    for item in fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        if item.file_type().unwrap().is_dir() {
            result.extend(files(&item.path()));
        } else {
            let bytes = fs::read(item.path()).unwrap();
            result.insert(item.path(), rf_store::sha256_hex(&bytes));
        }
    }
    result
}

fn hashes(files: &BTreeMap<PathBuf, String>) -> Vec<&str> {
    let mut hashes: Vec<_> = files.values().map(String::as_str).collect();
    hashes.sort_unstable();
    hashes
}

fn verify_save(c: &mut Client, write: Write, committed: bool, prior: &[CaseVersion]) {
    c.open_entry();
    assert_eq!(active(c).generation, if committed { 3 } else { 2 });
    assert_eq!(
        history(c).saved.heater_duty_w,
        if committed { 45_000. } else { 43_000. }
    );
    if !committed {
        assert_eq!(history(c).versions, prior);
        c.heat("45");
        if write == Write::Save {
            c.save_managed();
        } else {
            c.ok(freeze(c));
            c.finish(Outcome::Accepted);
        }
    }
    if write == Write::Freeze {
        c.ok(freeze(c));
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.duplicate_version"
        );
        let latest = &history(c).versions[2];
        assert_eq!(
            latest.parent_snapshot_id.as_ref(),
            Some(&prior[1].snapshot_id)
        );
        assert_eq!(latest.inputs, history(c).saved);
        assert_eq!(active(c).base_version, 2);
    } else {
        assert_eq!(active(c).base_version, 1);
    }
    assert_eq!(active(c).generation, 3);
    assert_eq!(
        history(c).versions.len(),
        2 + usize::from(write == Write::Freeze)
    );
    assert_eq!(&history(c).versions[..2], prior);
    assert_eq!(history(c).saved.heater_duty_w, 45_000.);
}

fn verify_fork(c: &mut Client, committed: bool, selected: &CaseVersion) {
    start_fork(c);
    if committed {
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.duplicate"
        );
        let copy = c
            .library_view()
            .entries
            .iter()
            .find(|e| e.name == "C_Copy")
            .unwrap();
        c.ok(open(copy));
    }
    c.finish(Outcome::Accepted);
    let entry = active(c);
    let origin = entry.origin.as_ref().unwrap();
    assert_ne!(entry.case_id, origin.case_id);
    assert_eq!(origin.snapshot_id, selected.snapshot_id);
    assert_eq!(origin.sha256, selected.sha256);
    assert_eq!((entry.generation, entry.version_count), (0, 1));
    assert_eq!(history(c).saved, selected.inputs);
    assert_ne!(history(c).versions[0].snapshot_id, selected.snapshot_id);
    c.heat("38");
    c.save_managed();
}
