use super::*;
use crate::studio_gui_shell::tests::result_export::current_snapshot;
use radishflow_studio::{PropertyPackageCacheRoot, StudioGuiWindowSolveSnapshotModel};
use std::path::Path;

const WIDTH: f32 = 400.;

fn saved_feed_a(path: &Path) -> ReadyAppState {
    write_project_file(path, &incomplete_dual_feed()).unwrap();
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
    add_zero(&mut app, A, "methane");
    assert!(!app.save_project());
    assert!(app.confirm_format_upgrade());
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
    let new = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_run_qualification();
    assert_eq!(old.document_id(), new.document_id());
    assert_eq!(old.revision(), new.revision());
    assert!(!old.same_session(&new));
    assert_eq!(
        app.platform_host.document().flowsheet,
        read_project_file(path).unwrap().document.flowsheet
    );
    assert!(app.flow_path.selected().is_none());
    assert!(app.run_diagnostic_navigation.is_none());
    assert!(!app.at_execution_trace_target());
    let runtime = app.platform_host.snapshot().window_model().runtime;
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

#[test]
fn reused_snapshot_ids_do_not_authorize_output_after_reopen_or_switch() {
    let dir = PropertyPackageCacheRoot::temporary("solved-feed-reopen").unwrap();
    let path = dir.path().join("dual.rfproj.json");
    let other = dir.path().join("other.rfproj.json");
    let output = dir.path().join("results.txt");
    let mut app = saved_feed_a(&path);
    add_zero(&mut app, B, "ethane");
    assert!(app.save_project());
    run(&mut app);
    let mut previous = current_snapshot(&app);
    check_aborted_opens(&mut app, dir.path());
    assert_eq!(current_snapshot(&app).result_guard, previous.result_guard);

    // Keep document ID, revision, stream IDs and snapshot sequence identical across files.
    let mut second = read_project_file(&path).unwrap();
    second
        .document
        .flowsheet
        .streams
        .get_mut(&StreamId::new(B))
        .unwrap()
        .total_molar_flow_mol_s = 7.0;
    write_project_file(&other, &second).unwrap();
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
