//! Author all four units in the editor. The fixture supplies only the package.
use super::*;
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome as Outcome;
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

mod authoring;
mod cli;
#[path = "../../../../tests/support/pr76_snapshot.rs"]
mod pr76_snapshot;

impl Session {
    fn build_quaternary() -> Self {
        let (dir, app, ctx) = pr76_basis_ui::blank_with_package_picker();
        assert!(app.platform_host.document().flowsheet.units.is_empty());
        assert!(app.current_project_path().is_none());
        let (app, ctx) = pr76_basis_ui::select_all_components(app, ctx);
        let mut s = Self {
            path: dir.path().join("新工程.rfproj.json"),
            _dir: dir,
            app,
            ctx,
        };
        for (kind, x) in [
            ("feed", 64.0),
            ("heater", 180.0),
            ("valve", 320.0),
            ("flash_drum", 460.0),
        ] {
            s.app
                .dispatch_ui_command(format!("canvas.begin_place_unit.{kind}"));
            s.app
                .dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(x, 40.0));
        }
        for suggestion in [
            "local.feed.create_outlet.feed-1",
            "local.heater.connect_inlet.heater-1.stream-feed-1-outlet",
            "local.heater.create_outlet.heater-1",
            "local.valve.connect_inlet.valve-1.stream-heater-1-outlet",
            "local.valve.create_outlet.valve-1",
            "local.flash_drum.connect_inlet.flash-1.stream-valve-1-outlet",
            "local.flash_drum.create_outlet.flash-1.liquid",
            "local.flash_drum.create_outlet.flash-1.vapor",
        ] {
            accept_canvas_suggestion_by_id(&mut s.app, suggestion);
        }
        s.select("feed-1");
        for (field, value) in [
            ("温度", "330 K"),
            ("压力", "5 MPa"),
            ("摩尔流量", "10 mol/s"),
            ("comp-a", "0.22"),
            ("comp-b", "0.18"),
            ("comp-c", "0.25"),
            ("comp-d", "0.35"),
        ] {
            s.replace(field, value);
        }
        s.click("应用");
        s.select("heater-1");
        s.click("定负荷");
        s.replace("热负荷", "35000");
        assert!(labels(&s.frame(vec![])).contains("应用后仍有待检查的输入，暂不复算。"));
        s.click("应用 2 项修改");
        for unit in ["valve-1", "flash-1"] {
            assert_eq!(s.app.pr76_auto.accepted_run().0, 0);
            commit_unit_parameter(
                &mut s.app,
                unit,
                &format!("unit:{unit}:outlet_pressure_pa"),
                "2000000",
            );
            s.frame(vec![]);
        }
        s.wait_for_run(1);
        s
    }

    pub(super) fn settle_editor(&mut self) -> String {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let tree = self.frame(vec![]);
            if !self.app.pr76_auto.busy() && !self.app.pr76_basis.validating() {
                return labels(&tree);
            }
            assert!(Instant::now() < until, "{}", labels(&tree));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub(super) fn wait_for_run(&mut self, count: usize) {
        self.settle_editor();
        let (starts, result) = self.app.pr76_auto.accepted_run();
        assert!(
            matches!(result, Some(Outcome::Acyclic(_))),
            "{}",
            labels(&self.frame(vec![]))
        );
        assert_eq!(starts, count);
    }

    fn save_new_project(&mut self) {
        assert!(!self.app.save_project());
        assert!(self.app.pending_format_upgrade.is_some());
        self.frame(vec![]);
        self.click("继续保存");
        assert_eq!(self.app.current_project_path(), Some(self.path.as_path()));
        self.wait_for_run(1);
    }

    fn save_copy(&mut self, path: &Path) {
        assert!(!path.exists());
        self.app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.to_owned())));
        if !self.app.save_project_as_from_picker() {
            assert!(self.app.pending_format_upgrade.is_some());
            self.frame(vec![]);
            self.click("继续保存");
        }
        assert_eq!(self.app.current_project_path(), Some(path));
        assert!(self.app.pending_format_upgrade.is_none());
        self.path = path.to_owned();
    }

    fn reopen_and_resume(&mut self, path: &Path) {
        // No in-memory bindings, open project or egui widget state can help
        // this instance. It must reconstruct them from the saved files.
        self.app = ReadyAppState::from_config_with_project_file_picker(
            &synced_workspace_config(),
            path.with_file_name("preferences.json"),
            Box::new(TestProjectFilePicker::new(None)),
        )
        .unwrap();
        self.app.enable_background_runs();
        self.app.locale = StudioShellLocale::ZhCn;
        self.ctx = egui::Context::default();
        self.ctx.enable_accesskit();
        assert!(
            self.app
                .project_open
                .recent_projects
                .iter()
                .any(|p| p == path)
        );
        self.app.open_recent_project(path.to_owned());
        assert_eq!(self.app.current_project_path(), Some(path));
        self.path = path.to_owned();
        let text = self.settle_editor();
        assert!(text.contains("查阅中"), "{text}");
        assert!(self.app.pr76_basis.binding().is_some());
        assert!(
            self.app
                .platform_host
                .modeling_inputs()
                .workspace
                .command_history
                .is_empty()
        );
        let (starts, result) = self.app.pr76_auto.accepted_run();
        assert!(result.is_none() && starts == 0);
        self.assert_saved_layout();
        self.click("恢复自动");
        self.wait_for_run(1);
    }

    fn assert_saved_layout(&self) {
        let layout = read_studio_layout_file(studio_layout_path_for_project(&self.path)).unwrap();
        assert_eq!(layout.canvas_unit_positions.len(), 4);
        let window = self.app.platform_host.snapshot().window_model();
        for pos in &layout.canvas_unit_positions {
            let unit = window
                .canvas
                .widget
                .view()
                .unit_blocks
                .iter()
                .find(|b| b.unit_id == pos.unit_id)
                .unwrap();
            assert_eq!(
                unit.layout_position,
                Some(rf_ui::CanvasPoint::new(pos.x, pos.y))
            );
        }
    }

    fn assert_saved_inputs(&self, temperature_k: f64, duty: f64) {
        let w = &self.app.platform_host.modeling_inputs().workspace;
        let ProjectV4Read::Editable(saved) =
            project_v4::read_with_support(&self.path, FlowPlanSupport::Pr76).unwrap()
        else {
            panic!("expected editable v4");
        };
        assert_eq!(saved.document.flowsheet, w.document.flowsheet);
        assert_eq!(saved.document.revision, w.document.revision);
        let StoredFlowPlan::Pr76(plan) = &saved.steady_state_plan else {
            panic!("wrong method")
        };
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            panic!("wrong workspace method")
        };
        assert_eq!(heat_duties_w, &plan.heat_duties_w);
        assert_eq!(json!(heat_duties_w), json!({"heater-1": duty}));
        let sheet = &w.document.flowsheet;
        let feed = FeedInput::read(sheet, &"feed-1".into()).unwrap();
        assert_eq!(
            (feed.temperature_k, feed.pressure_pa, feed.molar_flow_mol_s),
            (temperature_k, 5_000_000.0, 10.0)
        );
        assert_eq!(
            json!(feed.fractions),
            json!({"comp-a":0.22,"comp-b":0.18,"comp-c":0.25,"comp-d":0.35})
        );
        for unit in ["valve-1", "flash-1"] {
            assert_eq!(
                sheet.units[&UnitId::from(unit)]
                    .parameters
                    .outlet_pressure_pa,
                Some(2_000_000.0)
            );
        }
    }

    fn compare_saved(&self, duty: f64, stale: Option<&Value>) -> Value {
        self.assert_saved_inputs(330.0, duty);
        let sheet = &self.app.platform_host.document().flowsheet;
        let reply = cli::replay(self, stale, cli::Expected::Completed);
        let flow = &reply["queries"][0]["value"];
        let (_, outcome) = self.app.pr76_auto.accepted_run();
        pr76_snapshot::assert_snapshot(flow, outcome.unwrap());
        assert_balances(sheet, flow, duty);
        reply
    }
}

#[test]
fn saved_feed_cp_failure_and_explicit_recovery_match_cli_v17() {
    let mut s = Session::build_quaternary();
    s.save_new_project();
    let base = s.compare_saved(35_000.0, None);

    s.select("feed-1");
    s.replace("温度", "299 K");
    s.click("应用并复算");
    s.settle_editor();
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, None));
    let error = s.app.pr76_auto.solve_failure().unwrap().clone();
    let context = error.context();
    assert_eq!(
        context.diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
    assert_eq!(
        context.related_component_ids(),
        &[ComponentId::from("comp-d")]
    );
    assert_eq!(context.related_unit_ids(), &[UnitId::from("feed-1")]);
    let sheet = &s.app.platform_host.document().flowsheet;
    assert_eq!(
        context.related_stream_ids(),
        std::slice::from_ref(stream_at(sheet, "feed-1", "outlet"))
    );

    // Replace the previous success at the same path, then reject its digest.
    assert!(s.app.save_project());
    s.settle_editor();
    s.assert_saved_inputs(299.0, 35_000.0);
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, None));
    assert_eq!(s.app.pr76_auto.solve_failure(), Some(&error));
    let failed = cli::replay(
        &s,
        Some(&base["project"]),
        cli::Expected::SolveFailure(&error),
    );

    s.click("查看问题");
    let tree = s.frame(vec![]);
    let (id, temperature) = input(&tree, "温度");
    assert_eq!(tree.focus, *id);
    assert_eq!(temperature.value(), Some("299"));
    s.replace("温度", "330 K");
    s.click("仅应用");
    s.settle_editor();
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, None));
    assert!(s.app.pr76_auto.solve_failure().is_none());
    s.click("恢复自动");
    s.wait_for_run(3);
    assert!(s.app.save_project());
    s.wait_for_run(3);
    let restored = s.compare_saved(35_000.0, Some(&failed["project"]));
    assert_eq!(restored["queries"], base["queries"]);
}

#[test]
fn blank_save_as_reopen_and_undo_match_cli_v17() {
    let mut s = Session::build_quaternary();
    let initial = s.path.clone();
    let raised = initial.with_file_name("另存 40 kW.rfproj.json");
    let restored = initial.with_file_name("撤销后.rfproj.json");
    s.save_new_project();
    let base = s.compare_saved(35_000.0, None);
    let initial_bytes = fs::read(&initial).unwrap();
    s.reopen_and_resume(&initial);
    assert_eq!(s.compare_saved(35_000.0, None), base);

    s.select("heater-1");
    let plan = s
        .app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .clone();
    s.replace("热负荷", "35 kW");
    assert!(button(&s.frame(vec![]), "应用").1.is_disabled());
    s.choose_unit("热负荷 输入单位", egui::Key::Home);
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("35000"));
    s.choose_unit("热负荷 输入单位", egui::Key::End);
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("35"));
    s.wait_for_run(1);
    assert_eq!(
        s.app.platform_host.modeling_inputs().workspace.flow_plan,
        plan
    );
    s.replace("热负荷", "40 kW");
    assert!(!button(&s.frame(vec![]), "应用并复算").1.is_disabled());
    s.press(egui::Key::Enter);
    s.wait_for_run(2);
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40000"));
    s.click("本视图显示单位…");
    s.choose_unit("检查器显示单位：功率", egui::Key::End);
    s.click("应用本视图");
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40"));
    s.save_copy(&raised);
    s.wait_for_run(2);
    let changed = s.compare_saved(40_000.0, Some(&base["project"]));
    let raised_bytes = fs::read(&raised).unwrap();
    // Duty-only changes do not bump the document revision.
    assert_eq!(
        changed["project"]["flow_revision"],
        base["project"]["flow_revision"]
    );
    assert_eq!(
        changed["project"]["document_id"],
        base["project"]["document_id"]
    );
    assert_ne!(
        changed["project"]["file_sha256"],
        base["project"]["file_sha256"]
    );
    assert_ne!(changed["queries"], base["queries"]);

    s.app.dispatch_ui_command("edit.undo");
    s.wait_for_run(3);
    s.save_copy(&restored);
    s.wait_for_run(3);
    let undone = s.compare_saved(35_000.0, Some(&changed["project"]));
    assert_eq!(undone["queries"], base["queries"]);
    for (path, duty, expected, displayed) in [
        (
            &raised,
            40_000.0,
            changed,
            ["357.577817", "5.071318", "4.928682"],
        ),
        (
            &restored,
            35_000.0,
            undone,
            ["354.382482", "4.878461", "5.121539"],
        ),
    ] {
        s.reopen_and_resume(path);
        assert_eq!(s.compare_saved(duty, None), expected);
        s.select("heater-1");
        assert_eq!(
            input(&s.frame(vec![]), "热负荷").1.value(),
            Some(duty.to_string().as_str())
        );
        s.click("查看流程结果");
        let result = labels(&s.frame(vec![]));
        let [temperature, gas, liquid] = displayed;
        assert!(
            result.contains(temperature),
            "missing {temperature} in {result}"
        );
        let sheet = &s.app.platform_host.document().flowsheet;
        for (port, label, value) in [("vapor", "气相", gas), ("liquid", "液相", liquid)] {
            let id = stream_at(sheet, "flash-1", port);
            let row = format!("{label} · {id}  {value} mol/s");
            assert!(result.contains(&row), "missing {row} in {result}");
        }
    }
    assert_eq!(fs::read(initial).unwrap(), initial_bytes);
    assert_eq!(fs::read(raised).unwrap(), raised_bytes);
}

// Use the authored ports, not the stream names in the checked-in example.
fn stream_at<'a>(sheet: &'a rf_model::Flowsheet, id: &str, name: &str) -> &'a StreamId {
    sheet.units[&UnitId::from(id)]
        .ports
        .iter()
        .find(|p| p.name == name)
        .unwrap()
        .stream_id
        .as_ref()
        .unwrap()
}

fn assert_balances(sheet: &rf_model::Flowsheet, flow: &Value, duty: f64) {
    let port = |id, name| stream_at(sheet, id, name);
    let feed = port("feed-1", "outlet");
    let hot = port("heater-1", "outlet");
    let throttled = port("valve-1", "outlet");
    let vapor = port("flash-1", "vapor");
    let liquid = port("flash-1", "liquid");
    assert_eq!(feed, port("heater-1", "inlet"));
    assert_eq!(hot, port("valve-1", "inlet"));
    assert_eq!(throttled, port("flash-1", "inlet"));
    assert_ne!(vapor, liquid);
    let streams = &flow["streams"];
    assert_eq!(streams.as_object().unwrap().len(), 5);
    let stream = |id: &StreamId| &streams[id.as_str()];
    let rate = |s| stream(s)["total_molar_flow_mol_s"].as_f64().unwrap();
    let watts = |s| {
        rate(s)
            * stream(s)["overall_molar_enthalpy_j_per_mol"]
                .as_f64()
                .unwrap()
    };
    assert_eq!(stream(feed)["temperature_k"], 330.0);
    assert_eq!(rate(feed), 10.0);
    for s in [feed, hot] {
        assert_eq!(stream(s)["pressure_pa"], 5_000_000.0);
    }
    for s in [throttled, vapor, liquid] {
        assert_eq!(stream(s)["pressure_pa"], 2_000_000.0);
    }
    // Balances alone cannot distinguish two swapped outlets.
    for (id, label) in [(vapor, "vapor"), (liquid, "liquid")] {
        let outlet = stream(id);
        let phases = outlet["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 2);
        let phase = phases.iter().find(|p| p["label"] == label).unwrap();
        assert_eq!(phase["phase_fraction"], 1.0);
        assert_eq!(phase["mole_fractions"], outlet["overall_mole_fractions"]);
        assert_eq!(
            phase["molar_enthalpy_j_per_mol"],
            outlet["overall_molar_enthalpy_j_per_mol"]
        );
        assert!(rate(id) > 0.0);
    }
    assert!((rate(vapor) + rate(liquid) - 10.0).abs() <= 1e-10);
    for (id, z) in &sheet.streams[feed].overall_mole_fractions {
        let amount = |s| {
            rate(s)
                * stream(s)["overall_mole_fractions"][id.as_str()]
                    .as_f64()
                    .unwrap()
        };
        for s in [feed, hot, throttled] {
            assert!((amount(s) - 10.0 * z).abs() <= 1e-10, "{s} / {id}");
        }
        assert!(
            (amount(vapor) + amount(liquid) - 10.0 * z).abs() <= 1e-10,
            "{id}"
        );
    }
    let products = watts(vapor) + watts(liquid);
    assert!((products - watts(feed) - duty).abs() <= 1e-6);
    let steps = flow["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0]["unit_id"], "feed-1");
    assert!(steps[0]["energy_balance"].is_null());
    for (step, (id, input, output, q)) in steps[1..].iter().zip([
        ("heater-1", watts(feed), watts(hot), duty),
        ("valve-1", watts(hot), watts(throttled), 0.0),
        ("flash-1", watts(throttled), products, 0.0),
    ]) {
        assert_eq!(step["unit_id"], id);
        let b = &step["energy_balance"];
        assert_eq!(b["heat_duty_w"], q);
        assert!((b["inlet_enthalpy_flow_w"].as_f64().unwrap() - input).abs() <= 1e-6);
        assert!((b["outlet_enthalpy_flow_w"].as_f64().unwrap() - output).abs() <= 1e-6);
        assert!((output - input - q).abs() <= 1e-6);
        assert!(b["residual_w"].as_f64().unwrap().abs() <= 1e-6);
        assert!(b["scaled_residual"].as_f64().unwrap().abs() <= 1e-10);
    }
    eprintln!(
        "{duty} W: T={} K vapor={} liquid={} mol/s, enthalpy residual={} W",
        stream(hot)["temperature_k"],
        rate(vapor),
        rate(liquid),
        products - watts(feed) - duty
    );
}
