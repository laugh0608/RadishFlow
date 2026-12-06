use super::*;
use crate::studio_gui_shell::tests::reconnect_picker::paint_frame;
use std::{collections::BTreeMap, path::Path};

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click_at(app: &mut ReadyAppState, ctx: &egui::Context, pos: egui::Pos2) {
    for event in [
        egui::Event::PointerMoved(pos),
        button(pos, true),
        button(pos, false),
    ] {
        paint_frame(app, ctx, Some(event));
    }
}

fn drag(app: &mut ReadyAppState, ctx: &egui::Context, start: egui::Pos2, end: egui::Pos2) {
    paint_frame(app, ctx, Some(egui::Event::PointerMoved(start)));
    // A native input frame can deliver the press and the first motion together.
    paint_frame(
        app,
        ctx,
        [
            button(start, true),
            egui::Event::PointerMoved(start.lerp(end, 0.33)),
        ],
    );
    for event in [
        egui::Event::PointerMoved(start.lerp(end, 0.5)),
        egui::Event::PointerMoved(end),
        button(end, false),
    ] {
        paint_frame(app, ctx, Some(event));
    }
}

fn drag_in_one_frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    paint_frame(app, ctx, Some(egui::Event::PointerMoved(from)));
    paint_frame(
        app,
        ctx,
        [
            button(from, true),
            egui::Event::PointerMoved(to),
            button(to, false),
        ],
    );
}

struct StreamPoints {
    line: egui::Pos2,
    label: egui::Pos2,
    blank: egui::Pos2,
}

fn stream_points(app: &mut ReadyAppState, ctx: &egui::Context) -> StreamPoints {
    paint_frame(app, ctx, None);
    let output = paint_frame(app, ctx, None);
    let (segment, clip) = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, .. } if points[0].distance(points[1]) > 5_000.0 => {
                Some((*points, shape.clip_rect))
            }
            _ => None,
        })
        .unwrap();
    let center = segment[0].lerp(segment[1], 0.5);
    let line = center + (segment[1] - segment[0]).normalized() * 150.0;
    let blank = center + egui::vec2(-80.0, 80.0);
    let label = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == "Feed (stream-feed)" => {
                Some(t.pos + egui::vec2(4.0, t.galley.size().y * 0.5))
            }
            _ => None,
        })
        .unwrap();
    for point in [blank, line, label] {
        assert!(
            clip.contains(point)
                && egui::Rect::from_two_pos(segment[0], segment[1]).contains(point)
        );
    }

    StreamPoints { line, label, blank }
}

fn long_diagonal_project(path: &Path) -> (ReadyAppState, BTreeMap<UnitId, rf_ui::CanvasPoint>) {
    write_project_file(path, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    let positions = [
        ("feed-1".into(), rf_ui::CanvasPoint::new(40.0, 60.0)),
        ("heater-1".into(), rf_ui::CanvasPoint::new(6200.0, 3100.0)),
        ("flash-1".into(), rf_ui::CanvasPoint::new(6600.0, 3200.0)),
    ]
    .into();
    radishflow_studio::save_persisted_canvas_unit_positions(path, &positions).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.to_owned(),
        ..synced_workspace_config()
    });
    app.screen = StudioShellScreen::Workbench;
    (app, positions)
}

#[test]
fn long_diagonal_stream_allows_line_and_label_selection_and_blank_canvas_panning() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("stream-pointer").unwrap();
    let path = temp.path().join("example.rfproj.json");
    let (mut app, positions) = long_diagonal_project(&path);
    let original = fs::read(&path).unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let selected = Some(rf_ui::InspectorTarget::Stream(StreamId::new("stream-feed")));
    app.dispatch_ui_command("inspector.focus_stream:stream-feed");
    let blank = stream_points(&mut app, &ctx).blank;
    click_at(&mut app, &ctx, blank);
    assert_eq!(
        app.platform_host.snapshot().runtime.active_inspector_target,
        None,
        "blank corner of a long diagonal must clear selection"
    );
    for pick in [|p: StreamPoints| p.line, |p: StreamPoints| p.label] {
        let point = pick(stream_points(&mut app, &ctx));
        click_at(&mut app, &ctx, point);
        assert_eq!(
            app.platform_host.snapshot().runtime.active_inspector_target,
            selected,
            "selection at {point:?}"
        );
        let blank = stream_points(&mut app, &ctx).blank;
        click_at(&mut app, &ctx, blank);
        assert_eq!(
            app.platform_host.snapshot().runtime.active_inspector_target,
            None
        );
    }
    let frame = paint_frame(&mut app, &ctx, None);
    let tree = frame.platform_output.accesskit_update.unwrap();
    let buttons: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some("Feed") && n.role() == egui::accesskit::Role::Button)
        .map(|(id, _)| *id)
        .collect();
    let [stream_button] = buttons.as_slice() else {
        panic!("expected one accessible stream button: {buttons:?}")
    };
    paint_frame(
        &mut app,
        &ctx,
        Some(super::super::reconnect_picker::click(*stream_button)),
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.active_inspector_target,
        selected
    );
    let blank = stream_points(&mut app, &ctx).blank;
    click_at(&mut app, &ctx, blank);

    let points = stream_points(&mut app, &ctx);
    let start = app.canvas_initial_viewport_fit.offset;
    drag(
        &mut app,
        &ctx,
        points.line,
        points.line + egui::vec2(44.0, -42.0),
    );
    assert_eq!(
        app.canvas_initial_viewport_fit.offset, start,
        "pan starts only on blank canvas"
    );
    for from in [points.line, points.label] {
        drag_in_one_frame(&mut app, &ctx, from, points.blank);
        assert_eq!(app.canvas_initial_viewport_fit.offset, start);
    }
    // Ending over a stream still pans when the press was on blank canvas.
    drag_in_one_frame(&mut app, &ctx, points.blank, points.line);
    let panned = start + (points.line - points.blank);
    assert_eq!(app.canvas_initial_viewport_fit.offset, panned);
    let blank = stream_points(&mut app, &ctx).blank;
    let delta = egui::vec2(-14.0, 11.0);
    paint_frame(
        &mut app,
        &ctx,
        [egui::Event::PointerMoved(blank), button(blank, true)],
    );
    paint_frame(
        &mut app,
        &ctx,
        [
            egui::Event::PointerMoved(blank + delta),
            button(blank + delta, false),
        ],
    );
    let panned = panned + delta;
    assert_eq!(app.canvas_initial_viewport_fit.offset, panned);
    let points = stream_points(&mut app, &ctx);
    let blank = points.blank;
    let end = blank + egui::vec2(62.0, -44.0);
    let other = temp.path().join("damaged.rfproj.json");
    fs::write(&other, b"incomplete project").unwrap();
    save_persisted_canvas_viewport(&other, rf_ui::CanvasPoint::new(15.0, 90.0)).unwrap();
    let other_layout = studio_layout_path_for_project(&other);
    let other_layout_before = fs::read(&other_layout).unwrap();
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(other)));
    app.open_project_from_picker();
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().title,
        "Project open failed"
    );
    drag(&mut app, &ctx, blank, end);
    assert_eq!(
        app.canvas_initial_viewport_fit.offset,
        panned + (end - blank)
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.active_inspector_target,
        None
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(other_layout).unwrap(), other_layout_before);
    app.open_project(path, "project");
    let reopened = app.platform_host.snapshot().window_model();
    for unit in &reopened.canvas.widget.view().unit_blocks {
        assert_eq!(
            unit.layout_position.as_ref(),
            positions.get(&UnitId::new(&unit.unit_id))
        );
    }
    assert_eq!(
        app.canvas_initial_viewport_fit.offset,
        panned + (end - blank)
    );
}

#[test]
fn panning_while_paused_preserves_the_stop_and_the_resumed_flow_result() {
    use crate::studio_gui_shell::background_run::START_PAUSED;
    use crate::studio_gui_shell::tests::background_run::{drain, start_flow, wait_for_unit};
    use radishflow_studio::{StudioBackgroundRunAction, StudioRunOutcome, UnitRunCommand};

    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("paused-canvas").unwrap();
    let path = temp.path().join("paused.rfproj.json");
    let (mut app, _) = long_diagonal_project(&path);
    let original = fs::read(&path).unwrap();
    let layout = studio_layout_path_for_project(&path);
    let positions = read_studio_layout_file(&layout)
        .unwrap()
        .canvas_unit_positions;
    app.enable_background_runs();
    start_flow(&mut app);
    drain(&mut app);
    let baseline = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    app.dispatch_ui_command(START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    let inputs = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();
    app.dispatch_ui_command("inspector.focus_stream:stream-feed");

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let start = stream_points(&mut app, &ctx).blank;
    let delta = egui::vec2(59.0, -28.0);
    let offset = app.canvas_initial_viewport_fit.offset + delta;
    drag_in_one_frame(&mut app, &ctx, start, start + delta);
    assert_eq!(
        load_persisted_canvas_viewport(&path).unwrap(),
        Some(rf_ui::CanvasPoint::new(offset.x.into(), offset.y.into()))
    );
    assert_eq!(
        read_studio_layout_file(&layout)
            .unwrap()
            .canvas_unit_positions,
        positions
    );
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.flow_execution_qualification(), inputs);
    assert!(
        matches!(workspace.flow_result(), rf_ui::result_query::FlowResultView::Current { snapshot, .. } if snapshot == &baseline)
    );
    let still_paused = wait_for_unit(&mut app, 1);
    assert_eq!(still_paused.id, paused.id);
    assert_eq!(still_paused.unit_control, paused.unit_control);

    app.background_action(StudioBackgroundRunAction::ControlUnits {
        id: paused.id.clone(),
        command: UnitRunCommand::Continue { step: 1 },
    });
    drain(&mut app);
    let owner = app.background_runs.as_ref().unwrap().borrow();
    let receipt = owner.history().back().unwrap();
    assert_eq!(receipt.activity.id, paused.id);
    assert_eq!(receipt.outcome, StudioRunOutcome::Succeeded);
    assert!(receipt.applied);
    let result = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    assert_eq!(result.document_revision, baseline.document_revision);
    assert_eq!(result.sequence, baseline.sequence + 1);
    assert_eq!(result.streams, baseline.streams);
    assert_eq!(fs::read(&path).unwrap(), original);
}
