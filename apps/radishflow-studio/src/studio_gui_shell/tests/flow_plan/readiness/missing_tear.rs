use super::*;
use rf_solver::partitioned::PartitionedFailureKind;
use rf_types::units::MeasurementUnit;
use rf_ui::result_query::FlowResultUnavailable;

const EN_MISSING: &str = "Missing tear stream binding for cyclic block (mixer-2, splitter-1)";
const ZH_MISSING: &str = "循环块缺少撕裂流股绑定（mixer-2、splitter-1）";

#[test]
fn missing_tear_identifies_only_the_unbound_block_before_and_after_run() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.style_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = 20.0;
        }
    });
    click_text(&mut app, &ctx, "Remove binding", 1);
    click_text(&mut app, &ctx, "Apply plan", 0);
    let en = "Missing tear stream binding for cyclic block (mixer-3, splitter-2)";
    let zh = "循环块缺少撕裂流股绑定（mixer-3、splitter-2）";
    for (locale, reason, other, action) in [
        (
            StudioShellLocale::ZhCn,
            zh,
            ZH_MISSING,
            "选择该块的回流流股",
        ),
        (
            StudioShellLocale::En,
            en,
            EN_MISSING,
            "select the return stream for this block",
        ),
    ] {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(reason), "missing {reason} in {text}");
        assert!(!text.contains(other));
        assert!(!text.contains("cyclic block requires an explicit tear"));
        assert!(!text.contains("s-recycle-2"));
        let tree = output_at_width(&mut app, &ctx, 400.0, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let labels = [reason, action].map(|part| {
            tree.nodes
                .iter()
                .find(|(_, node)| node.value().is_some_and(|label| label.contains(part)))
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("missing bounds for {part}"))
        });
        assert!(labels.iter().all(|r| r.x0 >= 0.0 && r.x1 <= 400.0));
        assert!(labels[0].y1 <= labels[1].y0, "{labels:?}");
    }
    solve(&mut app, &ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let failure = workspace.partitioned_failure_evidence().unwrap();
    assert_eq!(failure.kind, PartitionedFailureKind::Assembly);
    assert_eq!(failure.costs.local_unit_calls, 0);
    assert_eq!(
        failure.error.context().related_unit_ids(),
        &["mixer-3".into(), "splitter-2".into()]
    );
    assert!(failure.error.context().related_stream_ids().is_empty());
    assert!(failure.error.context().related_port_targets().is_empty());
    for (locale, reason) in [(StudioShellLocale::ZhCn, zh), (StudioShellLocale::En, en)] {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(&format!("Failed · {reason}")), "{text}");
        assert!(!text.contains("cyclic block requires an explicit tear"));
    }
}

#[test]
fn missing_tear_guidance_tracks_the_active_editor_without_changing_the_diagnosis() {
    let mut app = serial_app();
    let ctx = egui::Context::default();
    let saved = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
    let mut unbound = saved.clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut unbound else {
        unreachable!()
    };
    options.tears.remove(1);
    plan_action(&mut app, FlowPlanCommand::Apply(unbound.clone()));
    let reason = "Missing tear stream binding for cyclic block (mixer-3, splitter-2)";
    let choose = "select the return stream for this block";
    let confirm = "The draft contains a binding in this block.";

    // The first block still has its own binding in this draft.
    let FlowPlanConfiguration::Partitioned(options) = &mut unbound else {
        unreachable!()
    };
    options.max_iteration_evaluations = 499;
    edit_draft(&mut app, unbound);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(reason) && text.contains(choose), "{text}");
    assert!(!text.contains(confirm));

    edit_draft(&mut app, FlowPlanConfiguration::Acyclic);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(reason));
    assert!(!text.contains(choose) && !text.contains(confirm));

    let workspace = &app.platform_host.modeling_inputs().workspace;
    let mut draft = FlowPlanDraft::new(workspace, saved.clone());
    draft
        .edit_number(
            FlowPlanNumericField::IterationBudget,
            500.0,
            MeasurementUnit::One,
        )
        .unwrap()
        .raw = "-".into();
    assert!(draft.configuration().is_err());
    app.background_action(Action::FlowPlanDraft {
        access: FlowEditAccess::Editable,
        draft: Some(draft),
    });
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(reason));
    assert!(!text.contains(choose) && !text.contains(confirm));

    edit_draft(&mut app, saved);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(reason) && text.contains(confirm));
    assert!(text.contains("Plan revision 1"));
}

#[test]
fn a_configured_but_missing_stream_is_not_an_unbound_block() {
    let mut app = app();
    let ctx = egui::Context::default();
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
    options.tears[0].stream_id = "missing".into();
    plan_action(&mut app, FlowPlanCommand::Apply(plan));
    solve(&mut app, &ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let context = workspace
        .partitioned_failure_evidence()
        .unwrap()
        .error
        .context();
    assert_eq!(
        context.diagnostic_code(),
        Some("solver.partitioned.missing_tear_stream")
    );
    assert_eq!(context.related_stream_ids(), &["missing".into()]);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Topology and bindings not ready"));
    assert!(text.contains("Failed ·"));
    assert!(!text.contains(EN_MISSING));
    assert!(!text.contains("select the return stream for this block"));
}

#[test]
fn remove_save_reopen_and_rebind_without_changing_the_flowsheet() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("plan-unbound").unwrap();
    let path = temp.path().join("unbound.rfproj.json");
    let mut app = app();
    let ctx = egui::Context::default();
    let initial = &app.platform_host.modeling_inputs().workspace;
    let document = initial.document.clone();
    let original = initial.flow_plan.current().clone();
    let mut unbound = original.clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut unbound else {
        unreachable!()
    };
    options.tears.clear();
    solve(&mut app, &ctx);
    let baseline = current(&app).clone();
    click_text(&mut app, &ctx, "Remove binding", 0);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Draft is not applied"));
    assert!(text.contains("Topology and bindings ready"));
    assert!(!text.contains(EN_MISSING));
    solve(&mut app, &ctx);
    assert_eq!(current(&app).streams, baseline.streams);
    apply_draft_by_keyboard(&mut app, &ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.current(), &unbound);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert!(workspace.flow_plan.is_dirty());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Stale {
            reason: FlowResultUnavailable::PlanChanged,
            ..
        }
    ));
    assert!(app.request_save_project_as(path.clone(), false));
    let bytes = fs::read(&path).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["schemaVersion"], 4);
    assert_eq!(
        file["simulation"]["steadyStatePlan"]["tears"],
        serde_json::json!([])
    );

    let mut reopened = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    reopened.enable_background_runs();
    reopened.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.current(), &unbound);
    assert!(!workspace.flow_plan.is_dirty());
    assert_eq!(workspace.flow_plan.revision(), 0);
    assert!(!workspace.flow_plan.can_undo());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains(EN_MISSING), "{text}");
    assert!(!text.contains("s-recycle"));
    solve(&mut reopened, &ctx);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains(&format!("Failed · {EN_MISSING}")), "{text}");
    assert!(text.contains("No formal result for this run"));

    click_text(&mut reopened, &ctx, "Add a tear stream binding…", 0);
    click_text(
        &mut reopened,
        &ctx,
        "s-recycle: splitter-1.outlet_a → mixer-2.inlet_b",
        0,
    );
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(
        text.contains("The draft contains a binding in this block."),
        "{text}"
    );
    assert!(text.contains("Topology and bindings not ready"));
    assert!(!text.contains("select the return stream for this block"));
    solve(&mut reopened, &ctx);
    assert!(reopened.save_project());
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_plan.current(), &unbound);
    assert_eq!(
        workspace
            .flow_plan
            .draft()
            .unwrap()
            .configuration()
            .unwrap(),
        original
    );
    assert_eq!(
        workspace
            .partitioned_failure_evidence()
            .unwrap()
            .error
            .context()
            .diagnostic_code(),
        Some("solver.partitioned.missing_tear")
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);

    click_text(&mut reopened, &ctx, "Apply plan", 0);
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document, document);
    assert_eq!(workspace.flow_plan.current(), &original);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert_eq!(workspace.flow_plan.pending_count(), 0);
    assert!(workspace.partitioned_failure_evidence().is_none());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains("Topology and bindings ready"));
    assert!(!text.contains(EN_MISSING));
    click_text(&mut reopened, &ctx, "Undo plan", 0);
    assert!(
        frame(&mut reopened, &ctx, 400.0)
            .join("\n")
            .contains(EN_MISSING)
    );
    click_text(&mut reopened, &ctx, "Redo plan", 0);
    assert!(
        frame(&mut reopened, &ctx, 400.0)
            .join("\n")
            .contains("Topology and bindings ready")
    );
    assert_eq!(reopened.platform_host.document(), &document);
    solve(&mut reopened, &ctx);
    assert_eq!(current(&reopened).blocks, baseline.blocks);
    assert_eq!(current(&reopened).streams, baseline.streams);
    assert!(reopened.save_project());
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.document, document);
    assert_eq!(saved.workspace.flow_plan.current(), &original);
}
