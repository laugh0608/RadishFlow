use super::*;
use radishflow_studio::StudioGuiWindowSolveSnapshotModel;
use std::path::Path;

fn export(app: &mut ReadyAppState, snapshot: &StudioGuiWindowSolveSnapshotModel, path: &Path) {
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.to_owned())));
    app.export_solve_snapshot_from_picker(snapshot, ResultExportFormat::RecycleTableCsv);
}

// This public fixture has simple ASCII IDs. Numerical cells must round-trip in SI.
fn value(csv: &str, section: &str, object: &str, component: &str, field: &str, unit: &str) -> f64 {
    let prefix = format!("\"{section}\",\"{object}\",\"{component}\",\"{field}\",\"{unit}\",");
    let mut matches = csv.lines().filter_map(|row| row.strip_prefix(&prefix));
    let cell = matches.next().unwrap_or_else(|| panic!("missing {prefix}"));
    assert!(matches.next().is_none(), "duplicate {prefix}");
    cell.strip_suffix(",\"\"").unwrap().parse().unwrap()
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
    let snapshot = |app: &ReadyAppState| {
        app.platform_host
            .snapshot()
            .window_model()
            .runtime
            .latest_solve_snapshot
            .unwrap()
    };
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
    let FlowResultView::Failed { diagnostic, .. } =
        app.platform_host.modeling_inputs().workspace.flow_result()
    else {
        panic!("expected full-recycle failure");
    };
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
