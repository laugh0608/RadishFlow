use super::*;

#[test]
fn save_and_close_retries_only_the_failed_layout_after_the_project_is_saved() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("close-layout-retry").unwrap();
    let path = temp.path().join("recycle.rfproj.json");
    let original = include_bytes!(
        "../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
    );
    fs::write(&path, original).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        rf_types::units::DisplayUnitSet::engineering(),
    ))
    .unwrap();
    let layout = studio_layout_path_for_project(&path);
    fs::write(&layout, b"damaged layout").unwrap();
    app.update_canvas_viewport_offset(egui::vec2(42.0, -17.0));
    assert!(!app.close_current_window_for_viewport_request());
    assert!(
        !app.save_pending_close_window(),
        "keep the window for layout recovery"
    );
    assert_eq!(app.logical_window_count(), 1);
    assert!(app.pending_format_upgrade.is_none());
    let notice = app.project_open.notice.clone().unwrap();
    assert_eq!(notice.level, ProjectOpenNoticeLevel::Warning);
    assert!(notice.detail.contains(layout.to_str().unwrap()));
    assert!(
        !app.platform_host
            .snapshot()
            .runtime
            .workspace_document
            .has_unsaved_changes
    );
    assert_ne!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(&layout).unwrap(), b"damaged layout");
    assert!(!app.close_current_window_for_viewport_request());
    assert_eq!(app.project_open.notice.as_ref(), Some(&notice));

    // A layout-only retry must preserve even an external edit to the saved file.
    let external = [fs::read(&path).unwrap().as_slice(), b"\n"].concat();
    fs::write(&path, &external).unwrap();
    assert!(!app.save_pending_close_window());
    assert_eq!(fs::read(&path).unwrap(), external);
    fs::remove_file(&layout).unwrap();
    assert!(app.save_pending_close_window());
    assert_eq!(app.logical_window_count(), 0);
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(
        load_persisted_canvas_viewport(&path).unwrap(),
        Some(rf_ui::CanvasPoint::new(42.0, -17.0))
    );
}

#[test]
fn save_and_close_keeps_the_upgrade_result_when_the_user_discards_the_failed_layout() {
    let (config, path) = flash_drum_local_rules_synced_config();
    let mut app = ready_app_state(&config);
    accept_focused_canvas_recommendation(&mut app);
    let layout = studio_layout_path_for_project(&path);
    fs::write(&layout, b"damaged layout").unwrap();
    assert!(!app.close_current_window_for_viewport_request());
    assert!(!app.save_pending_close_window());
    assert!(app.pending_format_upgrade.is_some());
    assert!(app.confirm_format_upgrade());
    assert!(!app.finish_saved_close());
    let saved = read_project_file(&path).unwrap();
    assert_eq!(
        stored_unit_port_stream_id(&saved, "flash-1", "vapor"),
        Some("stream-flash-1-vapor")
    );
    assert!(!app.close_current_window_for_viewport_request());
    assert!(app.confirm_pending_close_window());
    assert_eq!(app.logical_window_count(), 0);
    assert_eq!(fs::read(&layout).unwrap(), b"damaged layout");
    fs::remove_file(layout).unwrap();
    fs::remove_file(path).unwrap();
}

#[test]
fn layout_retry_with_an_unsubmitted_edit_keeps_the_close_confirmation_open() {
    let (config, path) = flash_drum_local_rules_synced_config();
    let mut app = ready_app_state(&config);
    accept_focused_canvas_recommendation(&mut app);
    let layout = studio_layout_path_for_project(&path);
    fs::write(&layout, b"damaged layout").unwrap();
    assert!(!app.close_current_window_for_viewport_request());
    assert!(!app.save_pending_close_window());
    assert!(app.confirm_format_upgrade());
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&layout).unwrap();

    app.dispatch_ui_command("inspector.focus_unit:heater-1");
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id("unit:heater-1:outlet_temperature_k"),
        "1e-",
    );
    let edit = app
        .platform_host
        .snapshot()
        .runtime
        .workspace_document
        .input_edits;
    // The old confirmation cannot discard the newly edited field.
    assert!(!app.confirm_pending_close_window());
    assert!(!app.save_pending_close_window());
    assert!(read_studio_layout_file(&layout).is_ok());
    assert!(app.project_open.pending_close_window_confirmation.is_some());
    app.cancel_pending_close_window();
    assert_eq!(app.logical_window_count(), 1);
    assert_eq!(
        app.platform_host
            .snapshot()
            .runtime
            .workspace_document
            .input_edits,
        edit
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::remove_file(layout).unwrap();
    fs::remove_file(path).unwrap();
}

#[test]
fn untitled_close_reviews_the_overwrite_in_the_modal_before_saving_and_exiting() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("untitled-close-overwrite").unwrap();
    let target = temp.path().join("target.rfproj.json");
    write_project_file(&target, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    let original = fs::read(&target).unwrap();
    let layout = studio_layout_path_for_project(&target);
    save_persisted_canvas_viewport(&target, rf_ui::CanvasPoint::new(-13.0, 7.0)).unwrap();
    let layout_before = fs::read(&layout).unwrap();
    let mut app = ready_app_state(&synced_workspace_config());
    app.locale = StudioShellLocale::En;
    app.create_blank_project();
    app.dispatch_ui_command("project.property_package.select:binary-hydrocarbon-lite-v1");
    app.dispatch_ui_command("project.component.select:methane");
    app.update_canvas_viewport_offset(egui::vec2(50.0, 26.0));
    let before = app.project_departure_checkpoint();
    assert!(!app.close_current_window_for_viewport_request());

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = |app: &mut ReadyAppState, key: Option<egui::Key>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(880.0, 640.0),
                )),
                focused: true,
                events: key
                    .map(|key| egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            },
            |ctx| app.update(ctx),
        )
    };
    let focused = |app: &mut ReadyAppState| {
        let tree = frame(app, None).platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
            .map(str::to_owned)
    };

    for key in [egui::Key::Escape, egui::Key::Enter, egui::Key::Tab] {
        app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(target.clone())));
        assert!(!app.save_pending_close_window());
        let _ = frame(&mut app, None);
        assert_eq!(focused(&mut app).as_deref(), Some("Cancel Save As"));
        let _ = frame(&mut app, Some(key));
        if key == egui::Key::Tab {
            assert_eq!(focused(&mut app).as_deref(), Some("Overwrite"));
            let output = frame(&mut app, Some(egui::Key::Enter));
            assert!(
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::Close)
            );
        } else {
            assert!(app.project_open.pending_save_as_overwrite.is_none());
            assert!(app.project_open.pending_close_window_confirmation.is_some());
            assert_eq!(app.project_departure_checkpoint(), before);
            assert_eq!(fs::read(&target).unwrap(), original);
            assert_eq!(fs::read(&layout).unwrap(), layout_before);
            let _ = frame(&mut app, None);
        }
    }
    assert_eq!(app.logical_window_count(), 0);
    assert_ne!(fs::read(target.as_path()).unwrap(), original);
    assert_eq!(
        read_project_file(&target)
            .unwrap()
            .document
            .flowsheet
            .components
            .len(),
        1
    );
    assert_eq!(
        load_persisted_canvas_viewport(&target).unwrap(),
        Some(rf_ui::CanvasPoint::new(50.0, 26.0))
    );
}
