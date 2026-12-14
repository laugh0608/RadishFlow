use super::*;
use crate::studio_gui_shell::tests::background_run::drain;

fn late_valve_failure(
    leading_feeds: usize,
) -> (ReadyAppState, radishflow_studio::PropertyPackageCacheRoot) {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("late-trace-step").unwrap();
    let path = temp.path().join("late-valve-failure.rfproj.json");
    let mut project: StoredProjectFile = serde_json::from_str(include_str!(
        "../../../../../../examples/flowsheets/failures/valve-execution-failure.rfproj.json"
    ))
    .unwrap();
    let flow = &mut project.document.flowsheet;
    flow.units
        .get_mut(&UnitId::new("valve-1"))
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(130_000.0);
    let feed = flow.units[&UnitId::new("feed-1")].clone();
    let feed_stream = flow.streams[&StreamId::new("stream-feed")].clone();
    for number in 1..=leading_feeds {
        let mut unit = feed.clone();
        let mut stream = feed_stream.clone();
        unit.id = format!("a-feed-{number:04}").into();
        stream.id = format!("a-stream-{number:04}").into();
        unit.ports[0].stream_id = Some(stream.id.clone());
        flow.units.insert(unit.id.clone(), unit);
        flow.streams.insert(stream.id.clone(), stream);
    }
    write_project_file(&path, &project).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path,
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    app.screen = StudioShellScreen::Workbench;
    select_builtin_binary_hydrocarbon_basis(&mut app);
    app.enable_background_runs();
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app);
    let runtime = app.platform_host.snapshot().window_model().runtime;
    assert!(
        runtime.latest_failure.is_some(),
        "expected Valve execution failure: {:?}",
        runtime.gui_activity_lines
    );
    app.open_execution_trace();
    (app, temp)
}

#[test]
fn narrow_execution_trace_reveals_a_late_failure_and_returns_to_its_step() {
    let (mut app, _temp) = late_valve_failure(40);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    let width = 400.0;
    let first = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let label = "42  Failed  ·  Valve";
    let step = diagnostic_button(&first, label, false);
    assert_ne!(first.focus, step);

    activate_diagnostic_button(&mut app, &ctx, width, step);
    let detail = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let back = diagnostic_button(&detail, "Back to steps", false);
    assert_eq!(detail.focus, back);
    activate_diagnostic_button(&mut app, &ctx, width, back);
    let returned = diagnostic_frame(&mut app, &ctx, width, vec![]);
    let step = diagnostic_button(&returned, label, false);
    assert_eq!(returned.focus, step);

    let bounds = returned
        .nodes
        .iter()
        .find_map(|(id, node)| (*id == step).then(|| node.bounds().unwrap()))
        .unwrap();
    let pointer = egui::pos2(
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
    );
    diagnostic_frame(
        &mut app,
        &ctx,
        width,
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 2400.0),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..24 {
        diagnostic_frame(&mut app, &ctx, width, vec![]);
    }
    let browsed = diagnostic_frame(&mut app, &ctx, width, vec![]);
    diagnostic_button(&browsed, "1  Completed  ·  Feed", false);
    assert!(
        !browsed
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some(label))
    );
}

#[test]
fn narrow_execution_trace_can_open_the_failure_after_a_truncated_prefix() {
    let (mut app, _temp) = late_valve_failure(1050);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let width = 400.0;
    let first = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert!(first.nodes.iter().any(|(_, node)| {
        node.value()
            .is_some_and(|text| text.starts_with("Trace truncated at event"))
    }));
    let failed_step = diagnostic_button(&first, "1052  Failed  ·  Valve", false);
    activate_diagnostic_button(&mut app, &ctx, width, failed_step);
    let detail = diagnostic_frame(&mut app, &ctx, width, vec![]);
    assert_eq!(
        detail.focus,
        diagnostic_button(&detail, "Back to steps", false)
    );
}
