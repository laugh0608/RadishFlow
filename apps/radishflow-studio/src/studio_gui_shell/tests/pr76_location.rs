use super::{modeling_problems::numeric, *};
use egui::accesskit::Role;

#[test]
fn pr76_flash_hint_focuses_pressure_without_applying_or_discarding_other_drafts() {
    let mut app = ready_app_state(&synced_workspace_config());
    app.locale = StudioShellLocale::ZhCn;
    app.enable_background_runs();
    app.create_pr76_project();
    for (kind, x) in [("flash_drum", 460.0), ("valve", 320.0)] {
        app.dispatch_ui_command(format!("canvas.begin_place_unit.{kind}"));
        app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(x, 40.0));
    }
    app.locate_pr76_input(&UnitId::new("valve-1"), false);
    let key = "unit:valve-1:outlet_pressure_pa";
    let mut draft = numeric(&app, key);
    assert!(app.edit_numeric_field(
        &mut draft,
        rf_ui::NumericEditEvent::ReplaceText("1e-".into())
    ));
    let before = app.platform_host.document().clone();
    let flash = UnitId::new("flash-1");
    assert_eq!(
        before
            .flowsheet
            .unit(&flash)
            .unwrap()
            .parameters
            .outlet_pressure_pa,
        None
    );

    app.screen = StudioShellScreen::Run;
    app.locate_pr76_input(&flash, true);
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_eq!(
        app.right_sidebar_tab,
        StudioShellRightSidebarTab::ModuleSettings
    );
    assert!(!app.modeling_problems.is_field_page());
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = |app: &mut ReadyAppState, events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 1000.0),
                )),
                focused: true,
                events,
                ..Default::default()
            },
            |ctx| app.update(ctx),
        )
        .platform_output
        .accesskit_update
        .unwrap()
    };
    frame(&mut app, vec![]);
    let tree = frame(&mut app, vec![]);
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus && node.role() == Role::TextInput)
    );
    frame(&mut app, vec![egui::Event::Text("2000000".into())]);
    assert_eq!(
        numeric(&app, "unit:flash-1:outlet_pressure_pa").text,
        "2000000"
    );
    assert_eq!(app.platform_host.document(), &before);
    app.locate_pr76_input(&UnitId::new("valve-1"), false);
    let preserved = numeric(&app, key);
    assert_eq!(preserved.text, "1e-");
    assert_eq!(preserved.generation, draft.generation);
    assert!(app.pending_input_action.is_none());
}

#[test]
fn pr76_location_ignores_other_workflows_and_deleted_targets() {
    let mut app = ready_app_state(&synced_workspace_config());
    let id = UnitId::new("flash-1");
    assert!(
        app.platform_host
            .document()
            .flowsheet
            .units
            .contains_key(&id)
    );
    app.screen = StudioShellScreen::Results;
    app.locate_pr76_input(&id, true);
    assert_eq!(app.screen, StudioShellScreen::Results);
    app.create_pr76_project();
    assert!(app.is_pr76_authoring());
    app.screen = StudioShellScreen::Property;
    app.locate_pr76_input(&id, true);
    assert_eq!(app.screen, StudioShellScreen::Property);
}
