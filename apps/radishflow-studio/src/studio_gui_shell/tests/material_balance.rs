use super::runtime::collect_shape_texts;
use super::*;
use radishflow_studio::{
    StudioBackgroundRunAction as Action, flow_actions::FlowEditContext,
    run_actions::StudioRunAccess,
};
use rf_solver::component_balance::MaterialBalancePlan;
use rf_ui::material_balance::MaterialBalanceResultView;
use std::time::{Duration, Instant};
fn app() -> ReadyAppState {
    let mut config = synced_workspace_config();
    config.project_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flowsheets/feed-mixer-material-balance.rfproj.json");
    let mut app = ready_app_state(&config);
    app.locale = StudioShellLocale::En;
    app.screen = StudioShellScreen::Run;
    app.enable_background_runs();
    app
}
fn frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    width: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 2600.0),
            )),
            events,
            focused: true,
            ..Default::default()
        },
        |ctx| {
            app.render_background_activity(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.render_material_balance(ui));
        },
    )
}
fn texts(output: &egui::FullOutput) -> Vec<String> {
    let mut values = vec![];
    for shape in &output.shapes {
        collect_shape_texts(&shape.shape, &mut values);
    }
    values
}
fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
        egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, label)),
        _ => None,
    }
}
fn press(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) -> egui::Pos2 {
    let output = frame(app, ctx, 900.0, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| find(&s.shape, label))
        .unwrap_or_else(|| panic!("missing button {label}: {:?}", texts(&output)));
    frame(
        app,
        ctx,
        900.0,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    pos
}
fn release(app: &mut ReadyAppState, ctx: &egui::Context, pos: egui::Pos2) -> egui::FullOutput {
    frame(
        app,
        ctx,
        900.0,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
}
fn click(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    let pos = press(app, ctx, label);
    release(app, ctx, pos);
}
fn drain(app: &mut ReadyAppState, ctx: &egui::Context) {
    let until = Instant::now() + Duration::from_secs(10);
    while app.background_busy() {
        app.poll_background_runs(ctx);
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
}
#[test]
fn gui_buttons_apply_settings_submit_real_worker_and_render_qualified_material_result() {
    let mut app = app();
    let ctx = egui::Context::default();
    let before = app.platform_host.document().clone();
    click(&mut app, &ctx, "Apply settings");
    assert!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .material_balance_plan()
            .is_some()
    );
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;
    click(&mut app, &ctx, "Calculate material balance");
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    drain(&mut app, &ctx);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    let out = frame(&mut app, &ctx, 900.0, vec![]);
    let labels = texts(&out).join("\n");
    assert!(labels.contains("Current material result"), "{labels}");
    assert!(labels.contains("0.44"), "{labels}");
    assert_eq!(app.platform_host.document(), &before);
    assert!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .snapshot_history
            .is_empty()
    );
}

#[test]
fn independent_material_run_keeps_the_current_flowsheet_result_on_the_results_tab() {
    use super::background_run::start_flow;
    use radishflow_studio::StudioRunId;
    use rf_ui::result_query::FlowResultView;

    let mut app = app();
    let ctx = egui::Context::default();
    let flow_run = start_flow(&mut app);
    drain(&mut app, &ctx);
    let baseline = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .expect("flowsheet calculation supplies a snapshot");
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;

    click(&mut app, &ctx, "Apply settings");
    click(&mut app, &ctx, "Calculate material balance");
    let owner = app.background_runs.as_ref().unwrap().clone();
    let material_run = owner.borrow().activity().expect("accepted material run");
    assert!(matches!(material_run.id, StudioRunId::Material(_)));
    assert_eq!(material_run.number, flow_run.number + 1);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );

    drain(&mut app, &ctx);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.latest_solve_snapshot,
        Some(baseline)
    );
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Current { .. }
    ));
    assert!(matches!(
        workspace.material_balance_result(),
        MaterialBalanceResultView::Current { .. }
    ));
    let owner = owner.borrow();
    let receipt = owner.history().back().unwrap();
    assert_eq!(receipt.activity.id, material_run.id);
    assert!(receipt.applied);
}

#[test]
fn releasing_material_copy_cannot_switch_to_new_project_units() {
    use rf_types::units::DisplayUnitSet;
    use rf_ui::ProjectPresentationCommand;

    let mut app = app();
    let ctx = egui::Context::default();
    app.apply_presentation_command(ProjectPresentationCommand::Apply(DisplayUnitSet::si()))
        .unwrap();
    click(&mut app, &ctx, "Apply settings");
    click(&mut app, &ctx, "Calculate material balance");
    drain(&mut app, &ctx);

    let pressed = press(&mut app, &ctx, "Copy current calculation table");
    app.apply_presentation_command(ProjectPresentationCommand::Apply(
        DisplayUnitSet::engineering(),
    ))
    .unwrap();
    let released = release(&mut app, &ctx, pressed);
    assert!(
        !released
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
    );

    let pressed = press(&mut app, &ctx, "Copy current calculation table");
    let copied = release(&mut app, &ctx, pressed);
    assert!(copied.platform_output.commands.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text.contains("Total outlet\t18 kmol/h"))));
}

#[test]
fn releasing_material_copy_cannot_switch_to_a_new_run_of_the_same_inputs() {
    let mut app = app();
    let ctx = egui::Context::default();
    click(&mut app, &ctx, "Apply settings");
    click(&mut app, &ctx, "Calculate material balance");
    drain(&mut app, &ctx);
    let original = current_material_run(&app);

    let pressed = press(&mut app, &ctx, "Copy current calculation table");
    let expected = FlowEditContext::capture(&app.platform_host.modeling_inputs().workspace);
    app.background_action(Action::RunMaterial {
        expected,
        access: StudioRunAccess::Allowed,
    });
    drain(&mut app, &ctx);
    assert_ne!(current_material_run(&app), original);
    let released = release(&mut app, &ctx, pressed);
    assert!(
        !released
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
    );

    let pressed = press(&mut app, &ctx, "Copy current calculation table");
    let copied = release(&mut app, &ctx, pressed);
    assert!(copied.platform_output.commands.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text.contains("Total outlet\t"))));
}

#[test]
fn undoing_feed_edits_requires_a_new_material_run_before_copying() {
    let mut app = app();
    let ctx = egui::Context::default();
    click(&mut app, &ctx, "Apply settings");
    click(&mut app, &ctx, "Calculate material balance");
    drain(&mut app, &ctx);
    let original_run = current_material_run(&app);
    let original_document = app.platform_host.document().clone();

    let temperature = "unit:feed-a:outlet_temperature_k";
    commit_unit_parameter(&mut app, "feed-a", temperature, "310");
    commit_unit_parameter(&mut app, "feed-a", temperature, "300");
    let feed = &app.platform_host.document().flowsheet.units[&UnitId::new("feed-a")];
    assert_eq!(feed.parameters.outlet_temperature_k, Some(300.0));
    click(&mut app, &ctx, "Calculate material balance");
    assert!(!app.background_busy());

    app.dispatch_ui_command("edit.undo");
    app.dispatch_ui_command("edit.undo");
    let restored = app.platform_host.document();
    assert_eq!(restored.flowsheet, original_document.flowsheet);
    assert_eq!(restored.revision, original_document.revision + 4);
    let revision = restored.revision;
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let MaterialBalanceResultView::Stale { origin } = workspace.material_balance_result() else {
        panic!("restoring the original inputs should leave the previous result stale");
    };
    assert_eq!(origin.qualification().run_id(), &original_run);
    let labels = texts(&frame(&mut app, &ctx, 900.0, vec![]));
    assert!(
        labels
            .iter()
            .any(|s| s == "Result is stale. Calculate again.")
    );
    assert!(!labels.iter().any(|s| s == "Copy current calculation table"));

    click(&mut app, &ctx, "Calculate material balance");
    drain(&mut app, &ctx);
    assert_ne!(current_material_run(&app), original_run);
    let pressed = press(&mut app, &ctx, "Copy current calculation table");
    let copied = release(&mut app, &ctx, pressed);
    let tables: Vec<_> = copied
        .platform_output
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            egui::OutputCommand::CopyText(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let [table] = tables.as_slice() else {
        panic!("expected one copied material table");
    };
    let mut lines = table.lines();
    let title = lines.next().expect("material table title");
    assert!(title.starts_with(&format!("Material balance · revision {revision} · ")));
    assert_eq!(
        lines.collect::<Vec<_>>(),
        [
            "Component\tInlet A\tInlet B\tOutlet\tMole fraction",
            "Ethane\t0.4 mol/s\t2.4 mol/s\t2.8 mol/s\t0.56 mol/mol",
            "Methane\t1.6 mol/s\t0.6 mol/s\t2.2 mol/s\t0.44 mol/mol",
            "Total outlet\t5 mol/s",
        ]
    );
}

fn current_material_run(app: &ReadyAppState) -> rf_ui::material_balance::MaterialBalanceRunId {
    let MaterialBalanceResultView::Current { origin, .. } = app
        .platform_host
        .modeling_inputs()
        .workspace
        .material_balance_result()
    else {
        panic!("expected a current material result");
    };
    origin.qualification().run_id().clone()
}

#[test]
fn material_activity_shows_row_counts_and_waits_for_result_acceptance() {
    use crate::studio_gui_shell::material_balance::render_progress;
    use radishflow_studio::WorkspaceRunPhase::{CancelRequested, Preparing, Running};
    use rf_solver::component_balance::{MaterialBalanceProgress, MaterialBalanceStage::*};

    for (zh, expected) in [
        (
            true,
            [
                "求解物料方程 · 已求解 2/6 行",
                "复核物料衡算 · 已求解 6/6 行",
                "复核结束，等待接收结果 · 已求解 6/6 行",
            ],
        ),
        (
            false,
            [
                "Solving material equations · 2/6 rows solved",
                "Verifying material balance · 6/6 rows solved",
                "Verification complete, awaiting result acceptance · 6/6 rows solved",
            ],
        ),
    ] {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 600.0),
            )),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_progress(ui, Running, None, zh);
                for (phase, stage, completed_rows) in [
                    (Preparing, Solving, 0),
                    (Running, Solving, 2),
                    (Running, Verifying, 6),
                    (Running, Completed, 6),
                    (CancelRequested, Completed, 6),
                ] {
                    render_progress(
                        ui,
                        phase,
                        Some(MaterialBalanceProgress {
                            stage,
                            completed_rows,
                            total_rows: 6,
                        }),
                        zh,
                    );
                }
            });
        });
        assert_eq!(texts(&output), expected);
        for (_, rect) in rendered_text_rects(&output) {
            assert!(
                rect.max.x <= 400.0,
                "material progress exceeds narrow panel: {rect:?}"
            );
        }
    }
}

#[test]
fn releasing_cancel_pressed_on_a_completed_material_run_leaves_its_successor_running() {
    for button in ["Cancel this calculation", "Cancel this run"] {
        let mut app = app();
        let ctx = egui::Context::default();
        click(&mut app, &ctx, "Apply settings");
        click(&mut app, &ctx, "Calculate material balance");
        let owner = app.background_runs.as_ref().unwrap().clone();
        let first = owner.borrow().activity().unwrap();
        let pos = press(&mut app, &ctx, button);
        drain(&mut app, &ctx);
        let expected = FlowEditContext::capture(&app.platform_host.modeling_inputs().workspace);
        app.background_action(Action::RunMaterial {
            expected,
            access: StudioRunAccess::Allowed,
        });
        let second = owner.borrow().activity().unwrap();
        assert_ne!(first.id, second.id);
        frame(&mut app, &ctx, 900.0, vec![]);
        release(&mut app, &ctx, pos);
        drain(&mut app, &ctx);

        let owner = owner.borrow();
        assert_eq!(owner.history().len(), 2);
        for (receipt, activity) in owner.history().iter().zip([&first, &second]) {
            assert_eq!(receipt.activity.id, activity.id);
            assert_eq!(
                receipt.cancellation, None,
                "{button} cancelled a different run"
            );
            assert!(receipt.applied);
        }
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let MaterialBalanceResultView::Current { solution, origin } =
            workspace.material_balance_result()
        else {
            panic!("expected the second calculation's result");
        };
        assert_eq!(
            radishflow_studio::StudioRunId::Material(origin.qualification().run_id().clone()),
            second.id
        );
        assert!((solution.values.total_molar_flow_mol_s - 5.0).abs() < 1e-12);
    }
}

#[test]
fn material_cancellation_disables_both_cancel_buttons_until_reaped() {
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click(&mut app, &ctx, "Apply settings");
    click(&mut app, &ctx, "Calculate material balance");
    let owner = app.background_runs.as_ref().unwrap().clone();
    let activity = owner.borrow().activity().unwrap();
    click(&mut app, &ctx, "Cancel this calculation");
    for (locale, waiting, buttons) in [
        (
            StudioShellLocale::En,
            "Cancelling · waiting for the current calculation",
            [
                "Cancel this calculation",
                "Cancel this run",
                "Calculate material balance",
            ],
        ),
        (
            StudioShellLocale::ZhCn,
            "正在取消 · 等待当前计算结束",
            ["取消本次计算", "取消本次运行", "计算物料衡算"],
        ),
    ] {
        app.locale = locale;
        let output = frame(&mut app, &ctx, 400.0, vec![]);
        assert!(texts(&output).contains(&format!("{} · {waiting}", activity.target)));
        let tree = output.platform_output.accesskit_update.unwrap();
        for label in buttons {
            let (_, button) = tree
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == egui::accesskit::Role::Button && node.label() == Some(label)
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            assert!(button.is_disabled(), "{label} is enabled while cancelling");
        }
    }
    drain(&mut app, &ctx);
    {
        let owner = owner.borrow();
        let receipt = owner.history().back().unwrap();
        assert_eq!(receipt.activity.id, activity.id);
        assert_eq!(
            receipt.cancellation,
            Some(radishflow_studio::WorkspaceRunCancelReason::UserRequested)
        );
        assert!(!receipt.applied);
    }
    app.locale = StudioShellLocale::En;
    click(&mut app, &ctx, "Calculate material balance");
    let rerun = owner.borrow().activity().unwrap();
    assert_ne!(rerun.id, activity.id);
    drain(&mut app, &ctx);
    let owner = owner.borrow();
    let receipt = owner.history().back().unwrap();
    assert_eq!(receipt.activity.id, rerun.id);
    assert!(receipt.applied);
}

#[test]
fn unfinished_numeric_draft_survives_narrow_bilingual_render_without_showing_old_values() {
    let mut app = app();
    let ctx = egui::Context::default();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let plan =
        MaterialBalancePlan::for_mixer(&workspace.document.flowsheet, "mixer-1".into()).unwrap();
    let expected = FlowEditContext::capture(workspace);
    app.background_action(Action::ConfigureMaterial {
        expected: expected.clone(),
        access: StudioRunAccess::Allowed,
        plan: Box::new(plan),
    });
    app.background_action(Action::RunMaterial {
        expected,
        access: StudioRunAccess::Allowed,
    });
    drain(&mut app, &ctx);
    frame(&mut app, &ctx, 400.0, vec![]);
    app.material.draft.as_mut().unwrap().text[2] = "1e-".into();
    for locale in [StudioShellLocale::En, StudioShellLocale::ZhCn] {
        app.locale = locale;
        let out = frame(&mut app, &ctx, 400.0, vec![]);
        let labels = texts(&out).join("\n");
        assert!(labels.contains("1e-"));
        assert!(!labels.contains("0.44"));
        assert_eq!(app.material.draft.as_ref().unwrap().text[2], "1e-");
    }
    assert!(matches!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .material_balance_result(),
        MaterialBalanceResultView::Current { .. }
    ));
}
