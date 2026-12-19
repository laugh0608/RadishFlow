use super::*;
use crate::studio_gui_shell::tests::{
    background_run::{drain, start_flow},
    failure_recovery_lifecycle::{assert_latest_stream_fraction, run_and_assert_converged},
    failure_recovery_navigation::{
        activate_diagnostic_button, diagnostic_button, diagnostic_frame,
    },
    reconnect_picker::{click, node},
};
use egui::accesskit::{Action, ActionRequest, NodeId, TreeUpdate};
use radishflow_studio::inspector_composition_component_add_command_id;

mod trace_return;

const A: &str = "stream-feed-a";
const B: &str = "stream-feed-b";

fn incomplete_dual_feed() -> StoredProjectFile {
    let mut project: StoredProjectFile = serde_json::from_str(include_str!(
        "../../../../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json"
    ))
    .unwrap();
    for (id, component) in [(A, "ethane"), (B, "methane")] {
        let feed = project
            .document
            .flowsheet
            .streams
            .get_mut(&StreamId::new(id))
            .unwrap();
        feed.overall_mole_fractions = [(component.into(), 1.0)].into();
    }
    project
}

fn dual_feed(selected: &str) -> ReadyAppState {
    let path = shell_test_project_path("dual-feed");
    write_project_file(&path, &incomplete_dual_feed()).unwrap();
    let mut app = ready_app_state(&StudioRuntimeConfig {
        project_path: path.clone(),
        ..synced_workspace_config()
    });
    fs::remove_file(path).unwrap();
    let checks = app.modeling_problems.checks();
    assert_eq!(checks.current_count(), Some(2));
    let target = SpecificationTarget::Composition(selected.into());
    let entry = checks
        .entries()
        .iter()
        .find(|e| e.key.targets.contains(&target))
        .unwrap();
    app.modeling_problems
        .select_problem(Some(entry.key.clone()));
    app.open_modeling_problems();
    app
}

fn row(tree: &TreeUpdate, stream: &str) -> NodeId {
    tree.nodes
        .iter()
        .find(|(_, n)| {
            n.label()
                .is_some_and(|s| s.starts_with("! ") && s.contains(stream))
        })
        .unwrap_or_else(|| panic!("missing issue row for {stream}"))
        .0
}

fn add_zero(app: &mut ReadyAppState, stream: &str, component: &str) {
    assert!(app.locate_specification_target(SpecificationTarget::Composition(stream.into())));
    app.dispatch_inspector_composition_component_add(
        inspector_composition_component_add_command_id(stream, component),
    );
}

#[test]
fn repairing_a_first_moves_the_failed_step_and_recovery_to_b() {
    let mut app = dual_feed(A);
    app.screen = StudioShellScreen::Workbench;
    app.enable_background_runs();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    for (stream, unit, component) in [(A, "feed-a", "methane"), (B, "feed-b", "ethane")] {
        let before = app.platform_host.document().clone();
        start_flow(&mut app);
        drain(&mut app);
        let runtime = app.platform_host.snapshot().runtime;
        assert!(runtime.latest_solve_snapshot.is_none());
        let diagnostic = runtime.control_state.latest_diagnostic.unwrap();
        assert_eq!(diagnostic.document_revision, before.revision);
        assert_eq!(diagnostic.related_unit_ids, [rf_types::UnitId::new(unit)]);
        assert_eq!(diagnostic.related_stream_ids, [StreamId::new(stream)]);
        let recovery = runtime
            .control_state
            .notice
            .unwrap()
            .recovery_action
            .unwrap();
        assert_eq!(recovery.target_stream_id, Some(StreamId::new(stream)));
        assert!(recovery.target_unit_id.is_none() && recovery.mutation.is_none());
        if stream == A {
            dispatch_shortcut_for_test(&mut app, egui::Key::F8, egui::Modifiers::NONE);
        } else {
            app.open_execution_trace();
            let trace = diagnostic_frame(&mut app, &ctx, 400., vec![]);
            for label in [
                "1  已完成  ·  Feed A",
                "2  失败  ·  Feed B",
                "3  未执行  ·  Mixer",
                "4  未执行  ·  Flash Drum",
            ] {
                diagnostic_button(&trace, label, false);
            }
            let toolbar = diagnostic_button(&trace, "检查流股组成", false);
            activate_diagnostic_button(&mut app, &ctx, 400., toolbar);
        }
        assert!(
            app.modeling_problems
                .is_destination(&SpecificationTarget::Composition(stream.into()))
        );
        assert_eq!(
            app.canvas_command_result.as_ref().unwrap().target.target_id,
            stream
        );
        assert_eq!(app.flow_path.selected(), Some(&StreamId::new(stream)));
        assert_eq!(app.platform_host.document(), &before);
        app.dispatch_inspector_composition_component_add(
            inspector_composition_component_add_command_id(stream, component),
        );
        assert_eq!(app.platform_host.document().revision, before.revision + 1);
        assert!(
            app.platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
    }
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    start_flow(&mut app);
    drain(&mut app);
    assert_latest_stream_fraction(&app, A, "methane", 0.0);
    assert_latest_stream_fraction(&app, B, "ethane", 0.0);
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 0.6);
    assert_latest_stream_fraction(&app, "stream-mix-out", "ethane", 0.4);
}

#[test]
fn locating_the_second_failed_step_switches_the_path_from_a_to_b() {
    let mut app = dual_feed(A);
    add_zero(&mut app, A, "methane");
    app.select_canvas_stream("inspector.focus_stream:stream-feed-a");
    assert_eq!(app.flow_path.selected(), Some(&StreamId::new(A)));
    app.enable_background_runs();
    start_flow(&mut app);
    drain(&mut app);
    app.open_execution_trace();
    let before = app.platform_host.document().clone();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    fonts::configure_studio_fonts(&ctx);
    for label in ["2  失败  ·  Feed B", "定位到流股组成 · stream-feed-b"] {
        let tree = diagnostic_frame(&mut app, &ctx, 400., vec![]);
        let id = diagnostic_button(&tree, label, false);
        activate_diagnostic_button(&mut app, &ctx, 400., id);
    }
    assert!(
        app.modeling_problems
            .is_destination(&SpecificationTarget::Composition(B.into()))
    );
    assert_eq!(app.flow_path.selected(), Some(&StreamId::new(B)));
    assert_eq!(app.platform_host.document(), &before);
}

#[test]
fn blocked_retry_keeps_feed_b_composition_recovery_and_draft() {
    let mut app = dual_feed(A);
    add_zero(&mut app, A, "methane");
    app.dispatch_ui_command("run_panel.run_manual");
    let failed = app.platform_host.snapshot().runtime;
    let key = "stream:stream-feed-b:overall_mole_fraction:methane";
    app.dispatch_ui_command("inspector.focus_stream:stream-feed-b");
    app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(key),
        "1e-",
    );
    let before = app.platform_host.snapshot().runtime.workspace_document;
    assert_eq!(before.save_state.pending_input_count, 1);
    app.dispatch_ui_command("run_panel.run_manual");
    app.dispatch_ui_command("run_panel.recover_failure");
    let after = app.platform_host.snapshot().runtime;
    let inspector = after.active_inspector_detail.unwrap();
    assert_eq!(inspector.target, rf_ui::InspectorTarget::Stream(B.into()));
    let draft = inspector
        .property_fields
        .iter()
        .find(|field| field.key == key)
        .unwrap();
    assert!(draft.is_dirty);
    assert_eq!(draft.current_value, "1e-");
    assert_eq!(after.workspace_document, before);
    assert_eq!(
        after.control_state.latest_diagnostic,
        failed.control_state.latest_diagnostic
    );
    assert_eq!(
        after.control_state.notice.unwrap().recovery_action,
        failed.control_state.notice.unwrap().recovery_action
    );
    assert!(after.latest_solve_snapshot.is_none());
    assert!(
        app.modeling_problems
            .is_destination(&SpecificationTarget::Composition(B.into()))
    );
    assert_eq!(
        app.canvas_command_result.as_ref().unwrap().target.target_id,
        B
    );
}

#[test]
fn activating_second_feed_keeps_enter_and_locate_on_that_feed() {
    for (locale, width, locate, missing) in [
        (
            StudioShellLocale::ZhCn,
            400.,
            "定位 Feed B (stream-feed-b) · 组成",
            "进料缺少 ethane",
        ),
        (
            StudioShellLocale::En,
            1100.,
            "Locate Feed B (stream-feed-b) · Composition",
            "Missing from feed: ethane",
        ),
    ] {
        let mut app = dual_feed(A);
        app.locale = locale;
        let before = app.platform_host.document().clone();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let frame = |app: &mut ReadyAppState, events| {
            panel(app, &ctx, width, events)
                .platform_output
                .accesskit_update
                .unwrap()
        };
        let initial = frame(&mut app, vec![]);
        assert_eq!(initial.focus, row(&initial, A));
        let selected = frame(&mut app, vec![click(row(&initial, B))]);
        assert_eq!(
            selected.focus,
            row(&selected, B),
            "the activated row owns Enter"
        );
        let enter = [true, false]
            .into_iter()
            .map(|pressed| egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .collect();
        let after = frame(&mut app, enter);
        assert!(
            after
                .nodes
                .iter()
                .any(|(_, n)| n.value().is_some_and(|s| s.contains(missing)))
        );
        frame(&mut app, vec![click(node(&after, locate))]);
        assert_eq!(app.flow_path.selected(), Some(&StreamId::new(B)));
        assert!(
            app.modeling_problems
                .is_destination(&SpecificationTarget::Composition(B.into()))
        );
        assert_eq!(app.platform_host.document(), &before);
    }
}

#[test]
fn history_returns_focus_from_the_resolved_notice_to_the_same_feed() {
    let mut app = dual_feed(B);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = |app: &mut ReadyAppState, events| {
        panel(app, &ctx, 1100., events)
            .platform_output
            .accesskit_update
            .unwrap()
    };
    add_zero(&mut app, B, "ethane");
    app.open_modeling_problems();
    let resolved = frame(&mut app, vec![]);
    assert!(
        resolved
            .nodes
            .iter()
            .any(|(id, n)| *id == resolved.focus && n.value() == Some("原问题已解决。"))
    );
    app.dispatch_ui_command("edit.undo");
    let restored = frame(&mut app, vec![]);
    assert_eq!(restored.focus, row(&restored, B));
    app.dispatch_ui_command("edit.redo");
    let again = frame(&mut app, vec![]);
    assert_eq!(again.focus, resolved.focus);

    let recheck = node(&again, "重新检查");
    let moved = frame(
        &mut app,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target: recheck,
            action: Action::Focus,
            data: None,
        })],
    );
    assert_eq!(moved.focus, recheck);
    app.dispatch_ui_command("edit.undo");
    assert_eq!(frame(&mut app, vec![]).focus, recheck);
}

#[test]
fn repairing_b_before_a_preserves_the_other_feed_through_history_and_rerun() {
    let mut app = dual_feed(B);
    let original = app.platform_host.document().flowsheet.clone();
    let mut only_b = original.clone();
    only_b
        .streams
        .get_mut(&StreamId::new(B))
        .unwrap()
        .overall_mole_fractions
        .insert("ethane".into(), 0.0);
    let mut both = only_b.clone();
    both.streams
        .get_mut(&StreamId::new(A))
        .unwrap()
        .overall_mole_fractions
        .insert("methane".into(), 0.0);

    add_zero(&mut app, B, "ethane");
    assert_eq!(app.platform_host.document().flowsheet, only_b);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(1));
    let remaining = app.modeling_problems.checks().entries()[0].key.clone();
    assert_eq!(
        remaining.targets[0],
        SpecificationTarget::Composition(A.into())
    );
    add_zero(&mut app, A, "methane");
    assert_eq!(app.platform_host.document().flowsheet, both);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    run_and_assert_converged(&mut app);
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 0.6);

    for (command, expected, count) in [
        ("edit.undo", &only_b, 1),
        ("edit.undo", &original, 2),
        ("edit.redo", &only_b, 1),
        ("edit.redo", &both, 0),
    ] {
        app.dispatch_ui_command(command);
        assert_eq!(&app.platform_host.document().flowsheet, expected);
        let checks = app.modeling_problems.checks();
        assert_eq!(checks.current_count(), Some(count));
        if count == 1 {
            assert_eq!(checks.entries()[0].key, remaining);
        }
        assert!(
            app.platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
    }
    run_and_assert_converged(&mut app);
    assert_latest_stream_fraction(&app, A, "methane", 0.0);
    assert_latest_stream_fraction(&app, B, "ethane", 0.0);
    assert_latest_stream_fraction(&app, "stream-mix-out", "methane", 0.6);
    assert_latest_stream_fraction(&app, "stream-mix-out", "ethane", 0.4);
}
