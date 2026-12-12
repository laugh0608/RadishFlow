use super::*;
use egui::accesskit::{Action as AccessAction, ActionRequest, Role};

const PICKER: &str = "Add a tear stream binding…";
const FORWARD: &str = "s-circulation: mixer-2.outlet → splitter-1.inlet";
const RETURN: &str = "s-recycle: splitter-1.outlet_a → mixer-2.inlet_b";
const DIRECTION: &str = "Unsupported tear direction (s-circulation)";

fn select_tear(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    click_text(app, ctx, PICKER, 0);
    click_text(app, ctx, label, 0);
}

fn apply_forward_tear(app: &mut ReadyAppState, ctx: &egui::Context) {
    click_text(app, ctx, "Remove binding", 0);
    select_tear(app, ctx, FORWARD);
    click_text(app, ctx, "Apply plan", 0);
    assert!(frame(app, ctx, 400.0).join("\n").contains(DIRECTION));
}

#[test]
fn accessible_tear_selection_closes_the_popup_and_returns_focus_to_the_picker() {
    let mut app = app();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click_text(&mut app, &ctx, "Remove binding", 0);
    click_text(&mut app, &ctx, PICKER, 0);
    let tree = output(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let target = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(FORWARD))
        .unwrap()
        .0;
    output(
        &mut app,
        &ctx,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target,
            action: AccessAction::Click,
            data: None,
        })],
    );
    let tree = output(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    assert!(!ctx.memory(|m| m.any_popup_open()));
    assert!(
        tree.nodes
            .iter()
            .any(|(id, n)| *id == tree.focus && n.role() == Role::ComboBox)
    );
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(RETURN)));
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("mixer-2 / outlet → s-circulation → splitter-1 / inlet"));
    assert!(text.contains("Topology and bindings ready"));
    assert!(text.contains("Plan revision 0"));
    assert!(!text.contains(DIRECTION));
}

#[test]
fn direction_is_reported_for_only_the_affected_serial_block_in_both_locales() {
    let mut app = serial_app();
    let ctx = large_text_context();
    click_text(&mut app, &ctx, "Remove binding", 1);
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
                "撕裂方向不受支持（s-circulation-2）",
                "Splitter.outlet_a 返回 Mixer 入口",
                "源端口  mixer-3.outlet",
                "汇端口  splitter-2.inlet",
                "「移除此绑定」",
            ],
        ),
        (
            StudioShellLocale::En,
            [
                "Unsupported tear direction (s-circulation-2)",
                "return from Splitter.outlet_a to a Mixer inlet",
                "Source port  mixer-3.outlet",
                "Sink port  splitter-2.inlet",
                "Remove binding for s-circulation-2",
            ],
        ),
    ];
    for (locale, parts) in labels {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(parts[0]), "{}", parts[0]);
        assert!(!text.contains(DIRECTION));
        assert!(!text.contains("撕裂方向不受支持（s-circulation）"));
        assert!(!text.contains("supported cyclic block requires"));
        assert_readiness_rows(&mut app, &ctx, &parts);
    }
    solve(&mut app, &ctx);
    for (locale, parts) in labels {
        app.locale = locale;
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(&format!("Failed · {}", parts[0])));
        assert!(!text.contains("supported cyclic block requires"));
    }
}

#[test]
fn guidance_only_offers_removal_when_the_editor_allows_it() {
    use rf_types::units::MeasurementUnit;

    let mut app = app();
    let ctx = large_text_context();
    apply_forward_tear(&mut app, &ctx);
    let hint = "Remove binding for s-circulation";
    for (budget, can_remove) in [("499", false), ("-", false), ("500", true)] {
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let mut draft = FlowPlanDraft::new(workspace, workspace.flow_plan.current().clone());
        draft
            .edit_number(
                FlowPlanNumericField::IterationBudget,
                500.0,
                MeasurementUnit::One,
            )
            .unwrap()
            .raw = budget.into();
        app.background_action(Action::FlowPlanDraft {
            access: FlowEditAccess::Editable,
            draft: Some(draft),
        });
        let text = frame(&mut app, &ctx, 400.0).join("\n");
        assert!(text.contains(DIRECTION));
        assert_eq!(text.contains(hint), can_remove, "{budget}");
        let tree = output_at_width(&mut app, &ctx, 400.0, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let (_, remove) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Remove binding"))
            .unwrap();
        assert_eq!(!remove.is_disabled(), can_remove, "{budget}");
    }
    edit_draft(&mut app, FlowPlanConfiguration::Acyclic);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains(DIRECTION) && !text.contains(hint));
}

fn route_return_via(app: &mut ReadyAppState, stream: &str, unit: &str, outlet: &str) {
    use radishflow_studio::{
        flow_actions::{FlowAction, FlowActionRequest, FlowEditContext},
        modeling_actions::{MaterialConnectionTarget, MaterialPortTarget},
    };

    // Feed the heater from outlet_a and explicitly choose the stream returning to mixer-2.
    let port = |unit: &str, name: &str| MaterialPortTarget {
        unit_id: unit.into(),
        port: name.into(),
    };
    for action in [
        FlowAction::Disconnect(port("mixer-2", "inlet_b")),
        FlowAction::Disconnect(port("heater-1", "inlet")),
        FlowAction::ConnectExact(MaterialConnectionTarget {
            stream_id: "s-recycle".into(),
            source: port("splitter-1", "outlet_a"),
            sink: Some(port("heater-1", "inlet")),
        }),
        FlowAction::ConnectExact(MaterialConnectionTarget {
            stream_id: stream.into(),
            source: port(unit, outlet),
            sink: Some(port("mixer-2", "inlet_b")),
        }),
    ] {
        app.platform_host
            .background_run_action(Action::EditFlow {
                access: FlowEditAccess::Editable,
                request: FlowActionRequest {
                    expected: FlowEditContext::capture(
                        &app.platform_host.modeling_inputs().workspace,
                    ),
                    action,
                },
            })
            .unwrap();
    }
}

fn assert_original_capability_error(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    members: usize,
    stream: &str,
) {
    solve(app, ctx);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let context = workspace
        .partitioned_failure_evidence()
        .unwrap()
        .error
        .context();
    assert_eq!(
        context.diagnostic_code(),
        Some("solver.partitioned.unsupported_recycle")
    );
    assert_eq!(context.related_unit_ids().len(), members);
    assert_eq!(context.related_stream_ids(), &[stream.into()]);
    let text = frame(app, ctx, 400.0).join("\n");
    assert!(text.contains("supported cyclic block requires"));
    assert!(!text.contains("Unsupported tear direction"));
    assert!(!text.contains("Remove binding for "));
}

#[test]
fn a_larger_cycle_with_the_same_tear_and_error_code_keeps_the_capability_error() {
    let mut app = app();
    let ctx = egui::Context::default();
    apply_forward_tear(&mut app, &ctx);
    route_return_via(&mut app, "s-product", "heater-1", "outlet");
    assert_original_capability_error(&mut app, &ctx, 3, "s-circulation");
}

#[test]
fn returning_from_the_wrong_splitter_outlet_is_not_a_forward_tear() {
    let mut app = app();
    let ctx = egui::Context::default();
    route_return_via(&mut app, "s-bleed", "splitter-1", "outlet_b");
    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(
        &mut app,
        &ctx,
        "s-bleed: splitter-1.outlet_b → mixer-2.inlet_b",
    );
    click_text(&mut app, &ctx, "Apply plan", 0);
    assert_original_capability_error(&mut app, &ctx, 2, "s-bleed");
}

#[test]
fn forward_tear_survives_reopen_and_changes_only_when_the_replacement_is_applied() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("tear-direction").unwrap();
    let path = temp.path().join("forward.rfproj.json");
    let mut app = app();
    let ctx = egui::Context::default();
    solve(&mut app, &ctx);
    let reference = current(&app).clone();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let document = workspace.document.clone();
    let original = workspace.flow_plan.current().clone();
    click_text(&mut app, &ctx, "Remove binding", 0);
    select_tear(&mut app, &ctx, FORWARD);
    solve(&mut app, &ctx);
    assert_eq!(current(&app).blocks, reference.blocks);
    apply_draft_by_keyboard(&mut app, &ctx);
    let text = frame(&mut app, &ctx, 400.0).join("\n");
    assert!(text.contains("Plan revision 1") && text.contains("Stale ·"));
    assert!(text.contains(DIRECTION));
    let forward = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
        .clone();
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
    assert_eq!(workspace.flow_plan.current(), &forward);
    assert!(!workspace.flow_plan.is_dirty());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains("Plan revision 0") && text.contains(DIRECTION));
    assert!(text.contains("Remove binding for s-circulation"));
    assert!(!text.contains("s-recycle"));

    click_text(&mut reopened, &ctx, "Remove binding", 0);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains(DIRECTION) && text.contains("select the return stream for this block"));
    assert!(!text.contains("Remove binding for s-circulation"));
    select_tear(&mut reopened, &ctx, RETURN);
    solve(&mut reopened, &ctx);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains(&format!("Failed · {DIRECTION}")));
    assert!(text.contains("The draft contains a binding in this block."));
    assert!(
        text.contains("Source port  mixer-2.outlet")
            && text.contains("Sink port  splitter-1.inlet")
    );
    assert!(!text.contains("Topology and bindings ready"));
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    let failure = workspace.partitioned_failure_evidence().unwrap();
    assert_eq!(
        failure.error.context().diagnostic_code(),
        Some("solver.partitioned.unsupported_recycle")
    );
    assert_eq!(failure.costs.local_unit_calls, 0);
    assert_eq!(workspace.flow_plan.current(), &forward);
    assert!(reopened.save_project());
    assert_eq!(fs::read(&path).unwrap(), bytes);

    click_text(&mut reopened, &ctx, "Apply plan", 0);
    let workspace = &reopened.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_plan.current(), &original);
    assert_eq!(workspace.flow_plan.revision(), 1);
    assert!(workspace.partitioned_failure_evidence().is_none());
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Missing { .. }
    ));
    click_text(&mut reopened, &ctx, "Undo plan", 0);
    assert!(
        frame(&mut reopened, &ctx, 400.0)
            .join("\n")
            .contains(DIRECTION)
    );
    click_text(&mut reopened, &ctx, "Redo plan", 0);
    let text = frame(&mut reopened, &ctx, 400.0).join("\n");
    assert!(text.contains("Topology and bindings ready") && !text.contains(DIRECTION));
    solve(&mut reopened, &ctx);
    assert_eq!(current(&reopened).blocks, reference.blocks);
    assert_eq!(current(&reopened).streams, reference.streams);
    assert!(reopened.save_project());
    let saved = radishflow_studio::load_project_app_state(&path).unwrap();
    assert_eq!(saved.workspace.document, document);
    assert_eq!(saved.workspace.flow_plan.current(), &original);
}
