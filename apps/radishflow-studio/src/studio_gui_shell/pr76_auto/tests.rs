use super::*;
use crate::studio_gui_shell::tests::{commit_unit_parameter, synced_workspace_config};
use radishflow_studio::{
    PropertyPackageCacheRoot, StudioBackgroundRunAction, flow_actions::FlowEditAccess,
};
use rf_types::{PhaseLabel, UnitId};
use rf_ui::pr76_edit::Specification;
use std::{fs, path::Path, time::Instant};

const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/automation/pr76-v17-synthetic"
);
struct Session {
    app: ReadyAppState,
    root: PropertyPackageCacheRoot,
    ctx: egui::Context,
    path: PathBuf,
}

impl Session {
    fn new(pressure: bool) -> Self {
        let root = PropertyPackageCacheRoot::temporary("pr76-auto").unwrap();
        let dir = root.path().canonicalize().unwrap();
        for name in ["full-manifest.json", "full-payload.json"] {
            fs::copy(Path::new(EXAMPLES).join(name), dir.join(name)).unwrap();
        }
        let path = dir.join("editor.rfproj.json");
        let mut json: serde_json::Value = serde_json::from_slice(
            &fs::read(Path::new(EXAMPLES).join("acyclic.rfproj.json")).unwrap(),
        )
        .unwrap();
        if !pressure {
            json["document"]["flowsheet"]["units"]["u-flash"]
                .as_object_mut()
                .unwrap()
                .remove("parameters");
        }
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        let mut app =
            ReadyAppState::from_config(&synced_workspace_config(), dir.join("prefs.json")).unwrap();
        app.enable_background_runs();
        app.locale = StudioShellLocale::ZhCn;
        app.open_project(path.clone(), "test");
        assert!(app.is_pr76_authoring());
        assert_eq!(app.pr76_auto.session.state().mode, Mode::Review);
        app.bind_auto_test_package(&dir);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            app,
            root,
            ctx,
            path,
        }
    }

    fn apply(&mut self, unit: &str, spec: Specification) {
        let expected = Box::new(self.app.project_departure_checkpoint());
        let reply = self
            .app
            .platform_host
            .background_run_action(StudioBackgroundRunAction::EditPr76Specification {
                access: FlowEditAccess::Editable,
                expected,
                unit: UnitId::from(unit),
                spec: Box::new(spec),
            })
            .unwrap();
        assert!(reply.changed);
        self.app.pr76_auto.applied();
    }

    fn heat(&mut self, w: f64) {
        self.apply(
            "u-heater",
            Specification::Heater {
                heat_duty_w: Some(w),
                outlet_temperature_k: None,
                outlet_pressure_pa: None,
            },
        );
    }

    fn feed(&mut self, t: f64) {
        let mut input = rf_ui::pr76_feed::FeedInput::read(
            &self.app.platform_host.document().flowsheet,
            &"u-feed".into(),
        )
        .unwrap();
        input.temperature_k = t;
        self.apply("u-feed", Specification::Feed(input));
    }

    fn tick(&mut self) {
        self.app.poll_pr76_basis(&self.ctx);
        self.app.finish_pr76_frame(&self.ctx);
    }

    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.tick();
            if !self.app.pr76_auto.busy() && !self.app.pr76_basis.validating() {
                return;
            }
            assert!(Instant::now() < until, "editor worker did not settle");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // Do not collect a ready reply. A command in its delivery frame must win.
    fn queued(&self) {
        let task = self.app.pr76_auto.task.as_ref().expect("task");
        let until = Instant::now() + Duration::from_secs(10);
        while !task.handle.is_finished() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn verify(&self, duty: f64) {
        let auto = &self.app.pr76_auto;
        let Some(Outcome::Acyclic(snapshot)) = &auto.session.state().result else {
            panic!(
                "missing accepted result: {:?}, {:?}, {:?}",
                auto.session.state().mode,
                auto.session.state().issue,
                auto.session.state().failure
            )
        };
        let stream = |id: &str| &snapshot.streams[&StreamId::from(id)];
        let vap = stream("s-vap");
        let liq = stream("s-liq");
        let feed = stream("s-feed");
        if duty == 35_000.0 {
            assert_eq!(
                format!("{:.6}", stream("s-heated").temperature_k),
                "354.382482"
            );
            assert_eq!(format!("{:.6}", vap.total_molar_flow_mol_s), "4.878461");
            assert_eq!(format!("{:.6}", liq.total_molar_flow_mol_s), "5.121539");
        }
        assert_eq!(snapshot.steps.len(), 4);
        assert_eq!(feed.overall_mole_fractions.len(), 4);
        assert!((vap.total_molar_flow_mol_s + liq.total_molar_flow_mol_s - 10.0).abs() <= 1e-10);
        for (id, z) in &feed.overall_mole_fractions {
            assert!(
                (vap.overall_mole_fractions[id] * vap.total_molar_flow_mol_s
                    + liq.overall_mole_fractions[id] * liq.total_molar_flow_mol_s
                    - 10.0 * z)
                    .abs()
                    <= 1e-10
            );
        }
        let watts = |s: &rf_model::MaterialStreamState| {
            s.total_molar_flow_mol_s
                * s.phases
                    .iter()
                    .find(|p| p.label == PhaseLabel::Overall)
                    .unwrap()
                    .molar_enthalpy_j_per_mol
                    .unwrap()
        };
        assert!((watts(vap) + watts(liq) - watts(feed) - duty).abs() <= 1e-6);
        for step in &snapshot.steps[1..] {
            let b = step.energy_balance.as_ref().unwrap();
            assert!(b.residual_w.abs() <= 1e-6 && b.scaled_residual.abs() <= 1e-10);
        }
        assert!(auto.session.state().failure.is_none() && auto.session.pending().is_none());
    }
}

#[test]
fn incomplete_is_saveable_then_only_one_attempt_and_reopen_requires_intent() {
    let mut s = Session::new(false);
    s.tick();
    let issue = s.app.pr76_auto.session.state().issue.as_ref().unwrap();
    assert!(!issue.blocking && issue.pressure);
    assert_eq!(issue.unit, Some("u-flash".into()));
    assert!(s.app.save_project());
    s.settle();
    assert_eq!(s.app.pr76_auto.starts, 0);
    assert!(s.app.pr76_auto.session.state().failure.is_none());
    assert!(
        s.app
            .background_runs
            .as_ref()
            .unwrap()
            .borrow()
            .history()
            .is_empty()
    );
    commit_unit_parameter(
        &mut s.app,
        "u-flash",
        "unit:u-flash:outlet_pressure_pa",
        "2000000",
    );
    s.settle();
    s.verify(35_000.0);
    assert!(s.app.save_project());
    for page in [
        StudioShellScreen::Property,
        StudioShellScreen::Results,
        StudioShellScreen::Workbench,
    ] {
        s.app.screen = page;
        s.tick();
    }
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.app.open_recent_project(s.path.clone());
    s.settle();
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Review);
    assert!(s.app.pr76_basis.binding().is_some());
    assert_eq!(s.app.pr76_auto.starts, 0);
    assert!(s.app.pr76_auto.session.state().result.is_none());
    s.app.pr76_auto.resume();
    s.settle();
    s.verify(35_000.0);
    assert_eq!(s.app.pr76_auto.starts, 1);
}

#[test]
fn pause_beats_a_queued_success_and_resume_uses_only_the_last_applied_plan() {
    let mut s = Session::new(true);
    s.settle();
    s.verify(35_000.0);
    let revision = s.app.platform_host.document().revision;
    s.heat(40_000.0);
    s.tick();
    assert!(s.app.pr76_auto.session.state().result.is_none());
    s.queued();
    s.tick();
    assert!(s.app.pr76_auto.task.as_ref().unwrap().verifying);
    s.queued();
    s.app.pr76_auto.pause();
    s.settle();
    assert!(s.app.pr76_auto.session.state().result.is_none());
    for duty in [36_000.0, 39_000.0, 40_000.0] {
        s.heat(duty);
        s.tick();
    }
    assert_eq!(revision, s.app.platform_host.document().revision);
    assert_eq!(s.app.pr76_auto.starts, 2);
    s.app.pr76_auto.resume();
    s.settle();
    assert_eq!(s.app.pr76_auto.starts, 3);
    s.verify(40_000.0);
    s.app.dispatch_ui_command("edit.undo");
    s.settle();
    s.verify(39_000.0);
}

#[test]
fn old_input_and_plan_cannot_publish_even_when_undo_restores_the_value() {
    let mut s = Session::new(true);
    s.tick();
    s.queued();
    s.heat(40_000.0);
    s.app.dispatch_ui_command("edit.undo");
    s.tick();
    assert!(s.app.pr76_auto.session.state().result.is_none());
    assert_eq!(s.app.pr76_auto.starts, 2);
    s.settle();
    s.verify(35_000.0);
    s.feed(299.0);
    s.tick();
    s.queued();
    s.feed(330.0);
    s.settle();
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Auto);
    assert_eq!(s.app.pr76_auto.starts, 4);
    s.verify(35_000.0);
}

#[test]
fn solver_error_pauses_and_correction_needs_resume() {
    let mut s = Session::new(true);
    s.feed(299.0);
    s.settle();
    let Some(Failure::Run(Pr76RunFailure::Solve(error))) = &s.app.pr76_auto.session.state().failure
    else {
        panic!("missing solver failure")
    };
    assert_eq!(
        error.error().context().diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Paused);
    s.feed(330.0);
    s.settle();
    assert!(
        s.app.pr76_auto.session.state().failure.is_none()
            && s.app.pr76_auto.session.state().result.is_none()
    );
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.app.pr76_auto.resume();
    s.settle();
    s.verify(35_000.0);
}

#[test]
fn replacement_before_receipt_revokes_binding_until_reconfirmed_and_resumed() {
    let mut s = Session::new(true);
    s.tick();
    s.queued();
    let path = s.root.path().join("full-payload.json");
    let saved = fs::read(&path).unwrap();
    fs::write(&path, b"{}").unwrap();
    s.settle();
    assert!(s.app.pr76_basis.binding_failure().is_some());
    assert!(s.app.pr76_auto.session.state().result.is_none());
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Paused);
    fs::write(&path, saved).unwrap();
    s.app
        .bind_auto_test_package(&s.root.path().canonicalize().unwrap());
    s.settle();
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.app.pr76_auto.resume();
    s.settle();
    s.verify(35_000.0);
}

#[test]
fn detached_success_and_failure_cannot_reach_reopened_session() {
    for failed in [false, true] {
        let mut s = Session::new(true);
        if failed {
            s.feed(299.0);
        }
        assert!(s.app.save_project());
        s.tick();
        s.queued();
        s.app.open_recent_project(s.path.clone());
        s.settle();
        assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Review);
        assert!(
            s.app.pr76_auto.session.state().result.is_none()
                && s.app.pr76_auto.session.state().failure.is_none()
        );
        assert_eq!(s.app.pr76_auto.starts, 0);
    }
}

#[test]
fn pending_canvas_edit_defers_start_until_cancelled() {
    let mut s = Session::new(true);
    s.app.dispatch_ui_command("canvas.begin_place_unit.feed");
    s.tick();
    assert!(s.app.pr76_inputs_pending());
    assert_eq!(s.app.pr76_auto.starts, 0);
    s.app.dispatch_ui_command("canvas.cancel_pending_edit");
    s.settle();
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.verify(35_000.0);
}

impl Controller {
    pub(in crate::studio_gui_shell) fn accepted_run(&self) -> (usize, Option<&Outcome>) {
        (self.starts, self.session.state().result.as_ref())
    }

    pub(in crate::studio_gui_shell) fn solve_failure(&self) -> Option<&rf_types::RfError> {
        match &self.session.state().failure {
            Some(Failure::Run(Pr76RunFailure::Solve(error))) => Some(error.error()),
            _ => None,
        }
    }
}

mod recovery;
mod ui;
