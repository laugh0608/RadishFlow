use super::*;

pub(super) fn render_canvas(app: &mut ReadyAppState, frame: &StudioGuiWindowModel) {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            app.render_canvas_area(ui, frame, StudioGuiWindowAreaId::Canvas);
        });
    });
}

fn fit_canvas(app: &mut ReadyAppState) -> radishflow_studio::StudioGuiCanvasCommandResultViewModel {
    app.request_canvas_viewport_fit_to_content();
    let window = app.platform_host.snapshot().window_model();
    render_canvas(app, &window);
    let result = app.canvas_command_result.clone().unwrap();
    assert_eq!(result.target.command_id, "canvas.fit_to_content");
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .gui_activity_lines
            .contains(&result.activity_line)
    );
    result
}

#[test]
fn untitled_viewport_fit_reports_session_only() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("fit-untitled").unwrap();
    let candidate = temp.path().join("candidate.rfproj.json");
    let mut app = ready_app_state(&studio_shell_blank_runtime_config());
    app.project_open.path_input = candidate.display().to_string();
    let receipt = fit_canvas(&mut app);
    assert_eq!(receipt.level, RunPanelNoticeLevel::Info);
    assert!(receipt.detail.contains("本次会话"));
    assert!(receipt.activity_line.contains("本次会话"));
    assert!(!studio_layout_path_for_project(&candidate).exists());
}

#[test]
fn viewport_fit_reports_layout_write_failure_and_retries_the_same_offset() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("fit-retry").unwrap();
    let path = temp.path().join("active.rfproj.json");
    write_project_file(&path, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    let original = fs::read(&path).unwrap();
    save_persisted_canvas_viewport(&path, rf_ui::CanvasPoint::new(400.0, 600.0)).unwrap();
    let layout = studio_layout_path_for_project(&path);
    let valid_layout = fs::read(&layout).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    let before = app.project_departure_checkpoint();
    fs::write(&layout, b"incomplete layout").unwrap();
    let warning = fit_canvas(&mut app);
    let fitted = app.canvas_initial_viewport_fit.offset;
    assert_ne!(fitted, egui::vec2(400.0, 600.0));
    assert_eq!(warning.level, RunPanelNoticeLevel::Warning);
    assert!(warning.detail.contains("Fit to content"));
    for text in [&warning.detail, &warning.activity_line] {
        assert!(text.contains("invalid_input"));
        assert!(text.contains(layout.to_str().unwrap()));
    }
    assert_eq!(fs::read(&layout).unwrap(), b"incomplete layout");
    assert_eq!(app.project_departure_checkpoint(), before);

    fs::write(&layout, valid_layout).unwrap();
    let recovered = fit_canvas(&mut app);
    assert_eq!(recovered.level, RunPanelNoticeLevel::Info);
    assert!(recovered.detail.contains("saved"));
    assert!(recovered.activity_line.contains("saved"));
    assert_eq!(
        load_persisted_canvas_viewport(&path).unwrap(),
        Some(rf_ui::CanvasPoint::new(fitted.x as f64, fitted.y as f64))
    );
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(app.project_departure_checkpoint(), before);
}

#[test]
fn untitled_viewport_stays_in_memory_until_an_open_project_owns_the_layout() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("untitled-viewport").unwrap();
    let path = temp.path().join("other.rfproj.json");
    write_project_file(&path, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    let original = fs::read(&path).unwrap();
    let mut app = ready_app_state(&studio_shell_blank_runtime_config());

    app.project_open.path_input = path.display().to_string();
    let offset = egui::vec2(35.0, -18.0);
    app.update_canvas_viewport_offset(offset);
    assert_eq!(app.canvas_initial_viewport_fit.offset, offset);
    assert!(!studio_layout_path_for_project(&path).exists());

    app.open_project_from_input();
    assert!(app.project_open.pending_confirmation.is_some());
    app.update_canvas_viewport_offset(egui::vec2(20.0, 10.0));
    assert!(!studio_layout_path_for_project(&path).exists());
    app.confirm_pending_project_open();
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .document_path
            .as_deref(),
        Some(path.as_path())
    );
    app.project_open.path_input.clear();
    app.update_canvas_viewport_offset(egui::vec2(-80.0, 45.0));
    assert_eq!(
        load_persisted_canvas_viewport(&path).unwrap(),
        Some(rf_ui::CanvasPoint::new(-80.0, 45.0))
    );
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn navigation_survives_selection_after_the_frame_snapshot_for_units_and_streams() {
    let (config, path) = flash_drum_local_rules_config();
    let mut app = ready_app_state(&config);
    for command in [
        "inspector.focus_unit:flash-1",
        "inspector.focus_stream:stream-feed",
    ] {
        let old_frame = app.platform_host.snapshot().window_model();
        app.dispatch_ui_command(command);
        render_canvas(&mut app, &old_frame);
        let result = app.canvas_command_result.as_ref().unwrap();
        assert_eq!(result.status_label, "located");
        assert_eq!(result.target.command_id, command);
        let active = app
            .canvas_viewport_navigation
            .active_anchor
            .as_ref()
            .unwrap();
        assert!(
            !active.pending_scroll,
            "current geometry consumes the focus request"
        );
        assert_eq!(
            Some(active.anchor_label.as_str()),
            result.anchor_label.as_deref()
        );
    }
    let _ = fs::remove_file(path);
}

#[test]
fn navigation_relocates_surviving_object_when_topology_changes_layout_slots() {
    let mut app = ready_app_state(&synced_workspace_config());
    app.create_blank_project();
    select_builtin_binary_hydrocarbon_basis(&mut app);
    for (kind, accepts) in [("feed", 1), ("heater", 2), ("flash_drum", 0)] {
        app.dispatch_ui_command(format!("canvas.begin_place_unit.{kind}"));
        app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(100.0, 80.0));
        for _ in 0..accepts {
            accept_focused_canvas_recommendation(&mut app);
        }
    }
    let before = app.platform_host.snapshot().window_model();
    let target = before
        .canvas
        .widget
        .view()
        .viewport
        .focus
        .as_ref()
        .unwrap()
        .clone();
    accept_focused_canvas_recommendation(&mut app);
    let after = app.platform_host.snapshot().window_model();
    let focus = after.canvas.widget.view().viewport.focus.as_ref().unwrap();
    assert_eq!(focus.target_id, target.target_id);
    assert_ne!(
        focus.anchor_label, target.anchor_label,
        "fixture must exercise slot renumbering"
    );
    app.reconcile_canvas_viewport_navigation(after.canvas.widget.view());
    let result = app.canvas_command_result.as_ref().unwrap();
    assert_eq!(result.status_label, "located");
    assert_eq!(
        result.anchor_label.as_deref(),
        Some(focus.anchor_label.as_str())
    );
}

#[test]
fn clearing_selection_does_not_report_existing_object_as_expired() {
    let (config, path) = flash_drum_local_rules_config();
    let mut app = ready_app_state(&config);
    app.dispatch_ui_command("inspector.focus_unit:flash-1");
    app.dispatch_event(StudioGuiEvent::WindowTriggerRequested {
        window_id: app.current_window_id().unwrap(),
        trigger: StudioRuntimeTrigger::ClearInspectorTarget,
    });
    let window = app.platform_host.snapshot().window_model();
    app.reconcile_canvas_viewport_navigation(window.canvas.widget.view());
    assert!(app.canvas_command_result.is_none());
    assert!(app.canvas_viewport_navigation.active_anchor.is_none());
    let _ = fs::remove_file(path);
}

fn paint_located_object(app: &mut ReadyAppState, ctx: &egui::Context, stream: bool) -> egui::Rect {
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500.0, 350.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_canvas_drop_surface(ui, ui.available_width());
            });
        },
    );
    if stream {
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        assert!(labels.contains(&"Feed (stream-feed)"));
        assert!(!labels.contains(&"Liquid Outlet") && !labels.contains(&"Vapor Outlet"));
    }
    output
        .shapes
        .iter()
        .find_map(|shape| {
            let bounds = match &shape.shape {
                egui::Shape::Circle(circle)
                    if stream
                        && circle.radius == 13.0
                        && circle.stroke.color == egui::Color32::from_rgb(210, 128, 38) =>
                {
                    egui::Rect::from_center_size(circle.center, egui::Vec2::splat(26.0))
                }
                egui::Shape::Rect(r)
                    if !stream
                        && r.fill == egui::Color32::from_rgba_unmultiplied(210, 128, 38, 28) =>
                {
                    r.rect
                }
                _ => return None,
            };
            shape.clip_rect.contains_rect(bounds).then_some(bounds)
        })
        .expect("the entire navigation highlight must be inside the painted canvas on this frame")
}

#[test]
fn far_objects_are_revealed_once_without_moving_equipment_or_replacing_the_saved_view() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("far-canvas").unwrap();
    let path = temp.path().join("example.rfproj.json");
    write_project_file(&path, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    radishflow_studio::save_persisted_canvas_unit_positions(
        &path,
        &[
            ("feed-1".into(), rf_ui::CanvasPoint::new(40.0, 60.0)),
            ("heater-1".into(), rf_ui::CanvasPoint::new(6200.0, 3100.0)),
            ("flash-1".into(), rf_ui::CanvasPoint::new(6600.0, 3200.0)),
        ]
        .into(),
    )
    .unwrap();
    save_persisted_canvas_viewport(&path, rf_ui::CanvasPoint::new(0.0, 0.0)).unwrap();
    let layout = studio_layout_path_for_project(&path);
    let files = (fs::read(&path).unwrap(), fs::read(&layout).unwrap());
    let config = StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    };
    let mut app = ready_app_state(&config);
    app.dispatch_ui_command("run_panel.run_manual");
    let snapshot = rf_ui::latest_snapshot(&app.platform_host.modeling_inputs().workspace)
        .expect("current baseline")
        .clone();
    let ctx = egui::Context::default();

    app.dispatch_ui_command("inspector.focus_unit:feed-1");
    paint_located_object(&mut app, &ctx, false);
    assert_eq!(app.canvas_initial_viewport_fit.offset, egui::Vec2::ZERO);

    for (command, stream) in [
        ("inspector.focus_unit:heater-1", false),
        ("inspector.focus_stream:stream-feed", true),
        ("inspector.focus_unit:feed-1", false),
    ] {
        app.dispatch_ui_command(command);
        let first = paint_located_object(&mut app, &ctx, stream);
        let offset = app.canvas_initial_viewport_fit.offset;
        assert_eq!(paint_located_object(&mut app, &ctx, stream), first);
        app.dispatch_ui_command(command);
        assert_eq!(paint_located_object(&mut app, &ctx, stream), first);
        assert_eq!(app.canvas_initial_viewport_fit.offset, offset);
    }
    let panned_offset = egui::vec2(-1200.0, -800.0);
    app.canvas_initial_viewport_fit.set_offset(panned_offset);
    let frame = app.platform_host.snapshot().window_model();
    render_canvas(&mut app, &frame);
    assert_eq!(app.canvas_initial_viewport_fit.offset, panned_offset);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(
        matches!(workspace.flow_result(), rf_ui::result_query::FlowResultView::Current { snapshot: current, .. } if current == &snapshot)
    );
    assert_eq!(
        (fs::read(&path).unwrap(), fs::read(&layout).unwrap()),
        files
    );
    // The highlighted heater is far from the remembered manual viewport.
    app.dispatch_ui_command("inspector.focus_unit:heater-1");
    paint_located_object(&mut app, &ctx, false);
    assert_ne!(app.canvas_initial_viewport_fit.offset, egui::Vec2::ZERO);
    let copy = temp.path().join("copy.rfproj.json");
    app.request_save_project_as(copy.clone(), true);
    if app.pending_format_upgrade.is_some() {
        assert!(app.confirm_format_upgrade());
    }
    assert_eq!(
        load_persisted_canvas_viewport(&copy).unwrap(),
        Some(rf_ui::CanvasPoint::new(0.0, 0.0))
    );
    assert_eq!(
        (fs::read(&path).unwrap(), fs::read(&layout).unwrap()),
        files
    );
    app.open_project(copy, "project copy");
    assert_eq!(
        app.canvas_initial_viewport_fit,
        CanvasInitialViewportFitState::restore(egui::Vec2::ZERO)
    );
    app.open_project(path, "project");
    assert_eq!(app.canvas_initial_viewport_fit.offset, egui::Vec2::ZERO);
}
