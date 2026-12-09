use super::*;
use crate::studio_gui_shell::tests::background_run::drain;
use radishflow_studio::{
    StudioBackgroundRunAction, flow_actions::FlowEditContext, run_actions::StudioRunAccess,
};
use rf_solver::component_balance::MaterialBalancePlan;
use rf_ui::material_balance::MaterialBalanceResultView;

#[test]
fn failed_material_balance_locates_the_stream_and_returns_to_the_same_failure() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("material-failure-route").unwrap();
    let project_path = temp.path().join("material-failure.rfproj.json");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flowsheets/feed-mixer-material-balance.rfproj.json");
    fs::copy(fixture, &project_path).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path,
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    app.screen = StudioShellScreen::Run;
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;
    app.enable_background_runs();
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let normal =
        MaterialBalancePlan::for_mixer(&workspace.document.flowsheet, "mixer-1".into()).unwrap();
    let expected = FlowEditContext::capture(workspace);
    let mut failed_plan = normal.clone();
    failed_plan.specification.scales.inlet_a_mol_s = 1e-320;
    app.background_action(StudioBackgroundRunAction::ConfigureMaterial {
        expected: expected.clone(),
        access: StudioRunAccess::Allowed,
        plan: Box::new(failed_plan),
    });
    app.background_action(StudioBackgroundRunAction::RunMaterial {
        expected: expected.clone(),
        access: StudioRunAccess::Allowed,
    });
    drain(&mut app);
    let MaterialBalanceResultView::Failed { failure, origin } = app
        .platform_host
        .modeling_inputs()
        .workspace
        .material_balance_result()
    else {
        panic!("expected the independent material task to fail");
    };
    assert_eq!(
        failure.diagnostic().context().diagnostic_code(),
        Some("material.non_finite_solution")
    );
    let original = origin.qualification().clone();
    let before = app.platform_host.snapshot().runtime.workspace_document;

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    let width = 1280.0;
    let initial = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let section = diagnostic_button(&initial, "Material balance (independent task)", false);
    activate_diagnostic_button(&mut app, &ctx, width, section);
    for _ in 0..10 {
        diagnostic_frame(&mut app, &ctx, width, vec![]);
    }
    let failure = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let locate = diagnostic_button(&failure, "Locate stream stream-feed-a", false);
    activate_diagnostic_button(&mut app, &ctx, width, locate);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_eq!(
        app.flow_path.selected(),
        Some(&StreamId::new("stream-feed-a"))
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );

    let target = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let back = diagnostic_button(&target, "← Back to originating run diagnostic", false);
    activate_diagnostic_button(&mut app, &ctx, width, back);
    let returned = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert_eq!(returned.focus, locate);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    assert!(
        matches!(app.platform_host.modeling_inputs().workspace.material_balance_result(),
        MaterialBalanceResultView::Failed { origin, .. } if origin.qualification() == &original)
    );

    let port = diagnostic_button(&returned, "Locate port · mixer-1:inlet_a", false);
    activate_diagnostic_button(&mut app, &ctx, width, port);
    assert_eq!(app.current_run_diagnostic_port("mixer-1"), Some("inlet_a"));
    app.background_action(StudioBackgroundRunAction::ConfigureMaterial {
        expected,
        access: StudioRunAccess::Allowed,
        plan: Box::new(normal),
    });
    assert_eq!(app.current_run_diagnostic_port("mixer-1"), None);
    let target = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let back = diagnostic_button(&target, "← Back to originating run diagnostic", false);
    activate_diagnostic_button(&mut app, &ctx, width, back);
    let returned = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert!(returned.nodes.iter().any(|(id, node)| *id == returned.focus
        && node.value()
            == Some("The run or inputs changed. The original diagnostic is no longer current.")));
}
