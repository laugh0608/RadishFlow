use super::*;

const CONFLICT: &str = "Only one tear stream per cyclic block (s-recycle, s-circulation)";
const REMOVE: &str = "Select Remove binding for s-circulation";
const KEEP: &str = "Keep s-recycle bound.";
const CONFIRM: &str = "The draft keeps s-recycle";
const CHOOSE: &str = "Select s-recycle in Add a tear stream binding";
const RAW: &str = "only one explicit tear per supported cyclic block";

#[track_caller]
fn assert_conflict(app: &mut ReadyAppState, ctx: &egui::Context, expected: Option<&str>) {
    let text = frame(app, ctx, 400.0).join("\n");
    assert!(text.contains(CONFLICT), "{text}");
    assert!(!text.contains(RAW));
    assert!(!text.contains("Remove binding for s-recycle"));
    for hint in [REMOVE, CHOOSE, CONFIRM] {
        assert_eq!(
            text.contains(hint),
            expected == Some(hint),
            "{hint} expected {expected:?}\n{text}"
        );
    }
}

#[test]
fn both_orders_identify_the_same_streams_even_when_the_diagnostic_targets_the_return() {
    for (order, target) in [
        ([RETURN, FORWARD], "s-circulation"),
        ([FORWARD, RETURN], "s-recycle"),
    ] {
        let mut app = app();
        let ctx = egui::Context::default();
        click_text(&mut app, &ctx, "Remove binding", 0);
        for choice in order {
            select_tear(&mut app, &ctx, choice);
        }
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains("Topology and bindings ready") && !text.contains(CONFLICT));
        click_text(&mut app, &ctx, "Apply plan", 0);
        assert_conflict(&mut app, &ctx, Some(REMOVE));
        assert!(frame(&mut app, &ctx, 400.0).join("\n").contains(KEEP));
        solve(&mut app, &ctx);
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let failure = workspace.partitioned_failure_evidence().unwrap();
        assert_eq!(
            failure.error.context().diagnostic_code(),
            Some("solver.partitioned.multiple_tears")
        );
        assert_eq!(
            failure.error.context().related_stream_ids(),
            &[target.into()]
        );
        assert_eq!(failure.costs.local_unit_calls, 0);
        assert_conflict(&mut app, &ctx, Some(REMOVE));
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(&format!("Failed · {CONFLICT}")));
    }
}

#[test]
fn serial_conflict_only_names_the_second_pair_in_both_locales() {
    let mut app = serial_app();
    let ctx = large_text_context();
    let mut original = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut original else {
        unreachable!()
    };
    let returning = &mut options.tears[1];
    returning.initial_component_flows_mol_s =
        Some([("ethane".into(), 1.0), ("methane".into(), 10.0)].into());
    returning.component_scales_mol_s =
        Some([("ethane".into(), 1.0), ("methane".into(), 0.25)].into());
    plan_action(&mut app, FlowPlanCommand::Apply(original.clone()));
    select_tear(
        &mut app,
        &ctx,
        "s-circulation-2: mixer-3.outlet → splitter-2.inlet",
    );
    click_text(&mut app, &ctx, "Apply plan", 0);
    let labels = [
        (
            StudioShellLocale::ZhCn,
            [
                "同一循环块只能绑定一条撕裂流股（s-recycle-2、s-circulation-2）",
                "回流  splitter-2.outlet_a → s-recycle-2 → mixer-3.inlet_b",
                "正向  mixer-3.outlet → s-circulation-2 → splitter-2.inlet",
                "保留 s-recycle-2 的绑定。",
                "在 s-circulation-2 下点「移除此绑定」",
            ],
        ),
        (
            StudioShellLocale::En,
            [
                "Only one tear stream per cyclic block (s-recycle-2, s-circulation-2)",
                "Return  splitter-2.outlet_a → s-recycle-2 → mixer-3.inlet_b",
                "Forward  mixer-3.outlet → s-circulation-2 → splitter-2.inlet",
                "Keep s-recycle-2 bound.",
                "Select Remove binding for s-circulation-2",
            ],
        ),
    ];
    for (locale, rows) in labels {
        app.locale = locale;
        assert_readiness_rows(&mut app, &ctx, &rows);
    }
    solve(&mut app, &ctx);
    for (locale, rows) in labels {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(&format!("Failed · {}", rows[0])), "{text}");
        assert!(!text.contains(CONFLICT) && !text.contains("（s-recycle、"));
        assert!(!text.contains(RAW));
    }
    app.locale = StudioShellLocale::En;
    click_text(&mut app, &ctx, "Remove binding", 2);
    click_text(&mut app, &ctx, "Apply plan", 0);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current(),
        &original
    );
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams.len(), 10);
}

#[test]
fn hints_follow_the_editable_draft_even_when_the_return_was_removed_first() {
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    select_tear(&mut app, &ctx, FORWARD);
    click_text(&mut app, &ctx, "Apply plan", 0);
    for budget in ["499", "-"] {
        edit_budget(&mut app, budget);
        assert_conflict(&mut app, &ctx, None);
    }
    edit_budget(&mut app, "500");
    assert_conflict(&mut app, &ctx, Some(REMOVE));
    click_text(&mut app, &ctx, "Remove binding", 0);
    assert_conflict(&mut app, &ctx, Some(REMOVE));
    assert!(!frame(&mut app, &ctx, 400.0).join("\n").contains(KEEP));
    click_text(&mut app, &ctx, "Remove binding", 0);
    assert_conflict(&mut app, &ctx, Some(CHOOSE));
    select_tear(&mut app, &ctx, RETURN);
    assert_conflict(&mut app, &ctx, Some(CONFIRM));
    let tree = output(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let (_, focused) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
    assert_eq!(focused.role(), egui::accesskit::Role::ComboBox);
    assert!(!ctx.memory(|m| m.any_popup_open()));
    let mut stale = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .draft()
        .unwrap()
        .candidate()
        .clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut stale else {
        unreachable!()
    };
    options.tears[0].sink.port_name = "inlet_a".into();
    edit_draft(&mut app, stale);
    assert_conflict(&mut app, &ctx, None);
    edit_draft(&mut app, FlowPlanConfiguration::Acyclic);
    assert_conflict(&mut app, &ctx, None);
}

#[test]
fn the_ports_determine_the_return_even_when_the_stream_names_suggest_the_opposite() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("swapped-streams").unwrap();
    let path = temp.path().join("swapped.rfproj.json");
    let mut project: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
    )))
    .unwrap();
    let units = &mut project["document"]["flowsheet"]["units"];
    for unit in ["mixer-2", "splitter-1"] {
        for port in units[unit]["ports"].as_array_mut().unwrap() {
            match port["stream_id"].as_str() {
                Some("s-recycle") => port["stream_id"] = "s-circulation".into(),
                Some("s-circulation") => port["stream_id"] = "s-recycle".into(),
                _ => {}
            }
        }
    }
    let returning = &mut project["simulation"]["steadyStatePlan"]["tears"][0];
    returning["streamId"] = "s-circulation".into();
    fs::write(&path, serde_json::to_vec(&project).unwrap()).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    select_tear(
        &mut app,
        &ctx,
        "s-recycle: mixer-2.outlet → splitter-1.inlet",
    );
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(
        text.contains("Failed · Only one tear stream per cyclic block (s-circulation, s-recycle)")
    );
    assert!(text.contains("Keep s-circulation bound."));
    assert!(text.contains("Select Remove binding for s-recycle."));
    assert!(!text.contains(REMOVE));
    click_text(&mut app, &ctx, "Remove binding", 1);
    click_text(&mut app, &ctx, "Apply plan", 0);
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams.len(), 7);
}

#[test]
fn saving_a_pending_repair_preserves_both_bindings_until_applied() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("multiple-tears").unwrap();
    let path = temp.path().join("both.rfproj.json");
    let mut app = app();
    let ctx = egui::Context::default();
    solve(&mut app, &ctx);
    let reference = current(&app).clone();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let document = workspace.document.clone();
    let original = workspace.flow_plan.current().clone();

    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(&mut app, &ctx, FORWARD);
    select_tear(&mut app, &ctx, RETURN);
    solve(&mut app, &ctx);
    assert_eq!(current(&app).blocks, reference.blocks);
    apply_draft_by_keyboard(&mut app, &ctx);
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        FlowResultView::Stale { .. }
    ));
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
    assert_eq!(
        workspace.flow_plan.current(),
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current()
    );
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(!workspace.flow_plan.is_dirty());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    assert_conflict(&mut reopened, &ctx, Some(REMOVE));

    click_text(&mut reopened, &ctx, "Remove binding", 0);
    solve(&mut reopened, &ctx);
    assert_conflict(&mut reopened, &ctx, Some(CONFIRM));
    let failure = reopened
        .platform_host
        .modeling_inputs()
        .workspace
        .partitioned_failure_evidence()
        .unwrap();
    assert_eq!(
        failure.error.context().related_stream_ids(),
        &["s-recycle".into()]
    );
    assert!(reopened.save_project());
    assert_eq!(fs::read(&path).unwrap(), bytes);

    click_text(&mut reopened, &ctx, "Apply plan", 0);
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_plan.current(), &original);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert!(workspace.partitioned_failure_evidence().is_none());
    click_text(&mut reopened, &ctx, "Undo plan", 0);
    assert_conflict(&mut reopened, &ctx, Some(REMOVE));
    click_text(&mut reopened, &ctx, "Redo plan", 0);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains("Topology and bindings ready") && !text.contains(CONFLICT));
    solve(&mut reopened, &ctx);
    assert_eq!(current(&reopened).blocks, reference.blocks);
    assert_eq!(current(&reopened).streams, reference.streams);
    assert!(reopened.save_project());
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.document, document);
    assert_eq!(saved.workspace.flow_plan.current(), &original);
}

#[test]
fn other_conflicts_explain_the_limit_without_recommending_a_binding() {
    for (stream, unit, outlet, choice) in [
        (
            "s-bleed",
            "splitter-1",
            "outlet_b",
            "s-bleed: splitter-1.outlet_b → mixer-2.inlet_b",
        ),
        (
            "s-product",
            "heater-1",
            "outlet",
            "s-recycle: splitter-1.outlet_a → heater-1.inlet",
        ),
    ] {
        let mut app = app();
        let ctx = egui::Context::default();
        route_return_via(&mut app, stream, unit, outlet);
        click_text(&mut app, &ctx, "Remove binding", 0);
        select_tear(&mut app, &ctx, FORWARD);
        select_tear(&mut app, &ctx, choice);
        click_text(&mut app, &ctx, "Apply plan", 0);
        solve(&mut app, &ctx);
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(
            text.contains("Failed · Only one tear stream per cyclic block ·"),
            "{text}"
        );
        assert!(!text.contains("Remove binding for ") && !text.contains("Forward  "));
        assert!(!text.contains("Unsupported tear direction"));
    }
}
