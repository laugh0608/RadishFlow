use super::*;
use crate::studio_gui_shell::tests::runtime::render_runtime_inspector_tab_texts;
use rf_types::units::QuantityKind;
use rf_ui::{DisplayUnitViewId, ProjectPresentationCommand, ViewDisplayUnits};

fn inspector_text(app: &mut ReadyAppState) -> String {
    let window = app.platform_host.snapshot().window_model();
    render_runtime_inspector_tab_texts(app, &window).join("\n")
}

#[test]
fn locate_sensible_tear_and_review_only_current_verification() {
    let temp = PropertyPackageCacheRoot::temporary("sensible-tear-inspector").unwrap();
    let path = temp.path().join("example.rfproj.json");
    fs::write(&path, PROJECT).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.enable_background_runs();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("inspector.focus_stream:recycle");
    let binding = "recycle · split.outlet_a → recycle-mixer.inlet_b";
    let missing = inspector_text(&mut app);
    assert!(missing.contains(binding) && missing.contains("No solve result yet"));
    assert!(!missing.contains("Assumed at inlet"));

    let ctx = egui::Context::default();
    let result = solve(&mut app, &ctx);
    app.screen = StudioShellScreen::Workbench;
    app.select_canvas_stream("inspector.focus_stream:product");
    assert_eq!(app.flow_path.selected(), Some(&StreamId::new("product")));
    let product = inspector_text(&mut app);
    assert!(!product.contains(binding) && !product.contains("Independent verification #"));
    let view = DisplayUnitViewId(app.current_window_id().unwrap());
    app.close_inspector_view(view).unwrap();
    app.screen = StudioShellScreen::Run;
    click_text(&mut app, &ctx, "Inspect tear stream on flowsheet", 0);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_eq!(app.right_sidebar_tab, StudioShellRightSidebarTab::Inspector);
    assert_eq!(app.flow_path.selected(), Some(&StreamId::new("recycle")));
    let current = inspector_text(&mut app);
    let verification = &result.verification;
    assert!(
        current.contains(binding) && current.contains("Independent verification #1"),
        "{current}"
    );
    for (label, state) in [
        ("Assumed at inlet", &verification.assumed),
        ("Returned at outlet", &verification.returned),
    ] {
        let watts =
            rf_ui::format_display_number(single_phase_enthalpy_flow_w(state).unwrap()).unwrap();
        assert!(
            current.contains(&format!("{label} · 7.5 mol/s · {watts} W")),
            "{current}"
        );
    }
    let residual = verification.residual.enthalpy_flow_residual_w;
    assert!(current.contains(&format!(
        "Enthalpy-flow residual (returned − assumed) {residual:+.6e} W"
    )));

    let mut units = ViewDisplayUnits::default();
    units
        .set_unit(
            QuantityKind::MolarFlow,
            Some(MeasurementUnit::KilomolePerHour),
        )
        .unwrap();
    app.apply_presentation_command(ProjectPresentationCommand::ApplyView { view, units })
        .unwrap();
    app.locale = StudioShellLocale::ZhCn;
    let converted = inspector_text(&mut app);
    let max = rf_ui::format_quantity(
        verification.residual.material.max_absolute_mol_s,
        QuantityKind::MolarFlow,
        MeasurementUnit::KilomolePerHour,
    )
    .unwrap();
    assert!(
        converted.contains("消费端试值 · 27 kmol/h")
            && converted.contains("生产端返回值 · 27 kmol/h")
    );
    assert!(converted.contains(&format!("最大组分残差 {max}")));

    write_fraction(&mut app, "split", 1.0);
    let stale = inspector_text(&mut app);
    assert!(stale.contains(binding) && stale.contains("求解结果已过期"));
    assert!(!stale.contains("消费端试值"));
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app, &ctx);
    let failed = inspector_text(&mut app);
    assert!(failed.contains(binding) && failed.contains("求解失败"));
    assert!(!failed.contains("消费端试值"));
    write_fraction(&mut app, "split", 0.5);
    solve(&mut app, &ctx);
    assert!(inspector_text(&mut app).contains("生产端返回值 · 18 kmol/h"));
    assert_eq!(fs::read_to_string(&path).unwrap(), PROJECT);
}

#[test]
fn sensible_tear_role_uses_applied_ports_and_exposes_a_disconnected_endpoint() {
    use radishflow_studio::{
        flow_actions::{FlowAction, FlowActionRequest, FlowEditContext},
        modeling_actions::MaterialPortTarget,
    };
    let config = StudioRuntimeConfig {
        project_path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"),
        ..synced_workspace_config()
    };
    let mut app = ready_app_state(&config);
    app.enable_background_runs();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("inspector.focus_stream:recycle");
    let workspace = &app.platform_host.modeling_inputs().workspace;
    app.background_action(Action::FlowPlanDraft {
        access: FlowEditAccess::Editable,
        draft: Some(FlowPlanDraft::new(
            workspace,
            FlowPlanConfiguration::Acyclic,
        )),
    });
    assert!(inspector_text(&mut app).contains("Sensible recycle tear in applied plan"));
    let workspace = &app.platform_host.modeling_inputs().workspace;
    app.background_action(Action::EditFlow {
        access: FlowEditAccess::Editable,
        request: FlowActionRequest {
            expected: FlowEditContext::capture(workspace),
            action: FlowAction::Disconnect(MaterialPortTarget {
                unit_id: "recycle-mixer".into(),
                port: "inlet_b".into(),
            }),
        },
    });
    let disconnected = inspector_text(&mut app);
    assert!(
        disconnected.contains("Current connections differ from the planned ports"),
        "{disconnected}"
    );
    assert!(!disconnected.contains("Independent verification #"));
    apply_test_plan(&mut app, FlowPlanConfiguration::Acyclic);
    assert!(!inspector_text(&mut app).contains("Sensible recycle tear in applied plan"));
}
