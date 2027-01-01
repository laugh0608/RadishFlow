//! DS1-F exercises Studio's actual Save As, open and manual-run routes. All
//! writes, including the recent-project preference, stay in temporary storage.
use super::*;
use crate::studio_gui_shell::ProjectOpenNoticeLevel;
use radishflow_studio::{PropertyPackageCacheRoot, design_specifications::trial::TrialFailure};
use rf_solver::equation_oriented::EquationFailureKind;
use rf_ui::{
    WorkspaceState,
    flow_plan::{FlowPlanCommand, FlowPlanConfiguration, FlowPlanEditContext},
    result_query::{FlowExecutionEvidence, FlowResultView},
};
use std::fs;

fn workspace(app: &ReadyAppState) -> &WorkspaceState {
    &app.platform_host.modeling_inputs().workspace
}

fn alpha(app: &ReadyAppState) -> f64 {
    workspace(app).document.flowsheet.units[&"splitter-1".into()]
        .parameters
        .outlet_a_split_fraction
        .unwrap()
}

fn adopt(app: &mut ReadyAppState, inverse: bool) -> f64 {
    if !inverse {
        target(app, 0.35);
    }
    candidate(app);
    perform(app, Command::Preview);
    let proposed = app
        .design_spec
        .session
        .as_ref()
        .unwrap()
        .borrow()
        .preview()
        .unwrap()
        .diff()
        .proposed;
    perform(app, Command::Confirm);
    assert_eq!(alpha(app), proposed);
    assert!((proposed - 0.5).abs() < 1e-10);
    perform(app, Command::Restore);
    assert!(!app.background_busy());
    proposed
}

fn verified_forward(app: &ReadyAppState) -> FlowExecutionEvidence {
    let w = workspace(app);
    let FlowResultView::Current { snapshot, origin } = w.flow_result() else {
        panic!("expected a fresh forward result")
    };
    assert!(snapshot.matches_plan(w.flow_plan.current()));
    for (unit, stream, flow, methane) in [
        ("splitter-1", "s-pa", 11.0 / 7.0, 1.0),
        ("splitter-2", "s-pb", 24.0 / 7.0, 1.2),
    ] {
        let outlet = snapshot
            .unit_result(&unit.into())
            .unwrap()
            .produced_streams
            .iter()
            .find(|s| s.stream_id.as_str() == stream)
            .unwrap();
        let fraction = outlet
            .overall_mole_fractions
            .iter()
            .find(|(id, _)| id == "methane")
            .unwrap()
            .1;
        assert!((outlet.total_molar_flow_mol_s - flow).abs() < 1e-10);
        assert!((outlet.total_molar_flow_mol_s * fraction - methane).abs() < 1e-10);
    }
    let execution = origin.execution().unwrap();
    let plan = execution.plan.as_ref().unwrap();
    assert_eq!(plan.acceptance_contract_version, 1);
    match w.flow_plan.current() {
        FlowPlanConfiguration::Simultaneous(_) => {
            let modular = plan.modular.as_ref().unwrap();
            assert_eq!(modular.core_method, Some(rf_solver::simultaneous::METHOD));
            assert_eq!(modular.response_contract_version, 1);
        }
        FlowPlanConfiguration::EquationOriented(options) => {
            assert!(options.released.is_none() && options.target.is_none());
            let eo = plan.equation_oriented.as_ref().unwrap();
            assert_eq!(
                eo.core_backend,
                Some(rf_solver::equation_oriented::FORWARD_BACKEND)
            );
            assert_eq!(eo.equation_contract_version, 1);
        }
        _ => panic!("unexpected forward method"),
    }
    assert!(execution.package.is_some());
    execution.clone()
}

fn manual_rerun(app: &mut ReadyAppState) {
    let ctx = egui::Context::default();
    app.dispatch_ui_command("run_panel.run_manual");
    assert!(app.background_busy());
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.background_busy() {
        app.poll_background_runs(&ctx);
        assert!(Instant::now() < deadline, "manual rerun did not settle");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn both_forward_plans_reopen_without_candidate_or_readings_then_run_from_the_saved_inputs() {
    for (name, inverse) in [("cross-recycle", false), ("product-composition", true)] {
        let temp = PropertyPackageCacheRoot::temporary("ds1-reopen").unwrap();
        let path = temp.path().join("forward.rfproj.json");
        let mut app = example(name);
        app.preferences_path = temp.path().join("preferences.json");
        let proposed = adopt(&mut app, inverse);
        perform(&mut app, Command::RunForward);
        let before = verified_forward(&app);
        let plan = workspace(&app).flow_plan.current().clone();
        assert!(app.request_save_project_as(path.clone(), false));
        assert_eq!(app.current_project_path(), Some(path.as_path()));
        let bytes = fs::read(&path).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved["schemaVersion"], 4);
        let persisted = &saved["simulation"]["steadyStatePlan"];
        assert_eq!(persisted["acceptanceContractVersion"], 1);
        let contract = if inverse {
            "equationContractVersion"
        } else {
            "responseContractVersion"
        };
        assert_eq!(persisted[contract], 1);
        let source = workspace(&app).flow_run_qualification();

        // A second trial in the saved workspace must not replace its Current.
        app.design_spec.reset(app.platform_host.modeling_inputs());
        perform(&mut app, Command::FromResult);
        target(&mut app, 0.4);
        candidate(&mut app);
        let previous = app.design_spec.session.clone().unwrap();
        let old_preview =
            Request::new(&previous, Command::Preview, FlowEditAccess::Editable, false);
        let broken = temp.path().join("broken.rfproj.json");
        fs::write(&broken, b"{").unwrap();
        app.request_open_project(broken, "invalid copy");
        assert_eq!(
            app.project_open.notice.as_ref().unwrap().level,
            ProjectOpenNoticeLevel::Error
        );
        assert!(std::rc::Rc::ptr_eq(
            app.design_spec.session.as_ref().unwrap(),
            &previous
        ));
        previous.borrow().report().unwrap().outcome().unwrap();
        assert_eq!(verified_forward(&app), before);

        app.open_recent_project(path.clone());
        assert!(app.read_only_project.is_none());
        assert_eq!(app.current_project_path(), Some(path.as_path()));
        let w = workspace(&app);
        let reopened = w.flow_run_qualification();
        assert_eq!(reopened.document_id(), source.document_id());
        assert_eq!(reopened.revision(), source.revision());
        assert!(!source.same_session(&reopened));
        assert_eq!(w.flow_plan.current(), &plan);
        assert_eq!(w.flow_plan.saved(), &plan);
        assert_eq!(alpha(&app), proposed);
        assert!(!w.command_history.can_undo() && !w.command_history.can_redo());
        assert!(!w.flow_plan.can_undo() && !w.flow_plan.can_redo());
        assert!(matches!(w.flow_result(), FlowResultView::Missing { .. }));
        assert!(!DesignTask::can_import(app.platform_host.modeling_inputs()));
        assert!(app.design_spec.session.is_none());
        assert!(!app.background_busy());

        app.background_action(StudioBackgroundRunAction::Design(old_preview));
        assert!(previous.borrow().problem().is_some());
        assert!(previous.borrow().preview().is_none());
        assert!(!app.background_busy());
        manual_rerun(&mut app);
        let rerun = verified_forward(&app);
        assert_ne!(rerun.run_id, before.run_id);
        assert_eq!(rerun.plan, before.plan);
        assert_eq!(rerun.package, before.package);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn unbracketed_trial_recovers_and_plan_history_does_not_undo_the_alpha_edit() {
    let mut app = example("product-composition");
    let initial = workspace(&app).document.clone();
    let inverse = workspace(&app).flow_plan.current().clone();
    target(&mut app, 0.45);
    perform(&mut app, Command::Check);
    perform(&mut app, Command::Start);
    let session = app.design_spec.session.clone().unwrap();
    assert!(matches!(session.borrow().report().unwrap().outcome(),
        Err(TrialFailure::Equation(error)) if error.kind == EquationFailureKind::TargetNotBracketed));
    app.design_action(Command::Preview);
    assert!(session.borrow().problem().is_some());
    assert!(!app.background_busy() && !app.design_spec.confirming());
    assert_eq!(workspace(&app).document, initial);
    assert_eq!(workspace(&app).flow_plan.current(), &inverse);
    assert!(!workspace(&app).command_history.can_undo());
    assert!(!workspace(&app).flow_plan.can_undo());

    target(&mut app, 0.35);
    let proposed = adopt(&mut app, true);
    let forward = workspace(&app).flow_plan.current().clone();
    assert_ne!(forward, inverse);
    assert_eq!(workspace(&app).flow_plan.saved(), &inverse);
    assert_eq!(workspace(&app).document.revision, initial.revision + 1);
    let ctx = egui::Context::default();
    for (command, expected) in [
        (FlowPlanCommand::Undo, &inverse),
        (FlowPlanCommand::Redo, &forward),
    ] {
        app.background_action(StudioBackgroundRunAction::ConfigureFlowPlan {
            expected: FlowPlanEditContext::capture(workspace(&app)),
            command,
            access: FlowEditAccess::Editable,
        });
        app.poll_design(&ctx);
        assert_eq!(workspace(&app).flow_plan.current(), expected);
        assert_eq!(alpha(&app), proposed);
        assert!(session.borrow().forward().unwrap().stale());
    }
    for (command, expected) in [("edit.undo", 0.6), ("edit.redo", proposed)] {
        app.dispatch_ui_command(command);
        app.poll_design(&ctx);
        assert_eq!(alpha(&app), expected);
        assert_eq!(workspace(&app).flow_plan.current(), &forward);
        assert!(session.borrow().report().is_none());
        assert!(!app.background_busy());
    }
    app.design_action(Command::RunForward);
    assert!(matches!(
        session.borrow().problem(),
        Some(Problem::Outdated)
    ));
    assert!(!app.background_busy());
}
