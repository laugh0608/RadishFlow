use super::*;
use std::{sync::mpsc, time::Duration};

#[test]
fn cancellation_interrupts_a_live_solver_and_retains_the_slot_until_joined() {
    let app = case(false);
    let before = app.workspace.clone();
    let b = basis();
    let h = host(&app, &b);
    let t = configured(&app);
    let mut s = TrialSession::default();
    let job = advance(&mut s, &t, h, TrialPhase::Solve);
    let step = job.step().clone();
    let (seen, ready) = mpsc::sync_channel(0);
    let (release, wait) = mpsc::sync_channel(0);
    let mut reached = false;
    let worker = job
        .spawn(provider(ID), move |p| {
            assert!(!reached, "a cancelled job must not deliver more progress");
            if p.stage == EquationStage::IntervalEvaluation {
                reached = true;
                seen.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        })
        .unwrap_or_else(|_| panic!("spawn"));
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(s.cancel(step.run_id()));
    assert!(!s.cancel(step.run_id()));
    assert!(s.cancelling());
    let retry = t.preflight(h).into_checked().unwrap();
    assert!(matches!(
        s.start(&t, h, retry),
        Err(Issue {
            reason: Reason::Busy,
            ..
        })
    ));
    release.send(()).unwrap();
    let done = worker.join();
    assert!(matches!(done.reply, Reply::Cancelled));
    assert_eq!(s.pending(), Some(&step));
    assert!(matches!(s.collect(&t, h, done), Ok(Collection::Discarded)));
    assert!(s.pending().is_none());
    assert!(s.review(&t, h).unwrap().is_none());
    assert!(run_trial(&mut s, &t, h).outcome().is_ok());
    assert_eq!(app.workspace, before);
}

#[test]
fn queued_success_failure_and_dispatch_errors_are_discarded_on_cancel_in_all_phases() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let mut t = configured(&app);
    let mut s = TrialSession::default();
    for phase in [
        TrialPhase::Load,
        TrialPhase::Solve,
        TrialPhase::VerifyPackage,
    ] {
        for target in [0.35, 0.45] {
            t.edit(|v| v.target = CompositionInput::MolPerMol(target));
            let job = advance(&mut s, &t, h, phase);
            let id = job.step().run_id().clone();
            let done = execute(job);
            assert!(s.cancel(&id));
            assert!(matches!(s.collect(&t, h, done), Ok(Collection::Discarded)));
            assert!(s.review(&t, h).unwrap().is_none());
        }
        let job = advance(&mut s, &t, h, phase);
        let step = job.step().clone();
        let done = job.reject("dispatch failed".into());
        assert!(s.cancel(step.run_id()));
        assert!(matches!(s.collect(&t, h, done), Ok(Collection::Discarded)));
        assert!(!s.cancelling() && s.pending().is_none());
    }
}

#[test]
fn stale_stage_or_foreign_attempt_cannot_settle_or_cancel_another_worker() {
    // Only internal fault injection can present the same step twice.
    let duplicate = |step| TrialCompletion {
        step,
        reply: Reply::Failure(TrialFailure::Worker("old worker".into())),
    };
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let task = configured(&app);
    let mut s = TrialSession::default();
    let mut other = TrialSession::default();
    let foreign = advance(&mut other, &task, h, TrialPhase::VerifyPackage);
    let job = start(&mut s, &task, h);
    let load = job.step().clone();
    let solve = next(&mut s, &task, h, execute(job));
    assert!(!s.cancel(foreign.step().run_id()));
    for late in [execute(foreign), duplicate(load.clone())] {
        assert!(matches!(
            s.collect(&task, h, late),
            Ok(Collection::Discarded)
        ));
        assert_eq!(s.pending(), Some(solve.step()));
    }
    let verify = next(&mut s, &task, h, execute(solve));
    settle(&mut s, &task, h, execute(verify)).outcome().unwrap();
    assert!(!s.cancel(load.run_id()));
    assert!(matches!(
        s.collect(&task, h, duplicate(load)),
        Ok(Collection::Discarded)
    ));
    assert!(s.review(&task, h).unwrap().unwrap().outcome().is_ok());
}

#[test]
fn worker_failure_clears_the_previous_candidate_and_can_retry() {
    let app = case(false);
    let b = basis();
    let h = host(&app, &b);
    let task = configured(&app);
    let mut s = TrialSession::default();
    let previous = run_trial(&mut s, &task, h).step().run_id().clone();
    let job = advance(&mut s, &task, h, TrialPhase::Solve);
    let step = job.step().clone();
    assert_ne!(step.run_id(), &previous);
    let worker = job
        .spawn(provider(ID), |_| panic!("injected worker panic"))
        .unwrap_or_else(|_| panic!("spawn"));
    let failure = settle(&mut s, &task, h, worker.join());
    assert!(matches!(failure.outcome(), Err(TrialFailure::Worker(_))));
    assert!(run_trial(&mut s, &task, h).outcome().is_ok());
}

#[test]
fn closing_the_owner_revokes_a_scheduled_job_before_it_can_execute() {
    let app = case(false);
    let b = basis();
    let t = configured(&app);
    let job = advance(
        &mut TrialSession::default(),
        &t,
        host(&app, &b),
        TrialPhase::Solve,
    );
    let done = job.execute(&provider(ID), |_| panic!("detached execution"));
    assert!(matches!(done.reply, Reply::Cancelled));
}
