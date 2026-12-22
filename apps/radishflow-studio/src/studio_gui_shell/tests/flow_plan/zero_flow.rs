use super::*;
use rf_solver::partitioned::{PartitionedFailureKind, ZeroFlowCompositionRule};
use rf_ui::result_query::ResultStatus;

mod history;

fn draft_feed(app: &mut ReadyAppState, stream: &str, text: &str) -> String {
    app.dispatch_ui_command(format!("inspector.focus_stream:{stream}"));
    let field = format!("stream:{stream}:total_molar_flow_mol_s");
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(&field),
        text.to_owned(),
    );
    field
}

fn set_feed(app: &mut ReadyAppState, stream: &str, flow: f64) {
    let field = draft_feed(app, stream, &flow.to_string());
    app.dispatch_inspector_field_draft_commit(
        radishflow_studio::inspector_draft_commit_command_id(&field),
    );
    assert_eq!(
        app.platform_host.document().flowsheet.streams[&stream.into()].total_molar_flow_mol_s,
        flow
    );
}

#[test]
fn zero_recycle_preserves_the_tear_and_uses_the_evaluated_fresh_composition() {
    let mut app = app();
    let ctx = egui::Context::default();
    let plan = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
    let FlowPlanConfiguration::Partitioned(options) = &plan else {
        unreachable!()
    };
    write_fraction(&mut app, "splitter-1", 0.0);
    let inputs = app.platform_host.document().clone();
    solve(&mut app, &ctx);
    assert_eq!(app.platform_host.document(), &inputs);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current(),
        &plan
    );
    let result = current(&app);
    assert_eq!(result.streams.len(), 7);
    let report = result.blocks[3].recycle.as_ref().unwrap();
    assert_eq!(report.tear, options.tears[0]);
    assert_eq!(
        (
            report.iteration_evaluations,
            report.verification_evaluations
        ),
        (1, 1)
    );
    assert_eq!(
        report.zero_flow_composition_rule,
        ZeroFlowCompositionRule::EvaluatedFreshBoundary("s-fresh".into())
    );
    let fresh = &result.streams[&"s-fresh".into()].overall_mole_fractions;
    for stream in [
        &report.assumed,
        &report.returned,
        &result.streams[&report.tear.stream_id],
    ] {
        assert_eq!(stream.total_molar_flow_mol_s, 0.0);
        assert_eq!(&stream.overall_mole_fractions, fresh);
    }
    assert!((fresh[&"methane".into()] - 0.44).abs() < 1e-12);
    assert!((fresh[&"ethane".into()] - 0.56).abs() < 1e-12);
    assert_eq!(
        result.streams[&"s-product".into()].total_molar_flow_mol_s,
        5.0
    );
    for (locale, label) in [
        (
            StudioShellLocale::ZhCn,
            "零流试值组成取自本次新鲜进料 s-fresh",
        ),
        (
            StudioShellLocale::En,
            "Zero-flow trial composition comes from evaluated fresh feed s-fresh",
        ),
    ] {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        for expected in [label, "methane 0.44 mol/mol", "ethane 0.56 mol/mol"] {
            assert!(text.contains(expected), "{text}");
        }
    }
}

#[test]
fn either_feed_can_supply_the_loop_and_no_feed_fails_before_local_evaluation() {
    let mut app = app();
    let ctx = egui::Context::default();
    set_feed(&mut app, "s-fa", 0.0);
    solve(&mut app, &ctx);
    assert_supply(&app, 3.0, 0.6, 2.4);
    assert!(
        !frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Zero-flow trial")
    );

    set_feed(&mut app, "s-fb", 0.0);
    solve(&mut app, &ctx);
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(runtime.result_review.status, ResultStatus::Failed);
    assert!(runtime.latest_solve_snapshot.is_none());
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let failure = workspace.partitioned_failure_evidence().unwrap();
    assert_eq!(failure.kind, PartitionedFailureKind::Initialization);
    assert_eq!(
        failure.error.context().diagnostic_code(),
        Some("solver.partitioned.nonpositive_fresh_flow")
    );
    assert_eq!(failure.costs.local_unit_calls, 0);
    assert_eq!(failure.costs.iteration_evaluations, 0);
    assert_eq!(failure.costs.verification_evaluations, 0);
    for (locale, reason) in [
        (StudioShellLocale::ZhCn, "新鲜进料总流量必须为有限正值"),
        (
            StudioShellLocale::En,
            "Total fresh feed must be finite and positive",
        ),
    ] {
        app.locale = locale;
        assert!(frame(&mut app, &ctx, 400.0).join("\n").contains(reason));
    }

    set_feed(&mut app, "s-fa", 2.0);
    solve(&mut app, &ctx);
    assert_supply(&app, 2.0, 1.6, 0.4);
    assert!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .partitioned_failure_evidence()
            .is_none()
    );
    set_feed(&mut app, "s-fb", 3.0);
    solve(&mut app, &ctx);
    assert_supply(&app, 5.0, 2.2, 2.8);
}
