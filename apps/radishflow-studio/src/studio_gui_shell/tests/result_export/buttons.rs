use super::*;
use crate::studio_gui_shell::tests::background_run::drain;

fn frame(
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

fn pointer_event(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn press(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) -> egui::Pos2 {
    let pos = rendered_text_rects(&frame(app, ctx, vec![]))
        .into_iter()
        .find(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("missing button {label}"))
        .1
        .center();
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(pos), pointer_event(pos, true)],
    );
    pos
}

fn check_snapshot_replacement(format: Option<ResultExportFormat>, reopen: bool) {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("snapshot-buttons").unwrap();
    let project = temp.path().join("recycle.rfproj.json");
    fs::write(
        &project,
        include_bytes!(
            "../../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
        ),
    )
    .unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: project.clone(),
        ..synced_workspace_config()
    });
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app);
    let old = current_snapshot(&app);
    let label = match format {
        None => "Copy current results",
        Some(ResultExportFormat::SnapshotText) => "Export current results...",
        Some(ResultExportFormat::RecycleTableCsv) => "Export recycle table (CSV, SI)",
    };
    let ctx = egui::Context::default();
    let pos = press(&mut app, &ctx, label);
    if reopen {
        app.open_project(project, "test");
    }
    app.dispatch_ui_command("run_panel.run_manual");
    drain(&mut app);
    let current = current_snapshot(&app);
    assert_ne!(old.result_guard, current.result_guard);
    if reopen {
        assert_eq!(old.snapshot_id, current.snapshot_id);
        assert_eq!(old.sequence, current.sequence);
    }
    let path = temp
        .path()
        .join("output")
        .with_extension(format.map_or("txt", |f| f.extension()));
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.clone())));
    let released = frame(&mut app, &ctx, vec![pointer_event(pos, false)]);
    assert!(
        !released
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_))),
        "old press copied a new result"
    );
    assert!(!path.exists(), "old press exported a new result");

    let pos = press(&mut app, &ctx, label);
    let released = frame(&mut app, &ctx, vec![pointer_event(pos, false)]);
    match format {
        None => {
            let expected = current.light_text_export().unwrap();
            assert!(released.platform_output.commands.iter().any(
                |cmd| matches!(cmd, egui::OutputCommand::CopyText(text) if text == &expected)
            ));
        }
        Some(ResultExportFormat::SnapshotText) => {
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                current.light_text_export().unwrap()
            );
        }
        Some(ResultExportFormat::RecycleTableCsv) => {
            let csv = fs::read_to_string(path).unwrap();
            let snapshot_row =
                format!(r#""run","","","snapshot_id","",,"{}""#, current.snapshot_id);
            assert!(csv.lines().any(|line| line == snapshot_row));
        }
    }
}

#[test]
fn rerun_during_copy_press() {
    check_snapshot_replacement(None, false);
}

#[test]
fn rerun_during_txt_export_press() {
    check_snapshot_replacement(Some(ResultExportFormat::SnapshotText), false);
}

#[test]
fn rerun_during_recycle_csv_export_press() {
    check_snapshot_replacement(Some(ResultExportFormat::RecycleTableCsv), false);
}

#[test]
fn reopen_reusing_snapshot_number_during_copy_press() {
    check_snapshot_replacement(None, true);
}

#[test]
fn reopen_reusing_snapshot_number_during_txt_export_press() {
    check_snapshot_replacement(Some(ResultExportFormat::SnapshotText), true);
}
