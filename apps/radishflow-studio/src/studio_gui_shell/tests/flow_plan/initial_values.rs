use super::*;
use radishflow_studio::PropertyPackageCacheRoot;
use rf_ui::result_query::FlowResultUnavailable;

fn enter_initial_values(app: &mut ReadyAppState, ctx: &egui::Context) {
    click_text(
        app,
        ctx,
        "Explicit component initial values (otherwise zero)",
        0,
    );
    for (component, value) in [("methane", "10"), ("ethane", "1")] {
        let mut labels = Vec::new();
        for shape in output(app, ctx, vec![]).shapes {
            text_position(&shape.shape, &format!("Initial {component}"), &mut labels);
        }
        assert_eq!(labels.len(), 1);
        click_at(app, ctx, labels[0] + egui::vec2(0., 19.));
        output(
            app,
            ctx,
            vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
                egui::Event::Text(value.into()),
            ],
        );
    }
    let plan = &app.platform_host.modeling_inputs().workspace.flow_plan;
    let FlowPlanConfiguration::Partitioned(candidate) =
        plan.draft().unwrap().configuration().unwrap()
    else {
        panic!("expected a fixed-T/P draft");
    };
    assert_eq!(
        candidate.tears[0].initial_component_flows_mol_s,
        Some([("methane".into(), 10.0), ("ethane".into(), 1.0)].into())
    );
    assert!(candidate.tears[0].component_scales_mol_s.is_none());
}

fn check_run(app: &ReadyAppState, iterations: usize, first_residual: f64) -> &str {
    assert_supply(app, 5.0, 2.2, 2.8);
    let result = current(app);
    let report = result.blocks[3].recycle.as_ref().unwrap();
    assert_eq!(report.iteration_evaluations, iterations);
    assert_eq!(report.verification_evaluations, 1);
    let first = &report.residual_trace[0];
    assert!((first.max_absolute_mol_s - first_residual).abs() < 1e-12);
    assert!((first.max_scaled - first_residual / 5.0).abs() < 1e-12);
    let calls = &result.costs.calls_by_unit;
    for id in ["mixer-2", "splitter-1"] {
        assert_eq!(calls[&id.into()], iterations + 1);
    }
    for id in ["feed-1", "feed-2", "mixer-1", "heater-1"] {
        assert_eq!(calls[&id.into()], 1);
    }
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowResultView::Current { origin, .. } = workspace.flow_result() else {
        unreachable!()
    };
    let evidence = origin.execution().unwrap().plan.as_ref().unwrap();
    &evidence.configuration_sha256
}

#[test]
fn running_and_saving_with_initial_values_pending_preserves_the_zero_plan() {
    let temp = PropertyPackageCacheRoot::temporary("fixed-tp-initial-draft").unwrap();
    let mut app = app();
    let ctx = egui::Context::default();
    solve(&mut app, &ctx);
    let baseline = check_run(&app, 48, 1.68).to_owned();
    let plan = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
    enter_initial_values(&mut app, &ctx);
    solve(&mut app, &ctx);
    assert_eq!(check_run(&app, 48, 1.68), baseline);
    let path = temp.path().join("draft.rfproj.json");
    app.request_save_project_as(path.clone(), false);
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.flow_plan.current(), &plan);
    assert!(saved.workspace.flow_plan.draft().is_none());
    let editor = &app.platform_host.modeling_inputs().workspace.flow_plan;
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.pending_count(), 1);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Draft is not applied"), "{text}");
    assert!(
        text.contains("Recycle initial values used · Zero component flows"),
        "{text}"
    );
    assert!(!text.contains("methane 10 mol/s"));
}

#[test]
fn applying_initial_values_expires_the_result_and_replays_the_same_trace_after_reopen() {
    let temp = PropertyPackageCacheRoot::temporary("fixed-tp-initial-applied").unwrap();
    let mut app = app();
    let ctx = egui::Context::default();
    let inputs = app.platform_host.document().clone();
    solve(&mut app, &ctx);
    let baseline = check_run(&app, 48, 1.68).to_owned();
    enter_initial_values(&mut app, &ctx);
    click_text(&mut app, &ctx, "Apply plan", 0);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, inputs);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert!(workspace.flow_plan.is_dirty());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Stale {
            reason: FlowResultUnavailable::PlanChanged,
            ..
        }
    ));
    assert!(
        app.platform_host
            .snapshot()
            .window_model()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Recycle initial values used")
    );

    solve(&mut app, &ctx);
    let applied = check_run(&app, 49, 2.68).to_owned();
    assert_ne!(baseline, applied);
    app.locale = StudioShellLocale::ZhCn;
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        text.contains("本次回流初值 · ethane 1 mol/s · methane 10 mol/s"),
        "{text}"
    );
    let path = temp.path().join("explicit.rfproj.json");
    app.request_save_project_as(path.clone(), false);
    let mut reopened = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    reopened.enable_background_runs();
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, inputs);
    assert_eq!(
        workspace.flow_plan.current(),
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current()
    );
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    solve(&mut reopened, &ctx);
    assert_eq!(check_run(&reopened, 49, 2.68), applied);
    assert_eq!(current(&reopened).blocks, current(&app).blocks);
    assert_eq!(current(&reopened).streams, current(&app).streams);

    reopened.locale = StudioShellLocale::En;
    reopened
        .apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
            rf_types::units::DisplayUnitSet::engineering(),
        ))
        .unwrap();
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(
        text.contains("Recycle initial values used · ethane 3.6 kmol/h · methane 36 kmol/h"),
        "{text}"
    );
    assert_eq!(check_run(&reopened, 49, 2.68), applied);
}
