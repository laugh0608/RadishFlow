use super::*;
use crate::{
    StudioRunId, StudioRunOwner, WorkspaceExecutionOutcome, WorkspaceRunCancelReason,
    design_specifications::forward::{ForwardCheck, ForwardError, Restoration},
    flow_plan_actions::execute_flow_plan_action,
};
use rf_ui::{
    FlowRunDisposition,
    flow_plan::{FlowPlanCommand, FlowPlanConfiguration, FlowPlanDraft, FlowPlanEditContext},
};
use std::time::{Duration, Instant};

fn adopt(app: &mut AppState, t: &DesignTask, b: &DesignBasis) -> ForwardCheck {
    let mut session = TrialSession::default();
    let trial = candidate(&mut session, t, app, b);
    let p = preview(&mut session, t, app, b, &trial);
    let mut receipt = confirm(&mut session, t, app, b, &p);
    let alpha = receipt.diff.proposed;
    // The displayed receipt cannot change the accepted target or fixed input.
    receipt.diff.target.target.value_mol_mol = 0.1;
    receipt.diff.proposed = 0.1;
    let check = receipt.into_forward();
    assert_eq!(check.trial_id(), &trial);
    assert_eq!(
        check.target().value_mol_mol,
        t.settings().target.mol_mol().unwrap()
    );
    assert_eq!(check.adopted_alpha(), alpha);
    check
}

fn drain(
    check: &mut ForwardCheck,
    app: &mut AppState,
    b: &DesignBasis,
    owner: &mut StudioRunOwner,
) -> Result<(), ForwardError> {
    let timeout = Instant::now() + Duration::from_secs(10);
    while !check.poll(writable(app, b), owner)? {
        assert!(Instant::now() < timeout, "forward solve timeout");
        std::thread::yield_now();
    }
    assert!(owner.is_idle());
    assert!(check.pending().is_none());
    Ok(())
}

fn solve(check: &mut ForwardCheck, app: &mut AppState, b: &DesignBasis) {
    let plan = app.workspace.flow_plan.clone();
    let input = app.workspace.document.clone();
    let mut owner = StudioRunOwner::default();
    let id = check
        .start(writable(app, b), &mut owner, provider(ID))
        .unwrap();
    assert_ne!(&id, check.trial_id());
    assert_eq!(check.pending(), Some(&id));
    assert_eq!(app.workspace.pending_flow_run(), Some(&id));
    assert!(matches!(
        check.start(writable(app, b), &mut owner, provider(ID)),
        Err(ForwardError::WrongStage)
    ));
    assert!(matches!(
        check.review(host(app, b)),
        Err(ForwardError::WrongStage)
    ));
    drain(check, app, b, &mut owner).unwrap();
    let report = check.review(host(app, b)).unwrap();
    assert_eq!(report.summary.run_id, id);
    assert_eq!(report.summary.disposition, FlowRunDisposition::Applied);
    assert_eq!(report.summary.outcome, WorkspaceExecutionOutcome::Succeeded);
    assert!(report.converged());
    assert_eq!(report.meets_target(), Some(true), "{report:?}");
    assert_eq!(app.workspace.flow_result().status(), ResultStatus::Current);
    assert_eq!(app.workspace.document, input);
    assert_eq!(app.workspace.flow_plan, plan);
    assert_paused(app);
}

fn verify_35(check: &mut ForwardCheck, app: &AppState, b: &DesignBasis) {
    let measured = check.review(host(app, b)).unwrap().comparison.unwrap();
    let balance = measured.balance;
    assert!(balance.conserved);
    for (actual, reference) in [
        (measured.actual_mol_mol, 0.35),
        (measured.residual_mol_mol, 0.0),
        (measured.residual_mol_s, 0.0),
        (measured.scaled_residual, 0.0),
        (balance.product_a_mol_s, 11.0 / 7.0),
        (balance.product_b_mol_s, 24.0 / 7.0),
        (balance.product_a_methane_mol_s, 1.0),
        (balance.product_b_methane_mol_s, 1.2),
        (balance.total_residual_mol_s, 0.0),
        (balance.methane_residual_mol_s, 0.0),
    ] {
        assert!(
            (actual - reference).abs() < 1e-10,
            "{actual} vs {reference}"
        );
    }
}

#[test]
fn forward_start_keeps_the_exact_plan_and_explicitly_reruns_both_solvers() {
    let b = basis();
    let mut scaled = case(false);
    let plan = explicit(&scaled, false);
    select(&mut scaled, plan);
    for (mut app, kind, explicit) in [
        (example("cross-recycle"), StartPlan::ForwardModular, false),
        (case(false), StartPlan::ForwardEquation, false),
        (scaled, StartPlan::ForwardEquation, true),
    ] {
        run(&mut app);
        let (mut t, _) = DesignTask::from_forward_result(host(&app, &b)).unwrap();
        t.edit(|settings| {
            settings.target = CompositionInput::MolPerMol(0.35);
            if explicit {
                settings.added_scales = Some(AddedScales {
                    parameter: 3.0,
                    composition_row_mol_s: 7.0,
                });
            }
        });
        let mut check = adopt(&mut app, &t, &b);
        let before = app.workspace.clone();
        assert!(matches!(
            check.start(
                writable(&mut app, &b),
                &mut StudioRunOwner::default(),
                provider(ID)
            ),
            Err(ForwardError::WrongStage)
        ));
        assert!(
            matches!(check.restore(&t, writable(&mut app, &b)), Ok(Restoration::Retained(k)) if k == kind)
        );
        assert!(matches!(
            check.restore(&t, writable(&mut app, &b)),
            Err(ForwardError::WrongStage)
        ));
        assert_eq!(app.workspace, before);
        assert_eq!(app.workspace.flow_result().status(), ResultStatus::Stale);
        solve(&mut check, &mut app, &b);
        verify_35(&mut check, &app, &b);
    }
}

fn history(app: &mut AppState, command: FlowPlanCommand) {
    let context = FlowPlanEditContext::capture(&app.workspace);
    assert!(
        execute_flow_plan_action(app, FlowEditAccess::Editable, &context, command)
            .unwrap()
            .changed
    );
}

#[test]
fn a_formal_inverse_is_removed_by_a_separate_undoable_transaction_then_solved() {
    let b = basis();
    let mut app = example("product-composition");
    let inverse = app.workspace.flow_plan.current().clone();
    let draft = FlowPlanDraft::new(&app.workspace, inverse.clone());
    app.workspace.flow_plan.set_draft(draft);
    assert_eq!(app.workspace.flow_plan.pending_count(), 0);
    let t = DesignTask::new(&app);
    let mut check = adopt(&mut app, &t, &b);
    let before = app.workspace.clone();
    let Restoration::RemovedComposition {
        write,
        removed_scales,
    } = check.restore(&t, writable(&mut app, &b)).unwrap()
    else {
        panic!("missing switch")
    };
    assert!(write.changed);
    assert_eq!(write.revision, write.before_revision + 1);
    assert_eq!(removed_scales, None);
    assert!(app.workspace.flow_plan.draft().is_none());
    assert_eq!(app.workspace.flow_plan.saved(), &inverse);
    assert_eq!(app.workspace.document, before.document);
    assert_eq!(app.workspace.command_history, before.command_history);
    assert_eq!(app.workspace.snapshot_history, before.snapshot_history);
    assert_eq!(
        app.workspace.solve_session.pending_reason,
        Some(SolvePendingReason::PlanChanged)
    );
    assert_paused(&app);
    let forward = app.workspace.flow_plan.current().clone();
    let FlowPlanConfiguration::EquationOriented(ref o) = forward else {
        panic!()
    };
    assert_eq!(o.contract_versions(), (1, 1));
    assert!(o.target.is_none() && o.released.is_none());
    solve(&mut check, &mut app, &b);
    verify_35(&mut check, &app, &b);
    history(&mut app, FlowPlanCommand::Undo);
    assert_eq!(app.workspace.flow_plan.current(), &inverse);
    assert_eq!(app.workspace.document, before.document);
    history(&mut app, FlowPlanCommand::Redo);
    assert_eq!(app.workspace.flow_plan.current(), &forward);
    assert!(check.review(host(&app, &b)).is_err());
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.units[&"splitter-1".into()]
            .parameters
            .outlet_a_split_fraction,
        Some(0.6)
    );
    assert_eq!(app.workspace.flow_plan.current(), &forward);
}

#[test]
fn explicit_composition_removes_only_the_matching_row_and_column_and_uses_the_adopted_target() {
    let b = basis();
    let mut app = case(false);
    let forward = explicit(&app, false);
    select(&mut app, forward.clone());
    let scales = AddedScales {
        parameter: 3.0,
        composition_row_mol_s: 7.0,
    };
    let mut original = configured(&app);
    original.edit(|v| v.added_scales = Some(scales));
    let checked = original.preflight(host(&app, &b)).into_checked().unwrap();
    assert_eq!(checked.options().contract_versions(), (2, 2));
    select(
        &mut app,
        FlowPlanConfiguration::EquationOriented(checked.options().clone()),
    );
    let mut t = DesignTask::new(&app);
    assert_eq!(t.settings().target, CompositionInput::MolPerMol(0.35));
    t.edit(|v| v.target = CompositionInput::MolPerMol(0.4));
    let mut check = adopt(&mut app, &t, &b);
    assert!(
        matches!(check.restore(&t, writable(&mut app,&b)), Ok(Restoration::RemovedComposition {removed_scales: Some(s),..}) if s == scales)
    );
    assert_eq!(app.workspace.flow_plan.current(), &forward);
    assert_ne!(app.workspace.flow_plan.saved(), &forward);
    solve(&mut check, &mut app, &b);
    let result = check.review(host(&app, &b)).unwrap().comparison.unwrap();
    assert_eq!(result.target.value_mol_mol, 0.4);
    assert!((result.actual_mol_mol - 0.4).abs() < 1e-10);
    assert_eq!(result.scaled_residual, result.residual_mol_s / 7.0);
}

mod checks;
mod lifecycle;
