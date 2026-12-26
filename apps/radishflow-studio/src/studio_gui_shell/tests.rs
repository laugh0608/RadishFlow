mod material_balance;
mod pr76_authoring;
mod pr76_basis_ui;
mod pr76_location;
mod pr76_specs_ui;
use super::*;
use radishflow_studio::{
    StudioRuntimeEntitlementPreflight, StudioRuntimeEntitlementSeed, StudioRuntimeTrigger,
};
use rf_store::{
    StoredDocumentMetadata, StoredProjectFile, read_project_file, read_studio_layout_file,
    studio_layout_path_for_project, write_project_file,
};
use rf_types::{StreamId, UnitId};
use std::{fs, path::PathBuf, time::UNIX_EPOCH};

fn lease_expiring_config() -> StudioRuntimeConfig {
    StudioRuntimeConfig {
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Auto,
        entitlement_seed: StudioRuntimeEntitlementSeed::LeaseExpiringSoon,
        ..StudioRuntimeConfig::default()
    }
}

fn shell_test_project_path(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("expected current timestamp")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "radishflow-studio-shell-{name}-{}-{timestamp}-{sequence}.rfproj.json",
        std::process::id()
    ))
}

fn flash_drum_local_rules_config() -> (StudioRuntimeConfig, PathBuf) {
    let project_path = shell_test_project_path("local-rules");
    let mut project = feed_heater_flash_binary_hydrocarbon_project();
    disconnect_unit_port(&mut project, "flash-1", "inlet");
    disconnect_unit_port(&mut project, "flash-1", "liquid");
    disconnect_unit_port(&mut project, "flash-1", "vapor");
    write_project_file(&project_path, &project).expect("expected local rules project");

    (
        StudioRuntimeConfig {
            project_path: project_path.clone(),
            ..lease_expiring_config()
        },
        project_path,
    )
}

pub(super) fn synced_workspace_config() -> StudioRuntimeConfig {
    StudioRuntimeConfig {
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
        ..StudioRuntimeConfig::default()
    }
}

fn blank_workspace_config() -> (StudioRuntimeConfig, PathBuf) {
    let project_path = shell_test_project_path("blank-project");
    let project = StoredProjectFile::new(
        rf_model::Flowsheet::new("Blank Project"),
        StoredDocumentMetadata::new("blank-doc", "Blank Project", UNIX_EPOCH),
    );
    write_project_file(&project_path, &project).expect("expected blank project write");

    (
        StudioRuntimeConfig {
            project_path: project_path.clone(),
            ..synced_workspace_config()
        },
        project_path,
    )
}

fn flash_drum_local_rules_synced_config() -> (StudioRuntimeConfig, PathBuf) {
    let project_path = shell_test_project_path("local-rules-synced");
    let mut project = feed_heater_flash_binary_hydrocarbon_project();
    project
        .document
        .flowsheet
        .streams
        .remove(&StreamId::new("stream-vapor"));
    disconnect_unit_port(&mut project, "flash-1", "vapor");
    write_project_file(&project_path, &project).expect("expected synced local rules project");

    (
        StudioRuntimeConfig {
            project_path: project_path.clone(),
            ..synced_workspace_config()
        },
        project_path,
    )
}

fn feed_heater_flash_binary_hydrocarbon_project() -> StoredProjectFile {
    serde_json::from_str(include_str!(
        "../../../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json"
    ))
    .expect("expected feed heater flash project fixture")
}

fn disconnect_unit_port(project: &mut StoredProjectFile, unit_id: &str, port_name: &str) {
    let unit = project
        .document
        .flowsheet
        .units
        .get_mut(&UnitId::new(unit_id))
        .expect("expected fixture unit");
    let port = unit
        .ports
        .iter_mut()
        .find(|port| port.name == port_name)
        .expect("expected fixture unit port");
    port.stream_id = None;
}

fn stored_unit_port_stream_id<'a>(
    project: &'a StoredProjectFile,
    unit_id: &str,
    port_name: &str,
) -> Option<&'a str> {
    project
        .document
        .flowsheet
        .units
        .get(&UnitId::new(unit_id))
        .and_then(|unit| unit.ports.iter().find(|port| port.name == port_name))
        .and_then(|port| port.stream_id.as_ref())
        .map(|stream_id| stream_id.as_str())
}

pub(super) fn commit_unit_parameter(
    app: &mut ReadyAppState,
    unit_id: &str,
    draft_key: &str,
    raw_value: &str,
) {
    app.dispatch_ui_command(format!("inspector.focus_unit:{unit_id}"));
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(draft_key),
        raw_value,
    );
    app.dispatch_inspector_field_draft_commit(
        radishflow_studio::inspector_draft_commit_command_id(draft_key),
    );
}

fn unbound_outlet_failure_synced_config() -> StudioRuntimeConfig {
    StudioRuntimeConfig {
        project_path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("examples")
            .join("flowsheets")
            .join("failures")
            .join("unbound-outlet-port.rfproj.json"),
        untitled_blank_project: None,
        entitlement_preflight: StudioRuntimeEntitlementPreflight::Skip,
        entitlement_seed: StudioRuntimeEntitlementSeed::Synced,
        trigger: StudioRuntimeTrigger::WidgetAction(rf_ui::RunPanelActionId::RunManual),
    }
}

fn test_preferences_path(name: &str) -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("expected current timestamp")
        .as_nanos();
    std::env::temp_dir()
        .join(format!("radishflow-studio-shell-{name}-{timestamp}"))
        .join("preferences.rfstudio-preferences.json")
}

mod basic;
mod canvas;
mod canvas_navigation;
mod command_palette;
mod command_surface;
mod component_catalog;
mod export_overwrite;
mod failure_recovery_lifecycle;
mod failure_recovery_navigation;
mod platform_shortcuts;
mod project_close;
mod project_lifecycle;
pub(super) mod reconnect_picker;
mod result_export;
mod result_review;
mod runtime;
mod runtime_synthetic_flash_inlet_boundary;
mod save_as;
mod sidebar_width;
mod unit_deletion;

fn palette_commands_for_test(commands: &[(&str, bool)]) -> Vec<&'static StudioGuiCommandEntry> {
    commands
        .iter()
        .map(|(command_id, enabled)| {
            let entry = Box::leak(Box::new(StudioGuiCommandEntry {
                command_id: (*command_id).to_string(),
                label: (*command_id).to_string(),
                detail: "test".to_string(),
                enabled: *enabled,
                sort_order: 100,
                target_window_id: None,
                menu_path: vec!["Commands".to_string()],
                search_terms: Vec::new(),
                shortcut: None,
                shortcut_aliases: Vec::new(),
            }));
            &*entry
        })
        .collect()
}

struct CommandSurfaceApps {
    menu_app: ReadyAppState,
    toolbar_app: ReadyAppState,
    list_app: ReadyAppState,
    palette_app: ReadyAppState,
    shortcut_app: ReadyAppState,
}

fn ready_command_surface_apps(config: &StudioRuntimeConfig) -> CommandSurfaceApps {
    CommandSurfaceApps {
        menu_app: ready_app_state(config),
        toolbar_app: ready_app_state(config),
        list_app: ready_app_state(config),
        palette_app: ready_app_state(config),
        shortcut_app: ready_app_state(config),
    }
}

fn ready_failed_command_surface_apps() -> CommandSurfaceApps {
    CommandSurfaceApps {
        menu_app: ready_failed_app_state(),
        toolbar_app: ready_failed_app_state(),
        list_app: ready_failed_app_state(),
        palette_app: ready_failed_app_state(),
        shortcut_app: ready_failed_app_state(),
    }
}

fn command_surface_window(app: &ReadyAppState) -> radishflow_studio::StudioGuiWindowModel {
    let mut window = app.platform_host.snapshot().window_model();
    app.project_canvas_recommendations(&mut window);
    stabilize_command_surface_window(&mut window);
    window
}

fn stabilize_command_surface_window(window: &mut radishflow_studio::StudioGuiWindowModel) {
    let canvas_view = &mut window.canvas.widget.presentation.view;
    canvas_view.viewport.layout_label = "normalized_layout";
    canvas_view.viewport.summary = format!(
        "normalized canvas layout: {} unit(s), {} material line(s)",
        canvas_view.viewport.unit_count, canvas_view.viewport.stream_line_count
    );
    for unit in &mut canvas_view.unit_blocks {
        unit.layout_position = None;
    }
    for stream in &mut canvas_view.stream_lines {
        if let Some(source) = stream.source.as_mut() {
            source.layout_position = None;
        }
        if let Some(sink) = stream.sink.as_mut() {
            sink.layout_position = None;
        }
    }
    for line in &mut window.canvas.widget.presentation.text.lines {
        if line.starts_with("viewport: ") {
            *line = "viewport: normalized canvas layout".to_string();
        }
    }
    window.runtime.control_state.latest_log_entry = None;
    window
        .runtime
        .run_panel
        .presentation
        .view
        .latest_log_message = None;
    window
        .runtime
        .run_panel
        .presentation
        .text
        .lines
        .retain(|line| !line.starts_with("Latest log: "));
    window.runtime.entitlement_host = None;
    window.runtime.platform_timer_lines.clear();
    window.runtime.gui_activity_lines.clear();
    window.runtime.log_entries.clear();
    window.runtime.latest_log_entry = None;
}

fn shared_command_surface_initial_window(
    apps: &CommandSurfaceApps,
) -> radishflow_studio::StudioGuiWindowModel {
    let initial_window = command_surface_window(&apps.menu_app);
    assert_command_surface_window_equal(&apps.toolbar_app, &initial_window);
    assert_command_surface_window_equal(&apps.list_app, &initial_window);
    assert_command_surface_window_equal(&apps.palette_app, &initial_window);
    assert_command_surface_window_equal(&apps.shortcut_app, &initial_window);
    initial_window
}

fn assert_command_surface_windows_equal(
    apps: &CommandSurfaceApps,
    expected: &radishflow_studio::StudioGuiWindowModel,
) {
    assert_command_surface_window_equal(&apps.menu_app, expected);
    assert_command_surface_window_equal(&apps.toolbar_app, expected);
    assert_command_surface_window_equal(&apps.list_app, expected);
    assert_command_surface_window_equal(&apps.palette_app, expected);
    assert_command_surface_window_equal(&apps.shortcut_app, expected);
}

fn dispatch_enabled_command_surface_interactions(
    apps: &mut CommandSurfaceApps,
    window: &radishflow_studio::StudioGuiWindowModel,
    command_id: &str,
    palette_query: &str,
    shortcut_key: egui::Key,
    shortcut_modifiers: egui::Modifiers,
) {
    let menu_command = find_menu_command(&window.commands.menu_tree, command_id)
        .cloned()
        .expect("expected menu command");
    let toolbar_command_id = find_toolbar_command_id(&window.commands.toolbar_sections, command_id)
        .expect("expected toolbar command");
    let list_command_id =
        find_command_list_command_id(&window.commands.command_list_sections, command_id)
            .expect("expected command list command");

    apps.menu_app.dispatch_menu_command(&menu_command);
    apps.toolbar_app.dispatch_ui_command(toolbar_command_id);
    apps.list_app.dispatch_ui_command(list_command_id);

    apps.palette_app.command_palette.open();
    apps.palette_app.command_palette.query = palette_query.to_string();
    let commands = apps
        .palette_app
        .platform_host
        .snapshot()
        .window_model()
        .commands;
    assert_eq!(
        selected_palette_item_command_id(&commands.palette_items(palette_query), 0),
        Some(command_id.to_string())
    );
    run_with_key_press(egui::Key::Enter, egui::Modifiers::NONE, |ctx| {
        assert!(
            apps.palette_app
                .handle_command_palette_keyboard(ctx, &commands)
        );
    });
    if command_id.starts_with("canvas.") {
        apps.shortcut_app.last_area_focus = Some(StudioGuiWindowAreaId::Canvas);
    }
    dispatch_shortcut_for_test(&mut apps.shortcut_app, shortcut_key, shortcut_modifiers);
}

fn dispatch_disabled_command_surface_interactions(
    apps: &mut CommandSurfaceApps,
    window: &radishflow_studio::StudioGuiWindowModel,
    command_id: &str,
    palette_query: &str,
    shortcut_key: egui::Key,
    shortcut_modifiers: egui::Modifiers,
) {
    let menu_command = find_menu_command(&window.commands.menu_tree, command_id)
        .cloned()
        .expect("expected menu command");
    assert!(
        !menu_command.enabled,
        "expected menu command to stay disabled before dispatch"
    );

    let toolbar_command = find_toolbar_command(&window.commands.toolbar_sections, command_id)
        .cloned()
        .expect("expected toolbar command");
    assert!(
        !toolbar_command.enabled,
        "expected toolbar command to stay disabled before dispatch"
    );

    let list_command =
        find_command_list_command(&window.commands.command_list_sections, command_id)
            .cloned()
            .expect("expected command list command");
    assert!(
        !list_command.enabled,
        "expected command list command to stay disabled before dispatch"
    );

    apps.menu_app.dispatch_menu_command(&menu_command);
    apps.toolbar_app
        .dispatch_ui_command(&toolbar_command.command_id);
    apps.list_app.dispatch_ui_command(&list_command.command_id);

    apps.palette_app.command_palette.open();
    apps.palette_app.command_palette.query = palette_query.to_string();
    let commands = apps
        .palette_app
        .platform_host
        .snapshot()
        .window_model()
        .commands;
    let palette_items = commands.palette_items(palette_query);
    assert_eq!(palette_items.len(), 1);
    assert_eq!(palette_items[0].command_id, command_id.to_string());
    assert!(
        !palette_items[0].enabled,
        "expected palette item to stay disabled before dispatch"
    );
    assert_eq!(selected_palette_item_command_id(&palette_items, 0), None);
    run_with_key_press(egui::Key::Enter, egui::Modifiers::NONE, |ctx| {
        assert!(
            apps.palette_app
                .handle_command_palette_keyboard(ctx, &commands)
        );
    });
    if command_id.starts_with("canvas.") {
        apps.shortcut_app.last_area_focus = Some(StudioGuiWindowAreaId::Canvas);
    }
    dispatch_shortcut_for_test(&mut apps.shortcut_app, shortcut_key, shortcut_modifiers);
}

fn find_menu_command<'a>(
    nodes: &'a [StudioGuiCommandMenuNode],
    command_id: &str,
) -> Option<&'a StudioGuiCommandMenuCommandModel> {
    for node in nodes {
        if let Some(command) = node.command.as_ref()
            && command.command_id == command_id
        {
            return Some(command);
        }
        if let Some(command) = find_menu_command(&node.children, command_id) {
            return Some(command);
        }
    }
    None
}

fn find_toolbar_command<'a>(
    sections: &'a [StudioGuiWindowToolbarSectionModel],
    command_id: &str,
) -> Option<&'a radishflow_studio::StudioGuiWindowToolbarItemModel> {
    sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|command| command.command_id == command_id)
}

fn find_toolbar_command_id<'a>(
    sections: &'a [StudioGuiWindowToolbarSectionModel],
    command_id: &str,
) -> Option<&'a str> {
    find_toolbar_command(sections, command_id).map(|command| command.command_id.as_str())
}

fn find_command_list_command<'a>(
    sections: &'a [radishflow_studio::StudioGuiWindowCommandListSectionModel],
    command_id: &str,
) -> Option<&'a radishflow_studio::StudioGuiWindowCommandListItemModel> {
    sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|command| command.command_id == command_id)
}

fn find_command_list_command_id<'a>(
    sections: &'a [radishflow_studio::StudioGuiWindowCommandListSectionModel],
    command_id: &str,
) -> Option<&'a str> {
    find_command_list_command(sections, command_id).map(|command| command.command_id.as_str())
}

fn ready_failed_app_state() -> ReadyAppState {
    let mut app = ready_app_state(&unbound_outlet_failure_synced_config());
    app.dispatch_ui_command("run_panel.run_manual");

    let window = app.platform_host.snapshot().window_model();
    assert_eq!(
        window.runtime.control_state.run_status,
        rf_ui::RunStatus::Error
    );
    assert!(
        find_menu_command(&window.commands.menu_tree, "run_panel.recover_failure")
            .map(|command| command.enabled)
            .unwrap_or(false),
        "expected recovery command to be enabled after failed run"
    );

    app
}

#[test]
fn run_command_surfaces_results_when_solve_succeeds() {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("expected current timestamp")
        .as_nanos();
    let project_path = std::env::temp_dir().join(format!(
        "radishflow-studio-shell-successful-run-tabs-{timestamp}.rfproj.json"
    ));
    write_project_file(
        &project_path,
        &feed_heater_flash_binary_hydrocarbon_project(),
    )
    .expect("expected project fixture write");
    let config = StudioRuntimeConfig {
        project_path: project_path.clone(),
        ..synced_workspace_config()
    };
    let mut app = ready_app_state(&config);

    app.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::Messages;
    app.dispatch_ui_command("run_panel.run_manual");

    let window = app.platform_host.snapshot().window_model();
    assert!(window.runtime.latest_solve_snapshot.is_some());
    assert_eq!(
        app.right_sidebar_tab,
        StudioShellRightSidebarTab::ModuleResults
    );
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn solve_snapshot_copy_and_export_use_latest_result_without_dirtying_project() {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("expected current timestamp")
        .as_nanos();
    let project_path = std::env::temp_dir().join(format!(
        "radishflow-studio-shell-result-export-{timestamp}.rfproj.json"
    ));
    let export_path = std::env::temp_dir().join(format!(
        "radishflow-studio-shell-result-export-{timestamp}.txt"
    ));
    write_project_file(
        &project_path,
        &feed_heater_flash_binary_hydrocarbon_project(),
    )
    .expect("expected project fixture write");
    let project_before = fs::read_to_string(&project_path).expect("expected project read");
    let config = StudioRuntimeConfig {
        project_path: project_path.clone(),
        ..synced_workspace_config()
    };
    let mut app = ready_app_state(&config);
    app.dispatch_ui_command("run_panel.run_manual");
    let snapshot = app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .latest_solve_snapshot
        .expect("expected latest solve snapshot");

    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.copy_solve_snapshot_to_clipboard(ctx, &snapshot);
    });
    assert!(
        output.platform_output.commands.iter().any(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text.contains(&snapshot.snapshot_id)
                && text.contains("stream-heated")
                && text.contains("flash-1"))
        }),
        "expected copy command to contain the current snapshot text"
    );

    app.export_solve_snapshot_to_path(&snapshot, export_path.clone());
    let exported = fs::read_to_string(&export_path).expect("expected result export read");
    assert!(exported.contains(&snapshot.snapshot_id));
    assert!(exported.contains("Units\nunit_id\tstep\tstatus\tsummary"));
    assert!(exported.contains("stream-heated"));
    assert!(exported.contains("flash-1"));
    assert_eq!(
        fs::read_to_string(&project_path).expect("expected project reread"),
        project_before,
        "result export must not rewrite the project JSON"
    );
    let window = app.platform_host.snapshot().window_model();
    assert!(
        !window.runtime.workspace_document.has_unsaved_changes,
        "result export must not dirty the workspace"
    );

    let _ = fs::remove_file(project_path);
    let _ = fs::remove_file(export_path);
}

#[test]
fn run_command_surfaces_messages_when_solve_fails() {
    let app = ready_failed_app_state();

    assert_eq!(app.right_sidebar_tab, StudioShellRightSidebarTab::Inspector);
    assert_eq!(app.bottom_drawer_tab, StudioShellBottomDrawerTab::Messages);
}

// Existing modeling scenarios explicitly accept the new v1 -> v2 save gate.
fn save_project_with_upgrade_consent(app: &mut ReadyAppState) {
    app.save_project();
    if app.pending_format_upgrade.is_some() {
        app.confirm_format_upgrade();
    }
}

fn rendered_text_rects(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    fn collect(shape: &egui::epaint::Shape, text: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, text);
                }
            }
            egui::epaint::Shape::Text(shape) => text.push((
                shape.galley.job.text.clone(),
                shape.galley.rect.translate(shape.pos.to_vec2()),
            )),
            _ => {}
        }
    }
    let mut text = Vec::new();
    for shape in &output.shapes {
        collect(&shape.shape, &mut text);
    }
    text
}

pub(super) fn ready_app_state(config: &StudioRuntimeConfig) -> ReadyAppState {
    ReadyAppState::from_config(config, test_preferences_path("default"))
        .expect("expected app state")
}

fn accept_focused_canvas_recommendation(app: &mut ReadyAppState) {
    app.dispatch_ui_command("canvas.accept_focused");
    app.accept_modeling_recommendation();
    app.close_recommendation_review();
}

fn accept_canvas_suggestion_by_id(app: &mut ReadyAppState, suggestion_id: &str) {
    app.dispatch_event(StudioGuiEvent::CanvasSuggestionAcceptByIdRequested {
        suggestion_id: rf_ui::CanvasSuggestionId::new(suggestion_id),
    });
    app.accept_modeling_recommendation();
    app.close_recommendation_review();
}

fn select_builtin_binary_hydrocarbon_basis(app: &mut ReadyAppState) {
    app.dispatch_ui_command("project.property_package.select:binary-hydrocarbon-lite-v1");
    app.dispatch_ui_command("project.component.select:methane");
    app.dispatch_ui_command("project.component.select:ethane");

    let document = &app
        .platform_host
        .snapshot()
        .window_model()
        .runtime
        .workspace_document;
    assert_eq!(
        document.property_package_id.as_deref(),
        Some("binary-hydrocarbon-lite-v1")
    );
    assert!(
        document
            .project_component_choices
            .iter()
            .filter(|choice| choice.selected)
            .map(|choice| choice.component_id.as_str())
            .eq(["methane", "ethane"].into_iter())
    );
}

struct TestProjectFilePicker {
    selected_project: Option<PathBuf>,
}

impl TestProjectFilePicker {
    fn new(selected_project: Option<PathBuf>) -> Self {
        Self { selected_project }
    }
}

impl ProjectFilePicker for TestProjectFilePicker {
    fn pick_project_file(&mut self) -> Option<PathBuf> {
        self.selected_project.take()
    }

    fn pick_save_project_file(&mut self) -> Option<PathBuf> {
        self.selected_project.take()
    }

    fn pick_result_export_file(&mut self, _: ResultExportFormat) -> Option<PathBuf> {
        self.selected_project.take()
    }
}

fn dispatch_shortcut_for_test(app: &mut ReadyAppState, key: egui::Key, modifiers: egui::Modifiers) {
    run_with_key_press(key, modifiers, |ctx| app.dispatch_shortcuts(ctx));
}

fn run_with_key_press<R>(
    key: egui::Key,
    modifiers: egui::Modifiers,
    run: impl FnOnce(&egui::Context) -> R,
) -> R {
    let ctx = egui::Context::default();
    ctx.begin_pass(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 720.0),
        )),
        focused: true,
        modifiers,
        events: vec![egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    });
    let output = run(&ctx);
    let _ = ctx.end_pass();
    output
}

fn run_with_key_press_and_focus<R>(
    key: egui::Key,
    modifiers: egui::Modifiers,
    focused_id: egui::Id,
    run: impl FnOnce(&egui::Context) -> R,
) -> R {
    let ctx = egui::Context::default();
    // Give the shortcut pass a real text editor, including its stored edit state.
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut String::new()).id(focused_id))
                .request_focus();
        });
    });
    ctx.begin_pass(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 720.0),
        )),
        focused: true,
        modifiers,
        events: vec![egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    });
    assert!(ctx.memory(|mem| mem.has_focus(focused_id)));
    let output = run(&ctx);
    let _ = ctx.end_pass();
    output
}

mod unit_rename;

mod input_departure;
mod keyboard_events;
mod modeling_problems;
mod modeling_recommendations;
mod numeric_edits;
mod unit_accessibility;
mod unit_menu_keyboard;
mod unit_presentation;
mod unit_settings_contrast;
mod unit_settings_layout;
mod unit_settings_localization;
mod view_units;

mod background_run;
mod equipment_adoption;
mod equipment_editor;
mod equipment_rating_storage;
mod equipment_storage;
mod formal_actions;

mod equipment_export;
mod equipment_matrix;
mod equipment_rating_editor;
mod equipment_return;
pub(super) use equipment_rating_editor::fits as assert_text_fits;
mod equipment_rating_export;

mod result_provenance_ui;

// These fixtures execute independently. Compare all presentation data while
// validating (rather than equating) their deliberately distinct run authorities.
fn assert_command_surface_window_equal(
    app: &ReadyAppState,
    expected: &radishflow_studio::StudioGuiWindowModel,
) {
    let mut actual = command_surface_window(app);
    // Numeric controls also carry a session guard. Validate each fixture's own
    // authority before comparing its user-visible presentation across routes.
    let normalize_numeric =
        |actual: &mut [radishflow_studio::StudioGuiWindowInspectorTargetFieldModel],
         expected: &[radishflow_studio::StudioGuiWindowInspectorTargetFieldModel]| {
            assert_eq!(actual.len(), expected.len());
            for (actual, expected) in actual.iter_mut().zip(expected) {
                if let (Some(Ok(actual)), Some(Ok(expected))) =
                    (&mut actual.numeric, &expected.numeric)
                {
                    assert!(
                        actual.workspace.same_session(
                            &app.platform_host
                                .modeling_inputs()
                                .workspace
                                .flow_run_qualification()
                        )
                    );
                    assert_eq!(
                        actual.workspace.revision(),
                        app.platform_host.document().revision
                    );
                    actual.workspace = expected.workspace.clone();
                }
            }
        };
    normalize_numeric(
        &mut actual.module_settings.parameter_fields,
        &expected.module_settings.parameter_fields,
    );
    if let (Some(actual), Some(expected)) = (
        &mut actual.runtime.active_inspector_detail,
        &expected.runtime.active_inspector_detail,
    ) {
        normalize_numeric(&mut actual.property_fields, &expected.property_fields);
    }
    for (actual, expected) in [
        (
            &mut actual.runtime.result_review,
            &expected.runtime.result_review,
        ),
        (
            &mut actual.module_results.result_review,
            &expected.module_results.result_review,
        ),
    ] {
        assert_eq!(
            radishflow_studio::flow_origin_lines(actual.origin.as_ref()),
            radishflow_studio::flow_origin_lines(expected.origin.as_ref())
        );
        if let Some(guard) = &actual.guard {
            assert!(guard.is_current(&app.platform_host.modeling_inputs().workspace));
        }
        actual.origin = expected.origin.clone();
        actual.guard = expected.guard.clone();
    }
    if let Some(guard) = expected.runtime.result_review.guard.as_ref() {
        let normalize = |action: &mut radishflow_studio::StudioGuiWindowCommandActionModel| {
            assert!(
                action
                    .result_guard
                    .as_ref()
                    .unwrap()
                    .is_current(&app.platform_host.modeling_inputs().workspace)
            );
            action.result_guard = Some(guard.clone());
        };
        if let Some(unit) = &mut actual.module_results.selected_unit {
            normalize(&mut unit.action);
        }
        if let Some(failure) = &mut actual.runtime.latest_failure {
            for action in &mut failure.diagnostic_actions {
                normalize(&mut action.action);
            }
            if let Some(action) = &mut failure.recovery_action {
                normalize(action);
            }
            if let Some(target) = &mut failure.recovery_target {
                normalize(&mut target.action);
            }
            if let Some(detail) = &mut failure.diagnostic_detail {
                for target in detail
                    .related_units
                    .iter_mut()
                    .chain(&mut detail.related_streams)
                {
                    normalize(&mut target.action);
                }
                for stream in &mut detail.related_stream_results {
                    normalize(&mut stream.focus_action);
                }
                for port in &mut detail.related_ports {
                    normalize(&mut port.unit_action);
                    if let Some(stream) = &mut port.stream_result {
                        normalize(&mut stream.focus_action);
                    }
                }
            }
        }
    }
    assert_eq!(&actual, expected);
}

mod flow_plan;

mod h3_review;
