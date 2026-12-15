use super::*;
use crate::studio_gui_shell::tests::result_export::current_snapshot;
use radishflow_studio::{PropertyPackageCacheRoot, StudioGuiWindowSolveSnapshotModel};
use std::path::Path;

const WIDTH: f32 = 400.;

fn open_dual_feed(path: &Path) -> ReadyAppState {
    let mut app = ReadyAppState::from_config(
        &StudioRuntimeConfig {
            project_path: path.to_owned(),
            ..synced_workspace_config()
        },
        path.with_extension("preferences.json"),
    )
    .unwrap();
    app.screen = StudioShellScreen::Workbench;
    app.enable_background_runs();
    app
}

fn saved_feed_a(path: &Path) -> ReadyAppState {
    write_project_file(path, &incomplete_dual_feed()).unwrap();
    let mut app = open_dual_feed(path);
    add_zero(&mut app, A, "methane");
    assert!(!app.save_project());
    assert!(app.confirm_format_upgrade());
    app
}

fn solved_dual_feed(path: &Path) -> ReadyAppState {
    let mut app = saved_feed_a(path);
    add_zero(&mut app, B, "ethane");
    assert!(app.save_project());
    run(&mut app);
    app
}

fn pick(app: &mut ReadyAppState, path: Option<&Path>) {
    app.project_file_picker = Box::new(TestProjectFilePicker::new(path.map(Path::to_owned)));
    app.open_project_from_picker();
}

fn check_aborted_opens(app: &mut ReadyAppState, root: &Path) {
    let broken = root.join("broken.rfproj.json");
    fs::write(&broken, b"{").unwrap();
    let before = app.platform_host.snapshot().runtime;
    let step_target = app.at_execution_trace_target();
    let diagnostic_target = app.at_run_diagnostic_target();
    for (choice, level) in [
        (None, ProjectOpenNoticeLevel::Info),
        (Some(broken.as_path()), ProjectOpenNoticeLevel::Error),
    ] {
        pick(app, choice);
        assert_eq!(app.project_open.notice.as_ref().unwrap().level, level);
        let after = app.platform_host.snapshot().runtime;
        assert_eq!(before.workspace_document, after.workspace_document);
        assert_eq!(before.result_review.guard, after.result_review.guard);
        assert_eq!(before.latest_solve_snapshot, after.latest_solve_snapshot);
        assert_eq!(app.at_execution_trace_target(), step_target);
        assert_eq!(app.at_run_diagnostic_target(), diagnostic_target);
    }
}

fn open_without_history(app: &mut ReadyAppState, path: &Path, ctx: &egui::Context) {
    let old = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_run_qualification();
    pick(app, Some(path));
    assert_reopened(app, path, &old, ctx);
}

fn assert_reopened(
    app: &mut ReadyAppState,
    path: &Path,
    old: &rf_ui::FlowRunQualification,
    ctx: &egui::Context,
) {
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let new = workspace.flow_run_qualification();
    assert_eq!(old.document_id(), new.document_id());
    assert_eq!(old.revision(), new.revision());
    assert!(!old.same_session(&new));
    assert!(!workspace.command_history.can_undo());
    assert!(!workspace.command_history.can_redo());
    assert!(workspace.snapshot_history.is_empty());
    assert_eq!(workspace.last_saved_revision, Some(new.revision()));
    assert_eq!(workspace.document_path.as_deref(), Some(path));
    assert_eq!(
        app.platform_host.document().flowsheet,
        read_project_file(path).unwrap().document.flowsheet
    );
    assert!(app.flow_path.selected().is_none());
    assert!(app.run_diagnostic_navigation.is_none());
    assert!(!app.at_execution_trace_target());
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(runtime.workspace_document.save_state.pending_input_count, 0);
    assert!(runtime.latest_solve_snapshot.is_none() && runtime.latest_failure.is_none());
    app.open_execution_trace();
    let trace = diagnostic_frame(app, ctx, WIDTH, vec![]);
    assert!(
        trace
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("暂无本会话的近期流程运行记录。"))
    );
    assert!(!trace.nodes.iter().any(|(_, n)| matches!(
        n.label(),
        Some("← 返回原运行诊断" | "← 返回原计算步骤" | "查看运行" | "查看结果")
    )));
}

#[test]
fn dual_feed_reopen_detaches_the_paused_attempt_only_after_a_successful_open() {
    use crate::studio_gui_shell::{
        background_run::START_PAUSED, tests::background_run::wait_for_unit,
    };
    use radishflow_studio::{StudioRunOutcome, WorkspaceRunCancelReason};

    let dir = PropertyPackageCacheRoot::temporary("paused-dual-feed").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let saved = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/dual-feed-r2.rfproj.json"
    ));
    fs::write(&path, saved).unwrap();
    let mut app = open_dual_feed(&path);
    run(&mut app);
    let original = current_snapshot(&app);
    app.dispatch_ui_command(START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    let owner = app.background_runs.clone().unwrap();
    check_aborted_opens(&mut app, dir.path());
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);
    assert_eq!(current_snapshot(&app), original);

    open_without_history(&mut app, &path, &trace_context());
    assert!(std::rc::Rc::ptr_eq(
        &owner,
        app.background_runs.as_ref().unwrap()
    ));
    drain(&mut app);
    let detached = owner.borrow().history().back().unwrap().clone();
    assert_eq!(detached.activity.id, paused.id);
    assert_eq!(
        detached.cancellation,
        Some(WorkspaceRunCancelReason::Detached)
    );
    assert_eq!(detached.outcome, StudioRunOutcome::Cancelled);
    assert!(!detached.applied);
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert!(runtime.latest_solve_snapshot.is_none() && runtime.latest_failure.is_none());
    assert_eq!(start_flow(&mut app).number, paused.number + 1);
    drain(&mut app);
    let current = current_snapshot(&app);
    assert_ne!(current.result_guard, original.result_guard);
    assert_eq!(
        current.light_text_export().unwrap(),
        original.light_text_export().unwrap()
    );
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 0.6);
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn only_a_successful_reopen_revokes_both_returns_to_the_failed_feed() {
    let dir = PropertyPackageCacheRoot::temporary("failed-feed-reopen").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let mut app = saved_feed_a(&path);
    let ctx = trace_context();
    run(&mut app);
    follow_b_from_step_and_diagnostic(&mut app, &ctx, WIDTH);
    let old = app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .latest_failure
        .unwrap()
        .recovery_action
        .unwrap();
    check_aborted_opens(&mut app, dir.path());
    assert!(old.result_is_current(&app.platform_host.modeling_inputs().workspace));
    open_without_history(&mut app, &path, &ctx);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(1));
    assert!(!old.result_is_current(&app.platform_host.modeling_inputs().workspace));
    run(&mut app);
    assert!(!old.result_is_current(&app.platform_host.modeling_inputs().workspace));
    follow_b_from_step_and_diagnostic(&mut app, &ctx, WIDTH);
    activate(&mut app, &ctx, WIDTH, "← 返回原运行诊断");
    let messages = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert_eq!(
        messages.focus,
        diagnostic_button(&messages, "检查流股组成", false)
    );
    activate(&mut app, &ctx, WIDTH, "← 返回原计算步骤");
    let trace = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    run_selector(&trace, "#2 · 失败");
    assert_eq!(trace.focus, diagnostic_button(&trace, LOCATE_B, false));
}

fn check_revoked_output(
    app: &mut ReadyAppState,
    old: &StudioGuiWindowSolveSnapshotModel,
    path: &Path,
) {
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, old);
    });
    assert!(
        !output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_)))
    );
    app.export_solve_snapshot_to_path(old, path.to_owned());
    assert!(!path.exists());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
}

fn write_higher_flow_copy(path: &Path, other: &Path) {
    // Keep document ID, revision and stream IDs identical across files.
    let mut second = read_project_file(path).unwrap();
    second
        .document
        .flowsheet
        .streams
        .get_mut(&StreamId::new(B))
        .unwrap()
        .total_molar_flow_mol_s = 7.0;
    write_project_file(other, &second).unwrap();
}

#[test]
fn reused_snapshot_ids_do_not_authorize_output_after_reopen_or_switch() {
    let dir = PropertyPackageCacheRoot::temporary("solved-feed-reopen").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let other = dir.path().join("other.rfproj.json");
    let output = dir.path().join("results.txt");
    let mut app = solved_dual_feed(&path);
    let mut previous = current_snapshot(&app);
    check_aborted_opens(&mut app, dir.path());
    assert_eq!(current_snapshot(&app).result_guard, previous.result_guard);

    write_higher_flow_copy(&path, &other);
    let ctx = trace_context();
    for (project, flow) in [(&path, 5.0), (&other, 9.0), (&path, 5.0)] {
        open_without_history(&mut app, project, &ctx);
        check_revoked_output(&mut app, &previous, &output);
        run(&mut app);
        let current = current_snapshot(&app);
        assert_eq!(previous.snapshot_id, current.snapshot_id);
        assert_ne!(previous.result_guard, current.result_guard);
        check_revoked_output(&mut app, &previous, &output);
        let mix = current
            .streams
            .iter()
            .find(|s| s.stream_id == "stream-mix-out")
            .unwrap();
        assert_eq!(mix.total_molar_flow_mol_s, flow);
        assert_latest_stream_fraction(&app, "stream-mix-out", "ethane", 2.0 / flow);
        app.export_solve_snapshot_to_path(&current, output.clone());
        assert_eq!(
            fs::read_to_string(&output).unwrap(),
            current.light_text_export().unwrap()
        );
        fs::remove_file(&output).unwrap();
        previous = current;
    }
}

fn edit_methane_fraction(app: &mut ReadyAppState, text: &str) {
    app.dispatch_ui_command("inspector.focus_stream:stream-feed-b");
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(
            "stream:stream-feed-b:overall_mole_fraction:methane",
        ),
        text,
    );
}

fn assert_pending_methane(app: &ReadyAppState, text: &str) {
    let document = app.platform_host.snapshot().runtime.workspace_document;
    let keys = rf_ui::InputDiscardScope::All.pending_keys(&document.input_edits);
    assert_eq!(document.save_state.pending_input_count, 1);
    assert_eq!(
        app.describe_affected_inputs(&keys),
        [format!("Feed B · 组分 methane 摩尔分数：{text}")]
    );
}

#[test]
fn composition_draft_and_committed_result_survive_cancellation_and_failed_open() {
    let dir = PropertyPackageCacheRoot::temporary("draft-feeds").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let mut app = solved_dual_feed(&path);
    app.locale = StudioShellLocale::ZhCn;
    let saved = fs::read(&path).unwrap();
    let original = current_snapshot(&app);
    let expected = original.light_text_export().unwrap();
    edit_methane_fraction(&mut app, "1e-");
    let edited = app.project_departure_checkpoint();

    let assert_retained = |app: &ReadyAppState, level| {
        assert_eq!(app.project_open.notice.as_ref().unwrap().level, level);
        assert!(app.project_open.pending_confirmation.is_none());
        assert_eq!(app.project_departure_checkpoint(), edited);
        assert_pending_methane(app, "1e-");
        assert_eq!(current_snapshot(app), original);
    };
    pick(&mut app, None);
    assert_retained(&app, ProjectOpenNoticeLevel::Info);
    pick(&mut app, Some(&path));
    let request = app.project_open.pending_confirmation.as_ref().unwrap();
    assert_eq!(request.project_path, path);
    assert_pending_methane(&app, "1e-");
    app.cancel_pending_project_open();
    assert_retained(&app, ProjectOpenNoticeLevel::Info);
    assert_eq!(fs::read(&path).unwrap(), saved);

    // The selected file can become unreadable while the confirmation is open.
    pick(&mut app, Some(&path));
    assert!(app.project_open.pending_confirmation.is_some());
    fs::write(&path, b"{").unwrap();
    app.confirm_pending_project_open();
    assert_retained(&app, ProjectOpenNoticeLevel::Error);
    let notice = app.project_open.notice.as_ref().unwrap();
    assert!(
        notice.detail.contains("project JSON (version probe):"),
        "{}",
        notice.detail
    );
    assert!(!notice.detail.contains("project v3 JSON"));

    app.dispatch_ui_command("run_panel.run_manual");
    assert!(!app.background_busy());
    assert_eq!(current_snapshot(&app), original);
    let ctx = trace_context();
    let copy = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, &original);
    });
    assert!(
        copy.platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(text) if text == &expected))
    );
    let output = dir.path().join("retained.txt");
    app.export_solve_snapshot_to_path(&original, output.clone());
    assert_eq!(fs::read_to_string(output).unwrap(), expected);
    assert_eq!(app.project_departure_checkpoint(), edited);
    assert_eq!(fs::read(path).unwrap(), b"{");
}

#[test]
fn broken_layout_keeps_the_draft_result_and_recent_projects_until_retry_succeeds() {
    let dir = PropertyPackageCacheRoot::temporary("draft-layout-retry").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let other = dir.path().join("other.rfproj.json");
    let mut app = solved_dual_feed(&path);
    app.locale = StudioShellLocale::ZhCn;
    write_higher_flow_copy(&path, &other);
    let layout = studio_layout_path_for_project(&other);
    let stored = rf_store::StoredStudioLayoutFile::new(vec![]).with_canvas_viewport(Some(
        rf_store::StoredStudioCanvasViewport {
            offset_x: 83.0,
            offset_y: -41.0,
        },
    ));
    rf_store::write_studio_layout_file(&layout, &stored).unwrap();
    let valid_layout = fs::read(&layout).unwrap();
    let files = [&path, &other].map(|p| fs::read(p).unwrap());
    let preferences = fs::read(&app.preferences_path).unwrap();
    let initial_recents = std::slice::from_ref(&path);
    assert_eq!(app.project_open.recent_projects, initial_recents);
    let session = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_run_qualification();
    let original = current_snapshot(&app);
    let viewport = app.canvas_initial_viewport_fit;
    edit_methane_fraction(&mut app, "1e-");
    let edited = app.project_departure_checkpoint();

    // Only the layout changes between choosing the valid project and confirming.
    pick(&mut app, Some(&other));
    assert!(app.project_open.pending_confirmation.is_some());
    fs::write(&layout, b"{").unwrap();
    app.confirm_pending_project_open();
    let notice = app.project_open.notice.as_ref().unwrap();
    assert_eq!(notice.level, ProjectOpenNoticeLevel::Error);
    assert_eq!(notice.title, "项目打开失败");
    assert!(notice.detail.contains("当前工作区保持打开。"));
    assert!(
        notice.detail.contains(&layout.display().to_string()),
        "{notice:?}"
    );
    assert!(!notice.detail.contains(&other.display().to_string()));
    assert!(notice.detail.contains("invalid_input"));
    assert!(notice.detail.contains("EOF") && notice.detail.contains("line 1 column 1"));
    assert!(app.project_open.pending_confirmation.is_none());
    assert_eq!(app.project_departure_checkpoint(), edited);
    assert_pending_methane(&app, "1e-");
    assert_eq!(app.canvas_initial_viewport_fit, viewport);
    assert_eq!(current_snapshot(&app), original);
    assert_eq!(app.project_open.recent_projects, initial_recents);
    assert_eq!(app.home_selected_recent_project.as_ref(), Some(&path));
    assert_eq!(fs::read(&app.preferences_path).unwrap(), preferences);
    assert_eq!(fs::read(&layout).unwrap(), b"{");
    assert_eq!([&path, &other].map(|p| fs::read(p).unwrap()), files);

    fs::write(&layout, &valid_layout).unwrap();
    app.confirm_pending_project_open();
    assert_eq!(app.project_departure_checkpoint(), edited);
    pick(&mut app, Some(&other));
    assert!(app.project_open.pending_confirmation.is_some());
    assert_pending_methane(&app, "1e-");
    app.confirm_pending_project_open();
    assert_reopened(&mut app, &other, &session, &trace_context());
    assert_eq!(
        app.canvas_initial_viewport_fit,
        CanvasInitialViewportFitState::restore(egui::vec2(83.0, -41.0))
    );
    assert_eq!(app.home_selected_recent_project.as_ref(), Some(&other));
    assert_eq!(
        app.project_open.recent_projects,
        [other.clone(), path.clone()]
    );
    assert_eq!(
        load_recent_project_paths(&app.preferences_path).unwrap(),
        app.project_open.recent_projects
    );
    let output = dir.path().join("revoked.txt");
    check_revoked_output(&mut app, &original, &output);
    run(&mut app);
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 7.0 / 9.0);
    check_revoked_output(&mut app, &original, &output);
    assert_eq!(fs::read(&layout).unwrap(), valid_layout);
    assert_eq!([&path, &other].map(|p| fs::read(p).unwrap()), files);
}

#[test]
fn unknown_window_area_reports_the_layout_path_when_reopening_in_english() {
    let dir = PropertyPackageCacheRoot::temporary("invalid-window-area").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let mut app = solved_dual_feed(&path);
    app.locale = StudioShellLocale::En;
    let original = current_snapshot(&app);
    let layout = studio_layout_path_for_project(&path);
    let stored =
        rf_store::StoredStudioLayoutFile::new(vec![rf_store::StoredStudioWindowLayoutEntry {
            layout_key: "studio.window.owner.slot-1".into(),
            center_area: "unknown-area".into(),
            panels: vec![],
            stack_groups: vec![],
            region_weights: vec![],
        }]);
    rf_store::write_studio_layout_file(&layout, &stored).unwrap();
    pick(&mut app, Some(&path));
    let notice = app.project_open.notice.as_ref().unwrap();
    assert_eq!(notice.level, ProjectOpenNoticeLevel::Error);
    assert_eq!(notice.title, "Project open failed");
    assert!(
        notice.detail.contains("Current workspace remains open."),
        "{notice:?}"
    );
    assert!(notice.detail.contains(&layout.display().to_string()));
    assert!(notice.detail.contains("unknown-area"));
    assert_eq!(current_snapshot(&app), original);
    assert_eq!(read_studio_layout_file(&layout).unwrap(), stored);
}

#[test]
fn changed_composition_requires_fresh_confirmation_before_same_path_reopen() {
    let dir = PropertyPackageCacheRoot::temporary("draft-reopen").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let output = dir.path().join("revoked.txt");
    let mut app = solved_dual_feed(&path);
    app.locale = StudioShellLocale::ZhCn;
    let saved = fs::read(&path).unwrap();
    let history = app
        .platform_host
        .modeling_inputs()
        .workspace
        .command_history
        .clone();
    assert!(history.can_undo());
    let original = current_snapshot(&app);
    let session = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_run_qualification();
    edit_methane_fraction(&mut app, "1e-");
    pick(&mut app, Some(&path));
    assert_pending_methane(&app, "1e-");

    // Same field and pending count, but the first confirmation covers different text.
    edit_methane_fraction(&mut app, "0.8");
    app.confirm_pending_project_open();
    assert!(app.project_open.pending_confirmation.is_some());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    assert_pending_methane(&app, "0.8");
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .command_history,
        history
    );
    assert_eq!(current_snapshot(&app), original);

    app.confirm_pending_project_open();
    assert!(app.project_open.pending_confirmation.is_none());
    assert_reopened(&mut app, &path, &session, &trace_context());
    check_revoked_output(&mut app, &original, &output);
    assert_eq!(start_flow(&mut app).number, 2);
    drain(&mut app);
    let fresh = current_snapshot(&app);
    assert_ne!(fresh.result_guard, original.result_guard);
    assert_eq!(
        fresh.light_text_export().unwrap(),
        original.light_text_export().unwrap()
    );
    assert_latest_stream_fraction(&app, B, "methane", 1.0);
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 0.6);
    check_revoked_output(&mut app, &original, &output);
    assert_eq!(fs::read(path).unwrap(), saved);
}
