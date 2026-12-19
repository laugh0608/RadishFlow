use super::*;

mod buttons;
mod overwrite_dialog;

pub(super) fn result_output_frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let window = app.platform_host.snapshot().window_model();
    ctx.run(
        egui::RawInput {
            events,
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_result_output_actions(ui, &window);
            });
        },
    )
}

pub(super) fn current_snapshot(
    app: &ReadyAppState,
) -> radishflow_studio::StudioGuiWindowSolveSnapshotModel {
    app.platform_host
        .snapshot()
        .window_model()
        .runtime
        .latest_solve_snapshot
        .unwrap()
}

fn solved_app() -> ReadyAppState {
    let mut app = ready_app_state(&synced_workspace_config());
    app.dispatch_ui_command("run_panel.run_manual");
    app
}

fn output_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "rf-result-export-{name}-{}.txt",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

#[test]
fn result_export_rejects_stale_missing_and_replaced_snapshots() {
    let mut app = solved_app();
    let old = current_snapshot(&app);
    app.dispatch_ui_command("run_panel.run_manual");
    let new = current_snapshot(&app);
    assert_ne!(old.snapshot_id, new.snapshot_id);
    let path = output_path("stale");
    for snapshot in [&old, &new] {
        if snapshot == &new {
            app.dispatch_ui_command("canvas.begin_place_unit.heater");
            app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(500.0, 200.0));
            assert!(
                app.platform_host
                    .snapshot()
                    .window_model()
                    .runtime
                    .latest_solve_snapshot
                    .is_none()
            );
        }
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            app.copy_solve_snapshot_to_clipboard(ctx, snapshot)
        });
        assert!(
            !output
                .platform_output
                .commands
                .iter()
                .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
        );
        app.export_solve_snapshot_to_path(snapshot, path.clone());
        assert!(!path.exists());
        assert_eq!(
            app.project_open.notice.as_ref().unwrap().level,
            ProjectOpenNoticeLevel::Warning
        );
    }
    let (config, project_path) = blank_workspace_config();
    let mut missing = ready_app_state(&config);
    missing.export_solve_snapshot_to_path(&old, path.clone());
    assert!(!path.exists());
    fs::remove_file(project_path).unwrap();
}

#[test]
fn accessible_overwrite_blocks_a_background_run_and_allows_cancel() {
    let dir =
        radishflow_studio::PropertyPackageCacheRoot::temporary("result-overwrite-click").unwrap();
    let path = dir.path().join("results.txt");
    let mut app = solved_app();
    app.screen = StudioShellScreen::Run;
    let snapshot = current_snapshot(&app);
    super::export_overwrite::check_accessible_overwrite(
        &mut app,
        &path,
        "Run F5",
        "Cancel export",
        |app| app.export_solve_snapshot_to_path(&snapshot, path.clone()),
        |app| assert_eq!(current_snapshot(app).snapshot_id, snapshot.snapshot_id),
    );
    assert_eq!(fs::read(path).unwrap(), b"original");
}

#[test]
fn close_during_export_preserves_the_clean_project_until_the_result_dialog_is_canceled() {
    let dir =
        radishflow_studio::PropertyPackageCacheRoot::temporary("result-export-close").unwrap();
    let path = dir.path().join("results.txt");
    fs::write(&path, b"original").unwrap();
    let mut app = solved_app();
    app.export_solve_snapshot_to_path(&current_snapshot(&app), path.clone());
    super::export_overwrite::check_close_during_export(&mut app, &path);
    app.cancel_result_export();
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert!(app.close_current_window_for_viewport_request());
    assert_eq!(app.logical_window_count(), 0);
}

#[test]
fn result_export_overwrite_requires_confirmation_and_rechecks_currentness() {
    let mut app = solved_app();
    let snapshot = current_snapshot(&app);
    let path = output_path("overwrite");
    fs::write(&path, "original").unwrap();
    app.export_solve_snapshot_to_path(&snapshot, path.clone());
    assert!(app.pending_result_export.is_some());
    assert_eq!(
        app.focus_context(&egui::Context::default()),
        StudioGuiFocusContext::ModalDialog
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    app.cancel_result_export();
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    app.export_solve_snapshot_to_path(&snapshot, path.clone());
    app.dispatch_ui_command("run_panel.run_manual");
    app.confirm_result_export();
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    app.export_solve_snapshot_to_path(&current_snapshot(&app), path.clone());
    let before = app.platform_host.snapshot().runtime.workspace_document;
    app.confirm_result_export();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        current_snapshot(&app).light_text_export().unwrap()
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );
    fs::remove_file(path).unwrap();
}

struct UnsupportedResultPicker;
impl ProjectFilePicker for UnsupportedResultPicker {
    fn supports_result_export_dialogs(&self) -> bool {
        false
    }
    fn pick_project_file(&mut self) -> Option<PathBuf> {
        unreachable!()
    }
    fn pick_save_project_file(&mut self) -> Option<PathBuf> {
        unreachable!()
    }
    fn pick_result_export_file(&mut self, _: ResultExportFormat) -> Option<PathBuf> {
        panic!("unsupported picker must not open")
    }
}

#[test]
fn result_export_distinguishes_cancel_unsupported_and_write_failure() {
    let mut app = solved_app();
    let snapshot = current_snapshot(&app);
    let before = app.platform_host.snapshot().runtime.workspace_document;
    app.project_file_picker = Box::new(TestProjectFilePicker::new(None));
    app.export_solve_snapshot_from_picker(&snapshot, ResultExportFormat::SnapshotText);
    let canceled = app.project_open.notice.as_ref().unwrap().clone();
    assert_eq!(canceled.level, ProjectOpenNoticeLevel::Info);
    app.project_file_picker = Box::new(UnsupportedResultPicker);
    app.export_solve_snapshot_from_picker(&snapshot, ResultExportFormat::SnapshotText);
    let unsupported = app.project_open.notice.as_ref().unwrap();
    assert_eq!(unsupported.level, ProjectOpenNoticeLevel::Warning);
    assert_ne!(unsupported.title, canceled.title);
    let path = output_path("directory");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("keep"), "original").unwrap();
    app.export_solve_snapshot_to_path(&snapshot, path.clone());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Error
    );
    assert_eq!(fs::read_to_string(path.join("keep")).unwrap(), "original");
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn result_export_rechecks_the_project_path_after_save_as() {
    let mut app = solved_app();
    app.locale = StudioShellLocale::En;
    let snapshot = current_snapshot(&app);
    let target = test_preferences_path("result-project-path").with_file_name("case.txt");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    let original = app
        .platform_host
        .modeling_inputs()
        .workspace
        .document_path
        .as_ref()
        .unwrap();
    fs::copy(original, &target).unwrap();

    app.export_solve_snapshot_to_path(&snapshot, target.clone());
    assert!(app.pending_result_export.is_some());
    app.request_save_project_as(target.clone(), true);
    app.confirm_pending_save_as_overwrite();
    assert!(app.confirm_format_upgrade());
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .document_path
            .as_ref(),
        Some(&target)
    );
    let project_bytes = fs::read(&target).unwrap();

    app.confirm_result_export();
    let notice = app.project_open.notice.as_ref().unwrap();
    assert_eq!(notice.level, ProjectOpenNoticeLevel::Warning);
    assert!(notice.detail.contains("open project file"), "{notice:?}");
    assert_eq!(fs::read(&target).unwrap(), project_bytes);

    app.export_solve_snapshot_to_path(&snapshot, target.with_extension(""));
    assert!(app.pending_result_export.is_none());
    assert_eq!(fs::read(&target).unwrap(), project_bytes);
    let result = target.with_file_name("result.txt");
    app.export_solve_snapshot_to_path(&snapshot, result.clone());
    assert_eq!(
        fs::read_to_string(result).unwrap(),
        snapshot.light_text_export().unwrap()
    );
    fs::remove_dir_all(target.parent().unwrap()).unwrap();
}

#[test]
fn result_export_normalizes_extension_before_overwrite_confirmation() {
    let mut app = solved_app();
    let snapshot = current_snapshot(&app);
    let path = output_path("中文 空格");
    fs::write(&path, "original").unwrap();
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.with_extension(""))));
    app.export_solve_snapshot_from_picker(&snapshot, ResultExportFormat::SnapshotText);
    assert!(app.pending_result_export.is_some());
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    app.cancel_result_export();
    fs::remove_file(path).unwrap();
    for name in ["结果.TXT", "result.txt"] {
        assert_eq!(
            project_picker::ensure_result_extension(
                PathBuf::from(name),
                ResultExportFormat::SnapshotText
            ),
            PathBuf::from(name)
        );
    }
}

#[test]
fn result_export_uses_fresh_payload_and_records_revision_without_changing_project() {
    let mut app = solved_app();
    let current = current_snapshot(&app);
    let mut rendered = current.clone();
    rendered.summary = "outdated render payload".to_string();
    let before = app.platform_host.snapshot().runtime.workspace_document;
    let path = output_path("current");
    app.export_solve_snapshot_to_path(&rendered, path.clone());
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text, current.light_text_export().unwrap());
    let package = current
        .origin
        .as_ref()
        .unwrap()
        .execution()
        .unwrap()
        .package
        .as_ref()
        .unwrap();
    let origin = text.split_once("\nExecution origin\n").unwrap().1;
    assert!(
        origin
            .lines()
            .any(|s| s == format!("package_id: {}", package.package_id))
    );
    assert!(
        origin
            .lines()
            .any(|s| s == format!("payload_fingerprint: {}", package.payload_fingerprint))
    );
    assert!(!origin.contains("project vapor heat capacities"));
    assert!(!text.contains("Sensible energy balances (SI)"));
    assert!(!text.contains("Final tear verification (SI)"));
    assert!(text.contains(&format!("document_revision: {}", before.revision)));
    for unit in [" K", " Pa", " mol/s", " J/mol"] {
        assert!(text.contains(unit), "missing {unit}");
    }
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        before
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn pending_export_keeps_invocation_units_and_new_copy_uses_current_project_units() {
    use rf_types::units::DisplayUnitSet;
    use rf_ui::ProjectPresentationCommand as P;
    let mut app = solved_app();
    let si = current_snapshot(&app);
    app.apply_presentation_command(P::Apply(DisplayUnitSet::engineering()))
        .unwrap();
    let captured = current_snapshot(&app).light_text_export().unwrap();
    let path = output_path("captured-units");
    fs::write(&path, "original").unwrap();
    // Even a prior render payload must use authoritative project units at invocation.
    app.export_solve_snapshot_to_path(&si, path.clone());
    app.apply_presentation_command(P::Apply(DisplayUnitSet::si()))
        .unwrap();
    app.confirm_result_export();
    assert_eq!(fs::read_to_string(&path).unwrap(), captured);
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, &si);
    });
    let expected = si.light_text_export().unwrap();
    assert!(output.platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)
    ));
    fs::remove_file(path).unwrap();
}

#[test]
fn pending_export_rejects_document_edits_and_is_cleared_on_project_switch() {
    let mut app = solved_app();
    let snapshot = current_snapshot(&app);
    let path = output_path("revision-project");
    fs::write(&path, "original").unwrap();
    app.export_solve_snapshot_to_path(&snapshot, path.clone());
    app.dispatch_ui_command("canvas.begin_place_unit.heater");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(500.0, 200.0));
    app.confirm_result_export();
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");

    let mut app = solved_app();
    app.export_solve_snapshot_to_path(&current_snapshot(&app), path.clone());
    let (config, project) = blank_workspace_config();
    app.open_project(config.project_path, "test");
    assert!(app.pending_result_export.is_none());
    app.confirm_result_export();
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    fs::remove_file(path).unwrap();
    fs::remove_file(project).unwrap();
}

#[test]
fn conversion_failure_preserves_file_and_clipboard_without_invalidating_si_result() {
    use rf_types::units::{DisplayUnitSet, MeasurementUnit as U, QuantityKind as Q};
    let project_path = output_path("overflow-input").with_extension("rfproj.json");
    let mut project = feed_heater_flash_binary_hydrocarbon_project();
    project
        .document
        .flowsheet
        .streams
        .get_mut(&StreamId::new("stream-feed"))
        .unwrap()
        .total_molar_flow_mol_s = 1e305;
    write_project_file(&project_path, &project).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: project_path.clone(),
        ..synced_workspace_config()
    });
    app.dispatch_ui_command("run_panel.run_manual");
    let si = current_snapshot(&app);
    assert!(si.presentation_errors.is_empty());
    let before = app.platform_host.snapshot().runtime.latest_solve_snapshot;
    let mut units = DisplayUnitSet::si();
    units.set_unit(Q::MolarFlow, U::MolePerHour).unwrap();
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(units))
        .unwrap();
    assert!(!current_snapshot(&app).presentation_errors.is_empty());
    let path = output_path("overflow-protected");
    fs::write(&path, "original").unwrap();
    app.export_solve_snapshot_to_path(&si, path.clone());
    assert!(app.pending_result_export.is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    // A failed conversion must not open even a supported picker.
    struct MustNotOpenPicker;
    impl ProjectFilePicker for MustNotOpenPicker {
        fn supports_result_export_dialogs(&self) -> bool {
            true
        }
        fn pick_project_file(&mut self) -> Option<PathBuf> {
            unreachable!()
        }
        fn pick_save_project_file(&mut self) -> Option<PathBuf> {
            unreachable!()
        }
        fn pick_result_export_file(&mut self, _: ResultExportFormat) -> Option<PathBuf> {
            panic!("conversion must precede picker")
        }
    }
    app.project_file_picker = Box::new(MustNotOpenPicker);
    app.export_solve_snapshot_from_picker(&si, ResultExportFormat::SnapshotText);
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, &si);
    });
    assert!(
        !output
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
    );
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Error
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.latest_solve_snapshot,
        before
    );
    fs::remove_file(path).unwrap();
    fs::remove_file(project_path).unwrap();
}

#[test]
fn result_review_rejects_identical_ids_from_another_session_and_preserves_drafts() {
    let config = synced_workspace_config();
    let mut first = ready_app_state(&config);
    let mut second = ready_app_state(&config);
    first.dispatch_ui_command("run_panel.run_manual");
    second.dispatch_ui_command("run_panel.run_manual");
    let old = current_snapshot(&first);
    let current = current_snapshot(&second);
    assert_eq!(
        (&old.snapshot_id, old.sequence, old.document_revision),
        (
            &current.snapshot_id,
            current.sequence,
            current.document_revision
        )
    );
    assert_ne!(old.result_guard, current.result_guard);
    let path = output_path("foreign-session");
    second.export_solve_snapshot_to_path(&old, path.clone());
    assert!(!path.exists());
    let key = "stream:stream-feed:pressure_pa";
    second.dispatch_ui_command("inspector.focus_stream:stream-feed");
    second.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(key),
        "123456",
    );
    let before = second.platform_host.modeling_inputs().workspace.clone();
    let old_action = &old.steps[0].unit_action;
    second.dispatch_result_action(old_action);
    assert_eq!(second.platform_host.modeling_inputs().workspace, before);
    let action = &current.steps[0].unit_action;
    assert!(action.result_is_current(&before));
    second.dispatch_result_action(action);
    assert_eq!(
        second
            .platform_host
            .modeling_inputs()
            .workspace
            .drafts
            .fields,
        before.drafts.fields
    );
    assert_eq!(second.platform_host.document(), &before.document);
    let mut missing = action.clone();
    missing.command_id = radishflow_studio::inspector_target_command_id(
        &rf_ui::InspectorTarget::Unit("missing".into()),
    );
    assert!(!missing.result_is_current(&second.platform_host.modeling_inputs().workspace));
    first.dispatch_ui_command("run_panel.run_manual");
    assert!(!old_action.result_is_current(&first.platform_host.modeling_inputs().workspace));
}

#[test]
fn overwrite_confirmation_tracks_export_target() {
    let mut app = solved_app();
    let snapshot = current_snapshot(&app);
    super::export_overwrite::check_target_changes(
        &mut app,
        &output_path("target-change"),
        |app, path| {
            app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.to_owned())));
            app.export_solve_snapshot_from_picker(&snapshot, ResultExportFormat::SnapshotText);
        },
        ReadyAppState::confirm_result_export,
        ReadyAppState::cancel_result_export,
    );
}
