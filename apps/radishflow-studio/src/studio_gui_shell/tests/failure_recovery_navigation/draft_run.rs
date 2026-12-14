use super::*;
use crate::studio_gui_shell::tests::{
    background_run::{drain, start_flow},
    basic::render_top_bar_texts,
};
use radishflow_studio::{
    inspector_draft_commit_command_id, inspector_draft_discard_command_id,
    inspector_draft_update_command_id,
};

const PRESSURE: &str = "unit:mixer-1:outlet_pressure_pa";
const PROJECT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json"
);

fn mixer_app() -> ReadyAppState {
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: PROJECT.into(),
        ..synced_workspace_config()
    });
    app.screen = StudioShellScreen::Workbench;
    app.dispatch_ui_command("inspector.focus_unit:mixer-1");
    app
}

fn draft(app: &mut ReadyAppState, key: &str, raw: &str) {
    app.dispatch_inspector_field_draft_update(inspector_draft_update_command_id(key), raw);
}

fn run_from_toolbar(app: &mut ReadyAppState, ctx: &egui::Context) {
    let tree = diagnostic_frame(app, ctx, 1280.0, vec![]);
    let run = diagnostic_button(&tree, "运行当前流程", false);
    activate_diagnostic_button(app, ctx, 1280.0, run);
}

#[test]
fn blocked_rerun_keeps_outlet_repair_cancellable_and_undoable() {
    let (mut app, path) = failed_fixture("unbound-outlet-port");
    app.screen = StudioShellScreen::Workbench;
    app.enable_background_runs();
    app.dispatch_ui_command("inspector.focus_unit:feed-1");
    let original = app.platform_host.document().clone();
    draft(&mut app, "unit:feed-1:name", "Draft B");
    draft(&mut app, "unit:feed-1:outlet_temperature_k", "1e-");
    let before = app.platform_host.snapshot().runtime;
    assert_eq!(before.workspace_document.save_state.pending_input_count, 2);
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert!(!app.background_busy());
    assert!(
        render_top_bar_texts(&mut app)
            .join("\n")
            .contains("本次未运行")
    );

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    dispatch_shortcut_for_test(&mut app, egui::Key::F8, egui::Modifiers::NONE);
    diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    let dialog = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    for label in ["Feed · 名称：Draft B", "Feed · 源温度：1e- K"] {
        assert!(
            dialog
                .nodes
                .iter()
                .any(|(_, node)| node.value() == Some(label)),
            "{label}"
        );
    }
    let cancel = diagnostic_button(&dialog, "返回编辑", true);
    assert_eq!(dialog.focus, cancel);
    activate_diagnostic_button(&mut app, &ctx, 1280.0, cancel);
    assert!(app.pending_input_action.is_none());
    let cancelled = app.platform_host.snapshot().runtime;
    assert_eq!(cancelled.workspace_document, before.workspace_document);
    assert_eq!(cancelled.result_review.guard, before.result_review.guard);
    assert_eq!(app.platform_host.document(), &original);

    app.dispatch_ui_command("run_panel.recover_failure");
    let dialog = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    let confirm = diagnostic_button(&dialog, "放弃受影响编辑后继续", true);
    activate_diagnostic_button(&mut app, &ctx, 1280.0, confirm);
    let repaired = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(repaired.workspace_document.revision, original.revision + 1);
    assert_eq!(
        repaired.workspace_document.save_state.pending_input_count,
        0
    );
    assert!(repaired.latest_failure.is_none() && repaired.latest_solve_snapshot.is_none());
    let flowsheet = &app.platform_host.document().flowsheet;
    let feed = &flowsheet.units[&"feed-1".into()];
    assert_eq!(feed.name, "Feed");
    assert_eq!(
        feed.parameters,
        original.flowsheet.units[&feed.id].parameters
    );
    assert_eq!(flowsheet.streams.len(), 1);
    let outlet = feed.ports[0].stream_id.as_ref().unwrap();
    assert_eq!(outlet.as_str(), "stream-feed-1-outlet");
    assert!(flowsheet.streams.contains_key(outlet));

    app.dispatch_ui_command("edit.undo");
    let undone = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(undone.workspace_document.revision, original.revision + 2);
    assert_eq!(undone.workspace_document.save_state.pending_input_count, 0);
    assert!(undone.latest_failure.is_none() && undone.latest_solve_snapshot.is_none());
    assert_eq!(app.platform_host.document().flowsheet, original.flowsheet);
    fs::remove_file(path).unwrap();
}

#[test]
fn blocked_rerun_preserves_the_original_failure_until_the_pressure_change_is_committed() {
    for background in [true, false] {
        let mut app = mixer_app();
        let flash = "unit:flash-1:outlet_pressure_pa";
        app.dispatch_ui_command("inspector.focus_unit:flash-1");
        draft(&mut app, flash, "100000");
        app.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(flash));
        app.dispatch_ui_command("inspector.focus_unit:mixer-1");
        if background {
            app.enable_background_runs();
        }
        app.dispatch_ui_command("run_panel.run_manual");
        if background {
            drain(&mut app);
        }
        let failed = app.platform_host.snapshot().window_model().runtime;
        let failure = failed.latest_failure.as_ref().unwrap();
        let action = failure.recovery_action.as_ref().unwrap();
        assert!(action.result_is_current(&app.platform_host.modeling_inputs().workspace));
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        app.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
        for (raw, via_f5) in [("1e-", true), ("100000", false)] {
            draft(&mut app, PRESSURE, raw);
            let before = app.input_checkpoint();
            if via_f5 {
                dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
            } else {
                run_from_toolbar(&mut app, &ctx);
            }
            let text = render_top_bar_texts(&mut app).join("\n");
            assert!(text.contains("本次未运行") && text.contains("返回编辑"));
            assert!(!app.background_busy());
            assert_eq!(app.input_checkpoint(), before);
            let blocked = app.platform_host.snapshot().window_model().runtime;
            assert_eq!(blocked.result_review.guard, failed.result_review.guard);
            assert_eq!(
                blocked
                    .latest_failure
                    .as_ref()
                    .and_then(|f| f.recovery_action.as_ref()),
                Some(action),
                "background={background}"
            );
            app.dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(
                PRESSURE,
            ));
            let cancelled = app.platform_host.snapshot().window_model().runtime;
            assert_eq!(
                cancelled.workspace_document.revision,
                failed.workspace_document.revision
            );
            assert_eq!(
                cancelled.latest_failure.as_ref().unwrap().diagnostic_detail,
                failure.diagnostic_detail
            );
            assert!(
                !render_top_bar_texts(&mut app)
                    .join("\n")
                    .contains("本次未运行")
            );
        }
        let tree = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
        let locate = diagnostic_button(&tree, &action.label, false);
        activate_diagnostic_button(&mut app, &ctx, 1280.0, locate);
        assert_eq!(app.current_run_diagnostic_port("mixer-1"), Some("outlet"));
        let tree = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.value() == Some("→ outlet"))
        );
        assert_eq!(
            app.platform_host.document().revision,
            failed.workspace_document.revision
        );
        draft(&mut app, PRESSURE, "100000");
        app.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(PRESSURE));
        let repaired = app.platform_host.snapshot().window_model().runtime;
        assert_eq!(
            repaired.workspace_document.revision,
            failed.workspace_document.revision + 1
        );
        assert!(repaired.latest_failure.is_none() && repaired.latest_solve_snapshot.is_none());
        assert!(!action.result_is_current(&app.platform_host.modeling_inputs().workspace));
        assert_eq!(app.current_run_diagnostic_port("mixer-1"), None);
        if background {
            assert_eq!(start_flow(&mut app).number, 2);
            drain(&mut app);
        } else {
            app.dispatch_ui_command("run_panel.run_manual");
        }
        let solved = app.platform_host.snapshot().window_model().runtime;
        assert!(solved.latest_failure.is_none() && solved.latest_solve_snapshot.is_some());
        assert!(!action.result_is_current(&app.platform_host.modeling_inputs().workspace));
    }
}

#[test]
fn f5_and_toolbar_block_without_leaving_the_editor_or_reusing_the_last_result() {
    let mut app = mixer_app();
    app.enable_background_runs();
    let first = start_flow(&mut app);
    drain(&mut app);
    let solved = app.platform_host.snapshot().runtime;
    assert!(solved.latest_solve_snapshot.is_some());
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    app.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ExecutionTrace;
    for (raw, reason, via_f5) in [
        ("650001", "输入无效", true),
        ("1e-", "输入未完成", false),
        ("640000", "输入尚未提交", false),
    ] {
        draft(&mut app, PRESSURE, raw);
        assert!(
            !render_top_bar_texts(&mut app)
                .join("\n")
                .contains("本次未运行")
        );
        let before = app.input_checkpoint();
        if via_f5 {
            dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
        } else {
            run_from_toolbar(&mut app, &ctx);
        }
        assert_eq!(app.right_sidebar_tab, StudioShellRightSidebarTab::Inspector);
        assert_eq!(
            app.bottom_drawer_tab,
            StudioShellBottomDrawerTab::ExecutionTrace
        );
        let text = render_top_bar_texts(&mut app).join("\n");
        assert!(
            text.contains("本次未运行") && text.contains(reason),
            "{text}"
        );
        assert!(
            text.contains("返回编辑") && text.contains("已提交的输入"),
            "{text}"
        );
        assert_eq!(app.input_checkpoint(), before);
        assert!(!app.background_busy());
        {
            let owner = app.background_runs.as_ref().unwrap().borrow();
            assert_eq!(owner.history().len(), 1);
            assert_eq!(owner.history().back().unwrap().activity.id, first.id);
        }
        let after = app.platform_host.snapshot().runtime;
        assert_eq!(after.result_review.guard, solved.result_review.guard);
        assert_eq!(after.latest_solve_snapshot, solved.latest_solve_snapshot);
        assert_eq!(
            after.workspace_document.revision,
            solved.workspace_document.revision
        );
        app.dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(PRESSURE));
    }
    let text = render_top_bar_texts(&mut app).join("\n");
    assert!(!text.contains("本次未运行"));
    assert_eq!(start_flow(&mut app).number, first.number + 1);
    drain(&mut app);
    let rerun = app.platform_host.snapshot().runtime;
    assert!(rerun.latest_solve_snapshot.is_some());
    assert_ne!(rerun.result_review.guard, solved.result_review.guard);
}

#[test]
fn keyboard_return_from_a_blocked_run_focuses_the_pending_field_without_applying_it() {
    let mut app = mixer_app();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("run_panel.run_manual");
    draft(&mut app, PRESSURE, "640000");
    let before = app.platform_host.snapshot().runtime;
    app.dispatch_ui_command("inspector.focus_unit:flash-1");
    app.screen = StudioShellScreen::Results;
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::Messages;
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert_eq!(app.screen, StudioShellScreen::Results);
    assert_eq!(app.bottom_drawer_tab, StudioShellBottomDrawerTab::Messages);

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    let tree = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    let button = diagnostic_button(&tree, "Return to editing", false);
    activate_diagnostic_button(&mut app, &ctx, 1280.0, button);
    let tree = diagnostic_frame(&mut app, &ctx, 1280.0, vec![]);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_eq!(
        app.right_sidebar_tab,
        StudioShellRightSidebarTab::ModuleSettings
    );
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| { *id == tree.focus && node.value() == Some("640000") })
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("← Return to current problems"))
    );
    assert!(!app.modeling_problems.is_field_page());
    let after = app.platform_host.snapshot().runtime;
    assert_eq!(
        after.workspace_document.input_edits,
        before.workspace_document.input_edits
    );
    assert_eq!(after.latest_solve_snapshot, before.latest_solve_snapshot);
    assert_eq!(after.result_review.guard, before.result_review.guard);
    app.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(PRESSURE));
    let committed = app.platform_host.snapshot().runtime;
    assert_eq!(
        committed.workspace_document.revision,
        before.workspace_document.revision + 1
    );
    assert!(committed.latest_solve_snapshot.is_none());
    assert!(committed.stale_solve_snapshot.is_some());
    assert!(
        !render_top_bar_texts(&mut app)
            .join("\n")
            .contains("Run not started")
    );
}

#[test]
fn a_blocked_run_lists_all_pending_fields_then_tracks_the_remaining_input() {
    let mut app = mixer_app();
    draft(&mut app, PRESSURE, "650001");
    app.dispatch_ui_command("inspector.focus_stream:stream-feed-1-outlet");
    let feed = "stream:stream-feed-1-outlet:name";
    draft(&mut app, feed, "Fresh feed");
    app.dispatch_ui_command("run_panel.run_manual");
    let text = render_top_bar_texts(&mut app).join("\n");
    assert!(
        text.contains("本次未运行") && text.contains("草稿 · 2"),
        "{text}"
    );
    assert!(!text.contains("当前结果") && !text.contains("返回编辑"));
    app.dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(feed));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    ctx.style_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = 20.0;
        }
    });
    for (locale, title, reason, action) in [
        (
            StudioShellLocale::ZhCn,
            "本次未运行",
            "输入无效",
            "返回编辑",
        ),
        (
            StudioShellLocale::En,
            "Run not started",
            "Invalid input",
            "Return to editing",
        ),
    ] {
        app.locale = locale;
        diagnostic_frame(&mut app, &ctx, 400.0, vec![]);
        let tree = diagnostic_frame(&mut app, &ctx, 400.0, vec![]);
        for label in [title, reason, action] {
            let node = tree
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.label() == Some(label) || n.value().is_some_and(|v| v.contains(label))
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            let rect = node.1.bounds().unwrap();
            assert!(rect.x0 >= 0.0 && rect.x1 <= 400.0, "{label}: {rect:?}");
        }
    }
    app.open_project(PROJECT.into(), "same file");
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .drafts
            .pending_count(),
        0
    );
    app.dispatch_ui_command("inspector.focus_unit:mixer-1");
    draft(&mut app, PRESSURE, "650001");
    assert!(
        !render_top_bar_texts(&mut app)
            .join("\n")
            .contains("Run not started")
    );
}
