use super::*;
use radishflow_studio::{flow_actions::FlowEditOutcome, run_actions::StudioRunReply};
use rf_ui::engineering::editor::*;

pub(super) fn mixer_equipment_fixture(name: &str) -> (ReadyAppState, PathBuf) {
    super::equipment_rating_export::fixture(name, |data| {
        let mixer: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json"
        ))
        .unwrap();
        data["document"] = mixer["document"].clone();
    })
}

#[test]
fn gui_equipment_consumes_formal_and_check_receipts_then_reports_busy_without_navigation() {
    let mut app = ready_app_state(&synced_workspace_config());
    app.equipment_command(EquipmentEditorCommand::CreateTask);
    let receipt = app.equipment.last_action.clone().unwrap();
    assert_eq!(receipt.outcome, EquipmentActionOutcome::Committed);
    let Some(EquipmentEditorTarget::Task(task)) = receipt.target else {
        panic!()
    };
    app.equipment_command(EquipmentEditorCommand::Check(task.clone()));
    assert!(
        matches!(&app.equipment.last_action.as_ref().unwrap().outcome, EquipmentActionOutcome::SizingChecked { task: checked, issues } if checked == &task && !issues.is_empty())
    );
    app.enable_background_runs();
    app.dispatch_ui_command("run_panel.run_manual");
    let occupied = app
        .background_runs
        .as_ref()
        .unwrap()
        .borrow()
        .activity()
        .unwrap()
        .id;
    let active = app
        .platform_host
        .modeling_inputs()
        .workspace
        .equipment_editor
        .active()
        .cloned();
    app.equipment_command(EquipmentEditorCommand::Calculate(task));
    assert_eq!(
        app.equipment.last_run_reply,
        Some(StudioRunReply::Busy(occupied))
    );
    assert_eq!(
        app.platform_host
            .modeling_inputs()
            .workspace
            .equipment_editor
            .active(),
        active.as_ref()
    );
    app.background_action(radishflow_studio::StudioBackgroundRunAction::BeginShutdown);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.background_busy() {
        assert!(std::time::Instant::now() < deadline);
        app.poll_background_runs(&egui::Context::default());
        std::thread::yield_now();
    }
}

#[test]
fn cross_domain_f5_preserves_current_results_while_the_worker_is_occupied() {
    use super::background_run::{drain, start_flow, wait_for_unit};
    use crate::studio_gui_shell::background_run::START_PAUSED;
    use radishflow_studio::{StudioBackgroundRunAction, UnitRunCommand};
    use rf_ui::engineering::EquipmentResultStatus;

    let (mut app, project) = mixer_equipment_fixture("cross-domain-f5");
    let member = super::equipment_rating_export::member();
    app.equipment_command(EquipmentEditorCommand::Select(
        EquipmentEditorTarget::RatingCase(member.clone()),
    ));
    super::equipment_rating_export::calculate(&mut app);
    let rating = app
        .platform_host
        .modeling_inputs()
        .workspace
        .engineering
        .case_calculation_id(&member)
        .unwrap()
        .clone();

    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    start_flow(&mut app);
    drain(&mut app);
    app.dispatch_ui_command(START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);

    app.enter_equipment();
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert_eq!(
        app.equipment.last_run_reply,
        Some(StudioRunReply::Busy(paused.id.clone()))
    );
    let engineering = &app.platform_host.modeling_inputs().workspace.engineering;
    assert_eq!(
        engineering.case_result_status(&member),
        EquipmentResultStatus::Current
    );
    assert_eq!(engineering.case_calculation_id(&member), Some(&rating));
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);
    app.screen = StudioShellScreen::Run;
    app.background_action(StudioBackgroundRunAction::ControlUnits {
        id: paused.id,
        command: UnitRunCommand::Continue { step: 1 },
    });
    drain(&mut app);
    let flow = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    let qualification = app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_execution_qualification();

    app.enter_equipment();
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    let owner = app.background_runs.as_ref().unwrap().clone();
    let rating_run = owner.borrow().activity().expect("expected rating to run");
    app.screen = StudioShellScreen::Run;
    app.bottom_drawer_tab = StudioShellBottomDrawerTab::ResultsTable;
    assert!(!app.background_command_enabled("run_panel.run_manual"));
    dispatch_shortcut_for_test(&mut app, egui::Key::F5, egui::Modifiers::NONE);
    assert_eq!(
        app.bottom_drawer_tab,
        StudioShellBottomDrawerTab::ResultsTable
    );
    assert_eq!(owner.borrow().activity().unwrap().id, rating_run.id);
    let workspace = &app.platform_host.modeling_inputs().workspace;
    assert_eq!(
        workspace.run_panel.notice.as_ref().unwrap().title,
        "Calculation busy"
    );
    assert_eq!(workspace.flow_execution_qualification(), qualification);
    assert!(workspace.pending_flow_run().is_none());

    drain(&mut app);
    assert_eq!(
        app.platform_host.snapshot().runtime.latest_solve_snapshot,
        Some(flow.clone())
    );
    let engineering = &app.platform_host.modeling_inputs().workspace.engineering;
    assert_eq!(
        engineering.case_result_status(&member),
        EquipmentResultStatus::Current
    );
    assert_ne!(engineering.case_calculation_id(&member).unwrap(), &rating);
    assert_eq!(owner.borrow().history().len(), 3);
    assert!(
        owner
            .borrow()
            .history()
            .iter()
            .all(|receipt| receipt.applied)
    );
    assert_eq!(
        owner.borrow().history().back().unwrap().activity.id,
        rating_run.id
    );

    let explicit = start_flow(&mut app);
    drain(&mut app);
    assert_eq!(explicit.number, rating_run.number + 1);
    let current = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    assert_eq!(current.sequence, flow.sequence + 1);
    assert_eq!(current.streams, flow.streams);
    fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[test]
fn execution_trace_reports_empty_recent_history_when_equipment_displaces_the_current_flow() {
    use super::background_run::{drain, start_flow};
    use super::basic::render_bottom_drawer_texts;

    let (mut app, project) = mixer_equipment_fixture("evicted-flow-trace");
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    start_flow(&mut app);
    drain(&mut app);
    let member = super::equipment_rating_export::member();
    for _ in 0..8 {
        app.equipment_command(EquipmentEditorCommand::CalculateRating(member.clone()));
        assert!(matches!(
            app.equipment.last_run_reply,
            Some(StudioRunReply::Accepted(_))
        ));
        drain(&mut app);
    }
    app.open_execution_trace();
    for (locale, history, result, view) in [
        (
            StudioShellLocale::ZhCn,
            "暂无本会话的近期流程运行记录。",
            "当前结果见结果表",
            "查看结果",
        ),
        (
            StudioShellLocale::En,
            "No recent flow runs for this session.",
            "Current result is in the result table",
            "View results",
        ),
    ] {
        app.locale = locale;
        let labels = render_bottom_drawer_texts(&mut app);
        assert!(labels.iter().any(|text| text == result), "{labels:?}");
        assert!(labels.iter().any(|text| text == history), "{labels:?}");
        assert!(!labels.iter().any(|text| text == view));
    }
    fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[test]
fn failed_save_and_close_keeps_the_paused_flow_through_save_retry() {
    use super::background_run::{drain, start_flow, wait_for_unit};
    use super::equipment_editor::change;
    use super::equipment_export::apply;
    use crate::studio_gui_shell::background_run::START_PAUSED;
    use radishflow_studio::{StudioBackgroundRunAction, StudioRunOutcome, UnitRunCommand};

    let (mut app, project) = mixer_equipment_fixture("paused-save-and-close");
    let original = fs::read(&project).unwrap();
    app.enable_background_runs();
    app.screen = StudioShellScreen::Run;
    start_flow(&mut app);
    drain(&mut app);
    let baseline = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();

    app.enter_equipment();
    let target = EquipmentEditorTarget::RatingCase(super::equipment_rating_export::member());
    app.equipment_command(EquipmentEditorCommand::Select(target.clone()));
    change(&mut app, &target, |draft| {
        let EquipmentDraft::RatingCase(case) = draft else {
            panic!("expected an editable rating case");
        };
        case.name = "Save retry rating".into();
    });
    apply(&mut app, &target);
    app.screen = StudioShellScreen::Run;
    app.dispatch_ui_command(START_PAUSED);
    let paused = wait_for_unit(&mut app, 1);
    let dirty = app.platform_host.snapshot().runtime.workspace_document;
    assert!(dirty.has_unsaved_changes);
    assert!(!app.close_current_window_for_viewport_request());

    // An existing directory at the target blocks the save on every supported OS.
    let parked_project = project.with_file_name("original.rfproj.json");
    fs::rename(&project, &parked_project).unwrap();
    fs::create_dir(&project).unwrap();
    let closed = app.save_pending_close_window();
    fs::remove_dir(&project).unwrap();
    fs::rename(parked_project, &project).unwrap();

    assert!(!closed);
    assert_eq!(fs::read(&project).unwrap(), original);
    assert_eq!(app.logical_window_count(), 1);
    assert!(app.project_open.pending_close_window_confirmation.is_some());
    assert!(app.pending_run_exit.is_none());
    assert_eq!(
        app.project_open.notice.as_ref().unwrap().title,
        "Project save failed"
    );
    assert_eq!(
        app.platform_host.snapshot().runtime.workspace_document,
        dirty
    );
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);

    app.cancel_pending_close_window();
    app.save_project();
    let after_save = app.platform_host.snapshot();
    assert!(!after_save.runtime.workspace_document.has_unsaved_changes);
    assert_eq!(
        after_save.runtime.latest_solve_snapshot,
        Some(baseline.clone())
    );
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
    assert_eq!(
        saved["engineering"]["tasks"][0]["cases"][0]["name"],
        "Save retry rating"
    );
    assert_eq!(wait_for_unit(&mut app, 1).id, paused.id);

    app.background_action(StudioBackgroundRunAction::ControlUnits {
        id: paused.id.clone(),
        command: UnitRunCommand::Continue { step: 1 },
    });
    drain(&mut app);
    let owner = app.background_runs.as_ref().unwrap().borrow();
    let receipt = owner.history().back().unwrap();
    assert_eq!(receipt.activity.id, paused.id);
    assert_eq!(receipt.outcome, StudioRunOutcome::Succeeded);
    assert!(receipt.applied);
    assert_eq!(owner.history().len(), 2);
    let current = app
        .platform_host
        .snapshot()
        .runtime
        .latest_solve_snapshot
        .unwrap();
    assert_eq!(current.sequence, baseline.sequence + 1);
    assert_eq!(current.document_revision, baseline.document_revision);
    assert_eq!(current.streams, baseline.streams);
    fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[test]
fn readonly_call_boundary_rejects_injected_equipment_and_flow_events() {
    let path = super::equipment_storage::v3_file("formal-readonly", true);
    let mut app = ready_app_state(&synced_workspace_config());
    app.open_project(path.clone(), "formal read-only test");
    assert!(app.read_only_project.is_some());
    let before = app.platform_host.modeling_inputs().clone();
    let window_id = app.current_window_id().unwrap();
    for event in [
        StudioGuiEvent::WindowTriggerRequested {
            window_id,
            trigger: StudioRuntimeTrigger::Equipment(EquipmentEditorCommand::CreateSource),
        },
        StudioGuiEvent::UiCommandRequested {
            command_id: "run_panel.run_manual".into(),
        },
        StudioGuiEvent::CanvasPendingEditCommitRequested {
            position: rf_ui::CanvasPoint::new(10.0, 20.0),
        },
    ] {
        assert!(app.dispatch_event_result(event).is_err());
        assert_eq!(app.platform_host.modeling_inputs(), &before);
    }
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn gui_numeric_commit_returns_input_context_and_does_not_turn_same_value_into_history() {
    use rf_ui::{
        NumericEditCommand as Command,
        variable_browser::{ObjectId, VariableField, VariableId, VariableSection},
    };
    let mut app = ready_app_state(&synced_workspace_config());
    let variable = VariableId {
        document: app.platform_host.document().metadata.document_id.clone(),
        object: ObjectId::Stream("stream-feed".into()),
        section: VariableSection::Inputs,
        field: VariableField::Pressure,
    };
    let window_id = app.current_window_id().unwrap();
    let dispatch = app
        .dispatch_event_result(StudioGuiEvent::WindowTriggerRequested {
            window_id,
            trigger: StudioRuntimeTrigger::NumericEdit(Command::Begin(variable.clone())),
        })
        .unwrap();
    let Some(radishflow_studio::StudioRuntimeDispatch::NumericEdit {
        generation: Some(generation),
        ..
    }) = failure_recovery::runtime_dispatch_from_gui(&dispatch)
    else {
        panic!()
    };
    let generation = *generation;
    let revision = app.platform_host.document().revision;
    let dispatch = app
        .dispatch_event_result(StudioGuiEvent::WindowTriggerRequested {
            window_id,
            trigger: StudioRuntimeTrigger::NumericEdit(Command::Commit {
                variable: variable.clone(),
                generation,
            }),
        })
        .unwrap();
    let Some(radishflow_studio::StudioRuntimeDispatch::NumericEdit {
        committed: Some(receipt),
        ..
    }) = failure_recovery::runtime_dispatch_from_gui(&dispatch)
    else {
        panic!()
    };
    assert_eq!(receipt.variable, variable);
    assert_eq!(receipt.outcome, FlowEditOutcome::Unchanged);
    assert_eq!(receipt.before, receipt.after);
    assert_eq!(app.platform_host.document().revision, revision);
}
