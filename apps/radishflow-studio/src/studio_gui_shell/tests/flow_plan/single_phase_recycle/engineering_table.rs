use super::*;
use radishflow_studio::StudioGuiWindowSolveSnapshotModel;
use std::path::Path;

fn export(app: &mut ReadyAppState, snapshot: &StudioGuiWindowSolveSnapshotModel, path: &Path) {
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.to_owned())));
    app.export_solve_snapshot_from_picker(snapshot, ResultExportFormat::RecycleTableCsv);
}

fn snapshot(app: &ReadyAppState) -> StudioGuiWindowSolveSnapshotModel {
    app.platform_host
        .snapshot()
        .window_model()
        .runtime
        .latest_solve_snapshot
        .unwrap()
}

#[test]
fn unapplied_recycle_plan_explains_blocked_run_and_export_until_discarded() {
    use crate::studio_gui_shell::tests::basic::render_top_bar_texts;
    let temp = PropertyPackageCacheRoot::temporary("recycle-draft-output").unwrap();
    let project = temp.path().join("input.rfproj.json");
    fs::write(&project, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: project,
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    let ctx = egui::Context::default();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let mut draft = FlowPlanDraft::new(workspace, workspace.flow_plan.current().clone());
    draft
        .edit_number(
            FlowPlanNumericField::IterationBudget,
            500.0,
            MeasurementUnit::One,
        )
        .unwrap()
        .raw = "1e-".into();
    let edit = |app: &mut ReadyAppState, draft| {
        app.background_action(Action::FlowPlanDraft {
            access: FlowEditAccess::Editable,
            draft,
        })
    };
    app.screen = StudioShellScreen::Results;
    app.locale = StudioShellLocale::En;
    edit(&mut app, Some(draft.clone()));
    let missing = render_top_bar_texts(&mut app).join("\n");
    let english = "Apply or discard the steady-state plan draft in Flowsheet run.";
    assert!(missing.contains(english), "{missing}");
    assert!(!missing.contains("Run to generate current results"));
    edit(&mut app, None);
    assert!(
        render_top_bar_texts(&mut app)
            .join("\n")
            .contains("Run to generate current results")
    );

    solve(&mut app, &ctx);
    let current = snapshot(&app);
    let baseline = temp.path().join("original.csv");
    export(&mut app, &current, &baseline);
    let original = fs::read(&baseline).unwrap();
    let target = temp.path().join("confirmed.csv");
    fs::write(&target, b"before confirmation").unwrap();
    export(&mut app, &current, &target);
    assert!(app.pending_result_export.is_some());
    edit(&mut app, Some(draft));
    app.locale = StudioShellLocale::ZhCn;
    app.screen = StudioShellScreen::Results;
    let chinese = "请到「流程运行」应用或放弃稳态运行计划草稿。";
    assert!(render_top_bar_texts(&mut app).join("\n").contains(chinese));
    app.confirm_result_export();
    assert_eq!(fs::read(&target).unwrap(), b"before confirmation");
    assert_eq!(app.project_open.notice.as_ref().unwrap().detail, chinese);
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert!(!app.background_busy());
    assert_eq!(app.screen, StudioShellScreen::Run);
    assert!(
        app.platform_host
            .gui_activity_lines()
            .last()
            .unwrap()
            .contains(chinese)
    );
    assert_eq!(snapshot(&app).snapshot_id, current.snapshot_id);
    assert!(frame(&mut app, &ctx, 400.0).join("\n").contains("1e-"));
    click_text(&mut app, &ctx, "放弃草稿", 0);
    export(&mut app, &current, &target);
    app.confirm_result_export();
    assert_eq!(fs::read(target).unwrap(), original);
}

// This public fixture has simple ASCII IDs. Numerical cells must round-trip in SI.
fn value(csv: &str, section: &str, object: &str, component: &str, field: &str, unit: &str) -> f64 {
    let prefix = format!("\"{section}\",\"{object}\",\"{component}\",\"{field}\",\"{unit}\",");
    let mut matches = csv.lines().filter_map(|row| row.strip_prefix(&prefix));
    let cell = matches.next().unwrap_or_else(|| panic!("missing {prefix}"));
    assert!(matches.next().is_none(), "duplicate {prefix}");
    cell.strip_suffix(",\"\"").unwrap().parse().unwrap()
}

pub(super) fn check_energy_review(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    result: &SinglePhaseRecycleResult,
    path: &Path,
) {
    let current = snapshot(app);
    export(app, &current, path);
    let csv = fs::read_to_string(path).unwrap();
    click_text(app, ctx, "Unit sensible energy balances", 0);
    let text = frame(app, ctx, 400.0).join("\n");
    let section = text
        .split_once("Flowsheet sensible energy balance\n")
        .unwrap()
        .1;
    let (overall, units) = section
        .split_once("Unit sensible energy balances\n")
        .unwrap();
    let check = |text: &str, section: &str, id: &str, residual_label: &str| {
        let watts = |field| value(&csv, section, id, "", field, "W");
        let inlet = watts("inlet_enthalpy_flow");
        let outlet = watts("outlet_enthalpy_flow");
        let duty = watts("heat_duty");
        let residual = watts("residual");
        let scale = watts("residual_scale");
        let scaled = value(&csv, section, id, "", "scaled_residual", "1");
        let expected = format!(
            "Inlet enthalpy flow {inlet:.6} W · Outlet enthalpy flow {outlet:.6} W\nHeat duty {duty:+.6} W · {residual_label} {residual:+.6e} W\nResidual scale {scale:.6e} W · Scaled residual {scaled:+.6e}"
        );
        assert!(text.starts_with(&expected), "{id}: {text}");
    };
    check(overall, "overall_energy", "", "Overall energy residual");
    for step in &result.final_units {
        let header = format!("{} · {}\n", step.unit_name, step.unit_id);
        if step.energy_balance.is_some() {
            let (_, rows) = units.split_once(&header).expect(&header);
            check(
                rows,
                "unit_energy",
                step.unit_id.as_str(),
                "Energy residual",
            );
        } else {
            assert!(!units.contains(&header), "{header}");
        }
    }
    click_text(app, ctx, "Unit sensible energy balances", 0);
}

fn check_table(csv: &str, result: &SinglePhaseRecycleResult, fraction: f64) {
    assert!(csv.starts_with("section,object_id,component_id,field,unit,value,text\r\n"));
    assert!(csv.contains("\"stream\",\"recycle\",\"\",\"source_port\",\"\",,\"outlet_a\""));
    assert!(csv.contains("\"stream\",\"recycle\",\"\",\"sink_port\",\"\",,\"inlet_b\""));
    assert!(csv.contains("\"stream\",\"product\",\"\",\"boundary\",\"\",,\"external_product\""));
    assert!(csv.contains("\"property_source\",\"\",,\"project vapor heat capacities\""));
    assert_eq!(
        value(
            csv,
            "unit_specification",
            "split",
            "",
            "outlet_a_split_fraction",
            "mol/mol"
        ),
        fraction
    );
    let fresh = value(csv, "overall_material", "", "", "inlet_flow", "mol/s");
    let product = value(csv, "overall_material", "", "", "outlet_flow", "mol/s");
    let recycle = value(csv, "stream", "recycle", "", "molar_flow", "mol/s");
    assert_eq!(fresh, 5.0);
    assert!((product - fresh).abs() < 1e-9);
    assert!((recycle - fresh * fraction / (1.0 - fraction)).abs() < 1e-9);
    assert_eq!(
        value(csv, "stream", "product", "", "temperature", "K"),
        380.0
    );
    assert!((value(csv, "unit_energy", "heater", "", "heat_duty", "W") - 7800.0).abs() < 1e-6);
    assert_eq!(
        value(csv, "overall_energy", "", "", "residual", "W"),
        result.overall_energy_balance.residual_w
    );
    assert!(!csv.contains("\"unit_energy\",\"feed-a\""));

    let assumed = result.verification.assumed.total_molar_flow_mol_s;
    let returned = result.verification.returned.total_molar_flow_mol_s;
    assert_ne!(assumed, returned);
    assert_eq!(
        value(
            csv,
            "unit_material",
            "recycle-mixer",
            "",
            "inlet_flow",
            "mol/s"
        ),
        fresh + assumed
    );
    assert_eq!(
        value(csv, "tear_returned", "recycle", "", "molar_flow", "mol/s"),
        returned
    );
    assert_eq!(
        value(
            csv,
            "tear_verification",
            "recycle",
            "",
            "enthalpy_flow_residual",
            "W"
        ),
        result.verification.residual.enthalpy_flow_residual_w
    );
    for (id, expected) in &result.verification.component_residuals_mol_s {
        assert_eq!(
            value(
                csv,
                "tear_verification",
                "recycle",
                id.as_str(),
                "returned_minus_assumed",
                "mol/s"
            ),
            *expected
        );
    }
}

#[test]
fn run_page_distinguishes_fresh_product_and_internal_flows_from_current_run() {
    use rf_types::units::{DisplayUnitSet, QuantityKind};
    let temp = PropertyPackageCacheRoot::temporary("sensible-boundary-review").unwrap();
    let path = temp.path().join("example.rfproj.json");
    let project = PROJECT
        .replace("\"product\"", "\"sale\"")
        .replace("\"recycle\"", "\"return-line\"");
    fs::write(&path, &project).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Flowsheet material balance")
    );
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert_eq!(text.matches("Fresh feed ·").count(), 2);
    for row in [
        "Fresh feed · a-out · 2 mol/s · 300 K",
        "Fresh feed · b-out · 3 mol/s · 360 K",
        "External product · sale · 5 mol/s · 380 K",
        "Internal recycle · return-line · 7.5 mol/s · 380 K",
    ] {
        assert!(text.contains(row), "{text}");
    }
    let first = snapshot(&app);
    let csv_path = temp.path().join("balance.csv");
    export(&mut app, &first, &csv_path);
    let csv = fs::read_to_string(&csv_path).unwrap();
    let residual = value(
        &csv,
        "overall_material",
        "",
        "",
        "outlet_minus_inlet",
        "mol/s",
    );
    assert_ne!(residual, 0.0);
    let difference = rf_ui::format_quantity_delta(
        residual,
        QuantityKind::MolarFlow,
        MeasurementUnit::MolePerSecond,
    )
    .unwrap();
    assert!(
        text.contains(&format!(
            "Total fresh feed 5 mol/s · Product minus feed {difference}"
        )),
        "{text}"
    );

    write_fraction(&mut app, "split", 1.0);
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Flowsheet material balance")
    );
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app, &ctx);
    let failed = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(failed.contains("Failed") && !failed.contains("Flowsheet material balance"));

    app.locale = StudioShellLocale::ZhCn;
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        DisplayUnitSet::engineering(),
    ))
    .unwrap();
    for (fraction, recycle) in [(0.5, "18 kmol/h"), (0.0, "0 kmol/h")] {
        write_fraction(&mut app, "split", fraction);
        solve(&mut app, &ctx);
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains("新鲜进料合计 18 kmol/h"), "{text}");
        assert!(
            text.contains("外送产品 · sale · 18 kmol/h · 106.85 °C"),
            "{text}"
        );
        assert!(
            text.contains(&format!("内部回流 · return-line · {recycle}")),
            "{text}"
        );
    }
    assert_eq!(fs::read_to_string(path).unwrap(), project);
}

#[test]
fn flowsheet_component_balances_count_external_streams_and_keep_signed_deltas() {
    use rf_types::units::{DisplayUnitSet, QuantityKind};
    let temp = PropertyPackageCacheRoot::temporary("recycle-component-balance").unwrap();
    let path = temp.path().join("blended-feeds.rfproj.json");
    let source = PROJECT
        .replace("component-a", "methane")
        .replace("component-b", "ethane");
    let mut project: serde_json::Value = serde_json::from_str(&source).unwrap();
    let graph = &mut project["document"]["flowsheet"];
    graph["components"]["tracer"] = serde_json::json!({"id": "tracer", "name": "Tracer"});
    for (feed, a, b) in [("a-out", 0.25, 0.75), ("b-out", 0.75, 0.25)] {
        graph["streams"][feed]["overall_mole_fractions"] =
            serde_json::json!({"methane": a, "ethane": b});
    }
    project["simulation"]["steadyStatePlan"]["singlePhaseRecycle"]["singlePhase"]["heatCapacitiesJPerMolK"]
        ["tracer"] = 45.0.into();
    fs::write(&path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let heading = "Flowsheet component balances";
    assert!(!frame(&mut app, &ctx, 400.0).iter().any(|s| s == heading));
    let result = solve(&mut app, &ctx);
    let current = snapshot(&app);
    let csv_path = temp.path().join("material.csv");
    export(&mut app, &current, &csv_path);
    let csv = fs::read_to_string(csv_path).unwrap();
    click_text(&mut app, &ctx, heading, 0);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    let product = &result.streams[&"product".into()];
    for (id, feed_a, feed_b) in [
        ("methane", 0.5, 2.25),
        ("ethane", 1.5, 0.75),
        ("tracer", 0.0, 0.0),
    ] {
        let feed = feed_a + feed_b;
        let fraction = product
            .overall_mole_fractions
            .get(&id.into())
            .copied()
            .unwrap_or_default();
        let outlet = product.total_molar_flow_mol_s * fraction;
        for (unit, supplied) in [("feed-a", feed_a), ("feed-b", feed_b)] {
            assert_eq!(
                value(&csv, "unit_material", unit, id, "external_feed", "mol/s"),
                supplied
            );
        }
        assert_eq!(
            value(&csv, "overall_material", "", id, "inlet_flow", "mol/s"),
            feed
        );
        assert_eq!(
            value(&csv, "overall_material", "", id, "outlet_flow", "mol/s"),
            outlet
        );
        let delta = value(
            &csv,
            "overall_material",
            "",
            id,
            "outlet_minus_inlet",
            "mol/s",
        );
        assert_eq!(delta, outlet - feed);
        assert_eq!(delta == 0.0, id == "tracer");
        let delta = rf_ui::format_quantity_delta(
            delta,
            QuantityKind::MolarFlow,
            MeasurementUnit::MolePerSecond,
        )
        .unwrap();
        assert!(text.contains(&format!("{id} · Fresh feed {feed} mol/s · External product {feed} mol/s · Product minus feed {delta}")), "{text}");
    }
    for row in csv
        .lines()
        .filter(|row| row.starts_with("\"unit_material\",\"feed-"))
    {
        assert!(row.contains(",\"external_feed\",\"mol/s\","), "{row}");
    }

    write_fraction(&mut app, "split", 1.0);
    assert!(!frame(&mut app, &ctx, 400.0).join("\n").contains(heading));
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app, &ctx);
    let failed = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(failed.contains("Sensible recycle failure") && !failed.contains(heading));
    write_fraction(&mut app, "split", 0.0);
    solve(&mut app, &ctx);
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        DisplayUnitSet::engineering(),
    ))
    .unwrap();
    app.locale = StudioShellLocale::ZhCn;
    let rerun = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        rerun.contains("methane · 新鲜进料 9.9 kmol/h · 外送产品 9.9 kmol/h"),
        "{rerun}"
    );
    assert!(
        rerun.contains("tracer · 新鲜进料 0 kmol/h · 外送产品 0 kmol/h · 产品减进料 0 kmol/h"),
        "{rerun}"
    );
}

#[test]
fn unit_material_review_uses_final_step_io_and_the_same_si_differences_as_csv() {
    use rf_types::units::{DisplayUnitSet, QuantityKind};
    let temp = PropertyPackageCacheRoot::temporary("recycle-unit-material").unwrap();
    let path = temp.path().join("project.rfproj.json");
    fs::write(&path, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Unit material balances")
    );
    let result = solve(&mut app, &ctx);
    let first = snapshot(&app);
    let csv_path = temp.path().join("units.csv");
    export(&mut app, &first, &csv_path);
    let csv = fs::read_to_string(&csv_path).unwrap();
    click_text(&mut app, &ctx, "Unit material balances", 0);
    click_text(&mut app, &ctx, "Feed A · feed-a", 0);
    let feed = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        feed.contains("Total · External supply 2 mol/s")
            && feed.contains("component-b · External supply 0 mol/s"),
        "{feed}"
    );
    assert!(!feed.contains("Outlet minus inlet"));
    click_text(&mut app, &ctx, "Recycle mixer · recycle-mixer", 0);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    let mixed = &result.streams[&"mixed".into()];
    let product = &result.streams[&"cycle-mixed".into()];
    let assumed = &result.verification.assumed;
    let total_in = mixed.total_molar_flow_mol_s + assumed.total_molar_flow_mol_s;
    assert_ne!(
        total_in,
        mixed.total_molar_flow_mol_s + result.verification.returned.total_molar_flow_mol_s
    );
    assert_eq!(
        value(
            &csv,
            "unit_material",
            "recycle-mixer",
            "",
            "inlet_flow",
            "mol/s"
        ),
        total_in
    );
    for id in ["component-a", "component-b"] {
        let component_flow = |stream: &rf_model::MaterialStreamState| {
            stream.total_molar_flow_mol_s * stream.overall_mole_fractions[&id.into()]
        };
        let inlet = component_flow(mixed) + component_flow(assumed);
        let outlet = component_flow(product);
        let component_row =
            |field| value(&csv, "unit_material", "recycle-mixer", id, field, "mol/s");
        assert_eq!(component_row("inlet_flow"), inlet);
        assert_eq!(component_row("outlet_flow"), outlet);
        let delta = component_row("outlet_minus_inlet");
        assert_eq!(delta, outlet - inlet);
        let flow = |v| {
            rf_ui::format_quantity(v, QuantityKind::MolarFlow, MeasurementUnit::MolePerSecond)
                .unwrap()
        };
        let delta = rf_ui::format_quantity_delta(
            delta,
            QuantityKind::MolarFlow,
            MeasurementUnit::MolePerSecond,
        )
        .unwrap();
        assert!(
            text.contains(&format!(
                "{id} · Inlet {} · Outlet {} · Outlet minus inlet {delta}",
                flow(inlet),
                flow(outlet)
            )),
            "{text}"
        );
    }
    write_fraction(&mut app, "split", 1.0);
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Unit material balances")
    );
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app, &ctx);
    let failed = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(failed.contains("Failed") && !failed.contains("Unit material balances"));
    app.locale = StudioShellLocale::ZhCn;
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        DisplayUnitSet::engineering(),
    ))
    .unwrap();
    write_fraction(&mut app, "split", 0.5);
    solve(&mut app, &ctx);
    click_text(&mut app, &ctx, "Return and product split · split", 0);
    let rerun = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        rerun.contains("总量 · 入口 36 kmol/h · 出口 36 kmol/h")
            && rerun.contains("component-a · 入口 14.4 kmol/h"),
        "{rerun}"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), PROJECT);
}

#[test]
fn csv_uses_current_run_and_survives_edit_reopen_failure_and_recovery() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-engineering-table").unwrap();
    let path = temp.path().join("project.rfproj.json");
    fs::write(&path, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    let ctx = egui::Context::default();
    let baseline_path = temp.path().join("baseline.csv");
    let rejected = temp.path().join("rejected.csv");
    let result = solve(&mut app, &ctx);
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        rf_types::units::DisplayUnitSet::engineering(),
    ))
    .unwrap();
    let first = snapshot(&app);
    export(&mut app, &first, &baseline_path.with_extension(""));
    let baseline = fs::read_to_string(&baseline_path).unwrap();
    check_table(&baseline, &result, 0.6);
    assert!(baseline.contains(&first.snapshot_id));

    export(&mut app, &first, &baseline_path);
    assert!(app.pending_result_export.is_some());
    write_fraction(&mut app, "split", 0.5);
    app.confirm_result_export();
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    export(&mut app, &first, &rejected);
    assert!(!rejected.exists());
    app.save_project();
    app.open_project(path.clone(), "reopen");
    export(&mut app, &first, &rejected);
    assert!(!rejected.exists());

    let result = solve(&mut app, &ctx);
    let half = snapshot(&app);
    let half_path = temp.path().join("50.CSV");
    export(&mut app, &half, &half_path);
    check_table(&fs::read_to_string(&half_path).unwrap(), &result, 0.5);
    let saved = fs::read(&path).unwrap();

    write_fraction(&mut app, "split", 1.0);
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app, &ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowResultView::Failed { diagnostic, .. } = workspace.flow_result() else {
        panic!("expected full-recycle failure");
    };
    assert!(rf_ui::stale_snapshot(workspace).is_none());
    assert_eq!(
        diagnostic.primary_code.as_deref(),
        Some("solver.single_phase_recycle.no_finite_steady_state")
    );
    export(&mut app, &half, &rejected);
    assert!(!rejected.exists());
    write_fraction(&mut app, "split", 0.5);
    let recovered = solve(&mut app, &ctx);
    assert_eq!(result, recovered);
    let current = snapshot(&app);
    assert_ne!(half.snapshot_id, current.snapshot_id);
    export(&mut app, &current, &half_path);
    app.confirm_result_export();
    let csv = fs::read_to_string(&half_path).unwrap();
    check_table(&csv, &recovered, 0.5);
    assert!(csv.contains(&current.snapshot_id));
    assert_eq!(fs::read_to_string(baseline_path).unwrap(), baseline);
    assert_eq!(fs::read(path).unwrap(), saved);
}

fn try_exports_during_and_after_cancel(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    previous: &StudioGuiWindowSolveSnapshotModel,
    while_waiting: &Path,
    after_cancel: &Path,
) {
    use crate::studio_gui_shell::tests::background_run::start_flow;
    use radishflow_studio::{StudioRunOutcome, WorkspaceRunPhase};

    let task = start_flow(app);
    app.background_action(Action::Cancel(task.id.clone()));
    let owner = app.background_runs.as_ref().unwrap().clone();
    assert_eq!(
        owner.borrow().activity().unwrap().phase,
        WorkspaceRunPhase::CancelRequested
    );
    export(app, previous, while_waiting);
    drain(app, ctx);
    {
        let owner = owner.borrow();
        let receipt = owner.history().back().unwrap();
        assert_eq!(receipt.activity.id, task.id);
        assert_eq!(receipt.outcome, StudioRunOutcome::Cancelled);
        assert!(!receipt.applied);
    }
    export(app, previous, after_cancel);
}

#[test]
fn cancelling_a_rerun_preserves_only_a_still_current_engineering_table() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-cancel-export").unwrap();
    let path = temp.path().join("project.rfproj.json");
    fs::write(&path, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    let ctx = egui::Context::default();
    let baseline_result = solve(&mut app, &ctx);
    let baseline = snapshot(&app);
    let baseline_path = temp.path().join("baseline.csv");
    export(&mut app, &baseline, &baseline_path);
    let original = fs::read_to_string(&baseline_path).unwrap();
    check_table(&original, &baseline_result, 0.6);

    let waiting = temp.path().join("while-cancelling.csv");
    let after = temp.path().join("after-cancellation.csv");
    try_exports_during_and_after_cancel(&mut app, &ctx, &baseline, &waiting, &after);
    assert_eq!(fs::read_to_string(waiting).unwrap(), original);
    assert_eq!(fs::read_to_string(after).unwrap(), original);

    write_fraction(&mut app, "split", 0.5);
    let rejected = temp.path().join("rejected.csv");
    try_exports_during_and_after_cancel(&mut app, &ctx, &baseline, &rejected, &baseline_path);
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        FlowResultView::Stale {
            reason: rf_ui::result_query::FlowResultUnavailable::InputChanged,
            ..
        }
    ));
    assert!(!rejected.exists());
    assert!(app.pending_result_export.is_none());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );

    let rerun = solve(&mut app, &ctx);
    let current = snapshot(&app);
    assert_eq!(current.sequence, baseline.sequence + 1);
    let path = temp.path().join("rerun.csv");
    export(&mut app, &current, &path);
    let csv = fs::read_to_string(path).unwrap();
    check_table(&csv, &rerun, 0.5);
    assert!(csv.contains(&current.snapshot_id));
    assert_eq!(fs::read_to_string(baseline_path).unwrap(), original);
}
