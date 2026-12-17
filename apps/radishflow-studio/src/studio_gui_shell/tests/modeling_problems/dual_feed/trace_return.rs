use super::*;

mod reopen;

const STEP_B: &str = "2  失败  ·  Feed B";
const LOCATE_B: &str = "定位到流股组成 · stream-feed-b";
const STALE_B: &str = "原目标无法在当前输入中确认 · 定位到流股组成 · stream-feed-b";
const EVICTED: &str = "所选运行已移出近期记录";

fn run(app: &mut ReadyAppState) {
    start_flow(app);
    drain(app);
    app.open_execution_trace();
}

fn trace_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    ctx
}

fn activate(app: &mut ReadyAppState, ctx: &egui::Context, width: f32, label: &str) {
    let tree = diagnostic_frame(app, ctx, width, vec![]);
    let id = diagnostic_button(&tree, label, false);
    activate_diagnostic_button(app, ctx, width, id);
}

fn press(app: &mut ReadyAppState, ctx: &egui::Context, width: f32, key: egui::Key) {
    let events = [true, false]
        .into_iter()
        .map(|pressed| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        })
        .collect();
    diagnostic_frame(app, ctx, width, events);
}

fn follow_b_from_step_and_diagnostic(app: &mut ReadyAppState, ctx: &egui::Context, width: f32) {
    for label in [STEP_B, LOCATE_B, "检查流股组成"] {
        activate(app, ctx, width, label);
    }
    assert!(app.at_execution_trace_target() && app.at_run_diagnostic_target());
}

fn return_to_expired_diagnostic(app: &mut ReadyAppState, ctx: &egui::Context, width: f32) {
    activate(app, ctx, width, "← 返回原运行诊断");
    let messages = diagnostic_frame(app, ctx, width, vec![]);
    assert!(
        messages.nodes.iter().any(|(id, n)| *id == messages.focus
            && n.value() == Some("运行或输入已变化，原诊断已失效。"))
    );
}

fn run_selector(tree: &TreeUpdate, expected: &str) -> NodeId {
    let (id, selector) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("查看运行"))
        .expect("run selector");
    assert_eq!(selector.value(), Some(expected));
    *id
}

#[test]
fn rerun_replaces_the_diagnostic_but_reviews_the_original_step_at_its_own_revision() {
    for change_revision in [false, true] {
        let mut app = dual_feed(A);
        add_zero(&mut app, A, "methane");
        app.enable_background_runs();
        run(&mut app);
        let original = app
            .platform_host
            .snapshot()
            .runtime
            .result_review
            .guard
            .unwrap();
        let ctx = trace_context();
        let width = 400.;
        follow_b_from_step_and_diagnostic(&mut app, &ctx, width);

        if change_revision {
            app.dispatch_inspector_composition_component_add(
                inspector_composition_component_add_command_id(B, "ethane"),
            );
            run(&mut app);
            assert_latest_stream_fraction(&app, B, "ethane", 0.0);
            app.dispatch_ui_command("edit.undo");
            assert!(
                app.platform_host
                    .snapshot()
                    .runtime
                    .latest_solve_snapshot
                    .is_none()
            );
        }
        run(&mut app);
        let before = app.platform_host.document().clone();
        let runtime = app.platform_host.snapshot().runtime;
        assert_ne!(runtime.result_review.guard.unwrap(), original);
        assert_eq!(
            runtime
                .control_state
                .latest_diagnostic
                .unwrap()
                .related_stream_ids,
            [StreamId::new(B)]
        );
        return_to_expired_diagnostic(&mut app, &ctx, width);

        activate(&mut app, &ctx, width, "← 返回原计算步骤");
        diagnostic_frame(&mut app, &ctx, width, vec![]);
        let trace = diagnostic_frame(&mut app, &ctx, width, vec![]);
        run_selector(&trace, "#1 · 失败");
        if change_revision {
            assert!(trace.nodes.iter().any(|(_, n)| n.value() == Some(STALE_B)));
            assert!(!trace.nodes.iter().any(|(_, n)| n.label() == Some(LOCATE_B)));
            assert_eq!(trace.focus, diagnostic_button(&trace, "返回步骤", false));
        } else {
            assert_eq!(trace.focus, diagnostic_button(&trace, LOCATE_B, false));
        }
        assert_eq!(app.flow_path.selected(), Some(&StreamId::new(B)));
        assert_eq!(app.platform_host.document(), &before);
        assert!(
            app.platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
    }
}

fn run_through_eviction(app: &mut ReadyAppState) {
    for number in 3..=10 {
        assert_eq!(start_flow(app).number, number);
        drain(app);
        if number >= 9 {
            let owner = app.background_runs.as_ref().unwrap().borrow();
            let history = owner.history();
            assert_eq!(history.len(), 8);
            assert_eq!(history.front().unwrap().activity.number, number - 7);
        }
    }
}

fn return_to_evicted_step(app: &mut ReadyAppState, ctx: &egui::Context, width: f32) -> TreeUpdate {
    activate(app, ctx, width, "← 返回原计算步骤");
    let returned = diagnostic_frame(app, ctx, width, vec![]);
    assert_eq!(returned.focus, run_selector(&returned, EVICTED));
    assert!(!returned.nodes.iter().any(|(_, n)| matches!(
        n.label(),
        Some(STEP_B | LOCATE_B | "查看结果")
    ) || n.value() == Some("执行步骤 · 4")));
    returned
}

fn at_second_failure(ctx: &egui::Context, width: f32) -> ReadyAppState {
    let mut app = dual_feed(A);
    app.enable_background_runs();
    run(&mut app);
    add_zero(&mut app, A, "methane");
    run(&mut app);
    follow_b_from_step_and_diagnostic(&mut app, ctx, width);
    app
}

#[test]
fn reviewing_an_older_success_after_eviction_keeps_the_latest_result() {
    use rf_ui::variable_browser::{ObjectId, ValueSource, VariableBrowser, VariableSection};

    let ctx = trace_context();
    let width = 400.;
    let mut app = at_second_failure(&ctx, width);
    app.dispatch_inspector_composition_component_add(
        inspector_composition_component_add_command_id(B, "ethane"),
    );
    run_through_eviction(&mut app);
    let before = app.platform_host.document().clone();
    let current = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    assert_eq!(current.sequence, 8);
    let guard = radishflow_studio::FlowResultGuard::from_snapshot(&current).unwrap();
    let returned = return_to_evicted_step(&mut app, &ctx, width);
    assert!(
        returned
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("当前结果 #10"))
    );
    return_to_expired_diagnostic(&mut app, &ctx, width);
    app.open_execution_trace();
    let trace = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let selector = run_selector(&trace, EVICTED);
    for (key, expected, can_view) in [
        (egui::Key::ArrowUp, "#3 · 已完成", false),
        (egui::Key::Home, "#10 · 已完成", true),
    ] {
        activate_diagnostic_button(&mut app, &ctx, width, selector);
        press(&mut app, &ctx, width, key);
        press(&mut app, &ctx, width, egui::Key::Enter);
        let trace = diagnostic_frame(&mut app, &ctx, width, vec![]);
        assert_eq!(trace.focus, run_selector(&trace, expected));
        assert!(
            trace
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("执行步骤 · 4"))
        );
        assert!(
            trace
                .nodes
                .iter()
                .any(|(_, n)| n.value() == Some("当前结果 #10"))
        );
        assert_eq!(
            trace
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("查看结果")),
            can_view
        );
        let workspace = &app.platform_host.modeling_inputs().workspace;
        assert!(guard.is_current(workspace));
        let rows = VariableBrowser::from_workspace(workspace)
            .variables(&ObjectId::Stream(B.into()))
            .unwrap();
        let source = ValueSource::SolveResult {
            snapshot: current.id.clone(),
            revision: current.document_revision,
            sequence: current.sequence,
        };
        assert!(
            rows.iter()
                .any(|v| v.id.section == VariableSection::Results && v.value.is_some())
        );
        assert!(
            rows.iter()
                .filter(|v| v.id.section == VariableSection::Results)
                .all(|v| v.source == source)
        );
        assert_eq!(
            app.platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .as_ref(),
            Some(&current)
        );
    }
    assert_eq!(app.platform_host.document(), &before);
}

#[test]
fn identical_failures_cannot_replace_either_evicted_origin() {
    let ctx = trace_context();
    let width = 400.;
    let mut app = at_second_failure(&ctx, width);
    run_through_eviction(&mut app);
    let before = app.platform_host.document().clone();
    return_to_expired_diagnostic(&mut app, &ctx, width);
    let returned = return_to_evicted_step(&mut app, &ctx, width);
    assert!(
        returned
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("暂无当前结果"))
    );
    for (confirm, expected) in [
        (egui::Key::Escape, EVICTED),
        (egui::Key::Enter, "#10 · 失败"),
    ] {
        for key in [egui::Key::Enter, egui::Key::ArrowDown, confirm] {
            press(&mut app, &ctx, width, key);
        }
        let trace = diagnostic_frame(&mut app, &ctx, width, vec![]);
        assert_eq!(trace.focus, run_selector(&trace, expected));
    }
    follow_b_from_step_and_diagnostic(&mut app, &ctx, width);
    activate(&mut app, &ctx, width, "← 返回原运行诊断");
    let messages = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert_eq!(
        messages.focus,
        diagnostic_button(&messages, "检查流股组成", false)
    );
    activate(&mut app, &ctx, width, "← 返回原计算步骤");
    let trace = diagnostic_frame(&mut app, &ctx, width, vec![]);
    run_selector(&trace, "#10 · 失败");
    assert_eq!(trace.focus, diagnostic_button(&trace, LOCATE_B, false));
    assert_eq!(app.flow_path.selected(), Some(&StreamId::new(B)));
    assert_eq!(app.platform_host.document(), &before);
}

fn returned_to_b(ctx: &egui::Context, width: f32) -> ReadyAppState {
    let mut app = dual_feed(A);
    add_zero(&mut app, A, "methane");
    add_zero(&mut app, B, "ethane");
    app.enable_background_runs();
    run(&mut app);
    app.dispatch_ui_command("edit.undo");
    run(&mut app);
    for label in [STEP_B, LOCATE_B, "← 返回原计算步骤"] {
        activate(&mut app, ctx, width, label);
    }
    let returned = diagnostic_frame(&mut app, ctx, width, vec![]);
    assert_eq!(
        returned.focus,
        diagnostic_button(&returned, LOCATE_B, false)
    );
    app
}

#[test]
fn redo_keeps_focus_on_the_read_only_target_of_the_original_step() {
    let ctx = trace_context();
    let width = 400.;
    let mut app = returned_to_b(&ctx, width);
    app.dispatch_ui_command("edit.redo");
    let before = app.platform_host.document().clone();
    diagnostic_frame(&mut app, &ctx, width, vec![]);
    let stale = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert!(!stale.nodes.iter().any(|(_, n)| n.label() == Some(LOCATE_B)));
    let notice = stale
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some(STALE_B))
        .expect("the original target remains readable")
        .0;
    assert_eq!(stale.focus, notice);
    for key in [egui::Key::Enter, egui::Key::Escape] {
        press(&mut app, &ctx, width, key);
        if key == egui::Key::Enter {
            assert!(!app.at_execution_trace_target());
        }
    }
    let list = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert_eq!(
        list.focus,
        diagnostic_button(&list, "2  失败  ·  feed-b", false)
    );
    assert_eq!(app.platform_host.document(), &before);
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
}

#[test]
fn redo_does_not_steal_focus_after_leaving_the_target() {
    let ctx = trace_context();
    let width = 400.;
    let mut app = returned_to_b(&ctx, width);
    let tree = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let back = diagnostic_button(&tree, "返回步骤", false);
    let moved = diagnostic_frame(
        &mut app,
        &ctx,
        width,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target: back,
            action: Action::Focus,
            data: None,
        })],
    );
    assert_eq!(moved.focus, back);
    app.dispatch_ui_command("edit.redo");
    let stale = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert!(stale.nodes.iter().any(|(_, n)| n.value() == Some(STALE_B)));
    assert_eq!(stale.focus, back);
}
