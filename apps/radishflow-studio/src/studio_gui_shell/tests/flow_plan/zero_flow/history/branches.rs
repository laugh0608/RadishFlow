use super::*;
use crate::studio_gui_shell::tests::reconnect_picker::node;
use radishflow_studio::{inspector_draft_commit_command_id, inspector_draft_discard_command_id};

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

fn choose(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    assert!(app.pending_input_action.is_some());
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| app.render_input_action_dialog(ctx),
        )
    };
    frame(vec![]);
    let tree = frame(vec![]).platform_output.accesskit_update.unwrap();
    frame(vec![click(node(&tree, label))]);
    assert!(app.pending_input_action.is_none());
}

#[test]
fn cancelling_or_confirming_redo_does_not_commit_a_pending_feed() {
    for confirm in [false, true] {
        let ctx = egui::Context::default();
        let (mut app, single, failed) = after_undo(&ctx);
        let history = app
            .platform_host
            .modeling_inputs()
            .workspace
            .command_history
            .clone();
        let stop = history.redo_entry().unwrap();
        let field = draft_feed(&mut app, "s-fb", if confirm { "-1" } else { "4" });
        let draft = app.input_checkpoint();
        app.dispatch_ui_command("edit.redo");
        assert_eq!(app.input_checkpoint(), draft);
        assert_eq!(
            app.platform_host
                .modeling_inputs()
                .workspace
                .command_history,
            history
        );
        if confirm {
            choose(&mut app, &ctx, "Discard affected edits and continue");
        } else {
            choose(&mut app, &ctx, "Return to editing");
            assert_eq!(app.input_checkpoint(), draft);
            app.dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(&field));
            check_pending(&mut app, &ctx, 3, &failed, Some(&single));
            assert_eq!(
                app.platform_host
                    .modeling_inputs()
                    .workspace
                    .command_history,
                history
            );
            app.dispatch_ui_command("edit.redo");
        }
        check_pending(&mut app, &ctx, 4, &failed, Some(&single));
        let w = &app.platform_host.modeling_inputs().workspace;
        assert_eq!(w.command_history.current_entry(), Some(stop));
        assert_eq!(
            w.document.flowsheet.streams[&"s-fb".into()].total_molar_flow_mol_s,
            0.0
        );
        assert!(!w.drafts.fields.contains_key(&field));
        solve(&mut app, &ctx);
        let w = &app.platform_host.modeling_inputs().workspace;
        let failure = w.partitioned_failure_evidence().unwrap();
        assert_eq!(
            failure.error.context().diagnostic_code(),
            Some("solver.partitioned.nonpositive_fresh_flow")
        );
        assert!(!failed.is_current_failure(w));
        assert_eq!(w.snapshot_history.len(), 2);
    }
}

// Share the exact r3 session and plan. Independent project opens would
// already reject each other's output solely on the session check.
fn fork_after_undo(source: &ReadyAppState) -> ReadyAppState {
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

#[test]
fn applying_the_draft_replaces_redo_and_same_numbered_snapshots_cannot_cross_outputs() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-branch-output").unwrap();
    let left = egui::Context::default();
    let right = egui::Context::default();
    right.enable_accesskit();
    let (mut one, single, failed) = after_undo(&left);
    let mut both = fork_after_undo(&one);
    for (app, ctx, stream, total, methane) in [
        (&mut one, &left, "s-fb", 4.0, 0.8),
        (&mut both, &right, "s-fa", 7.0, 3.8),
    ] {
        check_pending(app, ctx, 3, &failed, Some(&single));
        let before = app
            .platform_host
            .modeling_inputs()
            .workspace
            .command_history
            .clone();
        let field = draft_feed(app, stream, "4");
        app.dispatch_ui_command("edit.redo");
        choose(app, ctx, "Return to editing");
        app.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(&field));
        check_pending(app, ctx, 4, &failed, Some(&single));
        let w = &app.platform_host.modeling_inputs().workspace;
        assert_eq!(w.command_history.len(), 2);
        assert_ne!(w.command_history.current_entry(), before.redo_entry());
        let changed = w.document.clone();
        app.dispatch_ui_command("edit.redo");
        assert!(app.pending_input_action.is_none());
        assert_eq!(app.platform_host.document(), &changed);
        solve(app, ctx);
        assert_supply(app, total, methane, 3.2);
    }

    let a = one
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    let b = both
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    assert!(a.input.same_session(&b.input));
    assert_eq!(a.plan, b.plan);
    assert!(!a.input.same_input(&b.input));
    let single = current_snapshot(&one);
    let dual = current_snapshot(&both);
    assert_eq!(single.snapshot_id, dual.snapshot_id);
    assert_ne!(single.result_guard, dual.result_guard);
    for (app, ctx, current, other, file) in [
        (&mut one, &left, &single, &dual, "single.txt"),
        (&mut both, &right, &dual, &single, "both.txt"),
    ] {
        assert_eq!((current.document_revision, current.sequence), (4, 3));
        let path = temp.path().join(file);
        reject_previous_output(app, ctx, other, &path);
        let expected = current.light_text_export().unwrap();
        assert_ne!(other.light_text_export().unwrap(), expected);
        let [copy, export] = output_buttons(app, ctx, true);
        let output = result_output_frame(app, ctx, vec![click(copy)]);
        assert_eq!(copied_text(&output), [expected.as_str()]);
        app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.clone())));
        result_output_frame(app, ctx, vec![click(export)]);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}
