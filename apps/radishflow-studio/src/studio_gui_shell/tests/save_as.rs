use super::*;

#[cfg(any(unix, windows))]
mod native_path {
    use super::*;
    use rf_types::units::DisplayUnitSet;
    use std::ffi::OsString;
    use std::path::Path;

    fn native_component() -> OsString {
        #[cfg(unix)]
        let component = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(b"project-\x80".to_vec())
        };
        #[cfg(windows)]
        let component = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xd800])
        };
        component
    }

    fn edited_project(root: &Path) -> (ReadyAppState, PathBuf, PathBuf) {
        let native = root.join(native_component()).join("case.rfproj.json");
        let displayed = PathBuf::from(native.display().to_string());
        assert_ne!(native, displayed);
        fs::create_dir(displayed.parent().unwrap()).unwrap();
        fs::write(
            &displayed,
            include_bytes!("../../../tests/fixtures/dual-feed-r2.rfproj.json"),
        )
        .unwrap();
        let config = StudioRuntimeConfig {
            project_path: displayed.clone(),
            ..synced_workspace_config()
        };
        let mut app = ReadyAppState::from_config(&config, root.join("preferences.json")).unwrap();
        app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
            DisplayUnitSet::engineering(),
        ))
        .unwrap();
        (app, native, displayed)
    }

    // Preserve the session, revision and all edits. Only the underlying path changes.
    fn change_path(app: &mut ReadyAppState, path: &Path) {
        let mut state = app.platform_host.modeling_inputs().clone();
        state.workspace.document_path = Some(path.to_owned());
        let config = StudioRuntimeConfig {
            project_path: path.to_owned(),
            ..synced_workspace_config()
        };
        app.platform_host = StudioGuiPlatformHost::from_project_app(&config, state).unwrap();
        app.dispatch_event(StudioGuiEvent::OpenWindowRequested);
        assert!(app.current_window_id().is_some());
    }

    #[test]
    fn layout_read_and_write_never_use_the_display_alias() {
        let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("layout-native").unwrap();
        let mut name = native_component();
        name.push(".rfproj.json");
        let native = temp.path().join(name);
        let alias = PathBuf::from(native.display().to_string());
        let fixture = include_bytes!("../../../tests/fixtures/dual-feed-r2.rfproj.json");
        fs::write(&alias, fixture).unwrap();
        let native_project = fs::write(&native, fixture);
        let alias_layout = studio_layout_path_for_project(&alias);
        let offset = rf_ui::CanvasPoint::new(31.0, 77.0);
        save_persisted_canvas_viewport(&alias, offset).unwrap();
        let before = fs::read(&alias_layout).unwrap();
        let read = load_persisted_canvas_viewport(&native);
        let new_offset = rf_ui::CanvasPoint::new(9.0, 19.0);
        let write = save_persisted_canvas_viewport(&native, new_offset);
        assert_eq!(fs::read(&alias_layout).unwrap(), before);
        assert_eq!(
            load_persisted_canvas_viewport(&alias).unwrap(),
            Some(offset)
        );
        // An unsupported native name can fail, but must never fall back to the alias.
        assert_eq!(
            write.is_ok(),
            native_project.is_ok(),
            "{native_project:?} {write:?}"
        );
        if native_project.is_ok() {
            assert_eq!(read.unwrap(), None);
            assert_eq!(
                load_persisted_canvas_viewport(&native).unwrap(),
                Some(new_offset)
            );
        } else {
            assert!(!matches!(read, Ok(Some(_))));
            assert!(!studio_layout_path_for_project(&native).exists());
        }
    }

    #[test]
    fn export_reserves_the_native_layout_name_before_it_exists() {
        let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("export-native").unwrap();
        let (mut app, _, _) = edited_project(temp.path());
        let mut project = native_component();
        project.push(".rfproj.json");
        change_path(&mut app, &temp.path().join(project));
        let mut name = native_component();
        name.push(".rfstudio-layout.json");
        let layout = temp.path().join(name);
        assert!(app.select_export_target(layout.clone()).is_none());
        assert_eq!(
            app.project_open.notice.as_ref().unwrap().level,
            ProjectOpenNoticeLevel::Warning
        );
        assert!(!layout.exists());
    }

    #[test]
    fn unsupported_current_path_preserves_recent_preferences_and_does_not_hide_the_alias() {
        use radishflow_studio::{
            StudioGuiWindowHomeCaseTileSource as Source,
            StudioGuiWindowHomeCaseTileStatus as Status,
        };
        let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("recent-native").unwrap();
        let (mut app, native, displayed) = edited_project(temp.path());
        assert!(
            app.record_and_persist_recent_project(displayed.clone())
                .is_none()
        );
        // Distinguish preserving the original bytes from rewriting the same entries.
        let before = [fs::read(&app.preferences_path).unwrap().as_slice(), b"\n"].concat();
        fs::write(&app.preferences_path, &before).unwrap();
        change_path(&mut app, &native);
        let edited = app.project_departure_checkpoint();
        let notice = app
            .record_and_persist_recent_project(native.clone())
            .unwrap();
        assert_eq!(notice.level, ProjectOpenNoticeLevel::Warning);
        assert_eq!(
            app.project_open.recent_projects,
            std::slice::from_ref(&displayed)
        );
        assert_eq!(fs::read(&app.preferences_path).unwrap(), before);
        assert_eq!(
            load_recent_project_paths(&app.preferences_path).unwrap(),
            std::slice::from_ref(&displayed)
        );
        assert!(app.project_open.entered_path().is_none());
        assert!(app.home_selected_current_workspace);
        assert!(app.home_selected_recent_project.is_none());
        let window = app.window_model_with_shell_home(&app.platform_host.snapshot());
        let tiles = &window.home.recent_case_tiles;
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].source, Source::Current);
        assert_eq!(tiles[0].status, Status::Current);
        assert_eq!(tiles[1].source, Source::Recent);
        assert_eq!(tiles[1].status, Status::Ready);
        assert_eq!(tiles[0].path_text, tiles[1].path_text);
        app.open_selected_recent_project_or_picker();
        assert_eq!(app.project_departure_checkpoint(), edited);
        assert!(app.project_open.pending_confirmation.is_none());
        app.home_selected_current_workspace = false;
        app.home_selected_recent_project = Some(displayed.clone());
        app.open_selected_recent_project_or_picker();
        assert_eq!(
            app.project_open
                .pending_confirmation
                .as_ref()
                .unwrap()
                .project_path,
            displayed
        );
        app.cancel_pending_project_open();
        assert_eq!(app.project_departure_checkpoint(), edited);
        assert_eq!(fs::read(&app.preferences_path).unwrap(), before);
        app.open_selected_recent_project_or_picker();
        app.confirm_pending_project_open();
        assert_eq!(app.current_project_path(), Some(displayed.as_path()));
        assert_eq!(app.project_open.entered_path(), Some(displayed.clone()));
        let restarted = ReadyAppState::from_config(
            &StudioRuntimeConfig {
                project_path: displayed.clone(),
                ..synced_workspace_config()
            },
            app.preferences_path.clone(),
        )
        .unwrap();
        assert_eq!(restarted.project_open.recent_projects, [displayed]);
    }

    #[test]
    fn picker_does_not_copy_a_lossy_name_into_the_open_field() {
        let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("picker-native").unwrap();
        let (mut app, native, displayed) = edited_project(temp.path());
        let edited = app.project_departure_checkpoint();
        app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(native.clone())));
        app.open_project_from_picker();
        assert_eq!(
            app.project_open
                .pending_confirmation
                .as_ref()
                .unwrap()
                .project_path,
            native
        );
        app.cancel_pending_project_open();
        assert!(app.project_open.entered_path().is_none());
        app.open_project_from_input();
        assert!(app.project_open.pending_confirmation.is_none());
        assert_eq!(app.project_departure_checkpoint(), edited);
        assert_eq!(
            ProjectOpenState::from_path_and_recent(&native, vec![]).entered_path(),
            None
        );
        assert_eq!(
            ProjectOpenState::from_path_and_recent(&displayed, vec![]).entered_path(),
            Some(displayed)
        );
    }

    #[test]
    fn ordinary_save_preserves_a_literal_replacement_character() {
        let temp =
            radishflow_studio::PropertyPackageCacheRoot::temporary("save-unicode-path").unwrap();
        let (mut app, _, displayed) = edited_project(temp.path());
        assert!(app.save_project());
        let saved = read_project_file(&displayed).unwrap();
        assert_eq!(
            saved.presentation.display_units,
            DisplayUnitSet::engineering()
        );
        assert!(
            !app.platform_host
                .modeling_inputs()
                .workspace
                .project_save_state()
                .has_unsaved_changes()
        );
    }

    #[test]
    fn same_display_path_requires_new_close_confirmation() {
        let temp =
            radishflow_studio::PropertyPackageCacheRoot::temporary("close-native-path").unwrap();
        let (mut app, native, displayed) = edited_project(temp.path());
        let before = fs::read(&displayed).unwrap();
        assert!(!app.close_current_window_for_viewport_request());
        assert!(app.project_open.pending_close_window_confirmation.is_some());
        change_path(&mut app, &native);
        assert!(!app.confirm_pending_close_window());
        assert_eq!(app.logical_window_count(), 1);
        assert!(app.project_open.pending_close_window_confirmation.is_some());
        assert_eq!(
            app.project_open.notice.as_ref().unwrap().level,
            ProjectOpenNoticeLevel::Warning
        );
        assert!(app.confirm_pending_close_window());
        assert_eq!(fs::read(displayed).unwrap(), before);
    }

    #[test]
    fn same_display_path_invalidates_overwrite_even_if_the_target_has_not_changed() {
        let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("overwrite-native-path")
            .unwrap();
        let (mut app, native, displayed) = edited_project(temp.path());
        let target = temp.path().join("copy.rfproj.json");
        let before = fs::read(&displayed).unwrap();
        fs::write(&target, &before).unwrap();
        assert!(!app.request_save_project_as(target.clone(), true));
        assert!(app.project_open.pending_save_as_overwrite.is_some());
        change_path(&mut app, &native);
        let edited = app.project_departure_checkpoint();
        assert!(!app.confirm_pending_save_as_overwrite());
        assert!(app.project_open.pending_save_as_overwrite.is_none());
        assert!(app.pending_format_upgrade.is_none());
        assert_eq!(app.project_departure_checkpoint(), edited);
        assert_eq!(fs::read(&target).unwrap(), before);
        assert_eq!(fs::read(displayed).unwrap(), before);
    }

    #[test]
    fn ordinary_save_never_writes_the_display_path_alias() {
        let temp =
            radishflow_studio::PropertyPackageCacheRoot::temporary("save-native-path").unwrap();
        let (mut app, native, displayed) = edited_project(temp.path());
        let before = fs::read(&displayed).unwrap();
        // Some filesystems reject non-Unicode components. Exercise the failure
        // path there and a real second file where the native name is supported.
        let native_directory = fs::create_dir(native.parent().unwrap());
        if native_directory.is_ok() {
            fs::write(&native, &before).unwrap();
        }
        change_path(&mut app, &native);
        let edited = app.project_departure_checkpoint();
        let saved = app.save_project();
        assert!(
            fs::read(&displayed).unwrap() == before,
            "display alias was overwritten"
        );
        assert!(!studio_layout_path_for_project(&displayed).exists());
        assert_eq!(saved, native_directory.is_ok(), "{native_directory:?}");
        assert!(app.project_open.pending_save_as_overwrite.is_none());
        assert!(app.pending_format_upgrade.is_none());
        let workspace = &app.platform_host.modeling_inputs().workspace;
        assert_eq!(workspace.document_path.as_deref(), Some(native.as_path()));
        assert_eq!(workspace.project_save_state().has_unsaved_changes(), !saved);
        if saved {
            assert_eq!(
                read_project_file(&native)
                    .unwrap()
                    .presentation
                    .display_units,
                DisplayUnitSet::engineering()
            );
        } else {
            assert_eq!(app.project_departure_checkpoint(), edited);
            assert_eq!(
                app.project_open.notice.as_ref().unwrap().level,
                ProjectOpenNoticeLevel::Error
            );
        }
    }
}

#[test]
fn confirmed_save_as_of_an_automatic_view_keeps_target_window_settings() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("copy-auto-viewport").unwrap();
    let source = temp.path().join("automatic.rfproj.json");
    let target = temp.path().join("target.rfproj.json");
    let original = include_bytes!(
        "../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
    );
    fs::write(&source, original).unwrap();
    fs::write(&target, original).unwrap();
    let layout = studio_layout_path_for_project(&target);
    let stored =
        rf_store::StoredStudioLayoutFile::new(vec![rf_store::StoredStudioWindowLayoutEntry {
            layout_key: "studio.window.owner.slot-1".into(),
            center_area: "canvas".into(),
            panels: vec![],
            stack_groups: vec![],
            region_weights: vec![],
        }])
        .with_canvas_viewport(Some(rf_store::StoredStudioCanvasViewport {
            offset_x: 101.0,
            offset_y: 52.0,
        }));
    rf_store::write_studio_layout_file(&layout, &stored).unwrap();
    let layout_before = fs::read(&layout).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: target.clone(),
        ..synced_workspace_config()
    });
    app.open_project(source.clone(), "automatic view");
    let window = app.platform_host.snapshot().window_model();
    canvas_navigation::render_canvas(&mut app, &window);
    assert!(!app.canvas_initial_viewport_fit.pending);
    app.request_save_project_as(target.clone(), true);
    assert!(app.pending_format_upgrade.is_some());
    assert_eq!(fs::read(&layout).unwrap(), layout_before);
    assert!(app.confirm_format_upgrade());
    let saved = read_studio_layout_file(&layout).unwrap();
    assert_eq!(saved.entries, stored.entries);
    assert!(saved.canvas_viewport.is_none());
    app.open_project(target, "project copy");
    assert_eq!(
        app.canvas_initial_viewport_fit,
        CanvasInitialViewportFitState::default()
    );
    assert!(!studio_layout_path_for_project(&source).exists());
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn ordinary_save_retries_the_copied_viewport_after_a_layout_failure() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("copy-layout-retry").unwrap();
    let source = temp.path().join("source.rfproj.json");
    let target = temp.path().join("target.rfproj.json");
    write_project_file(&source, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    let manual = rf_ui::CanvasPoint::new(123.123456789, -76.5);
    save_persisted_canvas_viewport(&source, manual).unwrap();
    let layout = studio_layout_path_for_project(&target);
    fs::write(&layout, b"damaged layout").unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source,
        ..synced_workspace_config()
    });
    app.request_save_project_as(target.clone(), true);
    if app.pending_format_upgrade.is_some() {
        assert!(app.confirm_format_upgrade());
    }
    assert!(read_project_file(&target).is_ok());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    assert_eq!(fs::read(&layout).unwrap(), b"damaged layout");

    rf_store::write_studio_layout_file(&layout, &rf_store::StoredStudioLayoutFile::new(vec![]))
        .unwrap();
    save_project_with_upgrade_consent(&mut app);
    assert_eq!(
        load_persisted_canvas_viewport(&target).unwrap(),
        Some(manual)
    );
}

#[test]
fn recycle_save_as_requires_fresh_confirmation_after_a_draft_edit() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("recycle-draft-review").unwrap();
    let source = temp.path().join("source.rfproj.json");
    let target = temp.path().join("target.rfproj.json");
    let original = include_bytes!(
        "../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
    );
    fs::write(&source, original).unwrap();
    fs::write(&target, original).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source.clone(),
        ..synced_workspace_config()
    });
    flow_plan::write_fraction(&mut app, "split", 0.5);
    app.dispatch_ui_command("inspector.focus_unit:heater");
    let heater_field = "unit:heater:outlet_temperature_k";
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(heater_field),
        "1e-",
    );
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(target.clone())));
    assert!(!app.save_project_as_from_picker());
    assert!(app.pending_format_upgrade.is_some());
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(heater_field),
        "2e-",
    );
    let edited = app.project_departure_checkpoint();
    let drafts = app
        .platform_host
        .snapshot()
        .runtime
        .workspace_document
        .input_edits;
    assert!(drafts.contains_key(heater_field));
    assert!(!app.confirm_format_upgrade());
    assert_eq!(app.project_departure_checkpoint(), edited);
    assert!(app.project_open.recent_projects.is_empty());
    assert!(!studio_layout_path_for_project(&target).exists());
    assert_eq!(fs::read(&target).unwrap(), original);

    assert!(!app.confirm_pending_save_as_overwrite());
    assert!(app.pending_format_upgrade.is_some());
    assert!(app.confirm_format_upgrade());
    assert_eq!(app.project_open.recent_projects.first(), Some(&target));
    assert_eq!(
        app.platform_host
            .snapshot()
            .runtime
            .workspace_document
            .input_edits,
        drafts
    );
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
    let units = &saved["document"]["flowsheet"]["units"];
    assert_eq!(units["heater"]["parameters"]["outlet_temperature_k"], 380.0);
    assert_eq!(units["split"]["parameters"]["outlet_a_split_fraction"], 0.5);
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn recycle_save_as_retry_prepares_a_fresh_review_after_either_failure() {
    let temp =
        radishflow_studio::PropertyPackageCacheRoot::temporary("recycle-save-retry").unwrap();
    let source = temp.path().join("source.rfproj.json");
    let target = temp.path().join("copy.rfproj.json");
    let original = include_bytes!(
        "../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
    );
    fs::write(&source, original).unwrap();
    fs::write(&target, b"unreadable project").unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source.clone(),
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    app.screen = StudioShellScreen::Run;
    let before = app.project_departure_checkpoint();
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(target.clone())));
    app.save_project_as_from_picker();
    let assert_retry = |app: &mut ReadyAppState| {
        assert_eq!(
            app.project_open.notice.as_ref().unwrap().level,
            ProjectOpenNoticeLevel::Error
        );
        assert!(app.pending_format_upgrade.is_none());
        assert!(
            basic::render_top_bar_texts(app)
                .iter()
                .any(|text| text == "Retry Save As")
        );
        assert_eq!(app.project_departure_checkpoint(), before);
        assert!(app.project_open.recent_projects.is_empty());
        assert!(!studio_layout_path_for_project(&target).exists());
    };
    assert_retry(&mut app);
    app.confirm_pending_save_as_overwrite();
    assert_retry(&mut app);
    assert_eq!(fs::read(&target).unwrap(), b"unreadable project");

    fs::write(&target, original).unwrap();
    app.confirm_pending_save_as_overwrite();
    assert!(matches!(
        app.pending_format_upgrade,
        Some(project_save::PendingFormatUpgrade::FlowPlan {
            overwrite: true,
            ..
        })
    ));
    let external = [original.as_slice(), b"\n"].concat();
    fs::write(&target, &external).unwrap();
    assert!(!app.confirm_format_upgrade());
    assert_retry(&mut app);
    assert_eq!(fs::read(&target).unwrap(), external);

    flow_plan::write_fraction(&mut app, "split", 0.5);
    app.confirm_pending_save_as_overwrite();
    assert!(matches!(
        app.pending_format_upgrade,
        Some(project_save::PendingFormatUpgrade::FlowPlan {
            overwrite: true,
            ..
        })
    ));
    assert_eq!(fs::read(&target).unwrap(), external);
    assert!(app.confirm_format_upgrade());
    assert!(app.project_open.pending_save_as_overwrite.is_none());
    assert_eq!(app.project_open.recent_projects.first(), Some(&target));
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
    assert_eq!(
        saved["document"]["flowsheet"]["units"]["split"]["parameters"]["outlet_a_split_fraction"],
        0.5
    );
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn overwrite_confirmation_preserves_externally_changed_or_removed_target() {
    let source = equipment_storage::v3_file("overwrite-review", false);
    let target = source.with_file_name("copy.rfproj.json");
    let original = fs::read(&source).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source.clone(),
        ..synced_workspace_config()
    });
    let before = app.project_departure_checkpoint();
    for changed in [Some([original.as_slice(), b"\n"].concat()), None] {
        fs::copy(&source, &target).unwrap();
        app.request_save_project_as(target.clone(), true);
        assert!(app.project_open.pending_save_as_overwrite.is_some());
        match &changed {
            Some(bytes) => fs::write(&target, bytes).unwrap(),
            None => fs::remove_file(&target).unwrap(),
        }
        app.confirm_pending_save_as_overwrite();
        match changed {
            Some(bytes) => assert_eq!(fs::read(&target).unwrap(), bytes),
            None => assert!(!target.try_exists().unwrap()),
        }
        assert_eq!(app.project_departure_checkpoint(), before);
        assert!(app.project_open.recent_projects.is_empty());
        assert!(app.pending_format_upgrade.is_none());
        assert!(app.project_open.pending_save_as_overwrite.is_none());
        assert!(!studio_layout_path_for_project(&target).exists());
    }
    assert_eq!(fs::read(&source).unwrap(), original);
    fs::remove_dir_all(source.parent().unwrap()).unwrap();
}

#[test]
fn save_as_retry_reviews_a_newly_created_target_before_overwriting() {
    let source = equipment_storage::v3_file("save-as-retry-review", false);
    let target = source.with_file_name("copy.rfproj.json");
    let original = fs::read(&source).unwrap();
    let other = [original.as_slice(), b"\n"].concat();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source.clone(),
        ..synced_workspace_config()
    });
    let before = app.project_departure_checkpoint();
    fs::create_dir(&target).unwrap();
    app.request_save_project_as(target.clone(), true);
    assert_eq!(
        app.project_open
            .pending_save_as_overwrite
            .as_ref()
            .unwrap()
            .button_label(),
        ShellText::RetrySaveAs
    );
    fs::remove_dir(&target).unwrap();
    fs::write(&target, &other).unwrap();
    app.confirm_pending_save_as_overwrite();
    assert_eq!(
        app.project_open
            .pending_save_as_overwrite
            .as_ref()
            .unwrap()
            .button_label(),
        ShellText::ConfirmSaveAsOverwrite
    );
    app.cancel_pending_save_as_overwrite();
    app.confirm_pending_save_as_overwrite();
    assert_eq!(fs::read(&target).unwrap(), other);
    assert_eq!(app.project_departure_checkpoint(), before);
    assert!(app.project_open.recent_projects.is_empty());
    assert!(!studio_layout_path_for_project(&target).exists());

    app.request_save_project_as(target.clone(), true);
    app.confirm_pending_save_as_overwrite();
    assert_eq!(app.project_open.recent_projects.first(), Some(&target));
    assert_eq!(fs::read(&target).unwrap(), original);
    assert_eq!(fs::read(&source).unwrap(), original);
    fs::remove_dir_all(source.parent().unwrap()).unwrap();
}

#[test]
fn save_as_overwrite_rejects_workspace_edits_and_rechecks_after_upgrade_prompt() {
    let source = equipment_storage::v3_file("save-as-workspace-review", false);
    let target = source.with_file_name("copy.rfproj.json");
    let original = fs::read(&source).unwrap();
    let mut target_bytes = original.clone();
    target_bytes.resize(target_bytes.len() + 32 * 1024, b' ');
    fs::write(&target, &target_bytes).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: source.clone(),
        ..synced_workspace_config()
    });
    app.request_save_project_as(target.clone(), true);
    assert!(app.project_open.pending_save_as_overwrite.is_some());
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        rf_types::units::DisplayUnitSet::engineering(),
    ))
    .unwrap();
    assert!(
        app.platform_host
            .project_save_compatibility(&target)
            .unwrap()
            .is_none()
    );
    let edited = app.project_departure_checkpoint();
    app.confirm_pending_save_as_overwrite();
    assert!(app.pending_format_upgrade.is_none());
    assert_eq!(app.project_departure_checkpoint(), edited);
    assert_eq!(fs::read(&target).unwrap(), target_bytes);

    app.equipment_command(rf_ui::engineering::editor::EquipmentEditorCommand::CreateRatingTask);
    let with_rating = app.project_departure_checkpoint();
    app.request_save_project_as(target.clone(), true);
    app.confirm_pending_save_as_overwrite();
    assert!(app.pending_format_upgrade.is_some());
    *target_bytes.last_mut().unwrap() = b'\n';
    fs::write(&target, &target_bytes).unwrap();
    assert!(!app.confirm_format_upgrade());
    assert_eq!(app.project_departure_checkpoint(), with_rating);
    assert!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .engineering
            .is_dirty()
    );
    assert!(app.project_open.recent_projects.is_empty());
    assert!(!studio_layout_path_for_project(&target).exists());
    assert_eq!(fs::read(&target).unwrap(), target_bytes);
    assert_eq!(fs::read(&source).unwrap(), original);
    fs::remove_dir_all(source.parent().unwrap()).unwrap();
}
