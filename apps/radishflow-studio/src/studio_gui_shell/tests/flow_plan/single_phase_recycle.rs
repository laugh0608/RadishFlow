use super::*;
use radishflow_studio::PropertyPackageCacheRoot;
use rf_solver::single_phase_recycle::{SinglePhaseRecycleResult, single_phase_enthalpy_flow_w};
use rf_store::project_v4::{
    self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan, StoredSinglePhaseTearInitialization,
};
use rf_types::units::MeasurementUnit;
use rf_ui::{FlowResultRecord, result_query::FlowResultView};

mod engineering_table;
mod tear_inspector;

const PROJECT: &str =
    include_str!("../../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json");

fn solve(app: &mut ReadyAppState, ctx: &egui::Context) -> std::sync::Arc<SinglePhaseRecycleResult> {
    app.dispatch_ui_command("run_panel.run_manual");
    drain(app, ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowResultView::Current {
        snapshot: FlowResultRecord::SinglePhaseRecycle(snapshot),
        origin,
    } = workspace.flow_result()
    else {
        panic!(
            "expected current recycle result, got {:?} / {:?}",
            workspace.flow_result(),
            workspace.solve_session.latest_diagnostic
        );
    };
    assert!(origin.execution().unwrap().package.is_none());
    snapshot.result.clone()
}

#[test]
fn sensible_recycle_failure_reviews_only_completed_evaluations_and_recovers() {
    let temp = PropertyPackageCacheRoot::temporary("sensible-failure-review").unwrap();
    let path = temp.path().join("example.rfproj.json");
    fs::write(&path, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    let ctx = egui::Context::default();
    let baseline = solve(&mut app, &ctx);
    let old = app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowPlanConfiguration::SinglePhaseRecycle(original) = workspace.flow_plan.current().clone()
    else {
        panic!("expected the example's sensible recycle plan")
    };
    let mut limited = original.clone();
    limited.recycle.max_iteration_evaluations = 1;
    let mut high_guess = limited.clone();
    high_guess.recycle.initial_state =
        Some(rf_solver::single_phase_recycle::SinglePhaseTearState {
            component_flows_mol_s: [("component-a".into(), 6.0), ("component-b".into(), 9.0)]
                .into(),
            enthalpy_flow_w: 51565.5,
        });
    let mut outside = original.clone();
    outside.recycle.initial_state = Some(rf_solver::single_phase_recycle::SinglePhaseTearState {
        component_flows_mol_s: [("component-a".into(), 2.0), ("component-b".into(), 3.0)].into(),
        enthalpy_flow_w: 1e6,
    });
    for (options, expected_residual_w) in [
        (limited, Some(10313.1_f64)),
        (high_guess, Some(-10313.1)),
        (outside, None),
    ] {
        apply_test_plan(&mut app, FlowPlanConfiguration::SinglePhaseRecycle(options));
        assert!(
            app.platform_host
                .modeling_inputs()
                .workspace
                .single_phase_recycle_failure_evidence()
                .is_none()
        );
        app.dispatch_ui_command("run_panel.run_manual");
        drain(&mut app, &ctx);
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let FlowResultView::Failed { diagnostic, origin } = workspace.flow_result() else {
            panic!(
                "expected a qualified failure: {:?}",
                workspace.flow_result()
            );
        };
        assert!(origin.used_project_heat_capacities());
        assert!(
            diagnostic
                .related_stream_ids
                .iter()
                .any(|id| id.as_str() == "recycle")
        );

        app.locale = StudioShellLocale::En;
        let labels = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(labels.contains("Sensible recycle failure"), "{labels}");
        assert!(!labels.contains("Flowsheet sensible energy balance"));
        assert!(!labels.contains("Unit sensible energy balances"));
        assert!(
            labels.contains("Run uses the project vapor heat capacities"),
            "{labels}"
        );
        if let Some(watts) = expected_residual_w {
            assert!(
                labels.contains("Failure stage · Iteration 1 · completed"),
                "{labels}"
            );
            assert!(
                labels.contains("Last completed tear evaluation · recycle · Iteration 1"),
                "{labels}"
            );
            assert!(labels.contains("1.800000e0 mol/s"), "{labels}");
            assert!(labels.contains("Scaled residual 3.600000e-1"), "{labels}");
            assert!(
                labels.contains(&format!("Tear enthalpy-flow residual {watts:+.6e} W")),
                "{labels}"
            );
            assert!(
                labels.contains(&format!("Scaled residual {:+.6e}", watts / 9388.5)),
                "{labels}"
            );
        } else {
            assert!(labels.contains("Failure stage · Initializing"), "{labels}");
            assert!(labels.contains("No completed tear evaluation"), "{labels}");
            assert!(!labels.contains("Last completed tear evaluation"));
            assert!(!labels.contains("Tear enthalpy-flow residual"));
        }
        app.locale = StudioShellLocale::ZhCn;
        let labels = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(
            labels.contains(if expected_residual_w.is_some() {
                "最后完成的撕裂评价"
            } else {
                "尚无已完成的撕裂评价"
            }),
            "{labels}"
        );
        let output = temp.path().join("old.txt");
        app.export_solve_snapshot_to_path(&old, output.clone());
        assert!(!output.exists());
    }
    apply_test_plan(
        &mut app,
        FlowPlanConfiguration::SinglePhaseRecycle(original),
    );
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("显热回流失败")
    );
    assert_eq!(solve(&mut app, &ctx), baseline);
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("显热回流失败")
    );
    assert_eq!(fs::read_to_string(path).unwrap(), PROJECT);
}

fn apply_test_plan(app: &mut ReadyAppState, plan: FlowPlanConfiguration) {
    let workspace = &app.platform_host.modeling_inputs().workspace;
    app.background_action(Action::ConfigureFlowPlan {
        expected: FlowPlanEditContext::capture(workspace),
        access: FlowEditAccess::Editable,
        command: FlowPlanCommand::Apply(plan),
    });
}

#[test]
fn sensible_results_export_final_units_and_project_property_source() {
    let temp = PropertyPackageCacheRoot::temporary("sensible-result-export").unwrap();
    let ctx = egui::Context::default();
    for (case, count, locale) in [
        ("recycle", 6, StudioShellLocale::ZhCn),
        ("sensible", 4, StudioShellLocale::En),
    ] {
        let mut config = synced_workspace_config();
        config.project_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../examples/flowsheets/two-feed-single-vapor-{case}.rfproj.json"
        ));
        let mut app = ready_app_state(&config);
        app.enable_background_runs();
        app.dispatch_ui_command("run_panel.run_manual");
        drain(&mut app, &ctx);
        if case == "recycle" {
            app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
                rf_types::units::DisplayUnitSet::engineering(),
            ))
            .unwrap();
        }
        let window = app.platform_host.snapshot().window_model();
        assert_project_source_label(&window.runtime.result_review, locale);
        let snapshot = window.runtime.latest_solve_snapshot.unwrap();
        let path = temp.path().join(format!("{case}.txt"));
        app.export_solve_snapshot_to_path(&snapshot, path.clone());
        let report = fs::read_to_string(path).unwrap();
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let FlowResultView::Current {
            snapshot: accepted, ..
        } = workspace.flow_result()
        else {
            panic!("expected an accepted sensible result");
        };
        assert_energy_evidence(&report, accepted);
        let table = report
            .split_once("\nUnits\n")
            .unwrap()
            .1
            .split_once("\n\n")
            .unwrap()
            .0;
        let rows: Vec<_> = table
            .lines()
            .skip(1)
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .collect();
        assert_eq!(rows.len(), count, "{table}");
        if case == "recycle" {
            let units = snapshot.final_unit_results().unwrap();
            assert_eq!(units.len(), rows.len());
            for (row, unit) in rows.iter().zip(units) {
                assert_eq!(row[0], unit.unit_id);
                assert_eq!(row[1], "Recycle verification");
                assert_eq!(row[2], "Converged");
                for (cell, streams) in [
                    (row[4], &unit.consumed_stream_results),
                    (row[5], &unit.produced_stream_results),
                ] {
                    let expected = streams
                        .iter()
                        .map(|stream| format!("{} ({})", stream.stream_id, stream.summary))
                        .collect::<Vec<_>>()
                        .join("; ");
                    assert_eq!(cell, expected, "{}", unit.unit_id);
                }
            }
            assert!(!report.contains("\nSteps\n"));
        } else {
            assert!(report.contains("\nSteps\n"));
        }
        let origin = report.split_once("\nExecution origin\n").unwrap().1;
        assert!(
            origin
                .lines()
                .any(|line| line == "property_source: project vapor heat capacities"),
            "{origin}"
        );
        assert!(!origin.contains("not loaded") && !origin.contains("payload_fingerprint:"));
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            app.copy_solve_snapshot_to_clipboard(ctx, &snapshot);
        });
        assert!(output.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == &report)
        ));
    }
}

fn report_rows<'a>(report: &'a str, heading: &str) -> Vec<Vec<&'a str>> {
    let mut lines = report.lines().skip_while(|line| *line != heading);
    assert_eq!(lines.next(), Some(heading), "missing {heading}");
    lines
        .take_while(|line| !line.is_empty())
        .map(|line| line.split('\t').collect())
        .collect()
}

fn assert_energy_evidence(report: &str, accepted: &FlowResultRecord) {
    let rows = report_rows(report, "Sensible energy balances (SI)");
    assert_eq!(
        rows[0],
        [
            "scope",
            "unit_id",
            "inlet_enthalpy_flow_w",
            "outlet_enthalpy_flow_w",
            "heat_duty_w",
            "residual_w",
            "residual_scale_w",
            "scaled_residual"
        ]
    );
    let mut expected = Vec::new();
    match accepted {
        FlowResultRecord::Acyclic(snapshot) => {
            for (id, balance) in &snapshot.energy_balances {
                expected.push(("unit", id.as_str(), balance));
            }
            assert!(!report.contains("Final tear verification (SI)"));
        }
        FlowResultRecord::SinglePhaseRecycle(snapshot) => {
            let r = &snapshot.result;
            for step in &r.final_units {
                if let Some(balance) = &step.energy_balance {
                    expected.push(("unit", step.unit_id.as_str(), balance));
                }
            }
            expected.push(("flowsheet", "-", &r.overall_energy_balance));
            let tear = report_rows(report, "Final tear verification (SI)");
            assert_eq!(tear.len(), 2);
            assert_eq!(
                tear[0],
                [
                    "stream_id",
                    "evaluation",
                    "max_component_residual_mol_s",
                    "component_scale_mol_s",
                    "max_scaled_component_residual",
                    "enthalpy_flow_residual_w",
                    "enthalpy_scale_w",
                    "scaled_enthalpy_flow_residual"
                ]
            );
            assert_eq!(tear[1][0], r.tear.stream_id.as_str());
            let residual = &r.verification.residual;
            assert_eq!(
                tear[1][1].parse::<usize>().unwrap(),
                residual.material.evaluation
            );
            assert_numbers(
                &tear[1][2..],
                &[
                    residual.material.max_absolute_mol_s,
                    r.component_scale_mol_s,
                    residual.material.max_scaled,
                    residual.enthalpy_flow_residual_w,
                    r.tear_enthalpy_scale_w,
                    residual.scaled_enthalpy_flow_residual,
                ],
            );
        }
        _ => panic!("expected a sensible result"),
    }
    assert_eq!(rows.len(), expected.len() + 1);
    for (row, (scope, id, balance)) in rows[1..].iter().zip(expected) {
        assert_eq!(&row[..2], &[scope, id]);
        assert_numbers(
            &row[2..],
            &[
                balance.inlet_enthalpy_flow_w,
                balance.outlet_enthalpy_flow_w,
                balance.heat_duty_w,
                balance.residual_w,
                balance.residual_scale_w,
                balance.scaled_residual,
            ],
        );
    }
}

fn assert_numbers(cells: &[&str], expected: &[f64]) {
    let numbers: Vec<f64> = cells.iter().map(|cell| cell.parse().unwrap()).collect();
    assert_eq!(numbers, expected);
}

fn assert_project_source_label(
    review: &radishflow_studio::FlowResultReview,
    locale: StudioShellLocale,
) {
    let ctx = egui::Context::default();
    ctx.memory_mut(|m| m.set_everything_is_visible(true));
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            crate::studio_gui_shell::result_review::flow(ui, locale, review);
        });
    });
    let mut labels = Vec::new();
    for shape in output.shapes {
        collect_shape_texts(&shape.shape, &mut labels);
    }
    let expected = match locale {
        StudioShellLocale::ZhCn => "物性来源：工程指定的气相热容",
        StudioShellLocale::En => "Property source: project vapor heat capacities",
    };
    assert!(labels.iter().any(|text| text == expected), "{labels:?}");
}

#[test]
fn single_phase_recycle_gui_edits_saves_reopens_and_reviews_both_thermal_modes() {
    let temp = PropertyPackageCacheRoot::temporary("single-phase-recycle-shell").unwrap();
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.0);
    for (kind, temperature, duty) in [("heater", 380.0, 7800.0), ("cooler", 320.0, -4800.0)] {
        let path = temp.path().join(format!("{kind}.rfproj.json"));
        let mut project: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        let units = project["document"]["flowsheet"]["units"]
            .as_object_mut()
            .unwrap();
        let mut unit = units.remove("heater").unwrap();
        unit["id"] = kind.into();
        unit["kind"] = kind.into();
        unit["parameters"]["outlet_temperature_k"] = temperature.into();
        units.insert(kind.into(), unit);
        fs::write(&path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
        let mut config = synced_workspace_config();
        config.project_path = path.clone();
        let mut app = ready_app_state(&config);
        app.locale = StudioShellLocale::En;
        app.screen = StudioShellScreen::Run;
        app.enable_background_runs();
        assert!(app.read_only_project.is_none());

        let forward = solve(&mut app, &ctx);
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains("Single-vapor recycle verification"), "{text}");
        assert!(text.contains("Overall energy residual"), "{text}");
        assert!(text.contains(&format!("{duty:+.6} W")), "{text}");
        engineering_table::check_energy_review(
            &mut app,
            &ctx,
            &forward,
            &temp.path().join(format!("{kind}.csv")),
        );
        let window = app.platform_host.snapshot().window_model();
        let snapshot = window.runtime.latest_solve_snapshot.unwrap();
        let report = snapshot.light_text_export().unwrap();
        let rows = report_rows(&report, "Sensible energy balances (SI)");
        let heat_row = rows
            .iter()
            .find(|row| row[0] == "unit" && row[1] == kind)
            .unwrap();
        assert!((heat_row[4].parse::<f64>().unwrap() - duty).abs() < 1e-6);
        let units = snapshot.final_unit_results().unwrap();
        assert_eq!(units.len(), 6);
        assert_eq!(
            units
                .iter()
                .find(|u| u.unit_id == "recycle-mixer")
                .unwrap()
                .location,
            radishflow_studio::ResultExecutionLocation::RecycleVerification,
        );
        assert_eq!(
            snapshot.review_summary.terminal_stream_results[0].stream_id,
            "product"
        );

        click_text(&mut app, &ctx, "Clear outlet temperature", 0);
        let stale = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(!stale.contains("Flowsheet sensible energy balance"));
        assert!(!stale.contains("Unit sensible energy balances"));
        assert!(matches!(
            app.platform_host.modeling_inputs().workspace.flow_result(),
            FlowResultView::Stale { .. }
        ));
        let stale_path = temp.path().join(format!("{kind}-stale.txt"));
        app.export_solve_snapshot_to_path(&snapshot, stale_path.clone());
        assert!(!stale_path.exists());
        let stale_copy = ctx.run(egui::RawInput::default(), |ctx| {
            app.copy_solve_snapshot_to_clipboard(ctx, &snapshot);
        });
        assert!(
            !stale_copy
                .platform_output
                .commands
                .iter()
                .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
        );
        click_text(&mut app, &ctx, "Specify tear initial state", 0);
        click_text(&mut app, &ctx, "Specify heat duty", 0);
        let mut draft = app
            .platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .draft()
            .unwrap()
            .clone();
        for (field, value, unit) in [
            (
                FlowPlanNumericField::IterationBudget,
                120.0,
                MeasurementUnit::One,
            ),
            (
                FlowPlanNumericField::InitialComponent {
                    stream: "recycle".into(),
                    component: "component-a".into(),
                },
                3.0,
                MeasurementUnit::MolePerSecond,
            ),
            (
                FlowPlanNumericField::InitialComponent {
                    stream: "recycle".into(),
                    component: "component-b".into(),
                },
                4.5,
                MeasurementUnit::MolePerSecond,
            ),
            (
                FlowPlanNumericField::InitialEnthalpyFlow("recycle".into()),
                10000.0,
                MeasurementUnit::One,
            ),
            (
                FlowPlanNumericField::HeatDuty(kind.into()),
                duty,
                MeasurementUnit::One,
            ),
        ] {
            draft.edit_number(field, 0.0, unit).unwrap().raw = value.to_string();
        }
        app.background_action(Action::FlowPlanDraft {
            access: FlowEditAccess::Editable,
            draft: Some(draft),
        });
        click_text(&mut app, &ctx, "Apply plan", 0);
        let inverse = solve(&mut app, &ctx);
        app.save_project();
        if app.pending_format_upgrade.is_some() {
            app.confirm_format_upgrade();
        }
        let bytes = fs::read(&path).unwrap();
        let ProjectV4Read::Editable(project) =
            project_v4::read_with_support(&path, FlowPlanSupport::SinglePhaseRecycle).unwrap()
        else {
            panic!("expected editable v4 recycle project")
        };
        let StoredFlowPlan::SinglePhaseRecycle(options) = &project.steady_state_plan else {
            panic!("expected saved recycle plan")
        };
        assert_eq!(options.max_iteration_evaluations, 120);
        assert_eq!(options.single_phase.heat_duties_w[&kind.into()], duty);
        assert_eq!(
            options.tear.initialization,
            StoredSinglePhaseTearInitialization::ComponentFlowsAndEnthalpy {
                component_flows_mol_s: [("component-a".into(), 3.0), ("component-b".into(), 4.5)]
                    .into(),
                enthalpy_flow_w: 10000.0,
            }
        );
        app.open_project(path.clone(), "sensible recycle");
        assert!(matches!(
            app.platform_host.modeling_inputs().workspace.flow_result(),
            FlowResultView::Missing { .. }
        ));
        let reopened = solve(&mut app, &ctx);
        assert_eq!(reopened, inverse);
        for id in ["product", "recycle"] {
            let id = id.into();
            let stream = &reopened.streams[&id];
            assert!((stream.temperature_k - temperature).abs() <= 1e-8);
            assert!(
                (single_phase_enthalpy_flow_w(stream).unwrap()
                    - single_phase_enthalpy_flow_w(&forward.streams[&id]).unwrap())
                .abs()
                    <= 1e-6
            );
        }
        let residual = &reopened.verification.residual;
        assert!(residual.material.max_absolute_mol_s <= 1e-10);
        assert!(residual.enthalpy_flow_residual_w.abs() <= 1e-6);
        assert!(reopened.overall_energy_balance.residual_w.abs() <= 1e-6);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
