use super::*;
use crate::studio_gui_shell::tests::{
    reconnect_picker::click,
    result_export::{current_snapshot, result_output_frame},
};
use egui::accesskit::{NodeId, Role};
use radishflow_studio::{
    FlowResultGuard, PropertyPackageCacheRoot, StudioGuiWindowSolveSnapshotModel as Snapshot,
};
use rf_ui::{RunStatus, SimulationMode, result_query::FlowResultUnavailable};

mod branches;
mod plans;

fn after_undo(ctx: &egui::Context) -> (ReadyAppState, Snapshot, FlowResultGuard) {
    let mut app = app();
    ctx.enable_accesskit();
    solve(&mut app, ctx);
    set_feed(&mut app, "s-fa", 0.0);
    solve(&mut app, ctx);
    let single = current_snapshot(&app);
    set_feed(&mut app, "s-fb", 0.0);
    let failed = stopped(&mut app, ctx);
    app.dispatch_ui_command("edit.undo");
    check_pending(&mut app, ctx, 3, &failed, Some(&single));
    (app, single, failed)
}

// Share the exact session and plan. Independent project opens would
// already reject each other's output solely on the session check.
fn fork_workspace(source: &ReadyAppState) -> ReadyAppState {
    assert!(!source.background_busy());
    let config = StudioRuntimeConfig {
        project_path: source.current_project_path().unwrap().to_owned(),
        ..synced_workspace_config()
    };
    let inputs = source.platform_host.modeling_inputs();
    let host = StudioGuiPlatformHost::from_project_app(&config, inputs.clone()).unwrap();
    let mut fork = app();
    fork.replace_background_host(host);
    fork.dispatch_event(StudioGuiEvent::OpenWindowRequested);
    let other = &fork.platform_host.modeling_inputs().workspace;
    assert_eq!(
        inputs.workspace.flow_execution_qualification(),
        other.flow_execution_qualification()
    );
    assert_eq!(inputs.workspace.command_history, other.command_history);
    fork
}

fn output_buttons(app: &mut ReadyAppState, ctx: &egui::Context, enabled: bool) -> [NodeId; 2] {
    let frame = result_output_frame(app, ctx, vec![]);
    let tree = frame.platform_output.accesskit_update.unwrap();
    ["Copy current results", "Export current results..."].map(|label| {
        let (id, button) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some(label))
            .unwrap_or_else(|| panic!("missing {label}"));
        assert_eq!(button.is_disabled(), !enabled, "{label}");
        *id
    })
}

fn copied_text(frame: &egui::FullOutput) -> Vec<&str> {
    frame
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn check_current_output(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    snapshot: &Snapshot,
    path: &std::path::Path,
) {
    let expected = snapshot.light_text_export().unwrap();
    let [copy, export] = output_buttons(app, ctx, true);
    let output = result_output_frame(app, ctx, vec![click(copy)]);
    assert_eq!(copied_text(&output), [expected.as_str()]);
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.to_owned())));
    result_output_frame(app, ctx, vec![click(export)]);
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
}

fn reject_previous_output(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    old: &Snapshot,
    path: &std::path::Path,
) {
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(!old.result_guard.as_ref().unwrap().is_current(workspace));
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, old);
    });
    assert!(copied_text(&output).is_empty());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    app.export_solve_snapshot_to_path(old, path.to_owned());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    assert!(!path.exists());
    assert!(!app.export_overwrite_pending());
}

fn stopped(app: &mut ReadyAppState, ctx: &egui::Context) -> FlowResultGuard {
    solve(app, ctx);
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(runtime.result_review.status, ResultStatus::Failed);
    assert!(runtime.latest_solve_snapshot.is_none());
    let detail = runtime.latest_failure.unwrap().diagnostic_detail.unwrap();
    assert_eq!(detail.document_revision, 2);
    assert_eq!(
        detail.primary_code.as_deref(),
        Some("solver.partitioned.nonpositive_fresh_flow")
    );
    let guard = runtime.result_review.guard.unwrap();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(guard.is_current_failure(workspace));
    assert!(workspace.partitioned_failure_evidence().is_some());
    output_buttons(app, ctx, false);
    guard
}

fn check_pending(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    revision: u64,
    failed: &FlowResultGuard,
    previous: Option<&Snapshot>,
) {
    assert!(!app.background_busy());
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.solve_session.observed_revision, revision);
    assert_eq!(workspace.solve_session.mode, SimulationMode::Hold);
    assert_eq!(workspace.solve_session.status, RunStatus::Dirty);
    assert!(workspace.solve_session.latest_diagnostic.is_none());
    assert!(!failed.is_current_failure(workspace));
    assert!(workspace.partitioned_failure_evidence().is_none());
    assert!(workspace.command_history.can_undo());
    assert_eq!(workspace.command_history.can_redo(), revision == 3);
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert!(runtime.latest_failure.is_none());
    assert!(runtime.latest_solve_snapshot.is_none());
    let review = runtime.result_review;
    assert!(review.guard.is_none());
    if let Some(old) = previous {
        assert_eq!(review.status, ResultStatus::Stale);
        assert_eq!(
            review.unavailable,
            Some(FlowResultUnavailable::InputChanged)
        );
        assert_eq!(review.origin, old.origin);
        let stale = runtime.stale_solve_snapshot.unwrap();
        assert_eq!(stale.snapshot_id, old.snapshot_id);
        assert_eq!(stale.sequence, old.sequence);
        assert_eq!(stale.snapshot_document_revision, old.document_revision);
        assert_eq!(stale.current_document_revision, revision);
    } else {
        assert_eq!(review.status, ResultStatus::Missing);
        assert_eq!(review.unavailable, Some(FlowResultUnavailable::NoResult));
        assert!(review.origin.is_none());
        assert!(runtime.stale_solve_snapshot.is_none());
    }
    output_buttons(app, ctx, false);
}

#[test]
fn undo_and_redo_after_all_feeds_stop_require_a_new_result_for_copy_and_export() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-history").unwrap();
    let path = temp.path().join("restored.txt");
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    solve(&mut app, &ctx);
    set_feed(&mut app, "s-fa", 0.0);
    solve(&mut app, &ctx);
    assert_supply(&app, 3.0, 0.6, 2.4);
    let single = current_snapshot(&app);
    output_buttons(&mut app, &ctx, true);
    set_feed(&mut app, "s-fb", 0.0);
    let failed = stopped(&mut app, &ctx);
    reject_previous_output(&mut app, &ctx, &single, &path);

    for (command, rev, feed) in [("edit.undo", 3, 3.0), ("edit.redo", 4, 0.0)] {
        app.dispatch_ui_command(command);
        assert_eq!(
            app.platform_host.document().flowsheet.streams[&"s-fb".into()].total_molar_flow_mol_s,
            feed
        );
        check_pending(&mut app, &ctx, rev, &failed, Some(&single));
        reject_previous_output(&mut app, &ctx, &single, &path);
    }
    set_feed(&mut app, "s-fa", 4.0);
    check_pending(&mut app, &ctx, 5, &failed, Some(&single));
    reject_previous_output(&mut app, &ctx, &single, &path);
    solve(&mut app, &ctx);
    assert_supply(&app, 4.0, 3.2, 0.8);
    let restored = current_snapshot(&app);
    assert_eq!((restored.document_revision, restored.sequence), (5, 3));
    assert!(!failed.is_current_failure(&app.platform_host.modeling_inputs().workspace));
    reject_previous_output(&mut app, &ctx, &single, &path);

    check_current_output(&mut app, &ctx, &restored, &path);
}

#[test]
fn undo_after_the_first_solve_fails_has_no_successful_origin_to_restore() {
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    set_feed(&mut app, "s-fb", 0.0);
    set_feed(&mut app, "s-fa", 0.0);
    let failed = stopped(&mut app, &ctx);
    app.dispatch_ui_command("edit.undo");
    check_pending(&mut app, &ctx, 3, &failed, None);
    app.dispatch_ui_command("edit.redo");
    check_pending(&mut app, &ctx, 4, &failed, None);
    set_feed(&mut app, "s-fb", 4.0);
    check_pending(&mut app, &ctx, 5, &failed, None);
    solve(&mut app, &ctx);
    assert_supply(&app, 4.0, 0.8, 3.2);
    let restored = current_snapshot(&app);
    assert_eq!((restored.document_revision, restored.sequence), (5, 1));
    output_buttons(&mut app, &ctx, true);
}

#[test]
fn identical_streams_after_undo_do_not_reactivate_old_buttons_or_snapshots() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-undo-buttons").unwrap();
    let path = temp.path().join("recomputed.txt");
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    set_feed(&mut app, "s-fb", 0.0);
    solve(&mut app, &ctx);
    let single = current_snapshot(&app);
    let old_buttons = output_buttons(&mut app, &ctx, true);

    set_feed(&mut app, "s-fa", 0.0);
    let failed = stopped(&mut app, &ctx);
    app.dispatch_ui_command("edit.undo");
    check_pending(&mut app, &ctx, 3, &failed, Some(&single));
    solve(&mut app, &ctx);
    assert_supply(&app, 2.0, 1.6, 0.4);
    let recomputed = current_snapshot(&app);
    assert_eq!((recomputed.document_revision, recomputed.sequence), (3, 2));
    assert_eq!(
        single.partitioned.as_ref().unwrap().result.streams,
        recomputed.partitioned.as_ref().unwrap().result.streams
    );
    reject_previous_output(&mut app, &ctx, &single, &path);

    let buttons = output_buttons(&mut app, &ctx, true);
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.clone())));
    for (old, current) in old_buttons.into_iter().zip(buttons) {
        assert_ne!(old, current);
        let output = result_output_frame(&mut app, &ctx, vec![click(old)]);
        assert!(copied_text(&output).is_empty());
        assert!(!path.exists());
    }
    result_output_frame(&mut app, &ctx, vec![click(buttons[1])]);
    let expected = recomputed.light_text_export().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);

    app.dispatch_ui_command("edit.redo");
    check_pending(&mut app, &ctx, 4, &failed, Some(&recomputed));
    app.export_solve_snapshot_to_path(&recomputed, path.clone());
    assert!(!app.export_overwrite_pending());
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
}
