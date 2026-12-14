use super::*;

fn author_mixer_flash_from_blank(config: &StudioRuntimeConfig) -> ReadyAppState {
    let mut app = ready_app_state(config);
    select_builtin_binary_hydrocarbon_basis(&mut app);

    app.dispatch_ui_command("canvas.begin_place_unit.feed");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
    accept_canvas_suggestion_by_id(&mut app, "local.feed.create_outlet.feed-1");

    app.dispatch_ui_command("canvas.begin_place_unit.feed");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 140.0));
    accept_canvas_suggestion_by_id(&mut app, "local.feed.create_outlet.feed-2");

    normalize_stream_composition(
        &mut app,
        "stream-feed-1-outlet",
        &[("methane", "0.2"), ("ethane", "0.6")],
    );
    normalize_stream_composition(
        &mut app,
        "stream-feed-2-outlet",
        &[("methane", "0.7"), ("ethane", "0.1")],
    );

    app.dispatch_ui_command("canvas.begin_place_unit.mixer");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(210.0, 90.0));
    let mixer_suggestions = app.platform_host.snapshot().window_model();
    let mixer_action_labels = mixer_suggestions
        .canvas
        .widget
        .view()
        .suggestions
        .iter()
        .map(|suggestion| (suggestion.id.as_str(), suggestion.action_label))
        .collect::<Vec<_>>();
    assert!(
        mixer_action_labels.contains(&(
            "local.mixer.connect_inlet_a.mixer-1.stream-feed-1-outlet",
            "Connect stream",
        )),
        "expected mixer inlet suggestion to render a connect action label, labels: {mixer_action_labels:?}"
    );
    assert!(
        !mixer_action_labels
            .iter()
            .any(|(id, _)| *id == "local.mixer.create_outlet.mixer-1"),
        "mixer outlet suggestion must wait until both mixer inlets are bound, labels: {mixer_action_labels:?}"
    );
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.mixer.connect_inlet_a.mixer-1.stream-feed-1-outlet",
    );
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.mixer.connect_inlet_b.mixer-1.stream-feed-2-outlet",
    );
    let after_mixer_inlets = app.platform_host.snapshot().window_model();
    assert!(
        after_mixer_inlets
            .canvas
            .widget
            .view()
            .suggestions
            .iter()
            .any(
                |suggestion| suggestion.id == "local.mixer.create_outlet.mixer-1"
                    && suggestion.action_label == "Create stream"
            ),
        "expected mixer outlet suggestion after both inlets are bound"
    );
    accept_canvas_suggestion_by_id(&mut app, "local.mixer.create_outlet.mixer-1");

    app.dispatch_ui_command("canvas.begin_place_unit.flash_drum");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(360.0, 90.0));
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.flash_drum.connect_inlet.flash-1.stream-mixer-1-outlet",
    );
    accept_canvas_suggestion_by_id(&mut app, "local.flash_drum.create_outlet.flash-1.liquid");
    accept_canvas_suggestion_by_id(&mut app, "local.flash_drum.create_outlet.flash-1.vapor");

    commit_unit_parameter(
        &mut app,
        "feed-1",
        "unit:feed-1:outlet_temperature_k",
        "305",
    );
    commit_unit_parameter(
        &mut app,
        "feed-1",
        "unit:feed-1:outlet_pressure_pa",
        "130000",
    );
    commit_unit_parameter(
        &mut app,
        "feed-2",
        "unit:feed-2:outlet_temperature_k",
        "315",
    );
    commit_unit_parameter(
        &mut app,
        "feed-2",
        "unit:feed-2:outlet_pressure_pa",
        "120000",
    );
    commit_unit_parameter(
        &mut app,
        "mixer-1",
        "unit:mixer-1:outlet_pressure_pa",
        "90000",
    );
    commit_unit_parameter(
        &mut app,
        "flash-1",
        "unit:flash-1:outlet_temperature_k",
        "300",
    );
    commit_unit_parameter(
        &mut app,
        "flash-1",
        "unit:flash-1:outlet_pressure_pa",
        "85000",
    );

    app
}

#[test]
fn blank_project_mixer_path_saves_reopens_and_reruns() {
    let (config, project_path) = blank_workspace_config();
    let mut app = author_mixer_flash_from_blank(&config);
    app.dispatch_ui_command("run_panel.run_manual");
    let solved = app.platform_host.snapshot().window_model();
    assert_eq!(
        solved.runtime.control_state.run_status,
        rf_ui::RunStatus::Converged
    );
    assert_eq!(solved.runtime.control_state.pending_reason, None);
    let solved_mixer_outlet = solved
        .runtime
        .latest_solve_snapshot
        .as_ref()
        .expect("expected solve snapshot")
        .streams
        .iter()
        .find(|stream| stream.stream_id == "stream-mixer-1-outlet")
        .expect("expected mixer outlet result");
    assert_eq!(solved_mixer_outlet.total_molar_flow_mol_s, 2.0);
    assert_eq!(solved_mixer_outlet.pressure_pa, 90_000.0);
    assert_stream_fraction(solved_mixer_outlet, "methane", 0.5625);
    assert_stream_fraction(solved_mixer_outlet, "ethane", 0.4375);
    let solved_flash_liquid = solved
        .runtime
        .latest_solve_snapshot
        .as_ref()
        .expect("expected solve snapshot")
        .streams
        .iter()
        .find(|stream| stream.stream_id == "stream-flash-1-liquid")
        .expect("expected flash liquid outlet result");
    assert_eq!(solved_flash_liquid.temperature_k, 300.0);
    assert_eq!(solved_flash_liquid.pressure_pa, 85_000.0);

    app.save_project();
    let saved = read_project_file(&project_path).expect("expected saved blank mixer project");
    assert_eq!(saved.document.flowsheet.components.len(), 2);
    for unit_id in ["feed-1", "feed-2", "mixer-1", "flash-1"] {
        assert!(
            saved
                .document
                .flowsheet
                .units
                .contains_key(&UnitId::new(unit_id)),
            "expected saved unit {unit_id}"
        );
    }
    for stream_id in [
        "stream-feed-1-outlet",
        "stream-feed-2-outlet",
        "stream-mixer-1-outlet",
        "stream-flash-1-liquid",
        "stream-flash-1-vapor",
    ] {
        assert!(
            saved
                .document
                .flowsheet
                .streams
                .contains_key(&StreamId::new(stream_id)),
            "expected saved stream {stream_id}"
        );
    }
    assert_eq!(
        stored_unit_port_stream_id(&saved, "mixer-1", "inlet_a"),
        Some("stream-feed-1-outlet")
    );
    assert_eq!(
        stored_unit_port_stream_id(&saved, "mixer-1", "inlet_b"),
        Some("stream-feed-2-outlet")
    );
    assert_eq!(
        stored_unit_port_stream_id(&saved, "mixer-1", "outlet"),
        Some("stream-mixer-1-outlet")
    );
    assert_eq!(
        stored_unit_port_stream_id(&saved, "flash-1", "inlet"),
        Some("stream-mixer-1-outlet")
    );
    assert_eq!(
        stored_unit_port_stream_id(&saved, "flash-1", "liquid"),
        Some("stream-flash-1-liquid")
    );
    assert_eq!(
        stored_unit_port_stream_id(&saved, "flash-1", "vapor"),
        Some("stream-flash-1-vapor")
    );
    assert_close(
        saved.document.flowsheet.streams[&StreamId::new("stream-feed-1-outlet")]
            .overall_mole_fractions[&rf_types::ComponentId::new("methane")],
        0.25,
    );
    assert_close(
        saved.document.flowsheet.streams[&StreamId::new("stream-feed-2-outlet")]
            .overall_mole_fractions[&rf_types::ComponentId::new("methane")],
        0.875,
    );
    assert_eq!(
        saved
            .document
            .flowsheet
            .units
            .get(&UnitId::new("feed-1"))
            .expect("expected saved feed-1")
            .parameters
            .outlet_temperature_k,
        Some(305.0)
    );
    assert_eq!(
        saved
            .document
            .flowsheet
            .units
            .get(&UnitId::new("feed-2"))
            .expect("expected saved feed-2")
            .parameters
            .outlet_pressure_pa,
        Some(120_000.0)
    );
    assert_eq!(
        saved
            .document
            .flowsheet
            .units
            .get(&UnitId::new("mixer-1"))
            .expect("expected saved mixer")
            .parameters
            .outlet_pressure_pa,
        Some(90_000.0)
    );
    assert_eq!(
        saved
            .document
            .flowsheet
            .units
            .get(&UnitId::new("flash-1"))
            .expect("expected saved flash")
            .parameters
            .outlet_temperature_k,
        Some(300.0)
    );

    app.open_project(project_path.clone(), "project");
    let reopened = app.platform_host.snapshot().window_model();
    assert_eq!(
        reopened.runtime.workspace_document.revision,
        saved.document.revision
    );
    assert!(!reopened.runtime.workspace_document.has_unsaved_changes);

    app.dispatch_ui_command("run_panel.run_manual");
    let rerun = app.platform_host.snapshot().window_model();
    assert_eq!(
        rerun.runtime.control_state.run_status,
        rf_ui::RunStatus::Converged
    );
    assert_eq!(rerun.runtime.control_state.pending_reason, None);
    let snapshot = rerun
        .runtime
        .latest_solve_snapshot
        .as_ref()
        .expect("expected rerun solve snapshot");
    let rerun_streams = &snapshot.streams;
    let rerun_mixer_outlet = rerun_streams
        .iter()
        .find(|stream| stream.stream_id == "stream-mixer-1-outlet")
        .expect("expected mixer outlet rerun result");
    assert_eq!(rerun_mixer_outlet.total_molar_flow_mol_s, 2.0);
    assert_eq!(rerun_mixer_outlet.pressure_pa, 90_000.0);
    assert_stream_fraction(rerun_mixer_outlet, "methane", 0.5625);
    assert_stream_fraction(rerun_mixer_outlet, "ethane", 0.4375);
    assert_mixer_weighted_result(
        snapshot,
        &["stream-feed-1-outlet", "stream-feed-2-outlet"],
        "stream-mixer-1-outlet",
        90_000.0,
    );
    assert_flash_split_material_balance(
        snapshot,
        "stream-mixer-1-outlet",
        "stream-flash-1-liquid",
        "stream-flash-1-vapor",
    );
    assert_flash_outlet_phase_review_semantics(
        &mut app,
        snapshot,
        "stream-flash-1-liquid",
        "stream-flash-1-vapor",
        Some("flash-1"),
    );
    assert_case_review_summary_covers_flow(
        snapshot,
        &["stream-feed-1-outlet", "stream-feed-2-outlet"],
        &["stream-mixer-1-outlet"],
        &["stream-flash-1-liquid", "stream-flash-1-vapor"],
        &["feed-1", "feed-2", "mixer-1", "flash-1"],
    );
    assert!(
        rerun_streams
            .iter()
            .any(|stream| stream.stream_id == "stream-flash-1-liquid")
    );
    assert!(
        rerun_streams
            .iter()
            .any(|stream| stream.stream_id == "stream-flash-1-vapor")
    );
    assert_bottom_result_table_contains_streams_and_steps(
        &mut app,
        snapshot,
        &[
            "stream-feed-1-outlet",
            "stream-feed-2-outlet",
            "stream-mixer-1-outlet",
            "stream-flash-1-liquid",
            "stream-flash-1-vapor",
        ],
        &["mixer-1", "flash-1"],
    );
    for stream_id in [
        "stream-feed-1-outlet",
        "stream-feed-2-outlet",
        "stream-mixer-1-outlet",
        "stream-flash-1-liquid",
        "stream-flash-1-vapor",
    ] {
        assert_result_inspector_renders_stream_review_object(
            &mut app,
            snapshot,
            stream_id,
            Some("flash-1"),
        );
    }
    assert_result_inspector_renders_unit_stream_references(
        &mut app,
        snapshot,
        "stream-mixer-1-outlet",
        "mixer-1",
    );
    assert_result_inspector_renders_unit_stream_references(
        &mut app,
        snapshot,
        "stream-mixer-1-outlet",
        "flash-1",
    );

    let export_path = project_path.with_extension("txt");
    app.export_solve_snapshot_to_path(snapshot, export_path.clone());
    let exported = fs::read_to_string(&export_path).expect("expected case author export read");
    assert!(exported.contains("Review\ncategory\titems"));
    assert!(exported.contains("source_streams\tstream-feed-1-outlet"));
    assert!(exported.contains("stream-feed-2-outlet"));
    assert!(exported.contains("intermediate_streams\tstream-mixer-1-outlet"));
    assert!(exported.contains("terminal_streams\tstream-flash-1-liquid"));
    assert!(exported.contains("units\tfeed-1 status=Converged"));
    assert!(exported.contains("mixer-1 status=Converged"));
    assert!(exported.contains("Units\nunit_id\tstep\tstatus\tsummary"));
    assert!(exported.contains("mixer-1"));
    assert!(exported.contains("flash-1"));
    assert!(exported.contains("stream-mixer-1-outlet"));
    assert!(
        !app.platform_host
            .snapshot()
            .window_model()
            .runtime
            .workspace_document
            .has_unsaved_changes,
        "result export must not dirty the authored case"
    );

    let _ = fs::remove_file(export_path);
    let _ = fs::remove_file(studio_layout_path_for_project(&project_path));
    let _ = fs::remove_file(project_path);
}

#[test]
fn mixer_feed_flow_edits_propagate_through_saved_results_and_export() {
    let (config, project_path) = blank_workspace_config();
    let mut app = author_mixer_flash_from_blank(&config);
    for (unit, temperature) in [("feed-1", "300"), ("feed-2", "330")] {
        commit_unit_parameter(
            &mut app,
            unit,
            &format!("unit:{unit}:outlet_temperature_k"),
            temperature,
        );
    }
    normalize_stream_composition(
        &mut app,
        "stream-feed-1-outlet",
        &[("methane", "0.5"), ("ethane", "0.5")],
    );
    normalize_stream_composition(
        &mut app,
        "stream-feed-2-outlet",
        &[("methane", "0.8"), ("ethane", "0.2")],
    );
    let export_path = project_path.with_extension("txt");
    let mut previous = None;
    for (flow, expected_flow, temperature, methane) in
        [("2", 3.0, 310.0, 0.6), ("1", 2.0, 315.0, 0.65)]
    {
        commit_stream_field(
            &mut app,
            "stream-feed-1-outlet",
            "total_molar_flow_mol_s",
            flow,
        );
        if let Some(snapshot) = previous.as_ref() {
            let edited = app.platform_host.snapshot().window_model();
            assert_stale_solve_snapshot_notice(&edited, snapshot);
            app.export_solve_snapshot_to_path(snapshot, export_path.clone());
            assert!(!export_path.exists(), "stale mixture must not be exported");
        }
        app.save_project();
        let saved = read_project_file(&project_path).unwrap();
        assert_eq!(
            saved.document.flowsheet.streams[&StreamId::new("stream-feed-1-outlet")]
                .total_molar_flow_mol_s,
            flow.parse::<f64>().unwrap()
        );
        app.open_project(project_path.clone(), "project");
        assert!(
            app.platform_host
                .snapshot()
                .window_model()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
        app.dispatch_ui_command("run_panel.run_manual");
        let rerun = app.platform_host.snapshot().window_model();
        assert_eq!(
            rerun.runtime.control_state.run_status,
            rf_ui::RunStatus::Converged
        );
        let snapshot = rerun.runtime.latest_solve_snapshot.unwrap();
        assert_eq!(snapshot.document_revision, saved.document.revision);
        let mixed = snapshot_stream(&snapshot, "stream-mixer-1-outlet");
        assert_close(mixed.total_molar_flow_mol_s, expected_flow);
        assert_close(mixed.temperature_k, temperature);
        assert_stream_fraction(mixed, "methane", methane);
        assert_stream_fraction(mixed, "ethane", 1.0 - methane);
        assert_mixer_weighted_result(
            &snapshot,
            &["stream-feed-1-outlet", "stream-feed-2-outlet"],
            "stream-mixer-1-outlet",
            90_000.0,
        );
        assert_flash_split_material_balance(
            &snapshot,
            "stream-mixer-1-outlet",
            "stream-flash-1-liquid",
            "stream-flash-1-vapor",
        );
        let mixer = snapshot
            .steps
            .iter()
            .find(|step| step.unit_id == "mixer-1")
            .unwrap();
        let flash = snapshot
            .steps
            .iter()
            .find(|step| step.unit_id == "flash-1")
            .unwrap();
        assert_eq!(mixer.produced_stream_results, flash.consumed_stream_results);
        assert_bottom_result_table_contains_streams_and_steps(
            &mut app,
            &snapshot,
            &[
                "stream-feed-1-outlet",
                "stream-feed-2-outlet",
                "stream-mixer-1-outlet",
            ],
            &["mixer-1", "flash-1"],
        );
        let project_bytes = fs::read(&project_path).unwrap();
        app.export_solve_snapshot_to_path(&snapshot, export_path.clone());
        let exported = fs::read_to_string(&export_path).unwrap();
        assert_eq!(exported, snapshot.light_text_export().unwrap());
        assert!(exported.contains(&format!(
            "T {} K | P 90000 Pa | F {} mol/s",
            rf_ui::format_display_number(temperature).unwrap(),
            rf_ui::format_display_number(expected_flow).unwrap()
        )));
        assert_eq!(fs::read(&project_path).unwrap(), project_bytes);
        assert!(
            !app.platform_host
                .snapshot()
                .window_model()
                .runtime
                .workspace_document
                .has_unsaved_changes
        );
        fs::remove_file(&export_path).unwrap();
        previous = Some(snapshot);
    }
    let _ = fs::remove_file(studio_layout_path_for_project(&project_path));
    fs::remove_file(project_path).unwrap();
}

const FEED: &str = "stream-feed-1-outlet";
const LIQUID: &str = "stream-flash-1-liquid";
const VAPOR: &str = "stream-flash-1-vapor";
const PRODUCT: &str = "stream-mixer-1-outlet";

#[test]
fn reconnecting_both_flash_outlets_to_one_mixer_survives_reopen_and_rerun() {
    use crate::studio_gui_shell::tests::reconnect_picker::{click, frame, node};

    let (config, project_path) = blank_workspace_config();
    let mut app = ready_app_state(&config);
    select_builtin_binary_hydrocarbon_basis(&mut app);
    app.dispatch_ui_command("canvas.begin_place_unit.feed");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 90.0));
    accept_canvas_suggestion_by_id(&mut app, "local.feed.create_outlet.feed-1");
    normalize_stream_composition(&mut app, FEED, &[("methane", "0.2"), ("ethane", "0.8")]);
    commit_stream_field(&mut app, FEED, "total_molar_flow_mol_s", "5");

    app.dispatch_ui_command("canvas.begin_place_unit.flash_drum");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(210.0, 90.0));
    accept_canvas_suggestion_by_id(
        &mut app,
        "local.flash_drum.connect_inlet.flash-1.stream-feed-1-outlet",
    );
    accept_canvas_suggestion_by_id(&mut app, "local.flash_drum.create_outlet.flash-1.liquid");
    accept_canvas_suggestion_by_id(&mut app, "local.flash_drum.create_outlet.flash-1.vapor");
    app.dispatch_ui_command("canvas.begin_place_unit.mixer");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(360.0, 90.0));

    // Flash products stay terminal until the author chooses a downstream sink.
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    app.select_canvas_stream(&format!("inspector.focus_stream:{LIQUID}"));
    for label in ["选择目标端口…", "Mixer · mixer-1:inlet_a", "确认重连"] {
        let tree = frame(&mut app, &ctx, None);
        frame(&mut app, &ctx, Some(click(node(&tree, label))));
    }
    app.select_canvas_stream(&format!("inspector.focus_stream:{VAPOR}"));
    app.dispatch_ui_command("canvas.reconnect_selected_stream");
    accept_canvas_suggestion_by_id(&mut app, "local.mixer.create_outlet.mixer-1");
    for id in ["feed-1", "flash-1"] {
        commit_unit_parameter(
            &mut app,
            id,
            &format!("unit:{id}:outlet_temperature_k"),
            "300",
        );
    }
    for id in ["feed-1", "flash-1", "mixer-1"] {
        commit_unit_parameter(
            &mut app,
            id,
            &format!("unit:{id}:outlet_pressure_pa"),
            "650000",
        );
    }

    check_flash_mixer_round_trip(&mut app, &config, 650_000.0, 650_000.0, None);

    let _ = fs::remove_file(studio_layout_path_for_project(&project_path));
    fs::remove_file(project_path).unwrap();
}

fn flash_mixer_config() -> StudioRuntimeConfig {
    let project_path = shell_test_project_path("flash-mixer-pressure");
    fs::write(
        &project_path,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json"
        )),
    )
    .unwrap();
    StudioRuntimeConfig {
        project_path,
        ..synced_workspace_config()
    }
}

#[test]
fn flash_mixer_keeps_both_connections_as_each_phase_disappears_and_returns() {
    use rf_types::PhaseLabel::{Liquid, Vapor};

    let config = flash_mixer_config();
    let mut app = ready_app_state(&config);
    let initial = solve_flash_mixer(&mut app, 650_000.0, 650_000.0, None);
    let mut previous = initial.clone();
    for (pressure, absent) in [
        (100_000.0, Some(Liquid)),
        (1_000_000.0, Some(Vapor)),
        (650_000.0, None),
    ] {
        // Lower the Mixer set point first on the way down so it never exceeds its inlets.
        let mut order = ["feed-1", "flash-1", "mixer-1"];
        if pressure < snapshot_stream(&previous, FEED).pressure_pa {
            order.reverse();
        }
        for id in order {
            commit_unit_parameter(
                &mut app,
                id,
                &format!("unit:{id}:outlet_pressure_pa"),
                &pressure.to_string(),
            );
        }
        assert_stale_solve_snapshot_notice(&app.platform_host.snapshot().window_model(), &previous);
        previous = check_flash_mixer_round_trip(&mut app, &config, pressure, pressure, absent);
    }
    assert_same_flash_mixer_results(&initial, &previous);

    let _ = fs::remove_file(studio_layout_path_for_project(&config.project_path));
    fs::remove_file(config.project_path).unwrap();
}

#[test]
fn lowering_only_flash_pressure_requires_an_explicit_mixer_repair_and_rerun() {
    use radishflow_studio::{inspector_draft_commit_command_id, inspector_draft_update_command_id};

    let config = flash_mixer_config();
    let mut app = ready_app_state(&config);
    let initial = solve_flash_mixer(&mut app, 650_000.0, 650_000.0, None);
    let flash = "unit:flash-1:outlet_pressure_pa";
    app.dispatch_ui_command("inspector.focus_unit:flash-1");
    app.dispatch_inspector_field_draft_update(inspector_draft_update_command_id(flash), "100000");
    let draft = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(draft.latest_solve_snapshot.as_ref(), Some(&initial));
    app.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(flash));
    assert_stale_solve_snapshot_notice(&app.platform_host.snapshot().window_model(), &initial);
    let conflict = app.platform_host.document().clone();
    assert_eq!(conflict.revision, 3);
    assert_eq!(
        conflict.flowsheet.units[&UnitId::new("mixer-1")]
            .parameters
            .outlet_pressure_pa,
        Some(650_000.0)
    );
    run_and_locate_mixer_pressure_conflict(&mut app);
    let export = config.project_path.with_extension("txt");
    app.export_solve_snapshot_to_path(&initial, export.clone());
    assert!(!export.exists());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    app.save_project();

    let mut reopened = ready_app_state(&config);
    let cold = reopened.platform_host.snapshot().window_model().runtime;
    assert_eq!(
        reopened.platform_host.document().flowsheet,
        conflict.flowsheet
    );
    assert!(cold.latest_failure.is_none() && cold.latest_solve_snapshot.is_none());
    run_and_locate_mixer_pressure_conflict(&mut reopened);

    let mixer = "unit:mixer-1:outlet_pressure_pa";
    let before = reopened.platform_host.document().clone();
    reopened
        .dispatch_inspector_field_draft_update(inspector_draft_update_command_id(mixer), "100001");
    let invalid = reopened.platform_host.snapshot().window_model().runtime;
    let inspector = invalid.active_inspector_detail.unwrap();
    let field = inspector
        .property_fields
        .iter()
        .find(|f| f.key == mixer)
        .unwrap();
    assert!(field.is_dirty && field.commit_command_id.is_none());
    assert_eq!(reopened.platform_host.document(), &before);
    assert_eq!(invalid.control_state.run_status, rf_ui::RunStatus::Error);
    assert!(invalid.latest_failure.is_some());
    reopened
        .dispatch_inspector_field_draft_update(inspector_draft_update_command_id(mixer), "100000");
    reopened.dispatch_inspector_field_draft_commit(inspector_draft_commit_command_id(mixer));
    let repaired = reopened.platform_host.snapshot().window_model().runtime;
    assert_eq!(repaired.workspace_document.revision, 4);
    assert_eq!(repaired.control_state.run_status, rf_ui::RunStatus::Dirty);
    assert!(repaired.workspace_document.has_unsaved_changes);
    assert!(repaired.latest_failure.is_none() && repaired.latest_solve_snapshot.is_none());
    assert_eq!(reopened.current_run_diagnostic_port("mixer-1"), None);
    check_flash_mixer_round_trip(
        &mut reopened,
        &config,
        650_000.0,
        100_000.0,
        Some(rf_types::PhaseLabel::Liquid),
    );

    let _ = fs::remove_file(studio_layout_path_for_project(&config.project_path));
    fs::remove_file(config.project_path).unwrap();
}

#[test]
fn undo_and_redo_mixer_repair_require_fresh_diagnostics_and_a_new_snapshot() {
    use crate::studio_gui_shell::tests::numeric_edits::numeric_frame;

    let config = flash_mixer_config();
    let mut app = ready_app_state(&config);
    commit_unit_parameter(
        &mut app,
        "flash-1",
        "unit:flash-1:outlet_pressure_pa",
        "100000",
    );
    let conflict = app.platform_host.document().flowsheet.clone();
    let original_action = run_and_locate_mixer_pressure_conflict(&mut app);
    let key = "unit:mixer-1:outlet_pressure_pa";
    commit_unit_parameter(&mut app, "mixer-1", key, "100000");
    // The native field regains focus after Apply. This begins a session without typing.
    numeric_frame(&mut app, &egui::Context::default(), key, true, vec![]);
    let rf_ui::DraftValue::Numeric(session) =
        &app.platform_host.modeling_inputs().workspace.drafts.fields[key]
    else {
        panic!("expected the focused pressure field");
    };
    assert!(!session.is_pending());
    let pressure = session.variable().clone();
    let corrected = app.platform_host.document().flowsheet.clone();
    let liquid_absent = Some(rf_types::PhaseLabel::Liquid);
    let first = solve_flash_mixer(&mut app, 650_000.0, 100_000.0, liquid_absent);
    app.save_project();

    app.dispatch_ui_command("edit.undo");
    let undone = app.platform_host.snapshot().window_model();
    assert_eq!(app.platform_host.document().flowsheet, conflict);
    assert_eq!(undone.runtime.workspace_document.revision, 5);
    assert_stale_solve_snapshot_notice(&undone, &first);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let field = workspace.numeric_field_presentation(&pressure).unwrap();
    assert_eq!(field.text, "650000");
    assert_eq!(field.text, field.committed_text);
    assert_eq!(workspace.drafts.pending_count(), 0);
    assert!(!original_action.result_is_current(workspace));
    assert_eq!(app.current_run_diagnostic_port("mixer-1"), None);
    // Focusing the conflicting committed value must still allow the solver to diagnose it.
    numeric_frame(&mut app, &egui::Context::default(), key, true, vec![]);
    let fresh_action = run_and_locate_mixer_pressure_conflict(&mut app);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert!(fresh_action.result_is_current(workspace));
    assert!(!original_action.result_is_current(workspace));

    app.dispatch_ui_command("edit.redo");
    assert_eq!(app.platform_host.document().flowsheet, corrected);
    assert_eq!(app.platform_host.document().revision, 6);
    assert_stale_solve_snapshot_notice(&app.platform_host.snapshot().window_model(), &first);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let field = workspace.numeric_field_presentation(&pressure).unwrap();
    assert_eq!(field.text, "100000");
    assert_eq!(field.issue, None);
    assert!(!fresh_action.result_is_current(workspace));
    assert_eq!(app.current_run_diagnostic_port("mixer-1"), None);
    let export = config.project_path.with_extension("txt");
    app.export_solve_snapshot_to_path(&first, export.clone());
    assert!(!export.exists());
    let second = solve_flash_mixer(&mut app, 650_000.0, 100_000.0, liquid_absent);
    assert_eq!(second.document_revision, 6);
    assert_eq!(second.sequence, first.sequence + 1);
    assert_same_flash_mixer_results(&first, &second);
    app.export_solve_snapshot_to_path(&first, export.clone());
    assert!(!export.exists());
    app.export_solve_snapshot_to_path(&second, export.clone());
    assert_eq!(
        fs::read_to_string(&export).unwrap(),
        second.light_text_export().unwrap()
    );
    fs::remove_file(export).unwrap();
    let _ = fs::remove_file(studio_layout_path_for_project(&config.project_path));
    fs::remove_file(config.project_path).unwrap();
}

fn run_and_locate_mixer_pressure_conflict(
    app: &mut ReadyAppState,
) -> radishflow_studio::StudioGuiWindowCommandActionModel {
    use crate::studio_gui_shell::flow_diagnostics::RunDiagnosticSurface;

    let before = app.platform_host.document().clone();
    app.dispatch_ui_command("run_panel.run_manual");
    let failed = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(failed.control_state.run_status, rf_ui::RunStatus::Error);
    assert!(failed.latest_solve_snapshot.is_none());
    let failure = failed.latest_failure.unwrap();
    let detail = failure.diagnostic_detail.unwrap();
    assert_eq!(detail.document_revision, before.revision);
    assert_eq!(
        detail.primary_code.as_deref(),
        Some("solver.step.parameter")
    );
    assert_eq!(detail.related_ports.len(), 3);
    for (name, stream) in [("inlet_a", LIQUID), ("inlet_b", VAPOR), ("outlet", PRODUCT)] {
        let port = detail
            .related_ports
            .iter()
            .find(|port| port.unit_id == "mixer-1" && port.port_name == name)
            .unwrap();
        assert_eq!(port.stream_result.as_ref().unwrap().stream_id, stream);
    }
    let action = failure.recovery_action.unwrap();
    app.activate_run_diagnostic(RunDiagnosticSurface::Toolbar, egui::Id::NULL, &action, None);
    let located = app.platform_host.snapshot().window_model().runtime;
    assert_eq!(
        located.active_inspector_detail.unwrap().target.target_id,
        "mixer-1"
    );
    assert_eq!(app.current_run_diagnostic_port("mixer-1"), Some("outlet"));
    assert_eq!(located.control_state.run_status, rf_ui::RunStatus::Error);
    assert_eq!(
        located.workspace_document.has_unsaved_changes,
        failed.workspace_document.has_unsaved_changes
    );
    assert_eq!(app.platform_host.document(), &before);
    action
}

fn solve_flash_mixer(
    app: &mut ReadyAppState,
    feed_pressure_pa: f64,
    outlet_pressure_pa: f64,
    absent: Option<rf_types::PhaseLabel>,
) -> radishflow_studio::StudioGuiWindowSolveSnapshotModel {
    use rf_types::PhaseLabel::{Liquid, Vapor};

    app.dispatch_ui_command("run_panel.run_manual");
    let window = app.platform_host.snapshot().window_model();
    assert_eq!(
        window.runtime.control_state.run_status,
        rf_ui::RunStatus::Converged
    );
    let snapshot = window.runtime.latest_solve_snapshot.unwrap();
    let [feed, flash, mixer] = snapshot.steps.as_slice() else {
        panic!("expected one step per unit");
    };
    let units = ["feed-1", "flash-1", "mixer-1"];
    assert_eq!([feed, flash, mixer].map(|s| s.unit_id.as_str()), units);
    assert_eq!(snapshot.streams.len(), 4);
    assert_snapshot_step_links(&snapshot, "flash-1", FEED, &[LIQUID, VAPOR]);
    assert_eq!(flash.produced_stream_results, mixer.consumed_stream_results);
    assert_eq!(mixer.consumed_stream_results.len(), 2);
    assert_eq!(mixer.produced_stream_results.len(), 1);
    assert_eq!(mixer.produced_stream_results[0].stream_id, PRODUCT);
    assert_flash_split_material_balance(&snapshot, FEED, LIQUID, VAPOR);
    assert_mixer_weighted_result(&snapshot, &[LIQUID, VAPOR], PRODUCT, outlet_pressure_pa);
    let product = snapshot_stream(&snapshot, PRODUCT);
    assert_close(product.total_molar_flow_mol_s, 5.0);
    assert_stream_fraction(product, "methane", 0.2);
    assert_stream_fraction(product, "ethane", 0.8);
    let ids = [FEED, LIQUID, VAPOR, PRODUCT];
    assert_bottom_result_table_contains_streams_and_steps(app, &snapshot, &ids, &units);

    assert_case_review_summary_covers_flow(
        &snapshot,
        &[FEED],
        &[LIQUID, VAPOR],
        &[PRODUCT],
        &units,
    );
    assert_flash_outlet_results(&snapshot, 300.0, outlet_pressure_pa, 5.0);
    assert_close(
        snapshot_stream(&snapshot, FEED).pressure_pa,
        feed_pressure_pa,
    );
    for (id, phase) in [(LIQUID, Liquid), (VAPOR, Vapor)] {
        let outlet = snapshot_stream(&snapshot, id);
        if absent == Some(phase) {
            assert_eq!(outlet.total_molar_flow_mol_s, 0.0);
        } else {
            assert!(outlet.total_molar_flow_mol_s > 0.0);
            assert!(
                outlet
                    .phase_rows
                    .iter()
                    .any(|row| row.label == phase.as_str())
            );
            assert!(outlet.molar_enthalpy_j_per_mol.is_some());
            assert!(outlet.bubble_dew_window.is_some());
        }
    }
    if absent.is_some() {
        assert_flash_outlet_phase_review_semantics(app, &snapshot, LIQUID, VAPOR, Some("flash-1"));
    }
    snapshot
}

fn check_flash_mixer_round_trip(
    app: &mut ReadyAppState,
    config: &StudioRuntimeConfig,
    feed_pressure_pa: f64,
    outlet_pressure_pa: f64,
    absent: Option<rf_types::PhaseLabel>,
) -> radishflow_studio::StudioGuiWindowSolveSnapshotModel {
    let project_path = &config.project_path;
    let first = solve_flash_mixer(app, feed_pressure_pa, outlet_pressure_pa, absent);
    app.save_project();
    let saved = read_project_file(project_path).unwrap();
    for (phase, inlet, id) in [("liquid", "inlet_a", LIQUID), ("vapor", "inlet_b", VAPOR)] {
        assert_eq!(
            stored_unit_port_stream_id(&saved, "flash-1", phase),
            Some(id)
        );
        assert_eq!(
            stored_unit_port_stream_id(&saved, "mixer-1", inlet),
            Some(id)
        );
    }
    let bytes = fs::read(project_path).unwrap();
    let mut reopened = ready_app_state(config);
    assert_eq!(
        reopened.platform_host.document().flowsheet,
        saved.document.flowsheet
    );
    let window = reopened.platform_host.snapshot().window_model();
    assert!(window.runtime.latest_solve_snapshot.is_none());
    let rerun = solve_flash_mixer(&mut reopened, feed_pressure_pa, outlet_pressure_pa, absent);
    assert_eq!(rerun.document_revision, saved.document.revision);
    assert_same_flash_mixer_results(&first, &rerun);
    assert_eq!(fs::read(project_path).unwrap(), bytes);
    first
}

fn assert_same_flash_mixer_results(
    first: &radishflow_studio::StudioGuiWindowSolveSnapshotModel,
    rerun: &radishflow_studio::StudioGuiWindowSolveSnapshotModel,
) {
    for original in &first.streams {
        let current = snapshot_stream(rerun, &original.stream_id);
        assert_close(current.temperature_k, original.temperature_k);
        assert_close(current.pressure_pa, original.pressure_pa);
        assert_close(
            current.total_molar_flow_mol_s,
            original.total_molar_flow_mol_s,
        );
        assert_eq!(current.composition_rows, original.composition_rows);
        assert_eq!(current.phase_rows, original.phase_rows);
        assert_eq!(
            current.molar_enthalpy_j_per_mol,
            original.molar_enthalpy_j_per_mol
        );
        assert_eq!(current.bubble_dew_window, original.bubble_dew_window);
    }
}
