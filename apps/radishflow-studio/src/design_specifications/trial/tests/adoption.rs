use super::*;
use crate::{
    design_specifications::{DesignBasis, StartPlan},
    flow_actions::{FlowActionEffect, FlowEditAccess, FlowEditOutcome},
};
use rf_ui::{
    AppState, RunStatus, SimulationMode, SolvePendingReason,
    variable_browser::{ObjectId, VariableField, VariableSection},
};
use std::time::UNIX_EPOCH;

fn writable<'a>(app: &'a mut AppState, b: &'a DesignBasis) -> Host<'a, &'a mut AppState> {
    Host {
        app,
        basis: Some(b),
        access: FlowEditAccess::Editable,
        worker_busy: false,
        now: UNIX_EPOCH,
    }
}

fn candidate(s: &mut TrialSession, t: &DesignTask, app: &AppState, b: &DesignBasis) -> FlowRunId {
    let report = run_trial(s, t, host(app, b));
    report.outcome().unwrap();
    report.step().run_id().clone()
}

fn preview(
    s: &mut TrialSession,
    t: &DesignTask,
    app: &mut AppState,
    b: &DesignBasis,
    id: &FlowRunId,
) -> AdoptionPreview {
    let before = app.workspace.clone();
    let worker = s
        .request_preview(t, host(app, b), id, provider(ID))
        .unwrap();
    assert_eq!(worker.step().phase(), TrialPhase::Preview);
    let outcome = s
        .collect_adoption(t, writable(app, b), worker.join())
        .unwrap();
    let AdoptionOutcome::Preview(preview) = outcome else {
        panic!("preview expected")
    };
    assert_eq!(before, app.workspace);
    preview
}

fn confirm(
    s: &mut TrialSession,
    t: &DesignTask,
    app: &mut AppState,
    b: &DesignBasis,
    preview: &AdoptionPreview,
) -> AdoptionReceipt {
    let before = app.workspace.clone();
    let worker = s
        .request_confirmation(t, host(app, b), preview, provider(ID))
        .unwrap();
    assert_eq!(worker.step().phase(), TrialPhase::Confirm);
    let done = worker.join();
    assert_eq!(before, app.workspace);
    let outcome = s.collect_adoption(t, writable(app, b), done).unwrap();
    let AdoptionOutcome::Adopted(receipt) = outcome else {
        panic!("adoption expected")
    };
    *receipt
}

fn assert_paused(app: &AppState) {
    assert_eq!(app.workspace.solve_session.mode, SimulationMode::Hold);
    assert_eq!(
        app.workspace.run_panel.simulation_mode,
        SimulationMode::Hold
    );
    assert_eq!(
        app.workspace.run_panel.pending_reason,
        app.workspace.solve_session.pending_reason
    );
    assert!(!crate::StudioRunOwner::default().should_attempt_automatic(app));
    assert!(app.workspace.pending_flow_run().is_none());
}

#[test]
fn adoption_writes_only_the_original_precision_split_and_keeps_each_applied_plan() {
    let b = basis();
    for (mut app, start, current) in [
        (example("cross-recycle"), StartPlan::ForwardModular, true),
        (case(false), StartPlan::ForwardEquation, true),
        (
            example("product-composition"),
            StartPlan::AppliedComposition,
            true,
        ),
        (
            example("product-composition"),
            StartPlan::AppliedComposition,
            false,
        ),
    ] {
        app.set_simulation_mode(SimulationMode::Active);
        if current {
            run(&mut app);
        }
        let t = if start == StartPlan::AppliedComposition {
            DesignTask::new(&app)
        } else {
            let (mut t, _) = DesignTask::from_forward_result(host(&app, &b)).unwrap();
            t.edit(|v| v.target = CompositionInput::MolPerMol(0.35));
            t
        };
        let mut s = TrialSession::default();
        let before = app.workspace.clone();
        let id = candidate(&mut s, &t, &app, &b);
        let alpha = s
            .review(&t, host(&app, &b))
            .unwrap()
            .unwrap()
            .outcome()
            .unwrap()
            .split()
            .value;
        let p = preview(&mut s, &t, &mut app, &b, &id);
        let d = p.diff();
        assert_eq!(d.trial_id, id);
        assert_eq!(d.start_plan, start);
        assert_eq!(d.input_revision, before.document.revision);
        assert_eq!(d.variable.document, before.document.metadata.document_id);
        assert_eq!(d.variable.object, ObjectId::Unit("splitter-1".into()));
        assert_eq!(d.variable.section, VariableSection::Inputs);
        assert_eq!(d.variable.field, VariableField::OutletASplitFraction);
        assert_eq!(d.original, 0.6);
        assert_eq!(d.proposed.to_bits(), alpha.to_bits());
        assert!(d.changes_input());
        assert!((d.change() + 0.1).abs() < 1e-12);
        assert!((d.lower_margin() - 0.5).abs() < 1e-12);
        assert!((d.upper_margin() - 0.45).abs() < 1e-12);
        assert_eq!(d.target.target.value_mol_mol, 0.35);
        assert!((d.target.composition.actual_mol_mol - 0.35).abs() < 1e-10);
        assert_eq!(
            d.target.composition.residual_mol_mol,
            d.target.composition.actual_mol_mol - 0.35
        );
        assert_eq!(
            d.package.payload_fingerprint,
            b.provenance().payload_fingerprint
        );
        assert_eq!(app.workspace, before);
        let receipt = confirm(&mut s, &t, &mut app, &b, &p);
        assert_eq!(receipt.diff, *d);
        assert_eq!(
            receipt.write.effect,
            FlowActionEffect::Written(d.variable.clone())
        );
        assert_eq!(receipt.write.outcome, FlowEditOutcome::Committed);
        assert!(receipt.write.command.is_some());
        assert_eq!(
            app.workspace.command_history.cursor,
            before.command_history.cursor + 1
        );
        assert_eq!(
            app.workspace.document.revision,
            before.document.revision + 1
        );
        let mut expected = before.document.flowsheet.clone();
        expected
            .units
            .get_mut(&"splitter-1".into())
            .unwrap()
            .parameters
            .outlet_a_split_fraction = Some(alpha);
        assert_eq!(app.workspace.document.flowsheet, expected);
        assert_eq!(app.workspace.flow_plan, before.flow_plan);
        assert_eq!(
            app.workspace.last_saved_revision,
            before.last_saved_revision
        );
        assert_eq!(app.workspace.snapshot_history, before.snapshot_history);
        assert_eq!(
            app.workspace.flow_result().status(),
            if current {
                ResultStatus::Stale
            } else {
                ResultStatus::Missing
            }
        );
        assert_eq!(app.workspace.solve_session.status, RunStatus::Dirty);
        assert_eq!(
            app.workspace.solve_session.pending_reason,
            Some(SolvePendingReason::CandidateAdopted)
        );
        assert_paused(&app);
        assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
        assert!(matches!(
            s.request_confirmation(&t, host(&app, &b), &p, provider(ID)),
            Err(AdoptionError::StalePreview)
        ));
        app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(app.workspace.document.flowsheet, before.document.flowsheet);
        assert_eq!(app.workspace.flow_plan, before.flow_plan);
        assert!(
            s.request_preview(&t, host(&app, &b), &id, provider(ID))
                .is_err()
        );
        app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(app.workspace.document.flowsheet, expected);
        assert_eq!(app.workspace.flow_plan, before.flow_plan);
        assert_paused(&app);
    }
}

#[test]
fn exact_no_op_consumes_the_candidate_and_pauses_without_touching_current_or_redo() {
    let b = basis();
    let mut app = example("cross-recycle");
    change_alpha(&mut app);
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    app.set_simulation_mode(SimulationMode::Active);
    run(&mut app);
    let mut t = configured(&app);
    t.edit(|v| {
        v.target = CompositionInput::MolPerMol(13.0 / 35.0);
        v.release.lower = 0.6;
    });
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    let p = preview(&mut s, &t, &mut app, &b, &id);
    assert!(!p.diff().changes_input());
    assert_eq!(p.diff().lower_margin(), 0.0);
    let mut expected = app.clone();
    expected.set_simulation_mode(SimulationMode::Hold);
    let receipt = confirm(&mut s, &t, &mut app, &b, &p);
    assert_eq!(receipt.write.outcome, FlowEditOutcome::Unchanged);
    assert!(receipt.write.command.is_none());
    assert_eq!(app.workspace, expected.workspace);
    assert_eq!(app.workspace.flow_result().status(), ResultStatus::Current);
    assert_paused(&app);
    assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
    assert!(
        s.request_confirmation(&t, host(&app, &b), &p, provider(ID))
            .is_err()
    );
    assert!(
        s.request_preview(&t, host(&app, &b), &id, provider(ID))
            .is_err()
    );
    app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(
        app.workspace.document.flowsheet.units[&"splitter-1".into()]
            .parameters
            .outlet_a_split_fraction,
        Some(0.61)
    );
}

#[test]
fn one_ulp_is_a_real_change_even_when_the_displayed_numbers_coincide() {
    let b = basis();
    let mut app = example("product-composition");
    let mut t = DesignTask::new(&app);
    let next = f64::from_bits(0.6_f64.to_bits() + 1);
    t.edit(|v| {
        v.target = CompositionInput::MolPerMol(13.0 / 35.0);
        v.release.lower = next;
    });
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    let p = preview(&mut s, &t, &mut app, &b, &id);
    assert_eq!(p.diff().proposed, next);
    assert!(p.diff().changes_input());
    let receipt = confirm(&mut s, &t, &mut app, &b, &p);
    assert_eq!(receipt.write.outcome, FlowEditOutcome::Committed);
    let value = app.workspace.document.flowsheet.units[&"splitter-1".into()]
        .parameters
        .outlet_a_split_fraction
        .unwrap();
    assert_eq!(value.to_bits(), next.to_bits());
}

mod eligibility;
mod guards;

mod forward;
