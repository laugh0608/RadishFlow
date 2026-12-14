use super::*;
use radishflow_studio::PropertyPackageCacheRoot;
use rf_ui::result_query::FlowResultUnavailable;

const INITIAL: &str = "Explicit component initial values (otherwise zero)";
const SCALES: &str = "Explicit component scales (otherwise evaluated fresh total)";

fn edit_component(app: &mut ReadyAppState, ctx: &egui::Context, label: &str, value: &str) {
    let mut labels = Vec::new();
    for shape in output(app, ctx, vec![]).shapes {
        text_position(&shape.shape, label, &mut labels);
    }
    assert_eq!(labels.len(), 1, "{label}");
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

fn enter_initial_values(app: &mut ReadyAppState, ctx: &egui::Context) {
    click_text(app, ctx, INITIAL, 0);
    edit_component(app, ctx, "Initial methane", "10");
    edit_component(app, ctx, "Initial ethane", "1");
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

#[test]
fn switching_policies_or_removing_the_tear_cannot_erase_component_edits() {
    for (policy, label, raw) in [
        (INITIAL, "Initial methane", "-10.00"),
        (SCALES, "Scale ethane", "0"),
        (SCALES, "Scale methane", "1e-"),
        (INITIAL, "Initial ethane", "1.00"),
    ] {
        let mut app = app();
        let ctx = egui::Context::default();
        click_text(&mut app, &ctx, policy, 0);
        edit_component(&mut app, &ctx, label, raw);
        let plan = &app.platform_host.modeling_inputs().workspace.flow_plan;
        let draft = plan.draft().unwrap().clone();
        assert!(draft.numbers().values().any(|number| number.raw == raw));
        for action in [policy, "Remove binding"] {
            click_text(&mut app, &ctx, action, 0);
            let plan = &app.platform_host.modeling_inputs().workspace.flow_plan;
            assert_eq!(plan.draft(), Some(&draft), "{action} lost {label} {raw}");
            assert_eq!(plan.revision(), 0);
        }
        click_text(&mut app, &ctx, "Discard draft", 0);
        let plan = &app.platform_host.modeling_inputs().workspace.flow_plan;
        assert_eq!(plan.pending_count(), 0);
        assert_eq!(plan.revision(), 0);
    }
}

#[test]
fn rejected_component_inputs_keep_focus_and_identify_the_field_in_both_languages() {
    for (policy, field, raw, zh, en) in [
        (
            INITIAL,
            "Initial methane",
            "-10.00",
            "初值 methane · 请输入大于或等于 0 的有限数",
            "Initial methane · Enter a finite value of 0 or more",
        ),
        (
            SCALES,
            "Scale ethane",
            "0",
            "尺度 ethane · 请输入大于 0 的有限数",
            "Scale ethane · Enter a finite value greater than 0",
        ),
        (
            SCALES,
            "Scale methane",
            "-1",
            "尺度 methane · 请输入大于 0 的有限数",
            "Scale methane · Enter a finite value greater than 0",
        ),
        (
            INITIAL,
            "Initial ethane",
            "1e-",
            "初值 ethane · 请补全数值",
            "Initial ethane · Complete the number",
        ),
        (
            SCALES,
            "Scale ethane",
            "NaN",
            "尺度 ethane · 请输入大于 0 的有限数",
            "Scale ethane · Enter a finite value greater than 0",
        ),
        (
            SCALES,
            "Scale methane",
            "0.9 kmol/h",
            "尺度 methane · 请使用所选单位",
            "Scale methane · Use the selected unit",
        ),
    ] {
        let mut app = app();
        let ctx = egui::Context::default();
        click_text(&mut app, &ctx, policy, 0);
        edit_component(&mut app, &ctx, field, raw);
        let focused = ctx.memory(|m| m.focused()).expect("component input");
        for pressed in [true, false] {
            output(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        assert_eq!(ctx.memory(|m| m.focused()), Some(focused), "{field}");
        for (locale, expected) in [(StudioShellLocale::ZhCn, zh), (StudioShellLocale::En, en)] {
            app.locale = locale;
            let text = frame(&mut app, &ctx, 400.0).join("\n");
            assert!(text.contains(&format!("s-recycle · {expected}")), "{text}");
            let plan = &app.platform_host.modeling_inputs().workspace.flow_plan;
            assert_eq!(plan.revision(), 0);
            let draft = plan.draft().unwrap();
            assert!(draft.configuration().is_err());
            assert!(draft.numbers().values().any(|number| number.raw == raw));
        }
    }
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

fn save_and_replay(app: &mut ReadyAppState, ctx: &egui::Context, path: PathBuf) -> ReadyAppState {
    app.request_save_project_as(path.clone(), false);
    let mut reopened = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    reopened.enable_background_runs();
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    let saved = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, saved.document);
    assert_eq!(workspace.flow_plan.current(), saved.flow_plan.current());
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(workspace.flow_plan.draft().is_none());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    solve(&mut reopened, ctx);
    assert_eq!(current(&reopened).blocks, current(app).blocks);
    assert_eq!(current(&reopened).streams, current(app).streams);
    reopened
}

#[test]
fn invalid_vectors_survive_run_and_save_until_both_are_corrected() {
    let temp = PropertyPackageCacheRoot::temporary("fixed-tp-invalid-vectors").unwrap();
    let mut app = app();
    let ctx = egui::Context::default();
    let document = app.platform_host.document().clone();
    solve(&mut app, &ctx);
    let baseline = check_run(&app, 48, 1.68).to_owned();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let original = workspace.flow_plan.current().clone();
    let initial_context = FlowPlanEditContext::capture(workspace);
    click_text(&mut app, &ctx, INITIAL, 0);
    click_text(&mut app, &ctx, SCALES, 0);
    edit_component(&mut app, &ctx, "Initial methane", "-10.00");
    edit_component(&mut app, &ctx, "Scale methane", "0");
    let invalid = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .draft()
        .unwrap()
        .clone();
    assert!(invalid.configuration().is_err());
    click_text(&mut app, &ctx, "Apply plan", 0);
    let snapshot = |app: &ReadyAppState| {
        app.platform_host
            .snapshot()
            .window_model()
            .runtime
            .latest_solve_snapshot
            .unwrap()
    };
    let before = snapshot(&app);
    assert!(app.background_command_enabled("run_panel.run_manual"));
    solve(&mut app, &ctx);
    let rerun = snapshot(&app);
    assert_ne!(before.result_guard, rerun.result_guard);
    assert_eq!(check_run(&app, 48, 1.68), baseline);
    let text_path = temp.path().join("formal.txt");
    app.export_solve_snapshot_to_path(&rerun, text_path.clone());
    assert_eq!(
        fs::read_to_string(text_path).unwrap(),
        rerun.light_text_export().unwrap()
    );
    let path = temp.path().join("pending.rfproj.json");
    app.request_save_project_as(path.clone(), false);
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.flow_plan.current(), &original);
    assert!(saved.workspace.flow_plan.draft().is_none());
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(FlowPlanEditContext::capture(workspace), initial_context);
    assert_eq!(workspace.flow_plan.draft(), Some(&invalid));
    assert!(!workspace.flow_plan.is_dirty());

    edit_component(&mut app, &ctx, "Initial methane", "10");
    click_text(&mut app, &ctx, "Apply plan", 0);
    assert_eq!(check_run(&app, 48, 1.68), baseline);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .revision(),
        0
    );
    edit_component(&mut app, &ctx, "Scale methane", "0.25");
    click_text(&mut app, &ctx, "Apply plan", 0);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert_eq!(workspace.flow_plan.pending_count(), 0);
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Stale {
            reason: FlowResultUnavailable::PlanChanged,
            ..
        }
    ));
    solve(&mut app, &ctx);
    let result = current(&app);
    let report = result.blocks[3].recycle.as_ref().unwrap();
    assert_eq!(
        report.tear.initial_component_flows_mol_s,
        Some([("ethane".into(), 0.0), ("methane".into(), 10.0)].into())
    );
    assert_eq!(
        report.component_scales_mol_s,
        [("ethane".into(), 1.0), ("methane".into(), 0.25)].into()
    );
    assert_eq!(report.iteration_evaluations, 51);
    assert_eq!(report.verification_evaluations, 1);
    assert!((report.residual_trace[0].max_scaled - 10.72).abs() < 1e-12);
    let previous = &report.residual_trace[49];
    assert!(previous.max_absolute_mol_s <= report.tolerances.component_absolute_flow_mol_s);
    assert!(previous.max_scaled > report.tolerances.scaled_flow);
    assert_eq!(result.costs.local_unit_calls, 108);
    assert!((result.streams[&"s-recycle".into()].total_molar_flow_mol_s - 7.5).abs() < 1e-9);
    assert!((result.streams[&"s-product".into()].total_molar_flow_mol_s - 5.0).abs() < 1e-9);

    save_and_replay(&mut app, &ctx, temp.path().join("corrected.rfproj.json"));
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
    let mut reopened = save_and_replay(&mut app, &ctx, temp.path().join("explicit.rfproj.json"));
    assert_eq!(check_run(&reopened, 49, 2.68), applied);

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
