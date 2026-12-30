//! Reconstruct the view exclusively from wire replies. Holding poll() lets us
//! reproduce a command arriving just before either worker can publish.
use super::*;
use crate::PropertyPackageCacheRoot;
use Command::*;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

struct Client {
    w: Workbench,
    root: PropertyPackageCacheRoot,
    view: Snapshot,
    session: String,
    page: String,
    counter: u64,
    sequence: u64,
}

fn check_wire(reply: &Reply, root: &Path) {
    let json = serde_json::to_string(reply).unwrap();
    assert!(!json.contains(root.to_str().unwrap()), "{json}");
    assert!(!json.contains("full-payload.json"));
}

impl Client {
    fn open() -> Self {
        let root = PropertyPackageCacheRoot::temporary("wb2a").unwrap();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        for name in [
            "acyclic.rfproj.json",
            "full-manifest.json",
            "full-payload.json",
        ] {
            fs::copy(dir.join(name), root.path().join(name)).unwrap();
        }
        let w = Workbench::new(root.path().into());
        Self::attach(root, w)
    }

    fn attach(root: PropertyPackageCacheRoot, w: Workbench) -> Self {
        let mut c = Self::connected(root, w);
        assert!(c.view.controls.can_open);
        c.ok(OpenSampleCopy);
        assert_eq!(c.view.controls.phase, Phase::Opening);
        c.finish(Outcome::Accepted);
        assert_eq!(c.view.controls.mode, RunMode::Review);
        assert!(c.view.graph.as_ref().unwrap().property_package_id.is_none());
        assert!(c.view.result.is_none());
        c
    }

    fn connected(root: PropertyPackageCacheRoot, mut w: Workbench) -> Self {
        let r = w.dispatch(Request {
            protocol_version: 1,
            request_id: "1".into(),
            session_id: String::new(),
            view_id: String::new(),
            action: AttachWorkbench,
        });
        let Some(Update::Snapshot(view)) = r.data else {
            panic!("{r:?}")
        };
        Self {
            w,
            root,
            view: *view,
            session: r.session_id,
            page: r.view_id,
            counter: 1,
            sequence: r.sequence,
        }
    }

    fn request(&mut self, action: Command) -> Request {
        self.counter += 1;
        Request {
            protocol_version: 1,
            request_id: self.counter.to_string(),
            session_id: self.session.clone(),
            view_id: self.page.clone(),
            action,
        }
    }

    fn accept(&mut self, reply: Reply, expected: Outcome) -> Option<Diagnostic> {
        check_wire(&reply, self.root.path());
        assert_eq!(reply.outcome, expected, "{:?}", reply.diagnostic);
        assert_eq!(reply.sequence, self.sequence + 1);
        self.sequence = reply.sequence;
        assert_eq!(reply.view_id, self.page);
        if reply.session_id != self.session {
            assert!(matches!(reply.data, Some(Update::Snapshot(_))));
            self.session = reply.session_id;
        }
        match reply.data.unwrap() {
            Update::Snapshot(view) => self.view = *view,
            Update::Changes(changes) => {
                for change in changes {
                    match change {
                        Change::Graph(x) => self.view.graph = x,
                        Change::Drafts(x) => self.view.drafts = x,
                        Change::Package(x) => self.view.package = x,
                        Change::Controls(x) => self.view.controls = x,
                        Change::Result(x) => self.view.result = x,
                        Change::Issue(x) => self.view.issue = x,
                        Change::Library(x) => self.view.library = x,
                        Change::Close(x) => self.view.close = x,
                    }
                }
            }
        }
        reply.diagnostic
    }

    fn send(&mut self, action: Command, expected: Outcome) -> Option<Diagnostic> {
        let request = self.request(action);
        let encoded = serde_json::to_string(&request).unwrap();
        let r = self.w.dispatch(serde_json::from_str(&encoded).unwrap());
        self.accept(r, expected)
    }
    fn ok(&mut self, action: Command) {
        assert!(self.send(action, Outcome::Accepted).is_none());
    }
    fn reject(&mut self, action: Command) -> String {
        self.send(action, Outcome::Rejected).unwrap().code
    }

    fn finish(&mut self, expected: Outcome) -> Option<Diagnostic> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(r) = self.w.poll() {
                return self.accept(r, expected);
            }
            assert!(
                Instant::now() < deadline,
                "waiting for {:?}",
                self.view.controls.phase
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn files(&self) -> Files {
        Files {
            manifest: self.w.package_directory().join("full-manifest.json"),
            payload: self.w.package_directory().join("full-payload.json"),
        }
    }

    fn candidate(&mut self) -> String {
        self.ok(SelectPackage);
        let picker = self.w.take_picker().unwrap();
        assert!(self.w.take_picker().is_none());
        let reply = self.w.finish_picker(picker, Some(self.files())).unwrap();
        self.accept(reply, Outcome::Accepted);
        self.finish(Outcome::Accepted);
        self.view.package.candidate_id.clone().unwrap()
    }

    fn confirmed() -> Self {
        let mut c = Self::open();
        let candidate_id = c.candidate();
        assert!(c.view.package.bound.is_none());
        assert!(c.view.result.is_none());
        c.ok(ConfirmPackage { candidate_id });
        c.finish(Outcome::Accepted);
        assert_eq!(
            c.view
                .graph
                .as_ref()
                .unwrap()
                .property_package_id
                .as_deref(),
            Some("synthetic-quaternary-v17")
        );
        assert_eq!(
            c.view.package.bound.as_ref().unwrap().component_ids.len(),
            4
        );
        c.settle();
        c
    }

    fn settle(&mut self) {
        assert_eq!(self.view.controls.phase, Phase::Solving);
        let run = self.view.controls.run_id.clone().unwrap();
        self.finish(Outcome::Accepted);
        assert_eq!(self.view.controls.phase, Phase::Verifying);
        assert_eq!(self.view.controls.run_id.as_ref(), Some(&run));
        assert!(self.view.result.is_none());
        self.finish(Outcome::Accepted);
        assert_eq!(self.view.controls.phase, Phase::Idle);
        assert!(self.w.poll().is_none());
    }

    fn draft(&self, field: FieldKey) -> &DraftView {
        self.view.drafts.iter().find(|d| d.field == field).unwrap()
    }
    fn update(&mut self, field: FieldKey, text: &str) {
        self.ok(UpdateDraft {
            field,
            text: text.into(),
            draft_id: self.draft(field).draft_id.clone(),
        });
    }
    fn apply(&mut self, field: FieldKey) {
        let submission_id = self.draft(field).submission_id.clone().unwrap();
        let intent = if field == FieldKey::HeaterDuty {
            ApplyIntent::DutyEnter
        } else {
            ApplyIntent::Apply
        };
        self.ok(ApplyDraft {
            submission_id,
            intent,
        });
    }
    fn heat(&mut self, kw: &str) {
        if self.draft(FieldKey::HeaterDuty).unit != "kW" {
            self.ok(SwitchUnit {
                draft_id: self.draft(FieldKey::HeaterDuty).draft_id.clone(),
                unit: PowerUnit::Kw,
            });
        }
        self.update(FieldKey::HeaterDuty, kw);
        self.apply(FieldKey::HeaterDuty);
    }
    fn readings(&self, vapor: f64) -> String {
        let outcome = self.view.result.as_ref().unwrap();
        let r = &outcome.readings;
        assert_eq!((r.streams.len(), r.steps.len()), (5, 4));
        let stream = |id: &str| r.streams.iter().find(|s| s.id == id).unwrap();
        assert!((stream("s-vap").total_molar_flow_mol_s - vapor).abs() < 1e-6);
        assert!((stream("s-liq").total_molar_flow_mol_s - (10. - vapor)).abs() < 1e-6);
        assert_eq!(stream("s-feed").overall_mole_fractions["comp-d"], 0.35);
        assert!(r.steps.iter().any(|s| s.energy_balance.is_some()));
        for b in r.steps.iter().filter_map(|s| s.energy_balance.as_ref()) {
            assert!(b.residual_w.abs() <= 1e-6 && b.scaled_residual.abs() <= 1e-10);
        }
        outcome.result_id.clone()
    }
    fn save(&mut self) {
        self.ok(SaveCopy {
            save_id: self.view.controls.save_id.clone().unwrap(),
        });
        self.finish(Outcome::Accepted);
        assert!(!self.view.controls.dirty);
        let data = fs::read(self.w.package_directory().join("acyclic.rfproj.json")).unwrap();
        assert_eq!(
            self.view.controls.saved_sha256,
            Some(rf_store::sha256_hex(&data))
        );
    }
    fn close(&mut self) -> String {
        let r = self.w.request_close().unwrap();
        self.accept(r, Outcome::Accepted);
        assert!(self.w.request_close().is_none());
        self.view.close.as_ref().unwrap().close_id.clone()
    }
    fn reattach(&mut self) {
        assert!(self.w.disconnect(&self.page));
        let r = self.w.dispatch(Request {
            protocol_version: 1,
            request_id: "1".into(),
            session_id: String::new(),
            view_id: String::new(),
            action: AttachWorkbench,
        });
        assert_ne!(r.view_id, self.page);
        self.page = r.view_id.clone();
        self.sequence = 0;
        self.counter = 1;
        self.accept(r, Outcome::Accepted);
    }
}

use FieldKey::{FeedTemperature as Feed, HeaterDuty as Heat};

#[test]
fn drafts_do_not_recompute_and_undo_expires_results_even_at_one_revision() {
    let mut c = Client::confirmed();
    c.save();
    let original = c.readings(4.878461);
    let revision = c.view.graph.as_ref().unwrap().revision;
    c.ok(SwitchUnit {
        draft_id: c.draft(Heat).draft_id.clone(),
        unit: PowerUnit::Kw,
    });
    c.update(Heat, "1e-");
    let old = c.draft(Heat).clone();
    assert_eq!(
        c.reject(SwitchUnit {
            draft_id: old.draft_id.clone(),
            unit: PowerUnit::W
        }),
        "studio.pr76.unit_switch"
    );
    assert_eq!(c.draft(Heat), &old);
    c.update(Heat, "40");
    c.ok(SwitchUnit {
        draft_id: c.draft(Heat).draft_id.clone(),
        unit: PowerUnit::W,
    });
    assert_eq!(c.draft(Heat).text, "40000");
    assert_eq!(c.readings(4.878461), original);
    c.apply(Heat);
    assert!(c.view.result.is_none());
    c.settle();
    let raised = c.readings(5.071318);
    assert_ne!(raised, original);
    c.save();
    c.ok(PauseAuto);
    assert_eq!(c.readings(5.071318), raised);
    c.ok(Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    });
    assert!(c.view.result.is_none());
    assert_eq!(c.view.graph.as_ref().unwrap().revision, revision);
    assert_eq!(c.view.graph.as_ref().unwrap().streams.len(), 5);
    c.ok(ResumeAuto);
    c.settle();
    assert_ne!(c.readings(4.878461), original);
    c.save();
}

#[test]
fn failed_save_point_keeps_cp_diagnostic_and_repair_needs_resume() {
    let mut c = Client::confirmed();
    c.update(Feed, "299");
    let invalid = ApplyDraft {
        submission_id: c.draft(Feed).submission_id.clone().unwrap(),
        intent: ApplyIntent::DutyEnter,
    };
    assert_eq!(c.reject(invalid), "studio.pr76.group_required");
    c.apply(Feed);
    c.settle();
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    let issue = c.view.issue.clone().unwrap();
    assert_eq!(issue.code, "thermo.pr76.temperature_outside_cp_domain");
    assert_eq!(issue.component_ids, ["comp-d"]);
    assert_eq!(issue.unit_ids, ["u-feed"]);
    assert_eq!(issue.stream_ids, ["s-feed"]);
    c.save();
    assert_eq!(c.view.issue, Some(issue));
    c.update(Feed, "330");
    c.apply(Feed);
    assert!(c.view.result.is_none() && c.view.controls.can_resume);
    c.ok(ResumeAuto);
    c.settle();
    c.readings(4.878461);
}

#[test]
fn cancel_either_stage_drains_before_restarting_latest_and_old_cancel_is_inert() {
    for verify in [false, true] {
        let mut c = Client::confirmed();
        c.heat("39");
        if verify {
            c.finish(Outcome::Accepted);
        }
        let cancel = CancelRun {
            run_id: c.view.controls.run_id.clone().unwrap(),
        };
        c.ok(cancel.clone());
        assert_eq!(c.view.controls.phase, Phase::Draining);
        c.heat("30");
        c.heat("40");
        assert_eq!(c.reject(ResumeAuto), "studio.workbench.busy");
        c.finish(Outcome::Cancelled);
        assert!(c.view.result.is_none());
        c.ok(ResumeAuto);
        assert_eq!(c.reject(cancel), "studio.workbench.stale");
        c.settle();
        c.readings(5.071318);
    }
}

mod cancelled;
mod guards;
mod lifetime;
mod reopen;

mod library;
