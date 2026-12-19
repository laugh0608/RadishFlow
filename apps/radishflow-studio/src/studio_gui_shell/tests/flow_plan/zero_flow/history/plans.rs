use super::*;
use crate::studio_gui_shell::tests::flow_plan::readiness::{edit_budget, plan_action};

fn baseline(ctx: &egui::Context) -> (ReadyAppState, Snapshot) {
    let (mut app, _, _) = after_undo(ctx);
    set_feed(&mut app, "s-fb", 4.0);
    solve(&mut app, ctx);
    assert_supply(&app, 4.0, 0.8, 3.2);
    let current = current_snapshot(&app);
    assert_eq!((current.document_revision, current.sequence), (4, 3));
    (app, current)
}

fn check_plan_change(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    revision: u64,
    budget: usize,
    previous: &Snapshot,
) {
    let w = &app.platform_host.modeling_inputs().workspace;
    let FlowPlanConfiguration::Partitioned(options) = w.flow_plan.current() else {
        panic!("expected partitioned plan");
    };
    assert_eq!(w.document.revision, 4);
    assert_eq!(w.flow_plan.revision(), revision);
    assert_eq!(w.flow_plan.is_dirty(), budget != 500);
    assert_eq!(options.max_iteration_evaluations, budget);
    assert!(w.flow_plan.draft().is_none());
    assert_eq!(w.solve_session.status, RunStatus::Dirty);
    assert!(w.partitioned_failure_evidence().is_none());
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert!(runtime.latest_failure.is_none());
    assert!(runtime.latest_solve_snapshot.is_none());
    let stale = runtime.stale_solve_snapshot.unwrap();
    assert_eq!(stale.snapshot_id, previous.snapshot_id);
    assert_eq!(
        (
            stale.current_document_revision,
            stale.snapshot_document_revision
        ),
        (4, 4)
    );
    let review = runtime.result_review;
    assert_eq!(review.status, ResultStatus::Stale);
    assert_eq!(review.unavailable, Some(FlowResultUnavailable::PlanChanged));
    assert_eq!(review.origin, previous.origin);
    assert!(review.guard.is_none());
    output_buttons(app, ctx, false);
}

#[test]
fn restoring_the_saved_budget_needs_a_new_run_even_when_the_input_and_snapshot_names_match() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-plan-output").unwrap();
    let left = egui::Context::default();
    let right = egui::Context::default();
    right.enable_accesskit();
    let (mut limited, initial) = baseline(&left);
    let mut accepted = fork_workspace(&limited);
    let document = limited.platform_host.document().clone();
    for (app, ctx, budget) in [(&mut limited, &left, 47), (&mut accepted, &right, 48)] {
        let original = app
            .platform_host
            .modeling_inputs()
            .workspace
            .flow_execution_qualification();
        edit_budget(app, &budget.to_string());
        assert_eq!(current_snapshot(app).result_guard, initial.result_guard);
        click_text(app, ctx, "Apply plan", 0);
        check_plan_change(app, ctx, 1, budget, &initial);
        let now = app
            .platform_host
            .modeling_inputs()
            .workspace
            .flow_execution_qualification();
        assert!(original.input.same_input(&now.input));
        assert_ne!(original.plan, now.plan);
        reject_previous_output(app, ctx, &initial, &temp.path().join("stale.txt"));
        solve(app, ctx);
    }
    let runtime = limited.platform_host.snapshot().window_model().runtime;
    assert_eq!(runtime.result_review.status, ResultStatus::Failed);
    let failed = runtime.result_review.guard.unwrap();
    let w = &limited.platform_host.modeling_inputs().workspace;
    assert!(failed.is_current_failure(w));
    assert_eq!(
        w.partitioned_failure_evidence().unwrap().kind,
        PartitionedFailureKind::IterationLimit
    );
    assert!(runtime.latest_solve_snapshot.is_none());
    output_buttons(&mut limited, &left, false);
    let trial = current_snapshot(&accepted);
    assert_eq!(trial.sequence, 4);
    click_text(&mut limited, &left, "Restore saved", 0);
    check_plan_change(&mut limited, &left, 2, 500, &initial);
    assert!(!failed.is_current_failure(&limited.platform_host.modeling_inputs().workspace));
    reject_previous_output(
        &mut limited,
        &left,
        &initial,
        &temp.path().join("restored.txt"),
    );
    solve(&mut limited, &left);

    // The 47-iteration failure did not consume a sequence. Its recovery
    // under the saved plan and the 48-iteration success both produced #4.
    let restored = current_snapshot(&limited);
    assert_eq!(restored.snapshot_id, trial.snapshot_id);
    assert_eq!(current(&limited).streams, current(&accepted).streams);
    let a = limited
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    let b = accepted
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    assert!(a.input.same_input(&b.input));
    assert_ne!(a.plan, b.plan);
    for (app, ctx, own, other, file) in [
        (&mut limited, &left, &restored, &trial, "restored.txt"),
        (&mut accepted, &right, &trial, &restored, "trial.txt"),
    ] {
        assert_eq!(app.platform_host.document(), &document);
        let path = temp.path().join(file);
        reject_previous_output(app, ctx, other, &path);
        reject_previous_output(app, ctx, &initial, &path);
        check_current_output(app, ctx, own, &path);
    }

    click_text(&mut accepted, &right, "Restore saved", 0);
    check_plan_change(&mut accepted, &right, 2, 500, &trial);
    reject_previous_output(
        &mut accepted,
        &right,
        &trial,
        &temp.path().join("renewed.txt"),
    );
    solve(&mut accepted, &right);
    let renewed = current_snapshot(&accepted);
    assert_eq!(renewed.sequence, 5);
    check_current_output(
        &mut accepted,
        &right,
        &renewed,
        &temp.path().join("renewed.txt"),
    );
}

#[test]
fn delayed_overwrite_cannot_cross_a_plan_round_trip_and_a_fresh_export_still_works() {
    let temp = PropertyPackageCacheRoot::temporary("recycle-plan-overwrite").unwrap();
    let path = temp.path().join("result.txt");
    fs::write(&path, "preserve").unwrap();
    let ctx = egui::Context::default();
    let (mut app, _) = baseline(&ctx);
    edit_budget(&mut app, "48");
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    let old = current_snapshot(&app);
    let state = app.platform_host.modeling_inputs().clone();
    app.export_solve_snapshot_to_path(&old, path.clone());
    assert!(app.export_overwrite_pending());

    // Simulate plan updates delivered while confirmation is outstanding.
    // Do not send pointer events through a modal dialog.
    for command in [FlowPlanCommand::Undo, FlowPlanCommand::Redo] {
        plan_action(&mut app, command);
    }
    let w = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(w.document, state.workspace.document);
    assert_eq!(w.command_history, state.workspace.command_history);
    assert_eq!(w.flow_plan.current(), state.workspace.flow_plan.current());
    assert_ne!(
        w.flow_plan.generation(),
        state.workspace.flow_plan.generation()
    );
    assert!(app.export_overwrite_pending());
    app.confirm_result_export();
    assert!(!app.export_overwrite_pending());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    assert_eq!(fs::read(&path).unwrap(), b"preserve");
    check_plan_change(&mut app, &ctx, 3, 48, &old);
    solve(&mut app, &ctx);
    let new = current_snapshot(&app);
    assert_eq!(new.sequence, old.sequence + 1);
    app.export_solve_snapshot_to_path(&old, path.clone());
    assert!(!app.export_overwrite_pending());
    assert_eq!(fs::read(&path).unwrap(), b"preserve");
    app.export_solve_snapshot_to_path(&new, path.clone());
    assert!(app.export_overwrite_pending());
    app.confirm_result_export();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        new.light_text_export().unwrap()
    );
}

#[test]
fn an_unapplied_budget_preserves_the_result_but_redo_does_not_restore_a_failure() {
    let ctx = egui::Context::default();
    let (mut app, old) = baseline(&ctx);
    let original = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    edit_budget(&mut app, "0");
    click_text(&mut app, &ctx, "Apply plan", 0);
    let w = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(w.flow_execution_qualification(), original);
    assert_eq!(
        w.flow_plan.draft().unwrap().numbers()[&FlowPlanNumericField::IterationBudget].raw,
        "0"
    );
    let [copy, _] = output_buttons(&mut app, &ctx, true);
    let copied = result_output_frame(&mut app, &ctx, vec![click(copy)]);
    assert_eq!(
        copied_text(&copied),
        [old.light_text_export().unwrap().as_str()]
    );
    click_text(&mut app, &ctx, "Discard draft", 0);
    click_text(&mut app, &ctx, "Restore saved", 0);
    assert_eq!(current_snapshot(&app).result_guard, old.result_guard);
    edit_budget(&mut app, "47");
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    let first = app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .result_review;
    let guard = first.guard.unwrap();
    assert!(guard.is_current_failure(&app.platform_host.modeling_inputs().workspace));
    for (label, revision, budget) in [("Undo plan", 2, 500), ("Redo plan", 3, 47)] {
        click_text(&mut app, &ctx, label, 0);
        check_plan_change(&mut app, &ctx, revision, budget, &old);
        assert!(!guard.is_current_failure(&app.platform_host.modeling_inputs().workspace));
    }
    solve(&mut app, &ctx);
    let second = app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .result_review;
    let w = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(
        w.partitioned_failure_evidence().unwrap().kind,
        PartitionedFailureKind::IterationLimit
    );
    assert!(second.guard.unwrap().is_current_failure(w));
    assert!(!guard.is_current_failure(w));
    assert_ne!(first.origin, second.origin);
    assert_eq!(w.snapshot_history.len(), 3);
    output_buttons(&mut app, &ctx, false);
}
