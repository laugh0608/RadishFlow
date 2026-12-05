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
