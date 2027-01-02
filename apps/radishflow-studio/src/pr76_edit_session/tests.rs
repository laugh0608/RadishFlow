//! Exercise the editor's actual transactions and both worker stages without a window.
use super::*;
use crate::{
    PropertyPackageCacheRoot, StudioProjectOpen,
    flow_actions::{FlowEditAccess, pr76_basis::Pr76BasisEdit},
    read_studio_project_for_editing,
};
use rf_types::{ComponentId, StreamId, UnitId};
use rf_ui::{AppState, pr76_edit::Specification, pr76_feed::FeedInput};
use std::{
    fs,
    path::Path,
    sync::mpsc,
    time::{Duration, UNIX_EPOCH},
};

mod drafts;

struct Editor {
    root: PropertyPackageCacheRoot,
    app: AppState,
    binding: Binding,
    session: EditSession,
}

fn open_package(root: &Path) -> Binding {
    Binding::open(
        &root.join("full-manifest.json"),
        &root.join("full-payload.json"),
    )
    .unwrap()
}

impl Editor {
    fn open() -> Self {
        let root = PropertyPackageCacheRoot::temporary("pr76-edit-session").unwrap();
        let samples = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        for file in [
            "acyclic.rfproj.json",
            "full-manifest.json",
            "full-payload.json",
        ] {
            fs::copy(samples.join(file), root.path().join(file)).unwrap();
        }
        let StudioProjectOpen::Editable(mut app) =
            read_studio_project_for_editing(&root.path().join("acyclic.rfproj.json")).unwrap()
        else {
            panic!("expected editable PR76 project");
        };
        let binding = open_package(root.path());
        let package = binding.load().unwrap();
        let ids = app
            .workspace
            .document
            .flowsheet
            .components
            .keys()
            .cloned()
            .collect();
        let access = FlowEditAccess::Editable;
        let edit =
            Pr76BasisEdit::prepare(&app, access, package.descriptor(), &ids, UNIX_EPOCH).unwrap();
        assert!(edit.commit(&mut app, access, UNIX_EPOCH).unwrap());
        let mut session = EditSession::default();
        assert_eq!(session.state().mode, Mode::Review);
        assert!(session.prepare(&app.workspace, Some(&binding)).is_none());
        session.applied();
        assert_eq!(session.state().mode, Mode::Auto);
        Self {
            root,
            app: *app,
            binding,
            session,
        }
    }

    fn apply(&mut self, unit: &str, spec: Specification) {
        let checkpoint = self.app.workspace.project_departure_checkpoint();
        assert!(
            self.app
                .apply_pr76_specification(&checkpoint, &unit.into(), spec, UNIX_EPOCH)
                .unwrap()
        );
        self.session.applied();
        assert!(self.session.sync(&self.app.workspace, Some(&self.binding)));
        self.assert_empty();
    }

    fn heat(&mut self, watts: f64) {
        self.apply(
            "u-heater",
            Specification::Heater {
                heat_duty_w: Some(watts),
                outlet_temperature_k: None,
                outlet_pressure_pa: None,
            },
        );
    }

    fn feed(&mut self, kelvin: f64) {
        let mut input =
            FeedInput::read(&self.app.workspace.document.flowsheet, &"u-feed".into()).unwrap();
        input.temperature_k = kelvin;
        self.apply("u-feed", Specification::Feed(input));
    }

    fn assert_empty(&self) {
        let state = self.session.state();
        assert!(state.result.is_none());
        assert!(state.result_id.is_none());
        assert!(state.failure.is_none());
    }

    fn prepare(&mut self) -> Option<Job> {
        self.session
            .prepare(&self.app.workspace, Some(&self.binding))
    }

    fn verification(&mut self, solve: Job) -> Job {
        assert!(!solve.verifying());
        let id = solve.run_id().clone();
        let reply = solve.execute(|_| {});
        let verify = self
            .session
            .collect(&self.app.workspace, Some(&self.binding), reply)
            .unwrap()
            .expect("package must be checked again before publication");
        assert_eq!(verify.run_id(), &id);
        assert!(verify.verifying());
        assert_eq!(self.session.pending(), Some(&id));
        assert!(self.session.busy());
        assert!(self.prepare().is_none());
        self.assert_empty();
        verify
    }

    fn collect_final(&mut self, reply: Completion) {
        assert!(
            self.session
                .collect(&self.app.workspace, Some(&self.binding), reply)
                .unwrap()
                .is_none()
        );
        assert!(!self.session.busy());
        assert!(self.session.pending().is_none());
    }

    fn finish(&mut self, solve: Job) {
        let verify = self.verification(solve);
        self.collect_final(verify.execute(|_| panic!("verification must not solve again")));
        assert!(self.prepare().is_none());
    }

    fn run(&mut self) {
        let solve = self.prepare().expect("expected a runnable editor");
        self.finish(solve);
    }

    fn result(&self, watts: f64) -> ResultId {
        let state = self.session.state();
        assert!(state.failure.is_none());
        let Some(Outcome::Acyclic(snapshot)) = &state.result else {
            panic!("expected an accepted acyclic solve");
        };
        assert_eq!(snapshot.steps.len(), 4);
        assert_eq!(snapshot.streams.len(), 5);
        let heater = &snapshot.steps[1];
        assert_eq!(heater.unit_id, UnitId::from("u-heater"));
        assert_eq!(heater.energy_balance.as_ref().unwrap().heat_duty_w, watts);
        let vapor = snapshot.streams[&StreamId::from("s-vap")].total_molar_flow_mol_s;
        let liquid = snapshot.streams[&StreamId::from("s-liq")].total_molar_flow_mol_s;
        let expected = match watts {
            35_000.0 => ("4.878461", "5.121539"),
            40_000.0 => ("5.071318", "4.928682"),
            _ => panic!("unexpected test duty"),
        };
        assert_eq!(format!("{vapor:.6}"), expected.0);
        assert_eq!(format!("{liquid:.6}"), expected.1);
        assert!((vapor + liquid - 10.0).abs() <= 1e-10);
        state.result_id.unwrap()
    }
}

#[test]
fn plan_only_edit_and_undo_produce_three_distinct_results_at_one_revision() {
    let mut e = Editor::open();
    let revision = e.app.workspace.document.revision;
    let heater = UnitId::from("u-heater");
    let draft = e
        .session
        .drafts
        .review(&e.app.workspace, &heater, None, Some(&e.binding))
        .unwrap();
    draft.edit(|form| form.pressure.replace("1e-"));
    assert_eq!(e.session.drafts.pending_count(), 1);
    assert!(e.prepare().is_none());
    e.session.drafts.discard(&heater);
    e.run();
    let original = e.result(35_000.0);
    e.heat(40_000.0);
    assert_eq!(e.app.workspace.document.revision, revision);
    e.run();
    let raised = e.result(40_000.0);
    assert_ne!(raised, original);
    e.session.pause();
    assert_eq!(e.result(40_000.0), raised);
    assert!(e.app.undo_document_command(UNIX_EPOCH).unwrap().is_some());
    assert_eq!(e.app.workspace.document.revision, revision);
    assert!(e.session.sync(&e.app.workspace, Some(&e.binding)));
    e.assert_empty();
    assert!(e.prepare().is_none());
    e.session.resume();
    e.run();
    let restored = e.result(35_000.0);
    assert_ne!(restored, original);
    assert_ne!(restored, raised);
}

#[test]
fn cp_failure_clears_old_readings_and_repair_waits_for_explicit_resume() {
    let mut e = Editor::open();
    e.run();
    let original = e.result(35_000.0);
    e.feed(299.0);
    e.run();
    let state = e.session.state();
    assert_eq!(state.mode, Mode::Paused);
    assert!(state.result.is_none() && state.result_id.is_none());
    let Some(Failure::Run(Pr76RunFailure::Solve(error))) = &state.failure else {
        panic!("expected a PR76 solver failure");
    };
    let context = error.error().context();
    assert_eq!(
        context.diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
    assert_eq!(
        context.related_component_ids(),
        &[ComponentId::from("comp-d")]
    );
    assert_eq!(context.related_unit_ids(), &[UnitId::from("u-feed")]);
    assert_eq!(context.related_stream_ids(), &[StreamId::from("s-feed")]);
    e.feed(330.0);
    assert_eq!(e.session.state().mode, Mode::Paused);
    assert!(e.prepare().is_none());
    e.session.resume();
    e.run();
    assert_ne!(e.result(35_000.0), original);
}

#[test]
fn cancellation_drains_before_resuming_only_the_latest_plan() {
    let mut e = Editor::open();
    e.run();
    e.heat(39_000.0);
    let solve = e.prepare().unwrap();
    let id = solve.run_id().clone();
    let attempt = solve.attempt().clone();
    let (arrived, progress) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let timeout = Duration::from_secs(10);
    let worker = std::thread::spawn(move || {
        solve.execute(move |event| {
            if let WorkspaceSolveProgress::Solving(p) = event
                && p.stage == rf_solver::SolveStage::UnitCompleted
            {
                assert_eq!(p.completed_units, 1, "continued beyond the cancelled feed");
                arrived.send(p).unwrap();
                wait.recv_timeout(timeout).unwrap();
            }
        })
    });
    let first = progress.recv_timeout(timeout).unwrap();
    assert_eq!(first.total_units, Some(4));
    assert_eq!(first.current_unit, Some("u-feed".into()));
    assert!(e.session.cancel(&id));
    assert!(attempt.is_cancelled());
    assert!(e.session.pending().is_none());
    assert!(!e.session.cancel(&id));
    for duty in [30_000.0, 40_000.0] {
        e.heat(duty);
        assert!(e.session.busy());
        e.session.resume();
        assert_eq!(e.session.state().mode, Mode::Paused);
        assert!(e.prepare().is_none());
    }
    release.send(()).unwrap();
    let stopped = worker.join().unwrap();
    assert!(matches!(&stopped.reply, Ok(Ok(Outcome::Cancelled))));
    e.collect_final(stopped);
    e.assert_empty();
    assert_eq!(e.session.state().mode, Mode::Paused);
    assert!(e.prepare().is_none());
    e.session.resume();
    let latest = e.prepare().unwrap();
    assert_ne!(latest.run_id(), &id);
    assert!(!e.session.cancel(&id));
    e.finish(latest);
    e.result(40_000.0);
}

#[test]
fn queued_verification_cannot_publish_success_or_failure_after_cancellation() {
    for temperature in [330.0, 299.0] {
        let mut e = Editor::open();
        if temperature == 299.0 {
            e.feed(temperature);
        }
        let solve = e.prepare().unwrap();
        let verify = e.verification(solve);
        let id = verify.run_id().clone();
        let queued = verify.execute(|_| {});
        assert!(e.session.cancel(&id));
        assert!(e.session.busy());
        e.collect_final(queued);
        e.assert_empty();
        assert_eq!(e.session.state().mode, Mode::Paused);
        assert!(e.prepare().is_none());
    }
}

#[test]
fn reconfirming_identical_package_files_revokes_the_previous_verification() {
    let mut e = Editor::open();
    let solve = e.prepare().unwrap();
    let verify = e.verification(solve);
    let queued = verify.execute(|_| {});
    let replacement = open_package(e.root.path());
    assert_eq!(replacement.fingerprint(), e.binding.fingerprint());
    assert_ne!(replacement, e.binding);
    e.binding = replacement;
    // The host can deliver the reply before the next explicit input sync.
    e.collect_final(queued);
    e.assert_empty();
    e.run();
    e.result(35_000.0);
}

#[test]
fn late_package_errors_only_reject_a_still_current_confirmation() {
    for cancelled in [false, true] {
        let mut e = Editor::open();
        let solve = e.prepare().unwrap();
        let verify = e.verification(solve);
        let id = verify.run_id().clone();
        let path = e.root.path().join("full-payload.json");
        let original = fs::read(&path).unwrap();
        fs::write(&path, b"{}").unwrap();
        let queued = verify.execute(|_| {});
        assert!(matches!(&queued.reply, Err(LoadFailure::Package(_))));
        fs::write(&path, original).unwrap();
        if cancelled {
            assert!(e.session.cancel(&id));
            e.collect_final(queued);
        } else {
            assert!(matches!(
                e.session
                    .collect(&e.app.workspace, Some(&e.binding), queued),
                Err(LoadFailure::Package(_))
            ));
            assert!(!e.session.busy());
            e.session.resume();
            assert!(
                e.prepare().is_none(),
                "restoring bytes cannot renew a rejected binding"
            );
            e.binding = open_package(e.root.path());
            assert!(e.session.sync(&e.app.workspace, Some(&e.binding)));
        }
        e.assert_empty();
        e.session.resume();
        e.run();
        e.result(35_000.0);
    }
}

#[test]
fn same_path_reopen_can_drain_an_old_verification_without_switching_back() {
    let mut e = Editor::open();
    let solve = e.prepare().unwrap();
    let verify = e.verification(solve);
    let old = verify.attempt().clone();
    let queued = verify.execute(|_| {});
    let path = e.root.path().join("acyclic.rfproj.json");
    let StudioProjectOpen::Editable(mut reopened) = read_studio_project_for_editing(&path).unwrap()
    else {
        panic!("expected editable project");
    };
    let ids = reopened
        .workspace
        .document
        .flowsheet
        .components
        .keys()
        .cloned()
        .collect();
    let access = FlowEditAccess::Editable;
    let edit = Pr76BasisEdit::prepare(
        &reopened,
        access,
        e.binding.package().descriptor(),
        &ids,
        UNIX_EPOCH,
    )
    .unwrap();
    edit.commit(&mut reopened, access, UNIX_EPOCH).unwrap();
    assert_eq!(
        reopened.workspace.document.revision,
        e.app.workspace.document.revision
    );
    assert!(e.session.sync(&reopened.workspace, Some(&e.binding)));
    assert!(old.is_cancelled());
    assert!(e.session.busy());
    assert_eq!(e.session.state().mode, Mode::Review);
    e.collect_final(queued);
    e.assert_empty();
    e.app = *reopened;
    assert!(!e.session.sync(&e.app.workspace, Some(&e.binding)));
    assert!(e.prepare().is_none());
    e.session.resume();
    e.run();
    e.result(35_000.0);
}

#[test]
fn worker_failures_only_affect_the_owning_attempt_and_are_retriable() {
    let mut e = Editor::open();
    let failed = e.prepare().unwrap();
    let id = failed.run_id().clone();
    drop(failed);
    e.session.worker_failed(&id, "spawn failed".into());
    assert!(!e.session.busy() && e.session.pending().is_none());
    assert!(matches!(&e.session.state().failure, Some(Failure::Worker(m)) if m == "spawn failed"));
    assert!(e.session.can_resume());
    e.session.resume();
    let retry = e.prepare().unwrap();
    e.session.worker_failed(&id, "late failure".into());
    assert_eq!(e.session.pending(), Some(retry.run_id()));
    let verify = e.verification(retry);
    let detached = verify.run_id().clone();
    e.session.detach();
    assert!(verify.attempt().is_cancelled());
    drop(verify);
    assert!(e.session.busy() && !e.session.can_resume());
    e.session.worker_failed(&detached, "old host panic".into());
    assert!(!e.session.busy());
    e.assert_empty();
    assert_eq!(e.session.state().mode, Mode::Review);
    assert!(e.prepare().is_none());
    e.session.resume();
    e.run();
    e.result(35_000.0);
}
