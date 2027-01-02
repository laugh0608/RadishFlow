use super::*;
use crate::design_specifications::heater::vapor::VaporStage;

fn start(c: &mut Client, task: &VaporTask) -> FlowRunId {
    let ready = task.preflight(&c.w).into_checked().unwrap();
    let id = c.w.start_vapor_trial(task, ready).unwrap();
    c.ok(GetSnapshot);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(c.view.controls.phase, Phase::Solving);
    assert!(!c.view.controls.can_resume);
    assert!(c.w.vapor_trial_progress(task, &id).is_some());
    assert!(c.w.vapor_candidate(task, &id).is_none());
    id
}

// Keep the unmodified formal result visible while the host defers receipt.
pub(super) fn queued(c: &Client) {
    let until = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn cancel(c: &mut Client) -> String {
    let run_id = c.view.controls.run_id.clone().unwrap();
    c.ok(CancelRun {
        run_id: run_id.clone(),
    });
    assert_eq!(c.view.controls.phase, Phase::Draining);
    assert!(c.view.controls.run_id.is_none());
    c.reject(CancelRun {
        run_id: run_id.clone(),
    });
    c.reject(ResumeAuto);
    run_id
}

#[test]
fn exclusive_trial_publishes_only_after_receipt_then_requires_an_explicit_forward() {
    let (mut c, task) = example();
    let old = c.view.result.clone();
    assert!(old.is_some());
    let history = c.view.controls.history_id.clone();
    let heater = task.settings().heater.as_str();
    let temperature = manual(&c, heater).unwrap();
    let temp = temperature.preflight(&c.w).into_checked().unwrap();
    let another = task.preflight(&c.w).into_checked().unwrap();
    let first = start(&mut c, &task);
    assert!(c.w.start_heater_trial(&temperature, temp).is_err());
    assert!(c.w.start_vapor_trial(&task, another).is_err());
    assert!(c.w.heater_candidate(&temperature, &first).is_none());
    queued(&c);
    let progress = c.w.vapor_trial_progress(&task, &first).unwrap();
    let VaporStage::VerifyReplay { duty_w } = progress.stage else {
        panic!("{progress:?}")
    };
    assert!(c.w.vapor_candidate(&task, &first).is_none());
    c.finish(Outcome::Accepted);
    assert!(c.w.vapor_trial_progress(&task, &first).is_none());
    assert_eq!(c.view.result, old);
    assert_eq!(c.view.controls.history_id, history);
    let candidate = c.w.vapor_candidate(&task, &first).unwrap();
    assert_eq!(candidate.duty_w(), duty_w);
    assert_eq!(progress.completed, candidate.search.samples.len());
    assert_eq!(progress.last, Some(candidate.search.root));
    let preview = c.w.preview_vapor(&task, &first).unwrap();
    let changed = c.w.adopt_vapor(&task, &preview).unwrap();
    assert_eq!(changed.after_w, duty_w);
    c.ok(GetSnapshot);
    assert!(c.view.result.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    for verify in [false, true] {
        let id = c.w.start_heater_forward(&first).unwrap();
        c.ok(GetSnapshot);
        if verify {
            c.finish(Outcome::Accepted);
        }
        queued(&c);
        cancel(&mut c);
        c.finish(Outcome::Cancelled);
        assert!(c.w.vapor_forward_review(&id).is_none());
        assert!(c.view.result.is_none());
    }
    let id = c.w.start_heater_forward(&first).unwrap();
    c.ok(GetSnapshot);
    c.settle();
    let review = c.w.vapor_forward_review(&id).unwrap();
    assert_eq!(review.trial, first);
    assert_eq!(review.met(), Some(true));
    assert_eq!(review.duty_w, duty_w);
    assert!(c.w.heater_forward_review(&id).is_none());
    c.ok(ResumeAuto);
    assert_eq!(c.view.controls.mode, RunMode::Auto);
}

#[test]
fn cancellation_suppresses_early_and_queued_success_or_failure_and_allows_retry_after_join() {
    let (mut c, mut task) = example();
    let old = c.view.result.clone();
    let mut previous = None;
    for target in [5., 5., 6.] {
        task.edit(|s| s.target_mol_s = Some(target));
        let ready = task.preflight(&c.w).into_checked().unwrap();
        let id = start(&mut c, &task);
        if let Some(run_id) = previous {
            c.reject(CancelRun { run_id });
            queued(&c);
        }
        previous = Some(cancel(&mut c));
        assert!(c.w.vapor_trial_progress(&task, &id).is_none());
        assert!(c.w.start_vapor_trial(&task, ready).is_err());
        c.finish(Outcome::Cancelled);
        assert!(c.w.vapor_trial_error(&task, &id).is_none());
        assert!(c.w.vapor_candidate(&task, &id).is_none());
        assert_eq!(c.view.result, old);
        assert!(c.view.issue.is_none() && c.view.controls.can_resume);
    }
    task.edit(|s| s.target_mol_s = Some(5.));
    let id = start(&mut c, &task);
    c.finish(Outcome::Accepted);
    assert!(c.w.vapor_candidate(&task, &id).is_some());
}

#[test]
fn edited_dropped_reconnected_and_departing_tasks_cannot_deliver_queued_trials() {
    for action in 0..5 {
        let (mut c, mut task) = example();
        let id = start(&mut c, &task);
        queued(&c);
        match action {
            0 => {
                task.edit(|s| s.target_mol_s = Some(5.01));
                task.edit(|s| s.target_mol_s = Some(5.));
                assert!(c.w.vapor_trial_progress(&task, &id).is_none());
            }
            1 => drop(task),
            2 => c.reattach(),
            3 => {
                let feed = c
                    .view
                    .graph
                    .as_ref()
                    .unwrap()
                    .units
                    .iter()
                    .find(|u| u.kind == "feed")
                    .unwrap()
                    .id
                    .clone();
                c.set_cell(&feed, FeedTarget::Temperature, "1e-");
                c.ok(DiscardDraft {
                    draft_id: c.draft(Feed).draft_id.clone(),
                });
                assert!(c.w.vapor_trial_progress(&task, &id).is_none());
            }
            _ => {
                c.close();
            }
        }
        c.finish(Outcome::Cancelled);
        assert!(c.w.start_heater_forward(&id).is_err());
        assert!(c.view.issue.is_none());
    }
}

#[test]
fn an_active_temperature_preview_cannot_be_displaced_by_a_vapor_trial() {
    let (mut c, task) = example();
    let ready = || task.preflight(&c.w).into_checked().unwrap();
    let (blocking, background) = (ready(), ready());
    let id = task.settings().heater.to_string();
    let action = |c: &Client| {
        c.view
            .controls
            .heater_design
            .as_ref()
            .unwrap()
            .action_id
            .clone()
    };
    let step = |c: &Client, step| {
        HeaterDesign(HeaterOperation::Step {
            action_id: action(c),
            step,
        })
    };
    c.ok(HeaterDesign(HeaterOperation::Open {
        unit_id: id,
        reading: None,
    }));
    c.ok(HeaterDesign(HeaterOperation::Check {
        action_id: action(&c),
        fields: HeaterFields {
            target: "357 K".into(),
            lower: "0 W".into(),
            upper: "50 kW".into(),
        },
    }));
    c.ok(step(&c, HeaterStep::Trial));
    c.finish(Outcome::Accepted);
    c.ok(step(&c, HeaterStep::Preview));
    assert!(matches!(
        task.preflight(&c.w).into_checked(),
        Err(VaporIssue::Heater(HeaterIssue::PendingReview))
    ));
    assert!(matches!(
        c.w.start_vapor_trial(&task, background),
        Err(HeaterActionError::Ineligible(HeaterIssue::PendingReview))
    ));
    assert!(matches!(
        c.w.run_vapor_trial(&task, blocking, |_, _| panic!("blocked before compute")),
        Err(VaporError::Ineligible(HeaterIssue::PendingReview))
    ));
    c.ok(step(&c, HeaterStep::Adopt));
    assert_eq!(
        c.view.controls.heater_design.as_ref().unwrap().stage,
        HeaterStage::Adopted
    );
}

#[test]
fn queued_package_drift_replaces_numeric_results_but_preserves_the_first_package_failure() {
    let (mut c, mut task) = example();
    let old = c.view.result.clone();
    let files =
        c.w.project
            .as_ref()
            .unwrap()
            .binding
            .as_ref()
            .unwrap()
            .package()
            .files()
            .clone();
    for (path, stage, target) in [
        (&files.manifest, VaporStage::Load, 5.),
        (&files.payload, VaporStage::Receive, 5.),
        (&files.manifest, VaporStage::Receive, 6.),
    ] {
        let bytes = fs::read(path).unwrap();
        task.edit(|s| s.target_mol_s = Some(target));
        if stage == VaporStage::Load {
            fs::write(path, b"{}").unwrap();
        }
        let id = start(&mut c, &task);
        queued(&c);
        if stage == VaporStage::Receive {
            fs::write(path, b"{}").unwrap();
        }
        let d = c.finish(Outcome::Rejected).unwrap();
        fs::write(path, bytes).unwrap();
        let Some((actual, VaporError::Package(source))) = c.w.vapor_trial_error(&task, &id) else {
            panic!("{d:?}")
        };
        assert_eq!(actual, stage);
        assert_eq!(d.code, source.code);
        assert!(c.w.vapor_candidate(&task, &id).is_none());
        assert_eq!(c.view.result, old);
        assert!(c.view.issue.is_none());
    }
}

#[test]
fn failed_search_keeps_the_probe_trace_and_target_locations_only_for_the_issuing_draft() {
    let (mut c, mut task) = example();
    let old = c.view.result.clone();
    let other =
        c.w.vapor_task(
            task.settings().heater.clone(),
            task.settings().flash.clone(),
        )
        .unwrap();
    let temperature = manual(&c, task.settings().heater.as_str()).unwrap();
    let mut prior = None;
    for (bounds, target, suffix) in [
        ((35000., 40000.), 6., "no_bracket"),
        ((35000., 40000.), 10., "flow"),
        ((35000., 180000.), 5., "phase"),
        ((-1000000., 35000.), 5., "inner"),
    ] {
        task.edit(|s| {
            s.target_mol_s = Some(target);
            s.bounds_w = Some(bounds);
        });
        let id = start(&mut c, &task);
        assert!(c.w.vapor_trial_progress(&other, &id).is_none());
        if let Some(last) = &prior {
            assert!(c.w.vapor_trial_progress(&task, last).is_none());
        }
        let d = c.finish(Outcome::Rejected).unwrap();
        let Some((stage, VaporError::Search(failed))) = c.w.vapor_trial_error(&task, &id) else {
            panic!("{d:?}")
        };
        assert!(d.unit_ids.contains(&task.settings().heater.to_string()));
        assert!(d.unit_ids.contains(&task.settings().flash.to_string()));
        assert!(d.stream_ids.len() >= 2);
        assert!(c.w.vapor_trial_error(&other, &id).is_none());
        assert!(c.w.heater_trial_error(&temperature, &id).is_none());
        assert!(c.w.vapor_candidate(&task, &id).is_none());
        assert_eq!(c.view.result, old);
        assert!(c.view.issue.is_none());
        match &failed.reason {
            Stop::NoBracket => {
                assert_eq!(stage, VaporStage::Search);
                assert_eq!(failed.samples.len(), 9);
                assert_eq!(suffix, "no_bracket");
            }
            Stop::Evaluation { input, error } => {
                assert_eq!(stage, VaporStage::Probe { duty_w: *input });
                assert!(d.message.contains(&format!("{input} W")));
                match error {
                    VaporProbeError::Inner(inner) => {
                        assert_eq!(suffix, "inner");
                        assert!(matches!(**inner, TrialError::Solve { .. }));
                    }
                    VaporProbeError::TargetOutsideFlow { .. } => assert_eq!(suffix, "flow"),
                    VaporProbeError::NotTwoPhase => {
                        assert_eq!(suffix, "phase");
                        assert!(failed.samples.len() > 1);
                    }
                    _ => panic!("{error:?}"),
                }
            }
            _ => panic!("{failed:?}"),
        }
        if suffix != "inner" {
            assert_eq!(d.code, format!("studio.pr76.vapor_{suffix}"));
        }
        prior = Some(id);
    }
    task.edit(|s| s.target_mol_s = Some(4.99));
    assert!(c.w.vapor_trial_error(&task, &prior.unwrap()).is_none());
}
