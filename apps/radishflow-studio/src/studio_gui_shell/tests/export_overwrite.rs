use super::*;
use equipment::CalculationTableFormat as Format;
use std::path::Path;

pub(super) fn check_accessible_overwrite(
    app: &mut ReadyAppState,
    path: &Path,
    background_label: &str,
    dialog_action: &str,
    open: impl FnOnce(&mut ReadyAppState),
    check_background: impl FnOnce(&ReadyAppState),
) {
    use super::reconnect_picker::{click, node};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    app.locale = StudioShellLocale::En;
    let frame = |app: &mut ReadyAppState, event: Option<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 920.0),
                )),
                focused: true,
                events: event.into_iter().collect(),
                ..Default::default()
            },
            |ctx| app.update(ctx),
        )
        .platform_output
        .accesskit_update
        .unwrap()
    };
    frame(app, None);
    let initial = frame(app, None);
    let background = node(&initial, background_label);
    let workspace = initial
        .nodes
        .iter()
        .find(|(_, n)| n.children().contains(&background))
        .unwrap()
        .0;
    fs::write(path, b"original").unwrap();
    open(app);
    frame(app, None);
    let modal = frame(app, Some(click(background)));
    check_background(app);
    assert!(app.export_overwrite_pending());
    assert_eq!(fs::read(path).unwrap(), b"original");
    let (_, container) = modal.nodes.iter().find(|(id, _)| *id == workspace).unwrap();
    assert!(container.is_hidden() && container.children().contains(&background));
    let action = node(&modal, dialog_action);
    let root = modal.tree.as_ref().unwrap().root;
    let (_, root_node) = modal.nodes.iter().find(|(id, _)| *id == root).unwrap();
    assert!(root_node.children().contains(&action));
    assert_eq!(modal.focus, node(&modal, "Cancel export"));
    frame(app, Some(click(action)));
    assert!(!app.export_overwrite_pending());
    let closed = frame(app, None);
    assert!(
        closed.nodes.iter().any(|(id, n)| *id == workspace
            && !n.is_hidden()
            && n.children().contains(&background))
    );
}

pub(super) fn check_close_during_export(app: &mut ReadyAppState, path: &Path) {
    let ctx = egui::Context::default();
    let checkpoint = app.project_departure_checkpoint();
    let original = fs::read(path).unwrap();
    let quit = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Q,
            physical_key: Some(egui::Key::Q),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        focused: true,
        ..Default::default()
    };
    let close = crate::studio_gui_shell::timer_tests::close_raw_input();
    for input in [quit, close] {
        let native_close = input.viewport().close_requested();
        let output = ctx.run(input, |ctx| app.update(ctx));
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert_eq!(app.logical_window_count(), 1);
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        if native_close {
            assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        }
        assert!(app.project_open.pending_close_window_confirmation.is_none());
        assert!(app.pending_result_export.is_some() || app.equipment.pending_export.is_some());
        assert_eq!(app.project_departure_checkpoint(), checkpoint);
        assert_eq!(fs::read(path).unwrap(), original);
    }
}

pub(super) fn check_target_changes(
    app: &mut ReadyAppState,
    path: &Path,
    select: impl Fn(&mut ReadyAppState, &Path),
    confirm: fn(&mut ReadyAppState),
    cancel: fn(&mut ReadyAppState),
) {
    select(app, path);
    let expected = fs::read(path).unwrap();
    let pending = |app: &ReadyAppState| {
        app.pending_result_export.is_some() || app.equipment.pending_export.is_some()
    };

    let assert_expired = |app: &ReadyAppState| {
        assert!(!pending(app));
        let notice = app.project_open.notice.as_ref().unwrap();
        assert_eq!(notice.level, ProjectOpenNoticeLevel::Warning);
        assert!(notice.detail.contains(&path.display().to_string()));
    };

    // Only the final byte in a later read buffer changes.
    let mut external = vec![b'a'; 32 * 1024 + 57];
    fs::write(path, &external).unwrap();
    select(app, path);
    assert!(pending(app));
    *external.last_mut().unwrap() = b'b';
    fs::write(path, &external).unwrap();
    confirm(app);
    assert_eq!(fs::read(path).unwrap(), external);
    assert_expired(app);

    select(app, path);
    assert!(pending(app));
    cancel(app);
    confirm(app);
    assert_eq!(fs::read(path).unwrap(), external);
    select(app, path);
    assert!(pending(app));
    confirm(app);
    assert!(fs::read(path).unwrap() == expected);

    select(app, path);
    assert!(pending(app));
    fs::remove_file(path).unwrap();
    confirm(app);
    assert!(!path.try_exists().unwrap());
    assert_expired(app);

    select(app, path);
    assert!(!pending(app));
    assert!(fs::read(path).unwrap() == expected);
    fs::remove_file(path).unwrap();
}

pub(super) fn check_equipment_formats(
    app: &mut ReadyAppState,
    path: &Path,
    select: impl Fn(&mut ReadyAppState, Format, &Path),
) {
    for format in [Format::Csv, Format::Json] {
        check_target_changes(
            app,
            &path.with_extension(format.extension()),
            |app, path| select(app, format, path),
            ReadyAppState::confirm_equipment_export,
            ReadyAppState::cancel_equipment_export,
        );
    }
}
