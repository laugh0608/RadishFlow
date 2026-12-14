use super::*;
use rf_solver::partitioned::PartitionedFailureKind;

const FIRST: &str = "A cycle remains after cutting s-recycle";
const SECOND: &str = "A cycle remains after cutting s-recycle-2";
const MEMBERS: &str = "Original block members  mixer-2, mixer-3, splitter-1, splitter-2";
const SERIAL_HINT: &str = "For serial recycle, check the one-way flow between blocks";
const RAW: &str = "configured tear does not remove all cyclic dependencies";

fn reconnect_inputs(
    app: &mut ReadyAppState,
    fresh: MaterialPortTarget,
    product: MaterialPortTarget,
) {
    for stream in ["s-fresh", "s-product-2"] {
        edit_connection(
            app,
            FlowAction::DisconnectStream {
                stream: stream.into(),
                direction: None,
            },
        );
    }
    connect_exact(app, "s-fresh", port("mixer-1", "outlet"), fresh);
    connect_exact(app, "s-product-2", port("splitter-2", "outlet_b"), product);
}

fn interweave(app: &mut ReadyAppState, ctx: &egui::Context, remove: usize) {
    // The second splitter now feeds the first recycle mixer. One cut cannot open both loops.
    reconnect_inputs(app, port("heater-1", "inlet"), port("mixer-2", "inlet_a"));
    click_text(app, ctx, "Remove binding", remove);
    click_text(app, ctx, "Apply plan", 0);
}

#[test]
fn original_block_and_applied_cut_are_distinct_from_the_remaining_cycle() {
    let mut app = serial_app();
    let ctx = large_text_context();
    interweave(&mut app, &ctx, 1);
    let labels = [
        (
            StudioShellLocale::ZhCn,
            [
                "切开 s-recycle 后仍有循环依赖",
                "原循环块成员  mixer-2、mixer-3、splitter-1、splitter-2",
                "源端口  splitter-1.outlet_a",
                "汇端口  mixer-2.inlet_b",
                "若要串联回流，先核对块间的单向连接",
            ],
        ),
        (
            StudioShellLocale::En,
            [
                FIRST,
                MEMBERS,
                "Source port  splitter-1.outlet_a",
                "Sink port  mixer-2.inlet_b",
                SERIAL_HINT,
            ],
        ),
    ];
    for (locale, rows) in labels {
        app.locale = locale;
        assert_readiness_rows(&mut app, &ctx, &rows);
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(!text.contains(RAW) && !text.contains("s-recycle-2"));
    }

    solve(&mut app, &ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let failure = workspace.partitioned_failure_evidence().unwrap();
    let context = failure.error.context();
    assert_eq!(failure.kind, PartitionedFailureKind::Assembly);
    assert_eq!(failure.costs.local_unit_calls, 0);
    assert_eq!(
        context.diagnostic_code(),
        Some("solver.partitioned.remaining_cycle")
    );
    assert_eq!(context.related_stream_ids(), &["s-recycle".into()]);
    assert_eq!(
        context.related_unit_ids(),
        &[
            "mixer-2".into(),
            "mixer-3".into(),
            "splitter-1".into(),
            "splitter-2".into()
        ]
    );
    // Ports in the applied-plan panel are checked against the binding and the live graph.
    assert!(context.related_port_targets().is_empty());
    for (locale, rows) in labels {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(&format!("Failed · {}", rows[0])), "{text}");
        assert!(!text.contains(RAW) && !text.contains("s-recycle-2"));
        for row in rows {
            assert!(text.contains(row), "{row}");
        }
    }
}

#[test]
fn switching_the_cut_in_a_draft_does_not_relabel_the_applied_failure() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    interweave(&mut app, &ctx, 0);
    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(&mut app, &ctx, RETURN);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    for expected in [
        SECOND,
        MEMBERS,
        "Source port  splitter-2.outlet_a",
        "Sink port  mixer-3.inlet_b",
        SERIAL_HINT,
        "Plan revision 1",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    for unexpected in [
        "Source port  splitter-1.",
        "Sink port  mixer-2.",
        "The draft contains a binding",
        "select the return stream for this block",
        "Remove binding for",
        "Topology and bindings ready",
    ] {
        assert!(!text.contains(unexpected), "{unexpected}\n{text}");
    }
    apply_draft_by_keyboard(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(FIRST) && !text.contains(SECOND) && !text.contains("Failed ·"));
    assert!(text.contains("Plan revision 2") && text.contains("Sink port  mixer-2.inlet_b"));
    edit_budget(&mut app, "-");
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(FIRST) && !text.contains(SERIAL_HINT));
    edit_draft(&mut app, FlowPlanConfiguration::Acyclic);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(FIRST) && !text.contains(SERIAL_HINT));
}

#[test]
fn two_bindings_cannot_repair_one_interwoven_block() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    interweave(&mut app, &ctx, 1);
    select_tear(&mut app, &ctx, RETURN_2);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(FIRST) && text.contains(SERIAL_HINT));
    assert!(!text.contains("The draft contains a binding") && !text.contains("Remove binding for"));
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Failed · Only one tear stream per cyclic block"));
    assert!(!text.contains(MEMBERS) && !text.contains(SERIAL_HINT));
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(
        workspace
            .partitioned_failure_evidence()
            .unwrap()
            .error
            .context()
            .diagnostic_code(),
        Some("solver.partitioned.multiple_tears")
    );

    click_text(&mut app, &ctx, "Undo plan", 0);
    assert!(frame(&mut app, &ctx, 400.0).join("\n").contains(FIRST));
    click_text(&mut app, &ctx, "Redo plan", 0);
    reconnect_inputs(
        &mut app,
        port("mixer-2", "inlet_a"),
        port("heater-1", "inlet"),
    );
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Topology and bindings ready") && !text.contains("Failed ·"));
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams.len(), 10);
}

#[test]
fn a_forward_cut_in_an_interwoven_block_still_leaves_a_cycle() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    interweave(&mut app, &ctx, 1);
    replace_tear(&mut app, &ctx, 0, FORWARD);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 900.0).join("\n");
    for label in [
        "Failed · A cycle remains after cutting s-circulation",
        MEMBERS,
        "Source port  mixer-2.outlet",
        "Sink port  splitter-1.inlet",
    ] {
        assert!(text.contains(label), "{label}\n{text}");
    }
    assert!(!text.contains("Unsupported tear direction") && !text.contains("Remove binding for"));
}

#[test]
fn moving_the_return_inlet_requires_a_matching_binding_before_showing_the_cut_again() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    interweave(&mut app, &ctx, 1);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(FIRST) && text.contains("Sink port  mixer-2.inlet_b"));

    // Swap the two inlets without changing the original block or either stream ID.
    let a = port("mixer-2", "inlet_a");
    let b = port("mixer-2", "inlet_b");
    edit_connection(&mut app, FlowAction::Disconnect(b.clone()));
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(!text.contains(FIRST) && !text.contains("Sink port  ") && !text.contains("Failed ·"));
    edit_connection(&mut app, FlowAction::Disconnect(a.clone()));
    connect_exact(&mut app, "s-recycle", port("splitter-1", "outlet_a"), a);
    connect_exact(&mut app, "s-product-2", port("splitter-2", "outlet_b"), b);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("configured tear source/sink binding differs"));
    assert!(!text.contains(MEMBERS) && !text.contains(SERIAL_HINT) && !text.contains(FIRST));

    replace_tear(
        &mut app,
        &ctx,
        0,
        "s-recycle: splitter-1.outlet_a → mixer-2.inlet_a",
    );
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(&format!("Failed · {FIRST}")) && text.contains(MEMBERS));
    assert!(
        text.contains("Sink port  mixer-2.inlet_a") && !text.contains("Sink port  mixer-2.inlet_b")
    );
}

#[test]
fn reopening_and_restoring_serial_connections_requires_a_new_solve_with_both_bindings() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("remaining-cycle").unwrap();
    let path = temp.path().join("cycle.rfproj.json");
    let mut app = serial_app();
    let ctx = egui::Context::default();
    solve(&mut app, &ctx);
    let reference = current(&app).clone();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let serial = workspace.document.flowsheet.clone();
    let original = workspace.flow_plan.current().clone();
    interweave(&mut app, &ctx, 1);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document.revision, 4);
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Stale { .. }
    ));
    let crossed = workspace.document.flowsheet.clone();
    assert!(app.request_save_project_as(path.clone(), false));
    let bytes = fs::read(&path).unwrap();

    let mut reopened = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    reopened.locale = StudioShellLocale::En;
    reopened.enable_background_runs();
    let ctx = egui::Context::default();
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document.flowsheet, crossed);
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    assert!(frame(&mut reopened, &ctx, 400.0).join("\n").contains(FIRST));
    select_tear(&mut reopened, &ctx, RETURN_2);
    solve(&mut reopened, &ctx);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains(&format!("Failed · {FIRST}")) && text.contains(SERIAL_HINT));
    assert!(reopened.save_project());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    click_text(&mut reopened, &ctx, "Discard draft", 0);
    reconnect_inputs(
        &mut reopened,
        port("mixer-2", "inlet_a"),
        port("heater-1", "inlet"),
    );
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains("Missing tear stream binding for cyclic block (mixer-3, splitter-2)"));
    assert!(!text.contains(FIRST) && !text.contains(SERIAL_HINT) && !text.contains("Failed ·"));
    assert!(text.contains("Plan revision 0"));
    select_tear(&mut reopened, &ctx, RETURN_2);
    apply_draft_by_keyboard(&mut reopened, &ctx);
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document.flowsheet, serial);
    assert_eq!(workspace.document.revision, 8);
    assert_eq!(workspace.flow_plan.current(), &original);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert!(workspace.partitioned_failure_evidence().is_none());
    assert!(!matches!(
        workspace.flow_result(),
        FlowResultView::Current { .. }
    ));
    solve(&mut reopened, &ctx);
    assert_eq!(current(&reopened).streams, reference.streams);
    assert_eq!(current(&reopened).blocks, reference.blocks);
    assert!(reopened.save_project());
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.document.flowsheet, serial);
    assert_eq!(saved.workspace.flow_plan.current(), &original);
}
