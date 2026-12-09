use super::*;
use crate::studio_gui_shell::canvas_stream_layer::CanvasStreamLayer;
use rf_ui::result_query::FlowResultView;

const FEED_PRESSURE: &str = "stream:stream-feed:pressure_pa";
const EDITED_PRESSURE: &str = "110000 Pa";

#[test]
fn flow_path_and_stream_layers_use_the_current_attempt_number_after_a_failed_run() {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    start_flow(&mut app);
    drain(&mut app);
    app.select_canvas_stream("inspector.focus_stream:stream-heated");
    app.dispatch_ui_command("canvas.disconnect_selected_stream_sink");
    start_flow(&mut app);
    drain(&mut app);
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        FlowResultView::Failed { .. }
    ));
    app.dispatch_ui_command("edit.undo");
    let recovered = start_flow(&mut app);
    drain(&mut app);
    assert_eq!(recovered.number, 3);
    assert_eq!(current_sequence(&app), 2);

    let ctx = egui::Context::default();
    let output = frame(&mut app, &ctx, vec![]);
    let labels = rendered_text_rects(&output);
    assert!(labels.iter().any(|(label, _)| label == "Current result #3"));
    assert!(
        labels.iter().any(|(label, _)| {
            label.starts_with("Current result · molar flow") && label.contains("· Run #3 · r2")
        }),
        "path summary should use the same run number as the trace: {labels:?}"
    );
    for layer in [
        CanvasStreamLayer::MolarFlow,
        CanvasStreamLayer::Temperature,
        CanvasStreamLayer::AbsolutePressure,
    ] {
        app.canvas_stream_layer = layer;
        let output = frame(&mut app, &ctx, vec![]);
        let labels = rendered_text_rects(&output);
        assert!(
            labels
                .iter()
                .any(|(label, _)| label == "Current snapshot · Run #3 · r2"),
            "legend {layer:?} should use the same run number as the trace: {labels:?}"
        );
    }
}

#[test]
fn paused_flow_keeps_repainting_and_accepts_an_inspector_edit() {
    let (mut app, ctx, baseline) = workbench_with_current_result();
    let revision = app.platform_host.document().revision;

    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    let output = frame(&mut app, &ctx, vec![]);
    assert_activity_frame(&output, paused.number, "Paused");
    draft_feed_pressure(&mut app, &ctx, &output);
    let edited = frame(&mut app, &ctx, vec![]);
    assert_activity_frame(&edited, paused.number, "Paused");
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);
    assert_eq!(app.platform_host.document().revision, revision);
    assert_eq!(current_sequence(&app), baseline);
    assert_feed_pressure_draft(&app);

    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_pressure_committed(&app, revision);
    assert_cancelled_then_reruns(&mut app, paused, baseline);
}

#[test]
fn active_flow_recalculates_the_latest_input_once_after_a_draft_is_discarded() {
    let mut app = flow_app();
    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    let baseline = current_sequence(&app);
    let field = "stream:stream-feed:temperature_k";
    app.dispatch_ui_command("inspector.focus_stream:stream-feed");
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(field),
        "1e-",
    );
    commit_pressure(&mut app, "110000");
    let revision = app.platform_host.document().revision;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        app.poll_background_runs(&ctx);
        assert!(!app.background_busy());
    }
    assert!(matches!(
        app.platform_host.modeling_inputs().workspace.flow_result(),
        FlowResultView::Stale { .. }
    ));
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;
    app.dispatch_inspector_field_draft_discard(
        radishflow_studio::inspector_draft_discard_command_id(field),
    );
    drain(&mut app);
    assert_eq!(current_sequence(&app), baseline + 1);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    let model = &app.platform_host.modeling_inputs().workspace;
    let result = model.snapshot_history.back().unwrap();
    assert_eq!(result.document_revision, revision);
    assert_eq!(
        result
            .streams
            .iter()
            .find(|s| s.stream_id.as_str() == "stream-feed")
            .unwrap()
            .pressure_pa,
        110_000.0
    );
    for _ in 0..3 {
        app.poll_background_runs(&ctx);
        assert!(!app.background_busy());
    }
    assert_eq!(current_sequence(&app), baseline + 1);
}

#[test]
fn automatic_run_preserves_the_open_log_and_reviewed_step() {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        start_flow(&mut app);
        drain(&mut app);
    }

    click_workbench_text(&mut app, &ctx, "#2 · Completed");
    for selection_key in [egui::Key::End, egui::Key::Enter] {
        frame(
            &mut app,
            &ctx,
            vec![key(selection_key, egui::Modifiers::NONE)],
        );
    }
    click_workbench_text(&mut app, &ctx, "2  Completed  ·  Heater");
    click_workbench_text(&mut app, &ctx, "View run log");
    assert!(app.run_log_origin.is_some());

    app.dispatch_ui_command("run_panel.set_active");
    app.poll_background_runs(&ctx);
    assert!(app.background_busy());
    assert!(
        app.run_log_origin.is_some(),
        "automatic acceptance closed the run log"
    );
    assert!(
        app.platform_host
            .gui_activity_lines()
            .last()
            .unwrap()
            .contains("Calculation accepted.")
    );
    drain(&mut app);
    assert!(app.run_log_origin.is_some());
    assert_eq!(current_sequence(&app), 3);

    click_workbench_text(&mut app, &ctx, "Back to execution trace");
    let output = frame(&mut app, &ctx, vec![]);
    let labels = rendered_text_rects(&output);
    for expected in ["#1 · Completed", "Step 2 · Completed", "Current result #3"] {
        assert!(
            labels.iter().any(|(label, _)| label == expected),
            "missing {expected}"
        );
    }

    app.run_log_origin = Some(RunLogOrigin::ExecutionTrace);
    start_flow(&mut app);
    assert!(app.run_log_origin.is_none());
    drain(&mut app);
    let output = frame(&mut app, &ctx, vec![]);
    let labels = rendered_text_rects(&output);
    for expected in ["#4 · Completed", "Current result #4", "View results"] {
        assert!(
            labels.iter().any(|(label, _)| label == expected),
            "missing {expected}"
        );
    }
}

#[test]
fn automatic_runs_require_a_new_selection_after_the_reviewed_run_is_evicted() {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        start_flow(&mut app);
        drain(&mut app);
    }
    click_workbench_text(&mut app, &ctx, "#2 · Completed");
    for keypress in [egui::Key::End, egui::Key::Enter] {
        frame(&mut app, &ctx, vec![key(keypress, egui::Modifiers::NONE)]);
    }
    click_workbench_text(&mut app, &ctx, "2  Completed  ·  Heater");

    for expected in 3..=10 {
        app.dispatch_ui_command("run_panel.set_hold");
        app.dispatch_ui_command("run_panel.set_active");
        drain(&mut app);
        assert_eq!(current_sequence(&app), expected);
        let labels = rendered_text_rects(&frame(&mut app, &ctx, vec![]));
        let has = |expected: &str| labels.iter().any(|(label, _)| label == expected);
        assert!(has(&format!("Current result #{expected}")));
        if expected <= 8 {
            assert!(has("#1 · Completed"));
            assert!(has("Step 2 · Completed"));
        } else {
            assert!(has("Selected run no longer in history"), "{labels:?}");
            assert!(!has("Execution steps · 3"));
            assert!(!has("View results"));
        }
    }

    click_workbench_text(&mut app, &ctx, "Selected run no longer in history");
    for keypress in [egui::Key::Home, egui::Key::Enter] {
        frame(&mut app, &ctx, vec![key(keypress, egui::Modifiers::NONE)]);
    }
    let labels = rendered_text_rects(&frame(&mut app, &ctx, vec![]));
    for expected in ["#10 · Completed", "Execution steps · 3", "View results"] {
        assert!(
            labels.iter().any(|(label, _)| label == expected),
            "{labels:?}"
        );
    }

    let project = app
        .platform_host
        .modeling_inputs()
        .workspace
        .document_path
        .clone()
        .unwrap();
    app.open_project(project, "same project");
    app.open_execution_trace();
    let labels = rendered_text_rects(&frame(&mut app, &ctx, vec![]));
    assert!(
        labels
            .iter()
            .any(|(label, _)| label == "No recent flow runs for this session.")
    );
}

fn highlighted_review_run(tree: &egui::accesskit::TreeUpdate) -> &egui::accesskit::Node {
    let active = tree
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.label() == Some("Review run"))
                .then(|| node.active_descendant())
                .flatten()
        })
        .expect("open run picker has a highlighted option");
    &tree.nodes.iter().find(|(id, _)| *id == active).unwrap().1
}

#[test]
fn open_run_picker_keeps_the_highlighted_run_when_a_new_run_completes() {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    for _ in 0..2 {
        start_flow(&mut app);
        drain(&mut app);
    }
    click_workbench_text(&mut app, &ctx, "#2 · Completed");
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::End, egui::Modifiers::NONE)],
    );
    let before = accessibility_tree(&mut app, &ctx);
    let highlighted = highlighted_review_run(&before);
    assert_eq!(highlighted.label(), Some("#1 · Completed"));

    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    assert_eq!(current_sequence(&app), 3);
    let after = accessibility_tree(&mut app, &ctx);
    let updated = highlighted_review_run(&after);
    assert_eq!(updated.label(), highlighted.label());
    assert_eq!(updated.bounds(), highlighted.bounds());
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let labels = rendered_text_rects(&frame(&mut app, &ctx, vec![]));
    assert!(labels.iter().any(|(label, _)| label == "#1 · Completed"));
    assert!(labels.iter().any(|(label, _)| label == "Current result #3"));

    click_workbench_text(&mut app, &ctx, "#1 · Completed");
    let reopened = accessibility_tree(&mut app, &ctx);
    assert!(reopened.nodes.iter().any(|(_, node)| {
        node.role() == egui::accesskit::Role::ListBoxOption
            && node.label() == Some("#3 · Completed")
    }));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    let closed = accessibility_tree(&mut app, &ctx);
    assert!(closed.nodes.iter().any(|(_, node)| {
        node.label() == Some("Review run") && node.value() == Some("#1 · Completed")
    }));
}

#[test]
fn open_run_picker_does_not_reassign_a_highlighted_run_that_is_evicted() {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    for _ in 0..8 {
        start_flow(&mut app);
        drain(&mut app);
    }
    click_workbench_text(&mut app, &ctx, "#8 · Completed");
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::End, egui::Modifiers::NONE)],
    );
    let before = accessibility_tree(&mut app, &ctx);
    assert_eq!(
        highlighted_review_run(&before).label(),
        Some("#1 · Completed")
    );

    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    assert_eq!(current_sequence(&app), 9);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let labels = rendered_text_rects(&frame(&mut app, &ctx, vec![]));
    assert!(
        labels
            .iter()
            .any(|(label, _)| label == "Selected run no longer in history")
    );
    assert!(labels.iter().any(|(label, _)| label == "Current result #9"));
}

#[test]
fn activity_log_returns_to_the_results_table_and_its_opening_button() {
    use super::super::reconnect_picker::node;

    let (mut app, ctx, baseline) = workbench_with_current_result();
    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    click_workbench_text(&mut app, &ctx, "Results Table");
    click_workbench_text(&mut app, &ctx, "Run log");
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number))
    );
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    click_workbench_text(&mut app, &ctx, "Close run log");
    assert!(app.run_log_origin.is_none());
    let restored = accessibility_tree(&mut app, &ctx);
    assert_eq!(
        restored.focus,
        super::super::reconnect_picker::node(&restored, "Run log")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number)),
        "Enter should reopen the activity log"
    );
    app.home_workspace_return_available = true;
    app.screen = StudioShellScreen::Home;
    app.locale = StudioShellLocale::ZhCn;
    app.background_action(Action::Cancel(paused.id));
    drain(&mut app);
    let close = node(&accessibility_tree(&mut app, &ctx), "关闭运行日志");
    focus_button(&mut app, &ctx, close);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    let home = accessibility_tree(&mut app, &ctx);
    assert!(app.run_log_origin.is_none());
    assert!(app.activity_log_return_focus.is_none());
    assert_eq!(app.screen, StudioShellScreen::Home);
    assert_eq!(home.focus, node(&home, "返回工作区"));
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    assert_eq!(current_sequence(&app), baseline);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(app.screen, StudioShellScreen::Workbench);
    assert_eq!(current_sequence(&app), baseline);
}

#[test]
fn closing_the_log_of_a_finished_run_focuses_the_preserved_results_tab() {
    use super::super::reconnect_picker::node;

    let (mut app, ctx, baseline) = workbench_with_current_result();
    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    click_workbench_text(&mut app, &ctx, "Results Table");
    click_workbench_text(&mut app, &ctx, "Run log");
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number))
    );

    app.background_action(Action::Cancel(paused.id));
    drain(&mut app);
    assert!(!app.background_busy());
    let close = node(&accessibility_tree(&mut app, &ctx), "Close run log");
    focus_button(&mut app, &ctx, close);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );

    let restored = accessibility_tree(&mut app, &ctx);
    assert!(app.run_log_origin.is_none());
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    let (results_tab, _) = restored
        .nodes
        .iter()
        .find(|(_, node)| {
            node.label() == Some("Results Table")
                && node.toggled() == Some(egui::accesskit::Toggled::True)
        })
        .expect("selected bottom results tab");
    assert_eq!(restored.focus, *results_tab);
    assert_eq!(current_sequence(&app), baseline);
}

#[test]
fn closing_a_finished_run_log_keeps_focus_on_the_property_or_equipment_page() {
    use super::super::reconnect_picker::node;

    for (screen, label) in [
        (StudioShellScreen::Property, "Property"),
        (StudioShellScreen::Equipment, "Equipment"),
    ] {
        let (mut app, ctx, baseline) = workbench_with_current_result();
        app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
        let paused = wait_for_unit(&mut app, 1);
        click_workbench_text(&mut app, &ctx, label);
        assert_eq!(app.screen, screen);
        click_workbench_text(&mut app, &ctx, "Run log");
        assert_eq!(
            app.run_log_origin,
            Some(RunLogOrigin::Activity(paused.number))
        );

        app.background_action(Action::Cancel(paused.id));
        drain(&mut app);
        let close = node(&accessibility_tree(&mut app, &ctx), "Close run log");
        focus_button(&mut app, &ctx, close);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );

        let restored = accessibility_tree(&mut app, &ctx);
        assert!(app.run_log_origin.is_none());
        assert_eq!(app.screen, screen);
        assert!(
            restored.nodes.iter().any(|(id, tab)| {
                *id == restored.focus
                    && tab.label() == Some(label)
                    && tab.toggled() == Some(egui::accesskit::Toggled::True)
            }),
            "the selected {label} page should regain focus"
        );
        assert_eq!(current_sequence(&app), baseline);
    }
}

#[test]
fn expanded_browser_keeps_its_search_while_reviewing_and_closing_the_activity_log() {
    use super::super::reconnect_picker::node;

    let (mut app, ctx, baseline) = workbench_with_current_result();
    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    click_workbench_text(&mut app, &ctx, "Results Table");
    app.dispatch_ui_command("view.variable_browser");
    click_workbench_text(&mut app, &ctx, "Search objects / fields / units");
    let search = "HeAtEr-1";
    frame(&mut app, &ctx, vec![egui::Event::Text(search.into())]);

    click_workbench_text(&mut app, &ctx, "Run log");
    let visible = frame(&mut app, &ctx, vec![]);
    let labels = rendered_text_rects(&visible);
    for expected in ["Recent runs", search] {
        assert!(
            labels.iter().any(|(text, _)| text == expected),
            "missing {expected}"
        );
    }
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::K, egui::Modifiers::COMMAND)],
    );
    assert!(app.command_palette.open);
    frame(&mut app, &ctx, vec![egui::Event::Text("run".into())]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.command_palette.query, "run");
    let first = app.command_palette.selected_index;
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
    );
    assert!(app.command_palette.selected_index > first);
    frame(
        &mut app,
        &ctx,
        vec![
            key(egui::Key::ArrowUp, egui::Modifiers::NONE),
            key(egui::Key::Enter, egui::Modifiers::NONE),
        ],
    );
    assert_eq!(app.command_palette.selected_index, first);
    assert!(app.command_palette.open);
    assert!(!ctx.input(|input| input.key_pressed(egui::Key::Enter)));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    assert!(!app.command_palette.open);
    assert!(app.browser_expanded(), "Esc should close only the palette");
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number))
    );
    let close = node(&accessibility_tree(&mut app, &ctx), "Close run log");
    focus_button(&mut app, &ctx, close);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    assert!(app.run_log_origin.is_none());
    assert!(app.browser_expanded());
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);
    let restored = accessibility_tree(&mut app, &ctx);
    assert_eq!(restored.focus, node(&restored, "Run log"));

    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    click_workbench_text(&mut app, &ctx, "Cancel this run");
    drain(&mut app);
    let receipt = frame(&mut app, &ctx, vec![]);
    assert!(rendered_text_rects(&receipt).iter().any(|(text, _)| {
        text.starts_with(&format!("#{} ·", paused.number))
            && text.contains("Cancelled · Result not accepted")
    }));
    let close = node(&accessibility_tree(&mut app, &ctx), "Close run log");
    focus_button(&mut app, &ctx, close);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    let browser = accessibility_tree(&mut app, &ctx);
    assert!(app.run_log_origin.is_none());
    assert!(app.browser_expanded());
    assert!(
        browser.nodes.iter().any(|(id, field)| {
            *id == browser.focus
                && field.role() == egui::accesskit::Role::TextInput
                && field.value() == Some(search)
        }),
        "the search field should retain its query and regain focus"
    );
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    assert_eq!(current_sequence(&app), baseline);
}

#[test]
fn closing_a_finished_run_log_from_the_watch_list_focuses_its_tab() {
    use super::super::reconnect_picker::node;

    let (mut app, ctx, baseline) = workbench_with_current_result();
    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    app.dispatch_ui_command("view.variable_browser");
    click_workbench_text(&mut app, &ctx, "Watch list · 0");
    click_workbench_text(&mut app, &ctx, "Run log");
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number))
    );

    app.background_action(Action::Cancel(paused.id));
    drain(&mut app);
    let close = node(&accessibility_tree(&mut app, &ctx), "Close run log");
    focus_button(&mut app, &ctx, close);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );

    let browser = accessibility_tree(&mut app, &ctx);
    assert!(app.run_log_origin.is_none());
    assert!(app.browser_expanded());
    assert!(
        browser.nodes.iter().any(|(id, tab)| {
            *id == browser.focus
                && tab.label() == Some("Watch list · 0")
                && tab.toggled() == Some(egui::accesskit::Toggled::True)
        }),
        "the watch-list tab should remain selected and regain focus"
    );
    assert_eq!(current_sequence(&app), baseline);
}

#[test]
fn closing_a_trace_log_in_the_expanded_browser_keeps_the_browser_visible() {
    let (mut app, ctx, baseline) = workbench_with_current_result();
    click_workbench_text(&mut app, &ctx, "View run log");
    app.dispatch_ui_command("view.variable_browser");
    click_workbench_text(&mut app, &ctx, "Close run log");
    assert!(app.browser_expanded());
    assert!(app.run_log_origin.is_none());
    click_workbench_text(&mut app, &ctx, "Close");
    assert!(!app.browser_expanded());
    let workbench = accessibility_tree(&mut app, &ctx);
    assert_ne!(
        workbench.focus,
        super::super::reconnect_picker::node(&workbench, "View run log")
    );
    assert_eq!(current_sequence(&app), baseline);
}

#[test]
fn equipment_source_and_run_log_handle_escape_at_the_focused_control() {
    use super::super::reconnect_picker::{click, node};
    use rf_model::equipment::SeparatorGeometryInput;

    let (mut app, project) =
        super::super::formal_actions::mixer_equipment_fixture("equipment-source-log-escape");
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    app.dispatch_ui_command(crate::studio_gui_shell::background_run::START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    app.enter_equipment();
    let geometry = EquipmentEditorTarget::RatingGeometry(
        super::super::equipment_rating_export::member().task_id,
    );
    app.equipment_command(EquipmentEditorCommand::Select(geometry.clone()));
    super::super::equipment_editor::change(&mut app, &geometry, |draft| {
        let EquipmentDraft::RatingGeometry(draft) = draft else {
            panic!("expected rating geometry")
        };
        draft
            .fields
            .get_mut(&RatingGeometryField::Input(
                SeparatorGeometryInput::InternalDiameter,
            ))
            .unwrap()
            .value
            .set_text("1e-".into());
    });
    let draft = app
        .platform_host
        .modeling_inputs()
        .workspace
        .equipment_editor
        .draft(&geometry)
        .unwrap()
        .clone();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let tree = accessibility_tree(&mut app, &ctx);
    let field = node(&tree, "Edit / view source");
    frame(&mut app, &ctx, vec![click(field)]);
    let source = EquipmentEditorTarget::Source("drawing".into());
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .equipment_editor
            .active(),
        Some(&source)
    );
    click_workbench_text(&mut app, &ctx, "Run log");
    let tree = accessibility_tree(&mut app, &ctx);
    let close = node(&tree, "Close run log");
    focus_button(&mut app, &ctx, close);
    let escape = || key(egui::Key::Escape, egui::Modifiers::NONE);
    frame(&mut app, &ctx, vec![escape()]);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .equipment_editor
            .active(),
        Some(&source)
    );
    assert!(app.run_log_origin.is_none());
    let tree = accessibility_tree(&mut app, &ctx);
    assert_eq!(tree.focus, node(&tree, "Run log"));

    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let tree = accessibility_tree(&mut app, &ctx);
    let back = node(&tree, "Return to input field");
    focus_button(&mut app, &ctx, back);
    frame(&mut app, &ctx, vec![escape()]);
    let tree = accessibility_tree(&mut app, &ctx);
    assert_eq!(tree.focus, field);
    let editor = &app
        .platform_host
        .modeling_inputs()
        .workspace
        .equipment_editor;
    assert_eq!(editor.active(), Some(&geometry));
    assert_eq!(editor.draft(&geometry), Some(&draft));
    assert_eq!(
        app.run_log_origin,
        Some(RunLogOrigin::Activity(paused.number))
    );
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);
    app.background_action(Action::Cancel(paused.id));
    drain(&mut app);
    fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

fn accessibility_tree(app: &mut ReadyAppState, ctx: &egui::Context) -> egui::accesskit::TreeUpdate {
    frame(app, ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap()
}

fn focus_button(app: &mut ReadyAppState, ctx: &egui::Context, target: egui::accesskit::NodeId) {
    use egui::accesskit::{Action, ActionRequest};
    let event = egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Focus,
        target,
        data: None,
    });
    let output = frame(app, ctx, vec![event]);
    assert_eq!(
        output.platform_output.accesskit_update.unwrap().focus,
        target
    );
}

fn click_workbench_text(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    let output = frame(app, ctx, vec![]);
    let pos = rendered_text_rects(&output)
        .iter()
        .find(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("missing control {label}"))
        .1
        .center();
    click_workbench_at(app, ctx, pos);
}

fn click_workbench_at(app: &mut ReadyAppState, ctx: &egui::Context, pos: egui::Pos2) {
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn reactivating_after_convergence_runs_the_same_revision_once() {
    let mut app = flow_app();
    let revision = app.platform_host.document().revision;
    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    let first = current_sequence(&app);
    app.dispatch_ui_command("run_panel.set_hold");
    drain(&mut app);
    assert_eq!(current_sequence(&app), first);

    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    assert_eq!(current_sequence(&app), first + 1);
    drain(&mut app);
    let owner = app.background_runs.as_ref().unwrap().borrow();
    assert_eq!(owner.history().len(), 2);
    assert_ne!(
        owner.history()[0].activity.id,
        owner.history()[1].activity.id
    );
    assert!(owner.history().iter().all(|run| run.applied));
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(
        workspace.snapshot_history.back().unwrap().document_revision,
        revision
    );
    assert_eq!(workspace.solve_session.pending_reason, None);
}

#[test]
fn reactivating_after_user_cancellation_accepts_only_the_new_run() {
    let mut app = flow_app();
    app.dispatch_ui_command("run_panel.set_active");
    app.poll_background_runs(&egui::Context::default());
    let owner = app.background_runs.as_ref().unwrap().clone();
    let original = owner.borrow().activity().unwrap();
    app.command_palette.open();
    app.capture_background_palette_target();
    app.dispatch_ui_command(format!("background.cancel.{}", original.number));
    drain(&mut app);
    assert_eq!(owner.borrow().history().len(), 1);
    assert!(!owner.borrow().history()[0].applied);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .solve_session
            .mode,
        SimulationMode::Hold
    );

    app.dispatch_ui_command("run_panel.set_active");
    drain(&mut app);
    let owner = owner.borrow();
    assert_eq!(owner.history().len(), 2);
    assert_ne!(owner.history()[1].activity.id, original.id);
    assert!(owner.history()[1].applied);
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .snapshot_history
            .len(),
        1
    );
}

#[test]
fn repeated_cancel_while_draining_keeps_the_new_activation() {
    use radishflow_studio::WorkspaceRunCancelReply;

    let mut app = flow_app();
    app.dispatch_ui_command("run_panel.set_active");
    app.poll_background_runs(&egui::Context::default());
    let owner = app.background_runs.as_ref().unwrap().clone();
    let original = owner.borrow().activity().unwrap();
    let cancel = Action::Cancel(original.id.clone());
    let first = app
        .platform_host
        .background_run_action(cancel.clone())
        .unwrap();
    assert_eq!(first.cancellation, Some(WorkspaceRunCancelReply::Requested));
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .solve_session
            .mode,
        SimulationMode::Hold
    );

    commit_pressure(&mut app, "110000");
    let revision = app.platform_host.document().revision;
    app.dispatch_ui_command("run_panel.set_active");
    let duplicate = app.platform_host.background_run_action(cancel).unwrap();
    assert_eq!(
        duplicate.cancellation,
        Some(WorkspaceRunCancelReply::AlreadyRequested)
    );
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .solve_session
            .mode,
        SimulationMode::Active
    );
    assert_eq!(owner.borrow().activity().unwrap().id, original.id);

    drain(&mut app);
    let owner = owner.borrow();
    assert_eq!(owner.history().len(), 2);
    assert_eq!(owner.history()[0].activity.id, original.id);
    assert!(!owner.history()[0].applied);
    let radishflow_studio::StudioRunId::Flow(new_id) = &owner.history()[1].activity.id else {
        panic!("expected automatic flowsheet run");
    };
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowResultView::Current {
        origin, snapshot, ..
    } = workspace.flow_result()
    else {
        panic!("expected a current result after reactivation");
    };
    assert_eq!(&origin.execution().unwrap().run_id, new_id);
    assert_eq!(snapshot.document_revision, revision);
    assert_eq!(workspace.snapshot_history.len(), 1);
    assert_eq!(
        snapshot
            .streams
            .iter()
            .find(|s| s.stream_id.as_str() == "stream-feed")
            .unwrap()
            .pressure_pa,
        110_000.0
    );
}

fn workbench_with_current_result() -> (ReadyAppState, egui::Context, u64) {
    let mut app = flow_app();
    app.locale = StudioShellLocale::En;
    start_flow(&mut app);
    drain(&mut app);
    let baseline = current_sequence(&app);
    app.dispatch_ui_command("inspector.focus_stream:stream-feed");
    app.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&mut app, &ctx, vec![]);
    (app, ctx, baseline)
}

fn frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1500.0),
            )),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| app.update(ctx),
    )
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn assert_activity_frame(output: &egui::FullOutput, number: u64, status: &str) {
    assert!(
        rendered_text_rects(output).iter().any(|(text, _)| text
            .starts_with(&format!("Flowsheet #{number} ·"))
            && text.contains(status)),
        "run {number} must show {status}"
    );
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay <= Duration::from_millis(50)
    );
}

fn draft_feed_pressure(app: &mut ReadyAppState, ctx: &egui::Context, output: &egui::FullOutput) {
    let detail = app
        .platform_host
        .snapshot()
        .runtime
        .active_inspector_detail
        .unwrap();
    let field = detail
        .property_fields
        .iter()
        .find(|field| field.key == FEED_PRESSURE)
        .unwrap()
        .numeric
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap();
    let bounds = output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == egui::accesskit::Role::TextInput
                && node.value() == Some(field.text.as_str()))
            .then(|| node.bounds())
            .flatten()
        })
        .expect("visible feed pressure input");
    let pos = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    click_workbench_at(app, ctx, pos);
    let primary = egui::Modifiers {
        command: true,
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..egui::Modifiers::NONE
    };
    frame(
        app,
        ctx,
        vec![
            key(egui::Key::A, primary),
            egui::Event::Paste(EDITED_PRESSURE.into()),
        ],
    );
}

fn assert_feed_pressure_draft(app: &ReadyAppState) {
    let rf_ui::DraftValue::Numeric(draft) =
        &app.platform_host.modeling_inputs().workspace.drafts.fields[FEED_PRESSURE]
    else {
        panic!("expected a pressure draft");
    };
    assert_eq!(draft.raw_text(), EDITED_PRESSURE);
}

fn current_sequence(app: &ReadyAppState) -> u64 {
    match app.platform_host.modeling_inputs().workspace.flow_result() {
        FlowResultView::Current { snapshot, .. } => snapshot.sequence,
        other => panic!("expected Current, got {other:?}"),
    }
}

fn assert_pressure_committed(app: &ReadyAppState, previous_revision: u64) {
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.document.revision, previous_revision + 1);
    assert_eq!(
        workspace.document.flowsheet.streams[&"stream-feed".into()].pressure_pa,
        110_000.0
    );
    assert!(matches!(
        workspace.flow_result(),
        FlowResultView::Stale { .. }
    ));
}

fn assert_cancelled_then_reruns(
    app: &mut ReadyAppState,
    old: radishflow_studio::StudioRunActivity,
    baseline: u64,
) {
    drain(app);
    {
        let owner = app.background_runs.as_ref().unwrap().borrow();
        let terminal = owner.history().back().unwrap();
        assert_eq!(terminal.activity.id, old.id);
        assert_eq!(terminal.outcome, StudioRunOutcome::Cancelled);
        assert_eq!(
            terminal.cancellation,
            Some(radishflow_studio::WorkspaceRunCancelReason::QualificationChanged)
        );
        assert!(!terminal.applied);
    }
    let rerun = start_flow(app);
    assert_ne!(rerun.id, old.id);
    drain(app);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let FlowResultView::Current { snapshot, .. } = workspace.flow_result() else {
        panic!("expected fresh result after rerun");
    };
    assert_eq!(snapshot.sequence, baseline + 1);
    assert_eq!(snapshot.document_revision, workspace.document.revision);
    let feed = snapshot
        .streams
        .iter()
        .find(|stream| stream.stream_id.as_str() == "stream-feed")
        .expect("rerun feed result");
    assert_eq!(feed.pressure_pa, 110_000.0);
}
