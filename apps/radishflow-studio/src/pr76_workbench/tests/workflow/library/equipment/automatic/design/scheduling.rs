use super::*;
use crate::design_specifications::heater::trial::{TrialError, TrialPhase};
use rf_app::FlowRunId;

#[test]
fn both_cross_targets_replay_the_adopted_watts_including_the_downstream_flash() {
    let (mut c, heater) = trials::full_train();
    let first = check_duty(&c, &heater, 35_000.);
    let (_, low) =
        c.w.heater_task_from_result(&first, product(&c, &heater))
            .unwrap();
    change_duty(&mut c, &heater, "40 kW");
    c.settle();
    let second = check_duty(&c, &heater, 40_000.);
    let (_, high) =
        c.w.heater_task_from_result(&second, product(&c, &heater))
            .unwrap();
    for (target, expected) in [(low, 35_000.), (high, 40_000.)] {
        let mut task = manual(&c, &heater).unwrap();
        task.edit(|s| s.replace(Target, &format!("{target} K")));
        let trial = start(&mut c, &task);
        let duty = adopt(&mut c, &task, &trial);
        assert!((duty - expected).abs() <= 1e-6);
        let run = forward(&mut c, &trial);
        c.settle();
        check_duty(&c, &heater, duty);
        assert_eq!(c.view.result.as_ref().unwrap().readings.steps.len(), 4);
        let mut review = c.w.heater_forward_review(&run).unwrap();
        assert_eq!(review.target_k, target);
        assert_eq!(review.met(), Some(true));
        assert_eq!(review.fingerprint, files::PAYLOAD_FINGERPRINT);
        // Damage only the detached report. A missing balance is not a miss,
        // and neither change can alter the formal result held by the host.
        review.evidence.as_mut().unwrap().temperature_k = target + 0.00011;
        assert_eq!(review.met(), Some(false));
        review.evidence = Err(crate::design_specifications::heater::trial::EvidenceError::Product);
        assert_eq!(review.met(), None);
        assert_eq!(c.w.heater_forward_review(&run).unwrap().met(), Some(true));
    }
}

#[test]
fn ordinary_auto_result_cannot_stand_in_for_an_explicit_run() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let checked = task.preflight(&c.w).into_checked().unwrap();
    c.ok(ResumeAuto);
    assert!(c.w.start_heater_trial(&task, checked).is_err());
    assert_eq!(c.view.controls.mode, RunMode::Auto);
    c.settle();
    let trial = start(&mut c, &task);
    let duty = adopt(&mut c, &task, &trial);
    let run = forward(&mut c, &trial);
    cancel_queued(&mut c);
    c.finish(Outcome::Cancelled);
    c.ok(ResumeAuto);
    let automatic = c.w.session.pending().unwrap().clone();
    c.settle();
    check_duty(&c, &heater, duty);
    assert!(c.w.heater_forward_review(&run).is_none());
    assert!(c.w.heater_forward_review(&automatic).is_none());
    assert!(c.w.start_heater_forward(&trial).is_err());
    c.ok(PauseAuto);
    let fresh = forward(&mut c, &trial);
    assert_ne!(fresh, run);
    c.settle();
    assert_eq!(c.w.heater_forward_review(&fresh).unwrap().met(), Some(true));
}

#[test]
fn a_draft_or_reconnect_also_revokes_a_queued_explicit_verification() {
    for reconnect in [true, false] {
        let (mut c, feed, heater, _) = paused_train();
        let task = manual(&c, &heater).unwrap();
        let trial = start(&mut c, &task);
        adopt(&mut c, &task, &trial);
        let id = forward(&mut c, &trial);
        c.finish(Outcome::Accepted);
        wait_for_worker(&c, Phase::Verifying);
        if reconnect {
            c.reattach();
        } else {
            c.set_cell(&feed, FeedTarget::Temperature, "1e-");
            c.ok(DiscardDraft {
                draft_id: c.draft(Feed).draft_id.clone(),
            });
        }
        assert_eq!(c.view.controls.phase, Phase::Draining);
        c.finish(Outcome::Cancelled);
        assert!(c.w.heater_forward_review(&id).is_none());
        assert!(c.w.start_heater_forward(&trial).is_err());
        assert!(c.view.result.is_none());
    }
}

fn start(c: &mut Client, task: &HeaterTask) -> FlowRunId {
    let ready = task.preflight(&c.w).into_checked().unwrap();
    let id = c.w.start_heater_trial(task, ready).unwrap();
    c.ok(GetSnapshot);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(c.view.controls.phase, Phase::Solving);
    assert!(!c.view.controls.can_resume);
    assert!(c.view.controls.run_id.is_some());
    assert!(c.w.heater_candidate(task, &id).is_none());
    id
}

fn adopt(c: &mut Client, task: &HeaterTask, trial: &FlowRunId) -> f64 {
    c.finish(Outcome::Accepted);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    let preview = c.w.preview_heater(task, trial).unwrap();
    let diff = c.w.adopt_heater(task, &preview).unwrap();
    c.ok(GetSnapshot);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    assert!(c.w.poll().is_none());
    assert!(c.w.heater_forward_review(trial).is_none());
    diff.after_w
}

fn forward(c: &mut Client, trial: &FlowRunId) -> FlowRunId {
    let id = c.w.start_heater_forward(trial).unwrap();
    assert_ne!(&id, trial);
    c.ok(GetSnapshot);
    assert!(c.view.result.is_none());
    assert_eq!(c.view.controls.phase, Phase::Solving);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.w.heater_forward_review(&id).is_none());
    assert!(c.w.start_heater_forward(trial).is_err());
    id
}

fn cancel_queued(c: &mut Client) {
    wait_for_worker(c, c.view.controls.phase);
    let run_id = c.view.controls.run_id.clone().unwrap();
    c.ok(CancelRun {
        run_id: run_id.clone(),
    });
    assert_eq!(c.view.controls.phase, Phase::Draining);
    assert!(!c.view.controls.can_resume && c.view.controls.run_id.is_none());
    c.reject(CancelRun { run_id });
    c.reject(ResumeAuto);
}

#[test]
fn auto_pauses_for_trial_and_only_explicit_forward_reads_a_new_official_result() {
    for same in [false, true] {
        let (mut c, _, heater, _) = paused_train();
        if same {
            change_duty(&mut c, &heater, "0 W");
        }
        c.ok(ResumeAuto);
        c.settle();
        let old = check_duty(&c, &heater, if same { 0. } else { 35_000. });
        let old_id = c.w.session.state().result_id.unwrap();
        let (mut task, _) =
            c.w.heater_task_from_result(&old, product(&c, &heater))
                .unwrap();
        configure(&mut task);
        if same {
            task.edit(|s| s.replace(Target, "330 K"));
        }
        let second = task.preflight(&c.w).into_checked().unwrap();
        let trial = start(&mut c, &task);
        let trial_token = c.view.controls.run_id.clone().unwrap();
        assert!(c.w.start_heater_trial(&task, second).is_err());
        assert!(c.w.start_heater_forward(&trial).is_err());
        c.reject(ResumeAuto);
        assert_eq!(c.view.result.as_ref().unwrap().result_id, old);
        let duty = adopt(&mut c, &task, &trial);
        assert_eq!(c.w.session.state().result_id, same.then_some(old_id));
        drop(task);
        let id = forward(&mut c, &trial);
        c.reject(CancelRun {
            run_id: trial_token,
        });
        c.finish(Outcome::Accepted);
        assert_eq!(c.view.controls.phase, Phase::Verifying);
        assert!(c.view.result.is_none() && c.w.heater_forward_review(&id).is_none());
        c.finish(Outcome::Accepted);
        let new = check_duty(&c, &heater, duty);
        assert_ne!(new, old);
        let review = c.w.heater_forward_review(&id).unwrap();
        assert_eq!(review.trial, trial);
        assert_eq!(review.run, id);
        assert_eq!(review.product, product(&c, &heater));
        assert_eq!(review.target_k, if same { 330. } else { 357. });
        assert_eq!(review.duty_w, duty);
        assert_eq!(Some(review.result), c.w.session.state().result_id);
        assert_ne!(review.result, old_id);
        assert_eq!(review.met(), Some(true));
        let evidence = review.evidence.unwrap();
        let streams = &c.view.result.as_ref().unwrap().readings.streams;
        let actual = streams
            .iter()
            .find(|s| s.id == review.product.stream.as_str())
            .unwrap();
        assert_eq!(actual.temperature_k, evidence.temperature_k);
        assert_eq!(evidence.duty_w, duty);
        assert!(evidence.max_component_residual_mol_s <= 1e-10);
        assert!(evidence.max_energy_residual_w <= 1e-6);
        assert!(evidence.max_scaled_residual <= 1e-10);
        assert!(c.w.start_heater_forward(&trial).is_err());
        assert_eq!(c.view.controls.mode, RunMode::Paused);
        c.ok(ResumeAuto);
        assert_eq!(c.view.controls.mode, RunMode::Auto);
        assert_eq!(c.view.controls.phase, Phase::Idle);
        assert_eq!(check_duty(&c, &heater, duty), new);
        c.ok(PauseAuto);
        change_duty(&mut c, &heater, "40 kW");
        c.back();
        assert!(c.w.heater_forward_review(&id).is_none());
        assert!(c.w.start_heater_forward(&trial).is_err());
    }
}

#[test]
fn cancelling_queued_success_or_failure_holds_the_slot_until_join() {
    let (mut c, _, heater, _) = paused_train();
    let mut task = manual(&c, &heater).unwrap();
    for upper in ["50 kW", "1 W"] {
        task.edit(|s| s.replace(Upper, upper));
        let again = task.preflight(&c.w).into_checked().unwrap();
        let id = start(&mut c, &task);
        cancel_queued(&mut c);
        assert!(c.w.start_heater_trial(&task, again).is_err());
        c.finish(Outcome::Cancelled);
        assert!(c.view.controls.can_resume && c.view.result.is_none());
        assert!(c.w.heater_candidate(&task, &id).is_none());
        assert!(c.w.heater_trial_error(&task, &id).is_none());
    }
    let failed = start(&mut c, &task);
    c.finish(Outcome::Rejected);
    assert!(matches!(
        c.w.heater_trial_error(&task, &failed),
        Some(TrialError::OutsideBounds { .. })
    ));
    assert!(c.view.issue.is_none() && c.view.result.is_none());
    task.edit(|s| s.replace(Upper, "50 kW"));
    assert!(c.w.heater_trial_error(&task, &failed).is_none());
    let trial = start(&mut c, &task);
    let watts = adopt(&mut c, &task, &trial);
    for verify in [false, true] {
        let id = forward(&mut c, &trial);
        if verify {
            c.finish(Outcome::Accepted);
        }
        cancel_queued(&mut c);
        assert!(c.w.start_heater_forward(&trial).is_err());
        c.finish(Outcome::Cancelled);
        assert!(c.w.heater_forward_review(&id).is_none());
        assert!(c.view.result.is_none() && c.view.controls.can_resume);
    }
    let id = forward(&mut c, &trial);
    c.settle();
    check_duty(&c, &heater, watts);
    assert_eq!(c.w.heater_forward_review(&id).unwrap().met(), Some(true));
}

#[test]
fn draft_revert_task_drop_and_departure_invalidate_even_finished_trials() {
    let (mut c, feed, heater, _) = paused_train();
    for case in 0..5 {
        let mut task = manual(&c, &heater).unwrap();
        let id = start(&mut c, &task);
        wait_for_worker(&c, Phase::Solving);
        match case {
            0 => {
                task.edit(|s| s.replace(Target, "358 K"));
                task.edit(|s| s.replace(Target, "357 K"));
            }
            1 => drop(task),
            2 => {
                c.set_cell(&feed, FeedTarget::Temperature, "1e-");
                c.ok(DiscardDraft {
                    draft_id: c.draft(Feed).draft_id.clone(),
                });
            }
            3 => c.reattach(),
            _ => {
                c.close();
            }
        }
        c.finish(Outcome::Cancelled);
        assert!(c.w.project.as_ref().unwrap().heater.candidate.is_none());
        assert!(c.w.start_heater_forward(&id).is_err());
        assert!(c.view.issue.is_none() && c.view.result.is_none());
    }
}

#[test]
fn package_failure_keeps_its_first_phase_and_leaves_the_formal_result_intact() {
    let (mut c, _, heater, _) = paused_train();
    c.ok(ResumeAuto);
    c.settle();
    let formal = check_duty(&c, &heater, 35_000.);
    let task = manual(&c, &heater).unwrap();
    let path =
        c.w.project
            .as_ref()
            .unwrap()
            .binding
            .as_ref()
            .unwrap()
            .package()
            .files()
            .manifest
            .clone();
    let bytes = fs::read(&path).unwrap();
    let prior = start(&mut c, &task);
    c.finish(Outcome::Accepted);
    assert!(c.w.heater_candidate(&task, &prior).is_some());
    fs::write(&path, b"{}").unwrap();
    let failed = start(&mut c, &task);
    c.finish(Outcome::Rejected);
    fs::write(path, bytes).unwrap();
    assert!(matches!(
        c.w.heater_trial_error(&task, &failed),
        Some(TrialError::Package {
            phase: TrialPhase::Load,
            ..
        })
    ));
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    assert_eq!(check_duty(&c, &heater, 35_000.), formal);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
}

#[test]
fn replacement_after_background_verification_blocks_trial_and_formal_publication() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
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
    for path in [&files.manifest, &files.payload] {
        let id = start(&mut c, &task);
        wait_for_worker(&c, Phase::Solving);
        let bytes = fs::read(path).unwrap();
        fs::write(path, b"{}").unwrap();
        c.finish(Outcome::Rejected);
        fs::write(path, bytes).unwrap();
        assert!(matches!(
            c.w.heater_trial_error(&task, &id),
            Some(TrialError::Package {
                phase: TrialPhase::Verify,
                ..
            })
        ));
        assert!(c.w.heater_candidate(&task, &id).is_none());
    }
    let trial = start(&mut c, &task);
    adopt(&mut c, &task, &trial);
    let id = forward(&mut c, &trial);
    c.finish(Outcome::Accepted);
    wait_for_worker(&c, Phase::Verifying);
    fs::write(files.payload, b"{}").unwrap();
    c.finish(Outcome::Rejected);
    assert!(c.w.heater_forward_review(&id).is_none());
    assert!(c.view.result.is_none());
    assert!(c.w.project.as_ref().unwrap().binding.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
}
