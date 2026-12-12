use super::*;

const BLEED: &str = "s-bleed: splitter-1.outlet_b → heater-1.inlet";
const HANDOFF: &str = "s-bleed: splitter-1.outlet_b → mixer-3.inlet_a";
const RETURN_2: &str = "s-recycle-2: splitter-2.outlet_a → mixer-3.inlet_b";
const FAILED: &str = "Failed · Tear stream outside a cyclic block (s-bleed)";
const REMOVE: &str = "Select Remove binding for s-bleed";
const SELECT: &str = "The draft needs a return stream for cyclic block";
const APPLY: &str = "The draft removes the s-bleed binding.";

fn replace_tear(app: &mut ReadyAppState, ctx: &egui::Context, index: usize, label: &str) {
    click_text(app, ctx, "Remove binding", index);
    select_tear(app, ctx, label);
    click_text(app, ctx, "Apply plan", 0);
}

#[track_caller]
fn assert_hint(app: &mut ReadyAppState, ctx: &egui::Context, hint: Option<&str>) -> String {
    let text = frame(app, ctx, 400.0).join("\n");
    assert!(
        text.contains("The tear stream is outside a cyclic block."),
        "{text}"
    );
    assert!(text.contains("Stream  s-bleed") && text.contains("Source port  splitter-1.outlet_b"));
    for action in [REMOVE, SELECT, APPLY] {
        assert_eq!(
            text.contains(action),
            hint == Some(action),
            "{action}\n{text}"
        );
    }
    text
}

#[test]
fn both_languages_show_the_real_bleed_ports_and_name_the_rejected_stream_after_run() {
    let mut app = app();
    let ctx = large_text_context();
    replace_tear(&mut app, &ctx, 0, BLEED);
    let labels = [
        (
            StudioShellLocale::ZhCn,
            [
                "撕裂流股位于循环块外。",
                "流股  s-bleed",
                "源端口  splitter-1.outlet_b",
                "汇端口  heater-1.inlet",
                "在 s-bleed 下点「移除此绑定」",
            ],
            "Failed · 撕裂流股位于循环块外（s-bleed）",
        ),
        (
            StudioShellLocale::En,
            [
                "The tear stream is outside a cyclic block.",
                "Stream  s-bleed",
                "Source port  splitter-1.outlet_b",
                "Sink port  heater-1.inlet",
                REMOVE,
            ],
            FAILED,
        ),
    ];
    for (locale, rows, _) in labels {
        app.locale = locale;
        assert_readiness_rows(&mut app, &ctx, &rows);
    }
    solve(&mut app, &ctx);
    for (locale, rows, failure) in labels {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(failure), "{text}");
        for row in rows {
            assert!(text.contains(row), "{row}");
        }
        assert!(!text.contains("invalid_input: configured tear"));
        assert!(!text.contains("s-recycle") && !text.contains("mixer-3.inlet_a"));
    }
}

#[test]
fn removing_a_handoff_in_a_serial_draft_identifies_the_missing_block_not_the_handoff_units() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    replace_tear(&mut app, &ctx, 1, HANDOFF);
    assert_hint(&mut app, &ctx, Some(REMOVE));
    click_text(&mut app, &ctx, "Remove binding", 1);
    let text = assert_hint(&mut app, &ctx, Some(SELECT));
    assert!(
        text.contains(&format!("{SELECT} (mixer-3, splitter-2)")),
        "{text}"
    );
    assert!(text.contains("Sink port  mixer-3.inlet_a"));
    assert!(!text.contains("Topology and bindings ready"));
    select_tear(&mut app, &ctx, RETURN_2);
    let text = assert_hint(&mut app, &ctx, Some(APPLY));
    assert!(text.contains("Plan revision 1") && text.contains("Sink port  mixer-3.inlet_a"));
    click_text(&mut app, &ctx, "Discard draft", 0);
    assert_hint(&mut app, &ctx, Some(REMOVE));
    click_text(&mut app, &ctx, "Remove binding", 1);
    assert_hint(&mut app, &ctx, Some(SELECT));
    select_tear(&mut app, &ctx, RETURN_2);
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams.len(), 10);
}

#[test]
fn removing_an_extra_bleed_keeps_the_existing_return_in_either_order() {
    for bleed_index in [0, 1] {
        let mut app = app();
        let ctx = egui::Context::default();
        if bleed_index == 0 {
            click_text(&mut app, &ctx, "Remove binding", 0);
        }
        select_tear(&mut app, &ctx, BLEED);
        if bleed_index == 0 {
            select_tear(&mut app, &ctx, RETURN);
        }
        click_text(&mut app, &ctx, "Apply plan", 0);
        solve(&mut app, &ctx);
        let text = assert_hint(&mut app, &ctx, Some(REMOVE));
        assert!(text.contains(FAILED) && !text.contains("Remove binding for s-recycle"));
        click_text(&mut app, &ctx, "Remove binding", bleed_index);
        let text = assert_hint(&mut app, &ctx, Some(APPLY));
        assert!(!text.contains("select the return stream"));
        click_text(&mut app, &ctx, "Apply plan", 0);
        assert!(
            !app.platform_host
                .modeling_inputs()
                .workspace
                .flow_plan
                .is_dirty()
        );
        solve(&mut app, &ctx);
        assert_eq!(current(&app).streams.len(), 7);
    }
}

#[test]
fn blocked_removal_and_a_wrong_replacement_do_not_get_repair_instructions() {
    let mut app = app();
    let ctx = egui::Context::default();
    replace_tear(&mut app, &ctx, 0, BLEED);
    for raw in ["499", "-"] {
        edit_budget(&mut app, raw);
        assert_hint(&mut app, &ctx, None);
    }
    edit_budget(&mut app, "500");
    assert_hint(&mut app, &ctx, Some(REMOVE));
    click_text(&mut app, &ctx, "Remove binding", 0);
    let text = assert_hint(&mut app, &ctx, Some(SELECT));
    assert!(text.contains(&format!("{SELECT} (mixer-2, splitter-1)")));
    select_tear(&mut app, &ctx, FORWARD);
    assert_hint(&mut app, &ctx, None);
    let mut mismatched = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut mismatched else {
        unreachable!()
    };
    options.tears[0].sink = DiagnosticPortTarget::new("mixer-2", "inlet_b");
    edit_draft(&mut app, mismatched);
    assert_hint(&mut app, &ctx, None);
    edit_draft(&mut app, FlowPlanConfiguration::Acyclic);
    assert_hint(&mut app, &ctx, None);
}

#[test]
fn changing_connections_rechecks_the_repair_even_if_the_outside_stream_is_unchanged() {
    let mut app = app();
    let ctx = egui::Context::default();
    replace_tear(
        &mut app,
        &ctx,
        0,
        "s-fresh: mixer-1.outlet → mixer-2.inlet_a",
    );
    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(&mut app, &ctx, RETURN);
    let apply = "The draft removes the s-fresh binding.";
    assert!(frame(&mut app, &ctx, 400.0).join("\n").contains(apply));
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let draft = workspace.flow_plan.draft_generation().clone();
    let before = workspace.document.revision;

    // The draft still points to mixer-2, but the stream now feeds the heater.
    route_return_via(&mut app, "s-bleed", "splitter-1", "outlet_b");
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_plan.draft_generation(), &draft);
    assert!(text.contains("Stream  s-fresh") && text.contains("Sink port  mixer-2.inlet_a"));
    assert!(!text.contains(apply) && !text.contains(SELECT));
    for _ in before..workspace.document.revision {
        app.dispatch_ui_command("edit.undo");
    }
    assert!(frame(&mut app, &ctx, 400.0).join("\n").contains(apply));
}

#[test]
fn removing_a_feed_binding_in_an_acyclic_flowsheet_requires_no_replacement() {
    use rf_solver::partitioned::{FixedRecycleBoundary, RecycleSolveOptions};
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/flowsheets/feed-mixer-material-balance.rfproj.json"),
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    let plan = FlowPlanConfiguration::Partitioned(RecycleSolveOptions::new(
        FixedRecycleBoundary {
            temperature_k: 300.0,
            pressure_pa: 650000.0,
        },
        vec![],
    ));
    plan_action(&mut app, FlowPlanCommand::Apply(plan.clone()));
    let ctx = egui::Context::default();
    select_tear(
        &mut app,
        &ctx,
        "stream-feed-a: feed-a.outlet → mixer-1.inlet_a",
    );
    click_text(&mut app, &ctx, "Apply plan", 0);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        text.contains("Select Remove binding for stream-feed-a"),
        "{text}"
    );
    click_text(&mut app, &ctx, "Remove binding", 0);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        text.contains("The draft removes the stream-feed-a binding."),
        "{text}"
    );
    assert!(!text.contains("return stream"));
    click_text(&mut app, &ctx, "Apply plan", 0);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current(),
        &plan
    );
    assert!(
        frame(&mut app, &ctx, 400.0)
            .join("\n")
            .contains("Topology and bindings ready")
    );
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams.len(), 3);
}

#[test]
fn saved_outside_binding_stays_active_until_the_reopened_repair_is_applied() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("outside-tear").unwrap();
    let path = temp.path().join("bleed.rfproj.json");
    let mut app = app();
    let ctx = egui::Context::default();
    solve(&mut app, &ctx);
    let reference = current(&app).clone();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let document = workspace.document.clone();
    let original = workspace.flow_plan.current().clone();

    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(&mut app, &ctx, BLEED);
    solve(&mut app, &ctx);
    assert_eq!(current(&app).blocks, reference.blocks);
    apply_draft_by_keyboard(&mut app, &ctx);
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        FlowResultView::Stale { .. }
    ));
    assert_hint(&mut app, &ctx, Some(REMOVE));
    assert!(app.request_save_project_as(path.clone(), false));
    let bytes = fs::read(&path).unwrap();

    let mut reopened = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    reopened.enable_background_runs();
    reopened.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(!workspace.flow_plan.is_dirty());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    let text = assert_hint(&mut reopened, &ctx, Some(REMOVE));
    assert!(text.contains("Sink port  heater-1.inlet"));

    click_text(&mut reopened, &ctx, "Remove binding", 0);
    assert_hint(&mut reopened, &ctx, Some(SELECT));
    select_tear(&mut reopened, &ctx, RETURN);
    solve(&mut reopened, &ctx);
    let text = assert_hint(&mut reopened, &ctx, Some(APPLY));
    assert!(text.contains(FAILED) && text.contains("Sink port  heater-1.inlet"));
    let failure = reopened
        .platform_host
        .modeling_inputs()
        .workspace
        .partitioned_failure_evidence()
        .unwrap();
    assert_eq!(
        failure.error.context().related_stream_ids(),
        &["s-bleed".into()]
    );
    assert_eq!(failure.costs.local_unit_calls, 0);
    assert!(reopened.save_project());
    assert_eq!(fs::read(&path).unwrap(), bytes);

    click_text(&mut reopened, &ctx, "Apply plan", 0);
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_plan.current(), &original);
    assert!(workspace.partitioned_failure_evidence().is_none());
    click_text(&mut reopened, &ctx, "Undo plan", 0);
    assert_hint(&mut reopened, &ctx, Some(REMOVE));
    click_text(&mut reopened, &ctx, "Redo plan", 0);
    solve(&mut reopened, &ctx);
    assert_eq!(current(&reopened).blocks, reference.blocks);
    assert_eq!(current(&reopened).streams, reference.streams);
    assert!(reopened.save_project());
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.document, document);
    assert_eq!(saved.workspace.flow_plan.current(), &original);
}

#[test]
fn a_disconnected_or_mismatched_target_cannot_be_presented_as_an_outside_connection() {
    for (id, reason) in [
        ("s-product", "terminal stream cannot be a tear"),
        (
            "s-bleed",
            "configured tear source/sink binding differs from engineering connection",
        ),
    ] {
        let mut app = app();
        let mut plan = app
            .platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current()
            .clone();
        let FlowPlanConfiguration::Partitioned(options) = &mut plan else {
            unreachable!()
        };
        let tear = &mut options.tears[0];
        tear.stream_id = id.into();
        tear.source = DiagnosticPortTarget::new("splitter-1", "outlet_b");
        // The old mixer sink exists, but is not connected to either stream.
        plan_action(&mut app, FlowPlanCommand::Apply(plan));
        let ctx = egui::Context::default();
        solve(&mut app, &ctx);
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(reason), "{text}");
        assert!(!text.contains("outside a cyclic block"));
        for label in [
            "Source port  ",
            "Sink port  ",
            "Select Remove binding for",
            SELECT,
            APPLY,
        ] {
            assert!(!text.contains(label), "{label}\n{text}");
        }
    }
}
