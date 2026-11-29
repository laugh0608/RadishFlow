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

fn change_flow(app: &mut ReadyAppState, ctx: &egui::Context, flow: &str) {
    activate(app, ctx, "Edit cold inlet flow");
    frame(
        app,
        ctx,
        vec![press(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    frame(app, ctx, vec![egui::Event::Text(flow.into())]);
}

fn request_window_close(app: &mut ReadyAppState, ctx: &egui::Context) {
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    ctx.begin_pass(input);
    assert!(app.render_read_only_project(ctx));
    assert!(
        ctx.end_pass().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    );
}

#[test]
fn inlet_window_close_rechecks_disk_and_keeps_the_same_case_after_reordering() {
    let fixture = Fixture::new();
    let path = fixture.project(4, |_| {});
    let original = fs::read(&path).unwrap();
    let mut app = ready_app_state(&synced_workspace_config());
    let retained_id = app.platform_host.document().metadata.document_id.clone();
    app.locale = StudioShellLocale::En;
    let ctx = narrow_context();
    app.open_project(path.clone(), "independent review");
    frame(&mut app, &ctx, vec![]);
    activate(&mut app, &ctx, "Rate selected case");
    change_flow(&mut app, &ctx, "45");
    request_window_close(&mut app, &ctx);
    assert!(texts(&frame(&mut app, &ctx, vec![])).contains(&"5521.71 W"));
    assert_eq!(fs::read(&path).unwrap(), original);

    change_flow(&mut app, &ctx, "45");
    let mut document: Value = serde_json::from_slice(&original).unwrap();
    let tasks = document["engineering"]["tasks"].as_array_mut().unwrap();
    tasks[0]["case"]["cold"]["inlet"]["molarFlowMolS"] = json!(50.0);
    tasks.reverse();
    let external = serde_json::to_vec(&document).unwrap();
    fs::write(&path, &external).unwrap();
    request_window_close(&mut app, &ctx);
    let reopened = frame(&mut app, &ctx, vec![]);
    assert!(texts(&reopened).contains(&"Not yet rated"));
    assert!(texts(&reopened).contains(&"E-301 · Water"));
    assert!(!texts(&reopened).contains(&"5521.71 W"));
    let rated = activate(&mut app, &ctx, "Rate selected case");
    assert!(texts(&rated).contains(&"5877.49 W"));
    assert_eq!(fs::read(&path).unwrap(), external);

    activate(&mut app, &ctx, "Edit cold inlet flow");
    fs::remove_file(&path).unwrap();
    request_window_close(&mut app, &ctx);
    assert!(app.read_only_project.is_none());
    assert!(app.project_open.notice.is_some());
    assert!(!path.exists());
    assert_eq!(
        app.platform_host.document().metadata.document_id,
        retained_id
    );
}

#[test]
fn leaving_a_conflicted_inlet_draft_respects_replaced_documents_and_removed_cases() {
    let fixture = Fixture::new();
    for replaced_document in [true, false] {
        let path = fixture.project(4, |_| {});
        let mut app = ready_app_state(&synced_workspace_config());
        app.locale = StudioShellLocale::En;
        let ctx = narrow_context();
        app.open_project(path.clone(), "inlet save conflict");
        frame(&mut app, &ctx, vec![]);
        activate(&mut app, &ctx, "Rate selected case");
        change_flow(&mut app, &ctx, "45");

        fixture.project(4, |root| {
            let tasks = root["engineering"]["tasks"].as_array_mut().unwrap();
            if replaced_document {
                tasks.reverse();
                root["document"]["metadata"]["documentId"] = json!("replacement");
            } else {
                tasks.remove(0);
            }
        });
        let external = fs::read(&path).unwrap();
        let rejected = activate(&mut app, &ctx, "Apply and save");
        assert!(texts(&rejected).contains(&"45"));
        if replaced_document {
            activate(&mut app, &ctx, "Cancel");
        } else {
            frame(
                &mut app,
                &ctx,
                vec![press(egui::Key::Escape, egui::Modifiers::NONE)],
            );
        }
        let review = frame(&mut app, &ctx, vec![]);
        assert!(texts(&review).contains(&"E-302 · Water"));
        assert!(texts(&review).contains(&"Not yet rated"));
        assert!(!texts(&review).contains(&"5521.71 W"));
        assert_eq!(fs::read(&path).unwrap(), external);
    }
}

#[test]
fn inlet_close_routes_a_newly_linked_case_to_the_linked_review() {
    let fixture = Fixture::new();
    let path = fixture.project(4, |_| {});
    let mut linked: Value = serde_json::from_str(include_str!(
        "../../../../../../examples/flowsheets/h3-linked-water-40.rfproj.json"
    ))
    .unwrap();
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    linked["document"]["metadata"]["documentId"] =
        original["document"]["metadata"]["documentId"].clone();
    // E-301 keeps its task and case IDs but now takes both inlets from streams.
    // E-302 still has independent inputs, so both review tabs are valid.
    linked["engineering"]["tasks"]
        .as_array_mut()
        .unwrap()
        .push(original["engineering"]["tasks"][1].clone());
    let mut app = ready_app_state(&synced_workspace_config());
    app.locale = StudioShellLocale::En;
    let ctx = narrow_context();
    app.open_project(path.clone(), "case becomes linked");
    frame(&mut app, &ctx, vec![]);
    activate(&mut app, &ctx, "Rate selected case");
    change_flow(&mut app, &ctx, "45");
    let external = serde_json::to_vec(&linked).unwrap();
    fs::write(&path, &external).unwrap();
    request_window_close(&mut app, &ctx);
    let review = frame(&mut app, &ctx, vec![]);
    assert!(texts(&review).contains(&"Ready to run"));
    assert!(!texts(&review).contains(&"Edit cold inlet flow"));
    assert!(!texts(&review).contains(&"5521.71 W"));
    assert_eq!(fs::read(&path).unwrap(), external);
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
    change_flow(&mut app, &ctx, "50");
    let cancelled = activate(&mut app, &ctx, "Cancel");
    assert!(texts(&cancelled).iter().any(|s| s.contains("5521.71")));
    assert_eq!(fs::read(&path).unwrap(), original);
    change_flow(&mut app, &ctx, "50");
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
