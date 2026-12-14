use super::*;

const WIDTH: f32 = 1280.0;

fn assert_diagnostic_marker(app: &mut ReadyAppState, ctx: &egui::Context, port_name: Option<&str>) {
    let prefix = match app.locale {
        StudioShellLocale::ZhCn => "诊断端口 · ",
        StudioShellLocale::En => "Diagnostic port · ",
    };
    let output = diagnostic_output(app, ctx, WIDTH, vec![]);
    let marks: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if circle.radius == 7.0
                    && circle.stroke.color == egui::Color32::from_rgb(210, 128, 38) =>
            {
                Some((circle.center, shape.clip_rect))
            }
            _ => None,
        })
        .collect();
    let captions: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    let Some(name) = port_name else {
        assert!(marks.is_empty() && captions.is_empty());
        return;
    };
    assert_eq!(captions, [format!("{prefix}{name}")]);
    let [(center, clip)] = marks.as_slice() else {
        panic!("expected one port mark, got {marks:?}");
    };
    assert!(clip.contains_rect(egui::Rect::from_center_size(
        *center,
        egui::Vec2::splat(16.0)
    )));
    // Compare the mark with the actual label painted beside the inlet, including
    // its vertical slot among the mixer's two same-side ports.
    assert!(
        output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if s.clip_rect == *clip && t.galley.text() == name
        && (t.pos - (*center + egui::vec2(8.0, -5.5))).length() < 1.5))
    );
}

#[test]
fn execution_trace_marks_the_cycle_inlet_and_retires_it_on_return() {
    use crate::studio_gui_shell::tests::background_run::{drain, start_flow};

    let (mut app, path) = failed_fixture("multi-unit-cycle");
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    start_flow(&mut app);
    drain(&mut app);
    app.screen = StudioShellScreen::Run;
    let before = app.platform_host.snapshot().runtime.workspace_document;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    let locate = diagnostic_button(
        &diagnostic_frame(&mut app, &ctx, WIDTH, vec![]),
        "Locate port · valve-1:inlet",
        false,
    );
    activate_diagnostic_button(&mut app, &ctx, WIDTH, locate);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_diagnostic_marker(&mut app, &ctx, Some("inlet"));
    let at_target = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert!(
        at_target
            .nodes
            .iter()
            .any(|(_, node)| node.value() == Some("→ inlet"))
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );

    let back = diagnostic_button(&at_target, "← Back to execution step", false);
    activate_diagnostic_button(&mut app, &ctx, WIDTH, back);
    let returned = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert_eq!(returned.focus, locate);
    app.screen = StudioShellScreen::Workbench;
    assert_diagnostic_marker(&mut app, &ctx, None);
    fs::remove_file(path).unwrap();
}

#[test]
fn returning_from_the_canvas_after_trace_eviction_focuses_the_run_selector() {
    use crate::studio_gui_shell::tests::background_run::{drain, start_flow};

    let (mut app, path) = failed_fixture("multi-unit-cycle");
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    start_flow(&mut app);
    drain(&mut app);
    app.screen = StudioShellScreen::Run;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locate = diagnostic_button(
        &diagnostic_frame(&mut app, &ctx, WIDTH, vec![]),
        "Locate port · valve-1:inlet",
        false,
    );
    activate_diagnostic_button(&mut app, &ctx, WIDTH, locate);
    assert!(app.at_execution_trace_target());

    for number in 2..=9 {
        assert_eq!(start_flow(&mut app).number, number);
        drain(&mut app);
    }
    let at_target = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    let back = diagnostic_button(&at_target, "← Back to execution step", false);
    activate_diagnostic_button(&mut app, &ctx, WIDTH, back);
    let returned = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert!(!app.at_execution_trace_target());
    let (selector, node) = returned
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Review run"))
        .unwrap();
    assert_eq!(node.value(), Some("Selected run no longer in history"));
    assert_eq!(returned.focus, *selector);
    assert!(
        !returned
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Locate port · valve-1:inlet"))
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn run_diagnostic_reveals_the_exact_distant_mixer_port_and_retires_its_marker() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("distant-diagnostic-port").unwrap();
    let path = temp.path().join("mixer.rfproj.json");
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json");
    fs::copy(example, &path).unwrap();
    radishflow_studio::save_persisted_canvas_unit_positions(
        &path,
        &[("mixer-1".into(), rf_ui::CanvasPoint::new(6200.0, 3100.0))].into(),
    )
    .unwrap();
    save_persisted_canvas_viewport(&path, rf_ui::CanvasPoint::new(0.0, 0.0)).unwrap();
    let layout = studio_layout_path_for_project(&path);
    let saved = (fs::read(&path).unwrap(), fs::read(&layout).unwrap());
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    app.dispatch_ui_command("inspector.focus_stream:stream-feed-b");
    app.dispatch_ui_command("canvas.disconnect_selected_stream_sink");
    app.dispatch_ui_command("run_panel.run_manual");
    app.screen = StudioShellScreen::Run;
    let before = app.platform_host.snapshot().runtime.workspace_document;
    let origin = diagnostic_button(
        &diagnostic_frame(&mut app, &ctx, WIDTH, vec![]),
        "Inspect inlet path",
        false,
    );
    activate_diagnostic_button(&mut app, &ctx, WIDTH, origin);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_diagnostic_marker(&mut app, &ctx, Some("inlet_b"));
    let at_target = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert!(
        at_target
            .nodes
            .iter()
            .any(|(id, n)| *id == at_target.focus && n.value() == Some("→ inlet_b"))
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );
    let back = diagnostic_button(&at_target, "← 返回原运行诊断", false);
    activate_diagnostic_button(&mut app, &ctx, WIDTH, back);
    let returned = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert_eq!(returned.focus, origin);
    app.screen = StudioShellScreen::Workbench;
    assert_diagnostic_marker(&mut app, &ctx, None);

    app.screen = StudioShellScreen::Run;
    let origin = diagnostic_button(
        &diagnostic_frame(&mut app, &ctx, WIDTH, vec![]),
        "Inspect inlet path",
        false,
    );
    activate_diagnostic_button(&mut app, &ctx, WIDTH, origin);
    assert_diagnostic_marker(&mut app, &ctx, Some("inlet_b"));
    app.locale = StudioShellLocale::En;
    assert_diagnostic_marker(&mut app, &ctx, Some("inlet_b"));
    app.dispatch_ui_command("run_panel.run_manual");
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::Diagnostics;
    let stale = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
    assert!(
        stale
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("inlet_b"))
    );
    assert!(
        !stale
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("→ inlet_b"))
    );
    assert_diagnostic_marker(&mut app, &ctx, None);
    // The replacement attempt has its own diagnostic, even with the same port.
    app.screen = StudioShellScreen::Run;
    let origin = diagnostic_button(
        &diagnostic_frame(&mut app, &ctx, WIDTH, vec![]),
        "Inspect inlet path",
        false,
    );
    activate_diagnostic_button(&mut app, &ctx, WIDTH, origin);
    assert_diagnostic_marker(&mut app, &ctx, Some("inlet_b"));
    app.dispatch_ui_command("inspector.focus_stream:stream-feed-b");
    assert_diagnostic_marker(&mut app, &ctx, None);
    app.dispatch_ui_command("canvas.reconnect_selected_stream");
    app.dispatch_ui_command("inspector.focus_unit:mixer-1");
    assert_diagnostic_marker(&mut app, &ctx, None);
    app.dispatch_ui_command("run_panel.run_manual");
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        rf_ui::result_query::FlowResultView::Current { .. }
    ));
    app.dispatch_ui_command("inspector.focus_unit:mixer-1");
    assert_diagnostic_marker(&mut app, &ctx, None);
    assert_eq!(
        (fs::read(&path).unwrap(), fs::read(&layout).unwrap()),
        saved
    );
}
