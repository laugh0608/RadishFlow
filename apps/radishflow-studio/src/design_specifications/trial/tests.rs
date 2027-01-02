use super::super::{
    AddedScales, CompositionInput,
    tests::{basis, change_alpha, configured, example, host, run},
};
use super::*;
use crate::{
    qs1_test_support::select,
    qs2_test_support::cross_case,
    qs3_test_support::{case, explicit},
    test_support::{
        OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID as ID,
        build_official_binary_hydrocarbon_in_memory_provider as provider,
    },
};
use rf_solver::equation_oriented::{EquationFailureKind, EquationStage};
use rf_ui::result_query::ResultStatus;

fn start(s: &mut TrialSession, t: &DesignTask, h: Host<'_>) -> TrialJob {
    let checked = t.preflight(h).into_checked().unwrap();
    match s.start(t, h, checked) {
        Ok(job) => job,
        Err(e) => panic!("unexpected start rejection: {e:?}"),
    }
}

fn next(
    s: &mut TrialSession,
    t: &DesignTask,
    h: Host<'_>,
    completion: TrialCompletion,
) -> TrialJob {
    let Collection::Next(job) = s.collect(t, h, completion).unwrap() else {
        panic!("missing next worker")
    };
    job
}

fn execute(job: TrialJob) -> TrialCompletion {
    job.execute(&provider(ID), |_| {})
}

fn advance(s: &mut TrialSession, t: &DesignTask, h: Host<'_>, phase: TrialPhase) -> TrialJob {
    let mut job = start(s, t, h);
    while job.step().phase() != phase {
        job = next(s, t, h, execute(job));
    }
    job
}

fn settle<'a>(
    s: &'a mut TrialSession,
    t: &DesignTask,
    h: Host<'_>,
    done: TrialCompletion,
) -> &'a TrialReport {
    assert!(matches!(s.collect(t, h, done), Ok(Collection::Settled)));
    assert!(s.pending().is_none());
    s.review(t, h).unwrap().unwrap()
}

fn run_trial<'a>(s: &'a mut TrialSession, t: &DesignTask, h: Host<'_>) -> &'a TrialReport {
    let job = advance(s, t, h, TrialPhase::VerifyPackage);
    settle(s, t, h, execute(job))
}

#[test]
fn real_workers_preserve_workspace_and_both_starting_plans() {
    let b = basis();
    for (mut app, forward) in [
        (example("cross-recycle"), true),
        (case(false), true),
        (example("product-composition"), false),
    ] {
        if forward {
            run(&mut app);
        }
        let h = host(&app, &b);
        let task = if forward {
            let (mut task, value) = DesignTask::from_forward_result(h).unwrap();
            assert!((value - 13.0 / 35.0).abs() < 1e-12);
            task.edit(|s| s.target = CompositionInput::MolPerMol(0.35));
            task
        } else {
            assert_eq!(app.workspace.flow_result().status(), ResultStatus::Missing);
            DesignTask::new(&app)
        };
        let before = app.workspace.clone();
        let mut session = TrialSession::default();
        let mut job = start(&mut session, &task, h);
        let id = job.step().run_id().clone();
        let mut stages = Vec::new();
        for phase in [
            TrialPhase::Load,
            TrialPhase::Solve,
            TrialPhase::VerifyPackage,
        ] {
            assert_eq!(job.step().run_id(), &id);
            assert_eq!(job.step().phase(), phase);
            assert!(session.review(&task, h).unwrap().is_none());
            let (send, recv) = std::sync::mpsc::channel();
            let worker = job
                .spawn(provider(ID), move |p| send.send(p.stage).unwrap())
                .unwrap_or_else(|_| panic!("spawn"));
            let done = worker.join();
            stages.extend(recv);
            assert_eq!(app.workspace, before);
            if phase == TrialPhase::VerifyPackage {
                let report = settle(&mut session, &task, h, done);
                assert_eq!(report.step().run_id(), &id);
                assert_eq!(report.checked().original(), before.flow_plan.current());
                break;
            }
            job = next(&mut session, &task, h, done);
        }
        assert!(stages.contains(&EquationStage::BracketEndpoint));
        assert!(stages.contains(&EquationStage::GlobalVerification));
        let c = session
            .review(&task, h)
            .unwrap()
            .unwrap()
            .outcome()
            .unwrap();
        assert_eq!(
            c.package().payload_fingerprint,
            b.provenance().payload_fingerprint
        );
        assert!((c.split().value - 0.5).abs() < 1e-12);
        assert_eq!(c.split().stored_value, Some(0.6));
        let v = c.target();
        assert!((v.composition.actual_mol_mol - 0.35).abs() < 1e-10);
        assert!((v.composition.total_mol_s - 24.0 / 7.0).abs() < 1e-11);
        assert!((v.composition.component_mol_s - 1.2).abs() < 1e-11);
        assert!(v.composition.residual_mol_mol.abs() < 1e-10);
        assert!(v.residual_mol_s.abs() < 1e-10 && v.scaled_residual.abs() < 1e-10);
        let a = &c.result().streams[&"s-pa".into()];
        assert!((a.total_molar_flow_mol_s - 11.0 / 7.0).abs() < 1e-11);
        assert!(
            (a.total_molar_flow_mol_s * a.overall_mole_fractions[&"methane".into()] - 1.0).abs()
                < 1e-11
        );
        assert_eq!(app.workspace, before);
    }
}

#[test]
fn bracket_endpoints_and_failures_never_reuse_an_old_solution() {
    let mut app = example("product-composition");
    run(&mut app);
    let before = app.workspace.clone();
    let b = basis();
    let h = host(&app, &b);
    let mut task = DesignTask::new(&app);
    let mut session = TrialSession::default();
    for (target, alpha) in [(0.2, 0.0), (106.0 / 245.0, 0.95)] {
        task.edit(|s| s.target = CompositionInput::MolPerMol(target));
        let candidate = run_trial(&mut session, &task, h).outcome().unwrap();
        assert_eq!(candidate.split().value, alpha);
        assert_eq!(candidate.result().costs.target_evaluations, 2);
    }
    task.edit(|s| s.target = CompositionInput::MolPerMol(0.45));
    let job = advance(&mut session, &task, h, TrialPhase::VerifyPackage);
    assert!(session.review(&task, h).unwrap().is_none());
    let failure = settle(&mut session, &task, h, execute(job))
        .outcome()
        .unwrap_err();
    let TrialFailure::Equation(e) = failure else {
        panic!("{failure:?}")
    };
    assert_eq!(e.kind, EquationFailureKind::TargetNotBracketed);
    let samples = &e.evidence.conditional_evaluations;
    assert_eq!(samples.len(), 2);
    for (sample, alpha) in samples.iter().zip([0.0, 0.95]) {
        assert_eq!(sample.fraction, Some(alpha));
        let reading = sample.composition.unwrap();
        assert!(reading.residual_mol_mol < 0.0);
        assert!((reading.actual_mol_mol - (0.6 + 1.6 * alpha) / (3.0 + 2.0 * alpha)).abs() < 1e-13);
    }
    task.edit(|s| {
        s.target = CompositionInput::MolPerMol(0.35);
        s.release.max_iterations = 1;
    });
    let failure = run_trial(&mut session, &task, h).outcome().unwrap_err();
    assert!(
        matches!(failure,TrialFailure::Equation(e) if e.kind==EquationFailureKind::BudgetExceeded)
    );
    assert_eq!(app.workspace, before);
}

#[test]
fn zero_flow_and_tiny_flow_are_distinct_from_numerical_success() {
    let b = basis();
    let zero = cross_case(0.6, 1.0);
    let issue = configured(&zero)
        .preflight(host(&zero, &b))
        .into_checked()
        .unwrap_err();
    assert_eq!(issue.reason, Reason::UndefinedComposition);
    let tiny = cross_case(0.6, 1.0 - 1e-12);
    let mut task = configured(&tiny);
    task.edit(|s| s.release.lower = 0.6);
    let mut session = TrialSession::default();
    let failure = run_trial(&mut session, &task, host(&tiny, &b))
        .outcome()
        .unwrap_err();
    let TrialFailure::Equation(e) = failure else {
        panic!("{failure:?}")
    };
    assert_eq!(e.kind, EquationFailureKind::TargetNotBracketed);
    let sample = &e.evidence.conditional_evaluations[0];
    assert!(sample.target_residual_mol_s.unwrap().abs() < 1e-10);
    assert!(sample.composition.unwrap().residual_mol_mol > 0.02);
}

#[test]
fn explicit_scales_survive_the_trial_and_an_inner_linear_failure_is_diagnostic_only() {
    let mut app = case(false);
    let plan = explicit(&app, false);
    select(&mut app, plan);
    let b = basis();
    let h = host(&app, &b);
    let mut task = configured(&app);
    task.edit(|s| {
        s.added_scales = Some(AddedScales {
            parameter: 3.0,
            composition_row_mol_s: 7.0,
        })
    });
    let mut session = TrialSession::default();
    let c = run_trial(&mut session, &task, h).outcome().unwrap();
    assert_eq!(c.target().scaled_residual, c.target().residual_mol_s / 7.0);
    task.edit(|s| s.added_scales.as_mut().unwrap().parameter = 1e-30);
    let failure = run_trial(&mut session, &task, h).outcome().unwrap_err();
    let TrialFailure::Equation(e) = failure else {
        panic!("{failure:?}")
    };
    assert!(matches!(
        e.kind,
        EquationFailureKind::LinearSingular | EquationFailureKind::IllConditioned
    ));
    assert_eq!(e.costs.full_jacobian_evaluations, 1);
    assert!(e.evidence.verified_target.is_none());
}

mod adoption;
mod lifecycle;
mod qualification;
