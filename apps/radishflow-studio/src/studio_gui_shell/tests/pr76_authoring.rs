use super::*;
use radishflow_studio::PropertyPackageCacheRoot;
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::path::Path;

fn blank() -> (PropertyPackageCacheRoot, PathBuf, ReadyAppState) {
    let root = PropertyPackageCacheRoot::temporary("pr76-authoring").unwrap();
    let path = root.path().join("未完成.rfproj.json");
    let mut app = ReadyAppState::from_config_with_project_file_picker(
        &synced_workspace_config(),
        root.path().join("preferences.json"),
        Box::new(TestProjectFilePicker::new(Some(path.clone()))),
    )
    .unwrap();
    app.enable_background_runs();
    app.create_pr76_project();
    assert!(app.current_project_path().is_none());
    assert_eq!(app.platform_host.document().revision, 0);
    assert!(app.platform_host.document().flowsheet.units.is_empty());
    assert_incomplete(&mut app);
    (root, path, app)
}

fn assert_incomplete(app: &mut ReadyAppState) {
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.update(ctx));
    }
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert!(app.read_only_project.is_none());
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(matches!(
        workspace.flow_plan.current(),
        FlowPlanConfiguration::Pr76 { heat_duties_w } if heat_duties_w.is_empty()
    ));
    assert!(!workspace.flow_plan.can_undo());
    assert!(workspace.document.flowsheet.property_package_id().is_none());
    assert!(workspace.document.flowsheet.components.is_empty());
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
    let runs = app.background_runs.as_ref().unwrap().borrow();
    assert!(runs.activity().is_none());
    assert!(runs.history().is_empty());
}

fn save_and_reopen(app: &mut ReadyAppState, path: &Path) {
    let document = app.platform_host.document().clone();
    assert!(!app.save_project());
    assert!(matches!(
        app.pending_format_upgrade.as_ref(),
        Some(project_save::PendingFormatUpgrade::FlowPlan { prepared, .. })
            if prepared.support() == FlowPlanSupport::Pr76
    ));
    assert!(!path.exists());
    app.locale = StudioShellLocale::ZhCn;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click_button(app, &ctx, "继续保存");
    assert!(app.pending_format_upgrade.is_none());
    assert_eq!(app.current_project_path(), Some(path));
    assert_eq!(
        app.project_open
            .recent_projects
            .first()
            .map(PathBuf::as_path),
        Some(path)
    );
    let ProjectV4Read::Editable(saved) =
        project_v4::read_with_support(path, FlowPlanSupport::Pr76).unwrap()
    else {
        panic!("expected a PR76 project");
    };
    assert!(matches!(
        saved.steady_state_plan,
        StoredFlowPlan::Pr76(plan) if plan.heat_duties_w.is_empty()
    ));
    assert_eq!(saved.document.flowsheet, document.flowsheet);
    assert_eq!(saved.document.revision, document.revision);
    let bytes = fs::read(path).unwrap();
    app.create_blank_project();
    assert!(matches!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current(),
        FlowPlanConfiguration::Acyclic
    ));
    app.request_open_project(path.to_owned(), "project picker");
    assert!(app.project_open.pending_confirmation.is_some());
    app.confirm_pending_project_open();
    assert_eq!(
        app.current_project_path(),
        Some(path),
        "reopen: {:?}, read-only: {}",
        app.project_open.notice,
        app.read_only_project.is_some()
    );
    assert_incomplete(app);
    assert_eq!(app.platform_host.document(), &document);
    assert!(
        !app.platform_host
            .snapshot()
            .runtime
            .workspace_document
            .has_unsaved_changes
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
}

fn click_button(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    use egui::accesskit::{Action, ActionRequest, Role};
    let frame = |app: &mut ReadyAppState, events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 860.0),
                )),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| app.update(ctx),
        )
        .platform_output
        .accesskit_update
        .unwrap()
    };
    let tree = frame(app, vec![]);
    let target = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Button && n.label() == Some(label))
        .unwrap_or_else(|| panic!("missing {label} in {:?}", app.screen))
        .0;
    frame(
        app,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target,
            action: Action::Click,
            data: None,
        })],
    );
}

#[test]
fn home_to_blank_canvas_and_property_guide_do_not_require_a_demo_basis() {
    let mut app = ready_app_state(&synced_workspace_config());
    app.enable_background_runs();
    app.locale = StudioShellLocale::ZhCn;
    app.screen = StudioShellScreen::Home;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    for (label, screen) in [
        ("新建空白 PR76 工程", StudioShellScreen::Workbench),
        ("查看物性与组分", StudioShellScreen::Property),
        ("返回流程图", StudioShellScreen::Workbench),
    ] {
        click_button(&mut app, &ctx, label);
        assert_eq!(app.screen, screen);
    }
    let initial = app.platform_host.document().clone();
    for id in [
        "canvas.begin_place_unit.mixer",
        "run_panel.set_active",
        "run_panel.run_manual",
    ] {
        app.dispatch_ui_command(id);
    }
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(40.0, 40.0));
    app.screen = StudioShellScreen::Run;
    let _ = ctx.run(Default::default(), |ctx| app.update(ctx));
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    app.screen = StudioShellScreen::Results;
    let _ = ctx.run(Default::default(), |ctx| app.update(ctx));
    app.enter_flowsheet_modeling_from_property();
    assert_incomplete(&mut app);
    assert_eq!(app.platform_host.document(), &initial);
}

#[test]
fn picker_can_edit_and_review_same_sample_but_recycle_stays_read_only() {
    let root = PropertyPackageCacheRoot::temporary("pr76-edit-review").unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic");
    let copy = |name: &str| {
        let path = root.path().join(name);
        fs::copy(source.join(name), &path).unwrap();
        path
    };
    let path = copy("acyclic.rfproj.json");
    let recycle = copy("recycle.rfproj.json");
    let mut app = ReadyAppState::from_config_with_project_file_picker(
        &synced_workspace_config(),
        root.path().join("preferences.json"),
        Box::new(TestProjectFilePicker::new(Some(path.clone()))),
    )
    .unwrap();
    app.open_project_from_picker();
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert!(app.read_only_project.is_none());
    assert!(
        matches!(app.platform_host.modeling_inputs().workspace.flow_plan.current(),
        FlowPlanConfiguration::Pr76 {heat_duties_w} if heat_duties_w[&UnitId::new("u-heater")] == 35_000.0)
    );
    let document = app.platform_host.document().clone();
    assert_eq!(document.flowsheet.components.len(), 4);
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| app.update(ctx));
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(path.clone())));
    app.pick_project(ProjectOpenMode::ReviewPr76);
    assert!(app.has_pr76_review());
    app.close_read_only_project();
    assert_eq!(&document, app.platform_host.document());
    let ordinary = root.path().join("ordinary.rfproj.json");
    write_project_file(&ordinary, &feed_heater_flash_binary_hydrocarbon_project()).unwrap();
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(ordinary)));
    app.pick_project(ProjectOpenMode::ReviewPr76);
    assert!(app.read_only_project.is_none());
    assert_eq!(app.current_project_path(), Some(path.as_path()));
    assert_eq!(&document, app.platform_host.document());
    assert!(matches!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Error
    ));
    app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(recycle)));
    app.open_project_from_picker();
    assert!(app.has_pr76_review());
    assert_eq!(&document, app.platform_host.document());
    assert_eq!(
        fs::read(path).unwrap(),
        fs::read(source.join("acyclic.rfproj.json")).unwrap()
    );
}

#[test]
fn empty_pr76_project_can_be_saved_reopened_and_edited_without_a_package() {
    let (_root, path, mut app) = blank();
    assert!(!app.request_save_project_as(path.clone(), true));
    assert!(app.pending_format_upgrade.is_some());
    app.locale = StudioShellLocale::ZhCn;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    click_button(&mut app, &ctx, "取消");
    assert!(app.pending_format_upgrade.is_none());
    assert!(!path.exists());
    assert!(!studio_layout_path_for_project(&path).exists());
    assert!(app.current_project_path().is_none());
    save_and_reopen(&mut app, &path);

    app.dispatch_ui_command("canvas.begin_place_unit.feed");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
    let edited = app.platform_host.document().clone();
    assert_eq!(edited.flowsheet.units.len(), 1);
    app.request_open_project(path, "project picker");
    assert!(app.project_open.pending_confirmation.is_some());
    app.cancel_pending_project_open();
    assert_eq!(app.platform_host.document(), &edited);
    assert_incomplete(&mut app);
}

#[test]
fn partially_connected_pr76_canvas_preserves_ports_positions_and_continues_after_reopen() {
    let (root, path, mut app) = blank();
    let place = |app: &mut ReadyAppState, kind: &str, x| {
        app.dispatch_ui_command(format!("canvas.begin_place_unit.{kind}"));
        app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(x, 40.0));
    };
    // Start downstream, without a feed or property basis.
    place(&mut app, "flash_drum", 460.0);
    assert_eq!(app.platform_host.document().flowsheet.units.len(), 1);
    assert_incomplete(&mut app);
    place(&mut app, "feed", 64.0);
    accept_canvas_suggestion_by_id(&mut app, "local.feed.create_outlet.feed-1");
    place(&mut app, "heater", 180.0);
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.heater.connect_inlet.heater-1.stream-feed-1-outlet",
    );
    accept_canvas_suggestion_by_id(&mut app, "local.heater.create_outlet.heater-1");
    place(&mut app, "valve", 320.0);
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.valve.connect_inlet.valve-1.stream-heater-1-outlet",
    );
    commit_unit_parameter(
        &mut app,
        "valve-1",
        "unit:valve-1:outlet_pressure_pa",
        "90000",
    );
    let flow = &app.platform_host.document().flowsheet;
    assert_eq!(flow.units.len(), 4);
    assert_eq!(flow.streams.len(), 2);
    let feed = flow.stream(&StreamId::new("stream-feed-1-outlet")).unwrap();
    assert_eq!(feed.total_molar_flow_mol_s, 0.0);
    assert!(feed.overall_mole_fractions.is_empty());
    let outlet = flow
        .stream(&StreamId::new("stream-heater-1-outlet"))
        .unwrap();
    let initial = rf_model::MaterialStreamState::new(outlet.id.clone(), &outlet.name);
    assert_eq!(outlet, &initial);
    let valve = flow.unit(&UnitId::new("valve-1")).unwrap();
    assert_eq!(valve.parameters.outlet_pressure_pa, Some(90_000.0));
    assert!(
        valve
            .ports
            .iter()
            .any(|p| p.name == "inlet"
                && p.stream_id == Some(StreamId::new("stream-heater-1-outlet")))
    );
    assert!(
        valve
            .ports
            .iter()
            .any(|p| p.name == "outlet" && p.stream_id.is_none())
    );
    assert_incomplete(&mut app);
    save_and_reopen(&mut app, &path);

    let layout = read_studio_layout_file(studio_layout_path_for_project(&path)).unwrap();
    assert_eq!(layout.canvas_unit_positions.len(), 4);
    let window = app.platform_host.snapshot().window_model();
    for (id, x) in [
        ("feed-1", 64.0),
        ("heater-1", 180.0),
        ("valve-1", 320.0),
        ("flash-1", 460.0),
    ] {
        let block = window
            .canvas
            .widget
            .view()
            .unit_blocks
            .iter()
            .find(|b| b.unit_id == id)
            .unwrap();
        assert_eq!(
            block.layout_position,
            Some(rf_ui::CanvasPoint::new(x, 40.0))
        );
    }
    for suggestion in [
        "local.valve.create_outlet.valve-1",
        "local.flash_drum.connect_inlet.flash-1.stream-valve-1-outlet",
        "local.flash_drum.create_outlet.flash-1.liquid",
        "local.flash_drum.create_outlet.flash-1.vapor",
    ] {
        accept_canvas_suggestion_by_id(&mut app, suggestion);
    }
    assert_eq!(app.platform_host.document().flowsheet.streams.len(), 5);
    assert!(
        app.platform_host
            .document()
            .flowsheet
            .units
            .values()
            .flat_map(|unit| &unit.ports)
            .all(|port| port.stream_id.is_some())
    );
    assert_incomplete(&mut app);
    assert!(app.save_project());
    let completed = app.platform_host.document().clone();
    app.open_recent_project(path);
    assert!(app.project_open.pending_confirmation.is_none());
    assert_incomplete(&mut app);
    assert_eq!(app.platform_host.document(), &completed);
    let mut fresh = ReadyAppState::from_config_with_project_file_picker(
        &synced_workspace_config(),
        root.path().join("preferences.json"),
        Box::new(TestProjectFilePicker::new(None)),
    )
    .unwrap();
    fresh.enable_background_runs();
    let recent = fresh.project_open.recent_projects.first().unwrap().clone();
    assert_eq!(Some(recent.as_path()), app.current_project_path());
    fresh.open_recent_project(recent);
    assert_incomplete(&mut fresh);
    assert_eq!(fresh.platform_host.document(), &completed);
}
