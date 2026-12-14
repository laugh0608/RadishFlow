use super::*;

fn frame(app: &mut ReadyAppState, ctx: &egui::Context, key: Option<egui::Key>) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 900.0),
            )),
            focused: true,
            events: key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect(),
            ..Default::default()
        },
        |ctx| app.update(ctx),
    )
}

fn assert_focus(output: &egui::FullOutput, expected: &str) {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let node = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
    assert_eq!(node.and_then(|(_, n)| n.label()), Some(expected));
}

#[test]
fn keyboard_overwrite_confirms_only_the_selected_action_in_a_narrow_window() {
    use egui::Key::{Enter, Escape, Tab};
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("result-overwrite").unwrap();
    let project = temp.path().join("recycle.rfproj.json");
    fs::write(
        &project,
        include_bytes!(
            "../../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json"
        ),
    )
    .unwrap();
    for (format, locale, cancel, replace) in [
        (
            ResultExportFormat::SnapshotText,
            StudioShellLocale::ZhCn,
            "取消导出",
            "确认覆盖",
        ),
        (
            ResultExportFormat::RecycleTableCsv,
            StudioShellLocale::En,
            "Cancel export",
            "Replace file",
        ),
    ] {
        let mut app = ready_app_state(&StudioRuntimeConfig {
            project_path: project.clone(),
            ..synced_workspace_config()
        });
        app.locale = locale;
        app.dispatch_ui_command("run_panel.run_manual");
        let snapshot = current_snapshot(&app);
        let path = temp
            .path()
            .join("results".repeat(15))
            .with_extension(format.extension());
        let displayed_path = path.display().to_string();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        fonts::configure_studio_fonts(&ctx);
        for (choose_replace, key) in [
            (false, Enter),
            (true, Escape),
            (true, Enter),
            (false, Enter),
        ] {
            fs::write(&path, "original").unwrap();
            app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.clone())));
            app.export_solve_snapshot_from_picker(&snapshot, format);
            frame(&mut app, &ctx, None);
            let dialog = frame(&mut app, &ctx, None);
            assert_focus(&dialog, cancel);
            let (_, path_rect) = rendered_text_rects(&dialog)
                .into_iter()
                .find(|(text, _)| text == &displayed_path)
                .unwrap();
            assert!(
                path_rect.left() >= 0.0 && path_rect.right() <= 400.0,
                "{path_rect:?}"
            );
            if choose_replace {
                frame(&mut app, &ctx, Some(Tab));
                assert_focus(&frame(&mut app, &ctx, None), replace);
            }
            frame(&mut app, &ctx, Some(key));
            frame(&mut app, &ctx, None);
            assert!(app.pending_result_export.is_none());
            let written = fs::read_to_string(&path).unwrap();
            if choose_replace && key == Enter {
                match format {
                    ResultExportFormat::SnapshotText => {
                        assert_eq!(written, snapshot.light_text_export().unwrap())
                    }
                    ResultExportFormat::RecycleTableCsv => {
                        let snapshot_row = format!(
                            r#""run","","","snapshot_id","",,"{}""#,
                            snapshot.snapshot_id
                        );
                        assert!(written.lines().any(|row| row == snapshot_row));
                    }
                }
            } else {
                assert_eq!(written, "original");
            }
        }
    }
}
