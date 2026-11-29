use super::*;

fn activate(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) -> TreeUpdate {
    let tree = frame(app, ctx, vec![]);
    frame(app, ctx, vec![focus(button_node(&tree, label))]);
    frame(
        app,
        ctx,
        vec![press(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(app, ctx, vec![])
}

fn change_flow(app: &mut ReadyAppState, ctx: &egui::Context) {
    activate(app, ctx, "Edit cold inlet flow");
    frame(
        app,
        ctx,
        vec![press(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    frame(app, ctx, vec![egui::Event::Text("50".into())]);
}

#[test]
fn independent_cold_inlet_draft_cancels_or_saves_and_requires_rerating() {
    let fixture = Fixture::new();
    let path = fixture.project(4, |_| {});
    let original = fs::read(&path).unwrap();
    let ctx = narrow_context();
    let mut app = ready_app_state(&synced_workspace_config());
    app.locale = StudioShellLocale::En;
    app.open_project(path.clone(), "inlet edit");
    frame(&mut app, &ctx, vec![]);
    activate(&mut app, &ctx, "Rate selected case");
    change_flow(&mut app, &ctx);
    let cancelled = activate(&mut app, &ctx, "Cancel");
    assert!(texts(&cancelled).iter().any(|s| s.contains("5521.71")));
    assert_eq!(fs::read(&path).unwrap(), original);
    change_flow(&mut app, &ctx);
    let saved = activate(&mut app, &ctx, "Apply and save");
    assert!(texts(&saved).contains(&"Not yet rated"));
    assert!(!texts(&saved).iter().any(|s| s.contains("5521.71")));
    app.close_read_only_project();
    app.open_project(path.clone(), "reopen saved independent inlet");
    frame(&mut app, &ctx, vec![]);
    let rated = activate(&mut app, &ctx, "Rate selected case");
    assert!(texts(&rated).iter().any(|s| s.contains("5877.49")));
    assert!(texts(&rated).iter().any(|s| s.contains("1 limit exceeded")));
    let after: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let before: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(
        after["engineering"]["tasks"][1],
        before["engineering"]["tasks"][1]
    );
    assert_eq!(
        after["document"]["flowsheet"],
        before["document"]["flowsheet"]
    );
}

#[test]
fn cold_inlet_write_rejects_invalid_values_and_stale_or_missing_source() {
    let fixture = Fixture::new();
    let path = fixture.project(4, |_| {});
    let StudioProjectOpen::ReadOnly(view) = read_studio_gui_project(&path).unwrap() else {
        panic!()
    };
    let StudioReadOnlyProject::H3(review) = *view else {
        panic!()
    };
    let member = key(review.independent_cases().next().unwrap());
    let before = fs::read(&path).unwrap();
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY, 40.0] {
        assert!(review.save_independent_cold_flow(&member, invalid).is_err());
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    let mut changed = before;
    changed.push(b'\n');
    fs::write(&path, &changed).unwrap();
    assert!(review.save_independent_cold_flow(&member, 50.0).is_err());
    assert_eq!(fs::read(&path).unwrap(), changed);
    fs::remove_file(&path).unwrap();
    assert!(review.save_independent_cold_flow(&member, 50.0).is_err());
    assert!(!path.exists());
}
