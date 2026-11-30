use std::fs;

use super::test_support::*;
use super::*;

#[test]
fn gui_host_surfaces_ui_commands_for_disabled_command_dispatch() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");

    let dispatch = gui_host
        .dispatch_ui_command("run_panel.run_manual")
        .expect("expected gui host ui command result");

    match dispatch {
        StudioGuiHostUiCommandDispatchResult::IgnoredDisabled {
            command_id,
            detail,
            target_window_id,
            ui_commands,
        } => {
            assert_eq!(command_id, "run_panel.run_manual");
            assert_eq!(target_window_id, None);
            assert_eq!(detail, "Open a studio window before running the workspace");
            assert!(
                !ui_commands
                    .command("run_panel.run_manual")
                    .expect("expected run command model")
                    .enabled
            );
        }
        other => panic!("expected disabled ui command result, got {other:?}"),
    }
}

#[test]
fn gui_host_dispatches_ui_command_and_refreshes_command_registry() {
    let (config, project_path) = solver_failure_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let dispatch = gui_host
        .dispatch_ui_command("run_panel.run_manual")
        .expect("expected gui host ui command dispatch");

    match dispatch {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            assert!(
                dispatch
                    .ui_commands
                    .command("run_panel.recover_failure")
                    .expect("expected recovery command model")
                    .enabled
            );
            assert_eq!(
                dispatch.native_timers,
                StudioGuiNativeTimerEffects::from_driver(
                    &dispatch.effects.native_timer_transitions,
                    &dispatch.effects.native_timer_acks,
                )
            );
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::WorkspaceRun(run) => {
                        assert!(matches!(
                            run.outcome,
                            crate::StudioWorkspaceRunOutcome::Failed(_)
                        ));
                    }
                    other => panic!("expected workspace run dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command result, got {other:?}"),
    }

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_run_command_uses_modeling_readiness_before_solve_dispatch() {
    let (config, project_path) = feed_missing_composition_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");
    assert!(
        gui_host
            .command_registry()
            .sections
            .iter()
            .flat_map(|section| &section.commands)
            .any(|command| command.command_id == "run_panel.run_manual" && command.enabled)
    );

    let dispatch = gui_host
        .dispatch_ui_command("run_panel.run_manual")
        .expect("expected gui host ui command dispatch");

    match dispatch {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::WorkspaceRun(run) => {
                        assert_eq!(
                            run.package_id.as_deref(),
                            Some("binary-hydrocarbon-lite-v1")
                        );
                        assert!(matches!(
                            run.outcome,
                            crate::StudioWorkspaceRunOutcome::Blocked(
                                crate::StudioWorkspaceRunBlocked {
                                    reason:
                                        crate::StudioWorkspaceRunBlockedReason::ModelingInputsNotReady,
                                    ..
                                }
                            )
                        ));
                    }
                    other => panic!("expected workspace run dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command result, got {other:?}"),
    }

    let window = gui_host.window_model_for_window(None);
    assert!(window.runtime.latest_failure.is_none());
    assert_eq!(
        window
            .runtime
            .run_panel
            .presentation
            .view
            .notice
            .as_ref()
            .map(|notice| (notice.level, notice.title.as_str())),
        Some((
            rf_ui::RunPanelNoticeLevel::Warning,
            "Model inputs are not ready"
        ))
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_dispatches_property_package_selection_command() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");
    let initial_window = gui_host.window_model_for_window(None);
    let choice = initial_window
        .runtime
        .workspace_document
        .property_package_choices
        .iter()
        .find(|choice| choice.package_id == "binary-hydrocarbon-lite-v1")
        .expect("expected built-in property package choice")
        .clone();

    let dispatch = gui_host
        .dispatch_ui_command(&choice.command_id)
        .expect("expected property package selection dispatch");

    match dispatch {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::PropertyPackageSelection(outcome) => {
                    assert_eq!(outcome.command.package_id, "binary-hydrocarbon-lite-v1");
                    assert_eq!(
                        outcome.selected_package_id.as_deref(),
                        Some("binary-hydrocarbon-lite-v1")
                    );
                }
                other => panic!("expected property package selection dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command result, got {other:?}"),
    }

    let selected_window = gui_host.window_model_for_window(None);
    assert_eq!(
        selected_window
            .runtime
            .workspace_document
            .property_package_id
            .as_deref(),
        Some("binary-hydrocarbon-lite-v1")
    );
    assert!(
        selected_window
            .runtime
            .workspace_document
            .property_package_choices
            .iter()
            .any(
                |candidate| candidate.package_id == "binary-hydrocarbon-lite-v1"
                    && candidate.selected
            )
    );
}

#[test]
fn gui_host_dispatches_project_component_selection_commands() {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("expected current timestamp")
        .as_nanos();
    let project_path = std::env::temp_dir().join(format!(
        "radishflow-studio-gui-host-component-selection-{timestamp}.rfproj.json"
    ));
    let mut flowsheet = rf_model::Flowsheet::new("component-selection");
    flowsheet
        .set_property_package_id(Some("binary-hydrocarbon-lite-v1".to_string()))
        .expect("expected property package id");
    let project = rf_store::StoredProjectFile::new(
        flowsheet,
        rf_store::StoredDocumentMetadata::new(
            "doc-component-selection",
            "Component Selection",
            std::time::UNIX_EPOCH,
        ),
    );
    let project_json =
        rf_store::project_file_to_pretty_json(&project).expect("expected project serialization");
    fs::write(&project_path, project_json).expect("expected component selection project");
    let mut gui_host = StudioGuiHost::new(&StudioRuntimeConfig {
        project_path: project_path.clone(),
        ..lease_expiring_config()
    })
    .expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let initial_window = gui_host.window_model_for_window(None);
    let methane = initial_window
        .runtime
        .workspace_document
        .project_component_choices
        .iter()
        .find(|choice| choice.component_id == "methane")
        .expect("expected methane component choice")
        .clone();
    assert!(!methane.selected);

    let select_dispatch = gui_host
        .dispatch_ui_command(&methane.select_command_id)
        .expect("expected project component selection dispatch");

    match select_dispatch {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::ProjectComponentSelection(outcome) => {
                    assert!(outcome.applied);
                    assert_eq!(outcome.command.component_id, "methane");
                    assert_eq!(outcome.selected_component_ids, ["methane"]);
                }
                other => panic!("expected project component selection dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command result, got {other:?}"),
    }

    let selected_window = gui_host.window_model_for_window(None);
    let methane = selected_window
        .runtime
        .workspace_document
        .project_component_choices
        .iter()
        .find(|choice| choice.component_id == "methane")
        .expect("expected methane component choice")
        .clone();
    assert!(methane.selected);
    assert!(methane.remove_enabled);

    let remove_dispatch = gui_host
        .dispatch_ui_command(&methane.remove_command_id)
        .expect("expected project component removal dispatch");

    match remove_dispatch {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::ProjectComponentRemoval(outcome) => {
                    assert!(outcome.applied);
                    assert_eq!(outcome.command.component_id, "methane");
                    assert!(outcome.selected_component_ids.is_empty());
                }
                other => panic!("expected project component removal dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command result, got {other:?}"),
    }

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_command_surface_ids_converge_into_equivalent_host_dispatch_paths() {
    let mut surface_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = surface_host.open_window().expect("expected window open");
    let window = surface_host.window_model_for_window(Some(opened.registration.window_id));

    let palette_command_id = window
        .commands
        .palette_items("activate")
        .into_iter()
        .map(|item| item.command_id)
        .collect::<Vec<_>>();
    let toolbar_command_id = window
        .commands
        .toolbar_sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.label == "Activate workspace")
        .map(|item| item.command_id.clone())
        .expect("expected activate toolbar command");
    let command_list_command_id = window
        .commands
        .command_list_sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.label == "Activate workspace (Shift+F6)")
        .map(|item| item.command_id.clone())
        .expect("expected activate command list item");
    let menu_command_id =
        find_menu_command_by_label(&window.commands.menu_tree, "Activate workspace (Shift+F6)")
            .map(|item| item.command_id.clone())
            .expect("expected activate menu command");

    assert_eq!(palette_command_id, vec!["run_panel.set_active".to_string()]);
    assert_eq!(toolbar_command_id, "run_panel.set_active");
    assert_eq!(command_list_command_id, "run_panel.set_active");
    assert_eq!(menu_command_id, "run_panel.set_active");

    let dispatched = surface_host
        .dispatch_ui_command(&palette_command_id[0])
        .expect("expected dispatch ui command");
    match &dispatched {
        StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::WorkspaceMode(mode) => {
                        assert_eq!(mode.simulation_mode, rf_ui::SimulationMode::Active);
                    }
                    other => panic!("expected workspace mode dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed ui command dispatch, got {other:?}"),
    }

    let mut command_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = match command_host
        .execute_command(StudioGuiHostCommand::OpenWindow)
        .expect("expected open command")
    {
        StudioGuiHostCommandOutcome::WindowOpened(opened) => opened.registration.window_id,
        other => panic!("expected window opened outcome, got {other:?}"),
    };
    let executed = command_host
        .execute_command(StudioGuiHostCommand::DispatchUiCommand {
            command_id: menu_command_id,
        })
        .expect("expected command dispatch");
    match &executed {
        StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::Executed(dispatch),
        ) => {
            assert_eq!(dispatch.target_window_id, opened);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::WorkspaceMode(mode) => {
                        assert_eq!(mode.simulation_mode, rf_ui::SimulationMode::Active);
                    }
                    other => panic!("expected workspace mode dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed command outcome, got {other:?}"),
    }

    let dispatched_window = surface_host.window_model_for_window(Some(1));
    let executed_window = command_host.window_model_for_window(Some(1));
    assert_eq!(dispatched_window.commands, executed_window.commands);
    assert_eq!(
        dispatched_window.runtime.control_state,
        executed_window.runtime.control_state
    );
    assert_eq!(
        dispatched_window.runtime.run_panel.view(),
        executed_window.runtime.run_panel.view()
    );
}

#[test]
fn gui_host_executes_canvas_interaction_through_command_surface() {
    let (config, project_path) = flash_drum_local_rules_synced_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let _ = gui_host
        .dispatch_ui_command("run_panel.set_active")
        .expect("expected activate dispatch");

    let dispatch = gui_host
        .execute_command(StudioGuiHostCommand::DispatchCanvasInteraction {
            action: StudioGuiCanvasInteractionAction::AcceptFocusedByTab,
        })
        .expect("expected canvas interaction command");
    match dispatch {
        StudioGuiHostCommandOutcome::CanvasInteracted(result) => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::AcceptFocusedByTab
            );
            assert_eq!(
                result
                    .accepted
                    .as_ref()
                    .map(|suggestion| suggestion.id.as_str()),
                Some("local.flash_drum.create_outlet.flash-1.vapor")
            );
            assert_eq!(
                result
                    .latest_log_entry
                    .as_ref()
                    .map(|entry| entry.message.as_str()),
                Some(
                    "Solved document revision 1 with property package `binary-hydrocarbon-lite-v1` into snapshot `example-feed-heater-flash-binary-hydrocarbon-rev-1-seq-1`"
                )
            );
            assert!(
                !result
                    .ui_commands
                    .command("run_panel.resume_workspace")
                    .expect("expected resume command")
                    .enabled
            );
        }
        other => panic!("expected canvas interaction outcome, got {other:?}"),
    }
    assert_eq!(
        gui_host.state().foreground_window_id,
        Some(opened.registration.window_id)
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_dispatches_canvas_ui_command_by_command_id() {
    let (config, project_path) = flash_drum_local_rules_synced_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let _ = gui_host
        .dispatch_ui_command("run_panel.set_active")
        .expect("expected activate dispatch");

    let dispatch = gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected canvas ui command");
    match dispatch {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction {
            command_id,
            target_window_id,
            result,
        } => {
            assert_eq!(command_id, "canvas.accept_focused");
            assert_eq!(target_window_id, Some(opened.registration.window_id));
            assert_eq!(
                result
                    .accepted
                    .as_ref()
                    .map(|suggestion| suggestion.id.as_str()),
                Some("local.flash_drum.create_outlet.flash-1.vapor")
            );
        }
        other => panic!("expected canvas ui command outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(
        snapshot.runtime.result_review.status,
        rf_ui::result_query::ResultStatus::Current
    );
    assert_eq!(snapshot.command_registry, gui_host.command_registry());

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_dispatches_canvas_begin_place_unit_command_by_command_id() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let dispatch = gui_host
        .dispatch_ui_command("canvas.begin_place_unit.heater")
        .expect("expected begin place unit canvas ui command");

    match dispatch {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction {
            command_id,
            target_window_id,
            result,
        } => {
            assert_eq!(command_id, "canvas.begin_place_unit.heater");
            assert_eq!(target_window_id, Some(opened.registration.window_id));
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::BeginPlaceUnit {
                    unit_kind: "Heater".to_string(),
                }
            );
            assert_eq!(
                result.canvas.pending_edit,
                Some(rf_ui::CanvasEditIntent::PlaceUnit {
                    unit_kind: "Heater".to_string()
                })
            );
        }
        other => panic!("expected begin place unit canvas ui command outcome, got {other:?}"),
    }

    let placing = gui_host.snapshot();
    assert!(placing.canvas.view().pending_edit.is_some());
    assert!(
        placing
            .command_registry
            .command("canvas.cancel_pending_edit")
            .is_some_and(|command| command.enabled)
    );
    assert_eq!(placing.command_registry, gui_host.command_registry());

    gui_host
        .dispatch_ui_command("canvas.cancel_pending_edit")
        .expect("expected cancel placement command");
    let canceled = gui_host.snapshot();
    assert!(canceled.canvas.view().pending_edit.is_none());
    assert!(
        !canceled
            .command_registry
            .command("canvas.cancel_pending_edit")
            .is_some_and(|command| command.enabled)
    );
    assert_eq!(canceled.command_registry, gui_host.command_registry());
}

#[test]
fn gui_host_canvas_ui_command_focus_persists_for_followup_reject() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");

    let focus = gui_host
        .dispatch_ui_command("canvas.focus_next")
        .expect("expected focus-next dispatch");
    match focus {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result
                    .focused
                    .as_ref()
                    .map(|suggestion| suggestion.id.as_str()),
                Some("local.flash_drum.create_outlet.flash-1.vapor")
            );
        }
        other => panic!("expected focus-next canvas ui command outcome, got {other:?}"),
    }

    let reject = gui_host
        .dispatch_ui_command("canvas.reject_focused")
        .expect("expected reject dispatch");
    match reject {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result
                    .rejected
                    .as_ref()
                    .map(|suggestion| suggestion.id.as_str()),
                Some("local.flash_drum.create_outlet.flash-1.vapor")
            );
        }
        other => panic!("expected reject canvas ui command outcome, got {other:?}"),
    }

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disconnects_selected_stream_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    assert!(
        focused
            .runtime
            .active_inspector_detail
            .as_ref()
            .is_some_and(|detail| {
                detail
                    .connection_actions
                    .iter()
                    .any(|action| action.command_id == "canvas.disconnect_selected_stream")
                    && detail
                        .connection_actions
                        .iter()
                        .any(|action| action.command_id == "canvas.delete_selected_stream")
            }),
        "expected focused stream inspector to expose connection recovery actions"
    );

    let disconnect = gui_host
        .dispatch_ui_command("canvas.disconnect_selected_stream")
        .expect("expected selected stream disconnect dispatch");
    match disconnect {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::DisconnectSelectedStream
            );
            let view = crate::StudioGuiCanvasViewModel::from_state(&result.canvas);
            assert!(
                view.stream_lines
                    .iter()
                    .all(|line| line.stream_id != "stream-heated")
            );
            let item = view
                .object_list
                .items
                .iter()
                .find(|item| item.kind_label == "Stream" && item.target_id == "stream-heated")
                .expect("disconnected stream remains in project objects");
            assert!(item.is_active);
            assert!(item.viewport_anchor_label.is_none());
            assert_eq!(view.object_list.stream_count, 4);
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                None
            );
            assert_eq!(canvas_port_stream(&result.canvas, "flash-1", "inlet"), None);
        }
        other => panic!("expected selected stream disconnect outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(snapshot.runtime.workspace_document.stream_count, 4);
    assert_eq!(
        snapshot.runtime.active_inspector_target,
        Some(rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(
            "stream-heated"
        )))
    );
    let stream_detail = snapshot
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused endpointless stream detail");
    assert!(
        !stream_detail
            .connection_actions
            .iter()
            .any(|action| action.command_id == "canvas.disconnect_selected_stream"),
        "endpointless stream should not expose a no-op disconnect stream action"
    );
    assert!(
        stream_detail
            .connection_actions
            .iter()
            .any(|action| action.command_id == "canvas.delete_selected_stream"),
        "endpointless stream should still expose delete for orphan cleanup"
    );
    assert!(
        gui_host
            .command_registry()
            .command("canvas.disconnect_selected_stream")
            .is_none(),
        "disabled endpointless disconnect should not enter the command surface"
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disconnects_selected_stream_source_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let source_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.disconnect_selected_stream_source")
        .expect("expected source disconnect action");
    assert!(
        source_action.detail.contains("heater-1:outlet"),
        "expected source endpoint detail, got {:?}",
        source_action
    );

    let disconnect = gui_host
        .dispatch_ui_command("canvas.disconnect_selected_stream_source")
        .expect("expected selected stream source disconnect dispatch");
    match disconnect {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::DisconnectSelectedStreamSource
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                None
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "flash-1", "inlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
        }
        other => panic!("expected selected stream source disconnect outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(snapshot.runtime.workspace_document.stream_count, 4);
    assert_eq!(
        snapshot.runtime.active_inspector_target,
        Some(rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(
            "stream-heated"
        )))
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disconnects_selected_stream_sink_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let sink_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.disconnect_selected_stream_sink")
        .expect("expected sink disconnect action");
    assert!(
        sink_action.detail.contains("flash-1:inlet"),
        "expected sink endpoint detail, got {:?}",
        sink_action
    );

    let disconnect = gui_host
        .dispatch_ui_command("canvas.disconnect_selected_stream_sink")
        .expect("expected selected stream sink disconnect dispatch");
    match disconnect {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::DisconnectSelectedStreamSink
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
            assert_eq!(canvas_port_stream(&result.canvas, "flash-1", "inlet"), None);
        }
        other => panic!("expected selected stream sink disconnect outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(snapshot.runtime.workspace_document.stream_count, 4);
    assert_eq!(
        snapshot.runtime.active_inspector_target,
        Some(rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(
            "stream-heated"
        )))
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_reconnects_selected_source_only_stream_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let reconnect_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.reconnect_selected_stream")
        .expect("expected reconnect action");
    assert!(reconnect_action.enabled);
    assert!(
        reconnect_action
            .detail
            .contains("only available material inlet `flash-1:inlet`"),
        "expected source-only reconnect detail, got {:?}",
        reconnect_action
    );
    let focused_canvas = gui_host.canvas_state();
    assert_eq!(
        canvas_port_stream(&focused_canvas, "heater-1", "outlet"),
        Some(rf_types::StreamId::new("stream-heated"))
    );
    assert_eq!(
        canvas_port_stream(&focused_canvas, "flash-1", "inlet"),
        None
    );

    let reconnect = gui_host
        .dispatch_ui_command("canvas.reconnect_selected_stream")
        .expect("expected selected stream reconnect dispatch");
    match reconnect {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::ReconnectSelectedStream
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "flash-1", "inlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
        }
        other => panic!("expected selected stream reconnect outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(
        snapshot.runtime.active_inspector_target,
        Some(rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(
            "stream-heated"
        )))
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_reconnects_selected_sink_only_stream_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_sink_only_reconnect_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let reconnect_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.reconnect_selected_stream")
        .expect("expected reconnect action");
    assert!(reconnect_action.enabled);
    assert!(
        reconnect_action
            .detail
            .contains("only available material outlet `heater-1:outlet`"),
        "expected sink-only reconnect detail, got {:?}",
        reconnect_action
    );

    let focused_canvas = gui_host.canvas_state();
    assert_eq!(
        canvas_port_stream(&focused_canvas, "heater-1", "outlet"),
        None
    );
    assert_eq!(
        canvas_port_stream(&focused_canvas, "flash-1", "inlet"),
        Some(rf_types::StreamId::new("stream-heated"))
    );

    let reconnect = gui_host
        .dispatch_ui_command("canvas.reconnect_selected_stream")
        .expect("expected selected stream reconnect dispatch");
    match reconnect {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::ReconnectSelectedStream
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "flash-1", "inlet"),
                Some(rf_types::StreamId::new("stream-heated"))
            );
        }
        other => panic!("expected selected stream reconnect outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(
        snapshot.runtime.active_inspector_target,
        Some(rf_ui::InspectorTarget::Stream(rf_types::StreamId::new(
            "stream-heated"
        )))
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disables_selected_stream_reconnect_when_unique_target_would_create_cycle() {
    let (config, project_path) = cycle_reconnect_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let reconnect_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.reconnect_selected_stream")
        .expect("expected reconnect action");
    assert!(!reconnect_action.enabled);
    assert!(
        reconnect_action
            .detail
            .contains("only available material inlet would create"),
        "expected cycle-forming unique target detail, got {:?}",
        reconnect_action
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disables_selected_stream_reconnect_when_stream_is_already_connected() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let reconnect_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.reconnect_selected_stream")
        .expect("expected reconnect action");
    assert!(!reconnect_action.enabled);
    assert!(
        reconnect_action
            .detail
            .contains("already has both material endpoints"),
        "expected already-connected reconnect detail, got {:?}",
        reconnect_action
    );
    assert!(
        reconnect_action
            .detail
            .contains("current sink `flash-1:inlet`")
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_disables_selected_stream_reconnect_when_target_is_ambiguous() {
    let (config, project_path) = ambiguous_reconnect_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let focused = gui_host.snapshot();
    let stream_detail = focused
        .runtime
        .active_inspector_detail
        .as_ref()
        .expect("expected focused stream detail");
    let reconnect_action = stream_detail
        .connection_actions
        .iter()
        .find(|action| action.command_id == "canvas.reconnect_selected_stream")
        .expect("expected reconnect action");
    assert!(!reconnect_action.enabled);
    assert!(
        reconnect_action
            .detail
            .contains("there are 2 available material inlets"),
        "expected ambiguous reconnect detail, got {:?}",
        reconnect_action
    );

    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_deletes_selected_stream_from_canvas_command_surface() {
    let (config, project_path) = flash_drum_local_rules_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    gui_host.open_window().expect("expected window open");
    gui_host
        .dispatch_ui_command("canvas.accept_focused")
        .expect("expected flash inlet acceptance");
    gui_host
        .dispatch_ui_command("inspector.focus_stream:stream-heated")
        .expect("expected stream focus dispatch");

    let delete = gui_host
        .dispatch_ui_command("canvas.delete_selected_stream")
        .expect("expected selected stream delete dispatch");
    match delete {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction { result, .. } => {
            assert_eq!(
                result.action,
                StudioGuiCanvasInteractionAction::DeleteSelectedStream
            );
            assert!(
                !result
                    .canvas
                    .streams
                    .iter()
                    .any(|stream| { stream.stream_id == rf_types::StreamId::new("stream-heated") })
            );
            assert_eq!(
                canvas_port_stream(&result.canvas, "heater-1", "outlet"),
                None
            );
            assert_eq!(canvas_port_stream(&result.canvas, "flash-1", "inlet"), None);
        }
        other => panic!("expected selected stream delete outcome, got {other:?}"),
    }

    let snapshot = gui_host.snapshot();
    assert_eq!(snapshot.runtime.workspace_document.stream_count, 3);
    assert_eq!(snapshot.runtime.active_inspector_target, None);

    let _ = fs::remove_file(project_path);
}

fn canvas_port_stream(
    canvas: &StudioGuiCanvasState,
    unit_id: &str,
    port_name: &str,
) -> Option<rf_types::StreamId> {
    canvas
        .units
        .iter()
        .find(|unit| unit.unit_id == rf_types::UnitId::new(unit_id))
        .and_then(|unit| unit.ports.iter().find(|port| port.name == port_name))
        .and_then(|port| port.stream_id.as_ref().cloned())
}

#[test]
fn gui_host_dispatches_selected_unit_layout_nudge_by_command_id() {
    let (config, project_path, layout_path) = layout_persistence_config();
    let mut gui_host = StudioGuiHost::new(&config).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    gui_host
        .dispatch_ui_command("inspector.focus_unit:feed-1")
        .expect("expected unit focus dispatch");

    let dispatch = gui_host
        .dispatch_ui_command("canvas.move_selected_unit.right")
        .expect("expected selected unit layout move command");
    match dispatch {
        StudioGuiHostUiCommandDispatchResult::ExecutedCanvasUnitLayoutMove {
            command_id,
            target_window_id,
            result,
        } => {
            assert_eq!(command_id, "canvas.move_selected_unit.right");
            assert_eq!(target_window_id, Some(opened.registration.window_id));
            assert_eq!(result.unit_id, rf_types::UnitId::new("feed-1"));
            assert_eq!(result.previous_position, None);
            assert_eq!(result.position, rf_ui::CanvasPoint::new(58.0, 72.0));
            assert_eq!(
                result
                    .canvas
                    .units
                    .iter()
                    .find(|unit| unit.unit_id == rf_types::UnitId::new("feed-1"))
                    .and_then(|unit| unit.layout_position),
                Some(rf_ui::CanvasPoint::new(58.0, 72.0))
            );
        }
        other => panic!("expected selected unit layout move result, got {other:?}"),
    }

    assert!(
        !gui_host
            .snapshot()
            .runtime
            .workspace_document
            .has_unsaved_changes,
        "layout nudge should not dirty the project document"
    );

    let stored = rf_store::read_studio_layout_file(&layout_path).expect("expected layout sidecar");
    assert!(stored.canvas_unit_positions.iter().any(|position| {
        position.unit_id == "feed-1" && position.x == 58.0 && position.y == 72.0
    }));

    let _ = fs::remove_file(layout_path);
    let _ = fs::remove_file(project_path);
}

#[test]
fn gui_host_dispatches_foreground_entitlement_primary_action() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let dispatch = gui_host
        .execute_command(StudioGuiHostCommand::DispatchUiCommand {
            command_id: "entitlement.refresh_offline_lease".to_string(),
        })
        .expect("expected entitlement primary action dispatch");

    match dispatch {
        StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::Executed(dispatch),
        ) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::Entitlement(entitlement) => {
                        assert_eq!(
                            entitlement.action,
                            crate::StudioEntitlementAction::RefreshOfflineLease
                        );
                    }
                    other => panic!("expected entitlement dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed entitlement primary action outcome, got {other:?}"),
    }
}

#[test]
fn gui_host_dispatches_foreground_entitlement_secondary_action() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");

    let dispatch = gui_host
        .execute_command(StudioGuiHostCommand::DispatchUiCommand {
            command_id: "entitlement.sync".to_string(),
        })
        .expect("expected entitlement action dispatch");

    match dispatch {
        StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::Executed(dispatch),
        ) => {
            assert_eq!(dispatch.target_window_id, opened.registration.window_id);
            match &dispatch.effects.runtime_report.dispatch {
                crate::StudioRuntimeDispatch::AppCommand(outcome) => match &outcome.dispatch {
                    crate::StudioAppResultDispatch::Entitlement(entitlement) => {
                        assert_eq!(
                            entitlement.action,
                            crate::StudioEntitlementAction::SyncEntitlement
                        );
                    }
                    other => panic!("expected entitlement dispatch, got {other:?}"),
                },
                other => panic!("expected app command dispatch, got {other:?}"),
            }
        }
        other => panic!("expected executed entitlement action outcome, got {other:?}"),
    }
}

#[test]
fn gui_host_stably_ignores_entitlement_action_without_registered_window() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");

    let dispatch = gui_host
        .execute_command(StudioGuiHostCommand::DispatchUiCommand {
            command_id: "entitlement.sync".to_string(),
        })
        .expect("expected entitlement action result");

    match dispatch {
        StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::IgnoredDisabled {
                command_id,
                detail,
                target_window_id,
                ..
            },
        ) => {
            assert_eq!(command_id, "entitlement.sync");
            assert_eq!(detail, "Open a studio window before syncing entitlement");
            assert_eq!(target_window_id, None);
        }
        other => panic!("expected ignored entitlement action outcome, got {other:?}"),
    }
}

#[test]
fn gui_host_preserves_timer_retirement_summary_on_close() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let opened = gui_host.open_window().expect("expected window open");
    let _ = gui_host
        .dispatch_window_trigger(
            opened.registration.window_id,
            StudioRuntimeTrigger::EntitlementSessionEvent(
                StudioRuntimeEntitlementSessionEvent::TimerElapsed,
            ),
        )
        .expect("expected timer trigger");

    let closed = gui_host
        .close_window(opened.registration.window_id)
        .expect("expected close result");
    let close = closed.close.expect("expected close summary");

    assert!(matches!(
        close.retirement,
        StudioWindowHostRetirement::Parked {
            parked_entitlement_timer: Some(_)
        }
    ));
    assert!(matches!(
        closed.native_timers.operations.as_slice(),
        [crate::StudioGuiNativeTimerOperation::Park { from_window_id, .. }]
        if *from_window_id == opened.registration.window_id
    ));
    assert_eq!(closed.projection.state.windows.len(), 0);
    assert!(
        !closed
            .ui_commands
            .command("run_panel.run_manual")
            .expect("expected run command")
            .enabled
    );
}

#[test]
fn gui_host_routes_window_foregrounded_lifecycle_event_to_target_window() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let first = gui_host.open_window().expect("expected first window");
    let second = gui_host.open_window().expect("expected second window");

    let dispatch = gui_host
        .dispatch_lifecycle_event(StudioGuiHostLifecycleEvent::WindowForegrounded {
            window_id: second.registration.window_id,
        })
        .expect("expected lifecycle dispatch");

    let routed = dispatch.dispatch.expect("expected foreground dispatch");
    assert_eq!(routed.target_window_id, second.registration.window_id);
    assert_ne!(routed.target_window_id, first.registration.window_id);
    assert_eq!(
        dispatch.projection.state.foreground_window_id,
        Some(second.registration.window_id)
    );
    assert_eq!(
        dispatch
            .ui_commands
            .command("run_panel.run_manual")
            .and_then(|command| command.target_window_id),
        Some(second.registration.window_id)
    );
    match &routed.effects.runtime_report.dispatch {
        crate::StudioRuntimeDispatch::EntitlementSessionEvent(outcome) => {
            assert_eq!(outcome.event, crate::EntitlementSessionEvent::TimerElapsed);
        }
        other => panic!("expected entitlement session event dispatch, got {other:?}"),
    }
}

#[test]
fn gui_host_routes_timer_elapsed_lifecycle_event_to_timer_owner_window() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");
    let first = gui_host.open_window().expect("expected first window");
    let second = gui_host.open_window().expect("expected second window");
    let _ = gui_host
        .dispatch_window_trigger(
            first.registration.window_id,
            StudioRuntimeTrigger::EntitlementSessionEvent(
                StudioRuntimeEntitlementSessionEvent::TimerElapsed,
            ),
        )
        .expect("expected first timer dispatch");
    let _ = gui_host
        .dispatch_lifecycle_event(StudioGuiHostLifecycleEvent::WindowForegrounded {
            window_id: second.registration.window_id,
        })
        .expect("expected foreground update");

    let dispatch = gui_host
        .dispatch_lifecycle_event(StudioGuiHostLifecycleEvent::TimerElapsed)
        .expect("expected timer elapsed lifecycle dispatch");

    let routed = dispatch.dispatch.expect("expected routed timer dispatch");
    assert_eq!(routed.target_window_id, first.registration.window_id);
    assert_ne!(routed.target_window_id, second.registration.window_id);
    assert!(matches!(
        routed.native_timers.operations.as_slice(),
        [crate::StudioGuiNativeTimerOperation::Keep { window_id, .. }]
        if *window_id == first.registration.window_id
    ));
    assert_eq!(
        dispatch.projection.state.foreground_window_id,
        Some(second.registration.window_id)
    );
}

#[test]
fn gui_host_execute_command_routes_open_ui_command_and_close() {
    let mut gui_host = StudioGuiHost::new(&lease_expiring_config()).expect("expected gui host");

    let opened = gui_host
        .execute_command(StudioGuiHostCommand::OpenWindow)
        .expect("expected open command");
    let window_id = match opened {
        StudioGuiHostCommandOutcome::WindowOpened(opened) => opened.registration.window_id,
        other => panic!("expected window opened outcome, got {other:?}"),
    };

    let command_dispatch = gui_host
        .execute_command(StudioGuiHostCommand::DispatchUiCommand {
            command_id: "run_panel.set_active".to_string(),
        })
        .expect("expected ui command dispatch");
    match command_dispatch {
        StudioGuiHostCommandOutcome::UiCommandDispatched(
            StudioGuiHostUiCommandDispatchResult::Executed(dispatch),
        ) => {
            assert_eq!(dispatch.target_window_id, window_id);
        }
        other => panic!("expected executed ui command outcome, got {other:?}"),
    }

    let closed = gui_host
        .execute_command(StudioGuiHostCommand::CloseWindow { window_id })
        .expect("expected close command");
    match closed {
        StudioGuiHostCommandOutcome::WindowClosed(closed) => {
            assert!(closed.close.is_some());
            assert!(closed.projection.state.windows.is_empty());
        }
        other => panic!("expected window closed outcome, got {other:?}"),
    }
}
