//! Cross-session coverage goes through the same wire client as the original
//! sample, but the lifetime of the private app directory spans several hosts.
use super::*;
use serde_json::{Value, json};

const PROJECT: &str = "acyclic.rfproj.json";
const FILES: [&str; 3] = [PROJECT, "full-manifest.json", "full-payload.json"];

fn bytes(dir: &Path) -> [Vec<u8>; 3] {
    FILES.map(|f| fs::read(dir.join(f)).unwrap())
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic")
}

fn stage(base: &Path, from: &Path, name: &str) -> PathBuf {
    let dir = base.canonicalize().unwrap().join(name);
    fs::create_dir(&dir).unwrap();
    for f in FILES {
        fs::copy(from.join(f), dir.join(f)).unwrap();
    }
    dir
}

fn launch(base: &PropertyPackageCacheRoot, name: &str) -> Client {
    let startup = stage(base.path(), &fixture(), name);
    let c = Client::attach(base.clone(), Workbench::with_saved_copies(startup));
    assert!(c.view.controls.can_open_saved);
    assert_eq!(c.view.controls.copy_name.as_deref(), Some(name));
    c
}

impl Client {
    fn saved_dialog(&mut self) -> Picker {
        self.ok(OpenSavedCopy);
        assert_eq!(self.view.controls.phase, Phase::Picking);
        assert!(!self.view.controls.can_edit && !self.view.controls.can_open_saved);
        let ticket = self.w.take_picker().unwrap();
        assert!(ticket.is_saved_copy() && self.w.take_picker().is_none());
        ticket
    }

    fn begin_import(&mut self, source: &Path) {
        let ticket = self.saved_dialog();
        let r = self
            .w
            .finish_saved_picker(ticket, Ok(Some(source.join(PROJECT))))
            .unwrap();
        self.accept(r, Outcome::Accepted);
        assert_eq!(self.view.controls.phase, Phase::Opening);
    }

    fn reopen(&mut self, source: &Path) {
        let session = self.session.clone();
        let before = bytes(source);
        let old = self.request(PauseAuto);
        let draft = self.draft(Heat).draft_id.clone();
        self.begin_import(source);
        self.finish(Outcome::Accepted);
        assert_ne!(self.session, session);
        assert!(self.w.dispatch(old).data.is_none());
        assert_ne!(self.draft(Heat).draft_id, draft);
        let dest = self.w.package_directory();
        assert_ne!(dest, source);
        assert_eq!(
            self.view.controls.copy_name.as_deref(),
            dest.file_name().unwrap().to_str()
        );
        assert_eq!(bytes(dest), before);
        assert_eq!(
            self.view.controls.saved_sha256,
            Some(rf_store::sha256_hex(&before[0]))
        );
        assert!(self.view.controls.history_id.is_none() && !self.view.controls.dirty);
        assert_eq!(self.view.controls.pending_drafts, 0);
        assert_eq!(self.view.package, PackageView::default());
        assert!(!self.view.controls.can_resume);
        self.assert_held();
    }

    fn assert_held(&self) {
        let c = &self.view.controls;
        assert!(c.reviewing_saved && !c.can_pause && c.run_id.is_none());
        assert_eq!((c.mode, c.phase), (RunMode::Paused, Phase::Idle));
        assert!(self.view.result.is_none() && self.w.session.pending().is_none());
        assert!(self.w.worker.is_none());
    }

    fn confirm_again(&mut self) {
        let candidate_id = self.candidate();
        self.ok(ConfirmPackage { candidate_id });
        self.finish(Outcome::Accepted);
        self.assert_held();
        assert!(self.view.package.bound.is_some() && self.view.controls.can_resume);
    }

    fn resume_once(&mut self) {
        self.ok(ResumeAuto);
        assert!(!self.view.controls.reviewing_saved);
        assert_eq!(self.reject(ResumeAuto), "studio.workbench.busy");
        self.settle();
        assert!(self.w.poll().is_none());
    }

    // Hand the CLI the exact current on-disk snapshot and an independent
    // request outside the three-file directory. A revision alone is ambiguous.
    fn compare_cli(&self, expected_exit: i32) {
        let dir = self.w.package_directory();
        let before = bytes(dir);
        let sha = rf_store::sha256_hex(&before[0]);
        let path = self.root.path().join("execute.json");
        let mut body: Value =
            serde_json::from_slice(&fs::read(fixture().join("execute-acyclic.json")).unwrap())
                .unwrap();
        body["project"] = json!(dir.join(PROJECT));
        body["property_package_manifest"] = json!(self.files().manifest);
        body["property_package_payload"] = json!(self.files().payload);
        body["expected_project"]["file_sha256"] = json!(sha);
        fs::write(&path, serde_json::to_vec(&body).unwrap()).unwrap();
        let (mut out, mut errors) = (vec![], vec![]);
        let code =
            crate::headless::run_cli(&["execute".into(), path.into()], &mut out, &mut errors);
        let reply: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(code, expected_exit, "{reply}");
        assert!(errors.is_empty());
        assert_eq!(bytes(dir), before);
        assert_eq!(reply["schema_version"], 17);
        assert_eq!(reply["project"]["file_sha256"], sha);
        let flow = &reply["queries"][0]["value"];
        assert_eq!(
            flow["property_package"]["payload_fingerprint"],
            self.view.package.bound.as_ref().unwrap().fingerprint
        );
        if let Some(result) = &self.view.result {
            assert_eq!(flow["status"], "converged");
            for stream in &result.readings.streams {
                let other = &flow["streams"][&stream.id];
                for (key, actual) in [
                    ("temperature_k", stream.temperature_k),
                    ("pressure_pa", stream.pressure_pa),
                    ("total_molar_flow_mol_s", stream.total_molar_flow_mol_s),
                ] {
                    let expected = other[key].as_f64().unwrap();
                    assert!(
                        (expected - actual).abs() < 1e-12 * actual.abs().max(1.0),
                        "{key}"
                    );
                }
            }
        } else {
            assert_eq!(flow["status"], "failed");
            assert!(flow.get("streams").is_none());
            assert_eq!(
                flow["diagnostic"]["code"],
                self.view.issue.as_ref().unwrap().code
            );
        }
    }
}

#[test]
fn three_saved_plans_reopen_in_fresh_hosts_and_match_cli_v17() {
    let base = PropertyPackageCacheRoot::temporary("reopen").unwrap();
    let mut c = launch(&base, "sample-1");
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.finish(Outcome::Accepted);
    c.settle();
    let mut saved = vec![];
    for (step, duty, vapor) in [
        (1, 35000., 4.878461),
        (3, 40000., 5.071318),
        (5, 35000., 4.878461),
    ] {
        if step == 3 {
            c.heat("40");
            c.settle();
        } else if step == 5 {
            c.ok(PauseAuto);
            c.ok(Undo {
                history_id: c.view.controls.history_id.clone().unwrap(),
            });
            c.resume_once();
        }
        c.save();
        let source = stage(
            base.path(),
            c.w.package_directory(),
            &format!("sample-1{step}"),
        );
        saved.push((
            step,
            source,
            c.view.graph.clone(),
            c.readings(vapor),
            duty,
            vapor,
        ));
    }
    drop(c);
    for (step, source, graph, old_result, duty, vapor) in saved {
        let original = bytes(&source);
        let mut c = launch(&base, &format!("sample-2{step}"));
        c.reopen(&source);
        assert_eq!(c.view.graph, graph);
        assert_eq!(
            c.view
                .graph
                .as_ref()
                .unwrap()
                .units
                .iter()
                .find(|u| u.id == "u-heater")
                .unwrap()
                .heat_duty_w,
            Some(duty)
        );
        assert_eq!(c.reject(ResumeAuto), "studio.workbench.busy");
        c.confirm_again();
        assert!(c.view.controls.history_id.is_none() && !c.view.controls.dirty);
        c.reattach();
        c.assert_held();
        c.resume_once();
        assert_ne!(c.readings(vapor), old_result);
        c.compare_cli(0);
        assert_eq!(bytes(&source), original);
    }
}

#[test]
fn unconfirmed_changes_before_and_after_rebinding_stay_held_and_save_only_to_new_copy() {
    let base = PropertyPackageCacheRoot::temporary("unbound").unwrap();
    let mut c = launch(&base, "sample-1");
    c.heat("40");
    c.save();
    let source = c.w.package_directory().to_owned();
    let before = bytes(&source);
    assert!(c.view.graph.as_ref().unwrap().property_package_id.is_none());
    let old_save = c.view.controls.save_id.clone().unwrap();
    c.reopen(&source);
    assert_eq!(
        c.reject(SaveCopy { save_id: old_save }),
        "studio.workbench.stale"
    );
    c.heat("35");
    c.assert_held();
    c.confirm_again();
    c.save();
    let working = c.w.package_directory().to_owned();
    assert_ne!(bytes(&working), before);
    c.heat("40");
    c.assert_held();
    c.save();
    assert_eq!(bytes(&source), before);
    c.resume_once();
    c.readings(5.071318);
    c.compare_cli(0);
    c.reopen(&working);
    assert!(c.view.controls.history_id.is_none());
    c.confirm_again();
    c.resume_once();
    c.readings(5.071318);
    assert_eq!(bytes(&source), before);
}

#[test]
fn saved_failure_is_reproduced_only_after_explicit_resume() {
    let base = PropertyPackageCacheRoot::temporary("failed").unwrap();
    let mut c = launch(&base, "sample-1");
    let id = c.candidate();
    c.ok(ConfirmPackage { candidate_id: id });
    c.finish(Outcome::Accepted);
    c.settle();
    c.update(Feed, "299");
    c.apply(Feed);
    c.settle();
    let original = c.view.issue.clone().unwrap();
    c.save();
    let source = c.w.package_directory().to_owned();
    c.reopen(&source);
    assert_ne!(c.view.issue.as_ref(), Some(&original));
    c.confirm_again();
    assert!(c.view.issue.is_none());
    c.resume_once();
    assert_eq!(c.view.issue.as_ref(), Some(&original));
    assert_eq!(original.code, "thermo.pr76.temperature_outside_cp_domain");
    c.compare_cli(4);
    c.update(Feed, "330");
    c.apply(Feed);
    c.save();
    let repaired = c.w.package_directory().to_owned();
    c.reopen(&repaired);
    c.confirm_again();
    c.resume_once();
    c.readings(4.878461);
    c.compare_cli(0);
}

mod guards;

#[test]
fn library_legacy_import_stays_outside_the_index_and_cannot_replace_a_managed_case() {
    let root = PropertyPackageCacheRoot::temporary("library-legacy").unwrap();
    let source = stage(root.path(), &fixture(), "sample-42");
    let original = bytes(&source);
    let w = Workbench::with_library(root.path().canonicalize().unwrap(), "0.1.0-dev").unwrap();
    let mut c = Client::connected(root, w);
    c.ok(ListCases);
    c.finish(Outcome::Accepted);
    assert!(c.view.library.as_ref().unwrap().entries.is_empty());
    c.begin_import(&source);
    c.finish(Outcome::Accepted);
    c.assert_held();
    assert!(c.view.library.as_ref().unwrap().active.is_none());
    assert_ne!(c.w.package_directory(), source);
    c.heat("40");
    c.save();
    c.ok(CloseCase);
    c.ok(ListCases);
    c.finish(Outcome::Accepted);
    assert!(c.view.library.as_ref().unwrap().entries.is_empty());
    assert_eq!(bytes(&source), original);
    c.ok(CreateCase {
        name: "受管案例".into(),
    });
    c.finish(Outcome::Accepted);
    assert!(!c.view.controls.can_open_saved);
    assert_eq!(c.reject(OpenSavedCopy), busy().code);
    assert!(c.w.take_picker().is_none());
}
