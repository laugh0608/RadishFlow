//! Serialized v1 requests, real workers and reconstructed desktop deltas.
mod acceptance;

use super::*;
use HeaterStage as Stage;
use HeaterStep::*;

fn view(c: &Client) -> &VaporDesignView {
    assert!(c.view.controls.heater_design.is_none());
    c.view.controls.vapor_design.as_deref().unwrap()
}

fn open(task: &VaporTask, reading: Option<HeaterReading>) -> Command {
    VaporDesign(HeaterOperation::Open {
        unit_id: task.settings().flash.to_string(),
        reading,
    })
}

fn check(c: &mut Client, target: &str, upper: &str) {
    c.ok(VaporDesign(HeaterOperation::Check {
        action_id: view(c).action_id.clone(),
        fields: HeaterFields {
            target: target.into(),
            lower: "35 kW".into(),
            upper: upper.into(),
        },
    }));
}

fn step(c: &Client, step: HeaterStep) -> Command {
    VaporDesign(HeaterOperation::Step {
        action_id: view(c).action_id.clone(),
        step,
    })
}

fn ready(c: &mut Client, task: &VaporTask) {
    c.ok(open(task, None));
    check(c, "5 mol/s", "40000");
    assert_eq!(view(c).stage, Stage::Ready);
}

fn cancel(c: &mut Client) {
    let run_id = c.view.controls.run_id.clone().unwrap();
    c.ok(CancelRun { run_id });
    assert_eq!(c.view.controls.phase, Phase::Draining);
    assert!(view(c).progress.is_none() && c.w.poll_vapor_progress().is_none());
    c.reject(step(c, Trial));
}

#[test]
fn actual_vapor_reading_units_one_shot_preview_and_independent_forward() {
    let (mut c, task) = example();
    let before = c.view.clone();
    let heater = task.settings().heater.to_string();
    let result = check_duty(&c, &heater, 35000.);
    let flash = task.settings().flash.as_str();
    let stream = c.bound(flash, "vapor").unwrap().to_owned();
    let liquid = c.bound(flash, "liquid").unwrap().to_owned();
    let from = |result_id, stream_id| {
        open(
            &task,
            Some(HeaterReading {
                result_id,
                stream_id,
            }),
        )
    };
    c.reject(from(result.clone(), liquid));
    c.reject(from("old".into(), stream.clone()));
    let temp = manual(&c, &heater).unwrap();
    let checked = temp.preflight(&c.w).into_checked().unwrap();
    c.ok(from(result.clone(), stream));
    assert!(view(&c).fields.target.is_empty());
    assert_eq!(view(&c).heater_id, heater);
    assert_eq!(view(&c).observed_result_id.as_ref(), Some(&result));
    assert_eq!(
        format!("{:.6}", view(&c).observed_mol_s.unwrap()),
        "4.878461"
    );
    for (target, high) in [
        ("5 K", "40 kW"),
        ("5", "35 kW"),
        ("0", "40 kW"),
        ("1e-", "40 kW"),
    ] {
        check(&mut c, target, high);
        assert_eq!(view(&c).stage, Stage::Draft);
        assert!(view(&c).message.is_some());
        c.reject(step(&c, Trial));
    }
    check(&mut c, "18 kmol/h", "40 kW");
    let spec = view(&c).check.as_ref().unwrap();
    assert_eq!(
        (spec.target_mol_s, spec.lower_w, spec.upper_w),
        (5., 35000., 40000.)
    );
    let launch = step(&c, Trial);
    c.ok(launch.clone());
    c.reject(launch);
    assert_eq!(c.view.result, before.result);
    c.finish(Outcome::Accepted);
    let trial = view(&c).trial.clone().unwrap();
    assert!((trial.duty_w - 38160.353089).abs() < 0.001);
    assert!(trial.evidence.residual_mol_s.abs() <= FLOW_TOLERANCE_MOL_S);
    assert!(trial.search_residual_mol_s.abs() <= FLOW_TOLERANCE_MOL_S);
    assert!((9..=73).contains(&trial.samples));
    c.ok(step(&c, Preview));
    assert_eq!(before.graph, c.view.graph);
    let old = step(&c, Adopt);
    for key in ["dutyW", "path", "runId"] {
        let mut wire = serde_json::to_value(&old).unwrap();
        assert_eq!(wire["command"], "vapor_design");
        wire["payload"][key] = serde_json::json!(1);
        assert!(serde_json::from_value::<Command>(wire).is_err());
    }
    c.ok(step(&c, Dismiss));
    c.ok(step(&c, Preview));
    c.reject(old);
    c.reject(HeaterDesign(HeaterOperation::Step {
        action_id: view(&c).action_id.clone(),
        step: Adopt,
    }));
    assert!(matches!(
        c.w.run_heater_trial(&temp, checked, |_, _| panic!("cannot run")),
        Err(TrialError::Ineligible(HeaterIssue::PendingReview))
    ));
    let adopt = step(&c, Adopt);
    c.ok(adopt.clone());
    c.reject(adopt);
    assert_eq!(view(&c).stage, Stage::Adopted);
    assert!(c.view.result.is_none() && c.w.worker.is_none());
    c.ok(step(&c, Forward));
    c.finish(Outcome::Accepted);
    assert!(view(&c).forward.is_none());
    cancel(&mut c);
    c.finish(Outcome::Cancelled);
    assert_eq!(view(&c).stage, Stage::Adopted);
    c.ok(step(&c, Forward));
    c.settle();
    let verdict = view(&c).forward.as_ref().unwrap();
    assert_eq!(verdict.met, Some(true));
    assert_eq!(verdict.result_id, check_duty(&c, &heater, trial.duty_w));
    assert_ne!(verdict.result_id, result);
    c.ok(step(&c, Close));
    c.back();
    assert_eq!(c.view.graph, before.graph);
}

#[test]
fn progress_has_no_authority_and_cancel_or_detach_revokes_queued_receipts() {
    let (mut c, task) = example();
    let prior = c.view.result.clone();
    ready(&mut c, &task);
    c.ok(step(&c, Trial));
    assert_eq!(c.view.controls.phase, Phase::Solving);
    assert_eq!(c.view.result, prior);
    assert!(prior.is_some() && c.view.issue.is_none());
    background::queued(&c);
    assert!(c.w.poll_vapor_progress().is_none());
    let release = c.w.worker.as_mut().unwrap().hold_trial_receipt();
    let grant = view(&c).action_id.clone();
    let reply = c.w.poll_vapor_progress().unwrap();
    assert!(reply.request_id.is_none());
    c.accept(reply, Outcome::Accepted);
    assert_eq!(view(&c).action_id, grant);
    let p = view(&c).progress.as_ref().unwrap();
    assert!(matches!(p.stage, VaporCheckpoint::VerifyReplay { .. }));
    assert!(p.last.is_some() && p.completed > 0);
    assert!(view(&c).trial.is_none() && c.w.poll_vapor_progress().is_none());
    c.reject(step(&c, Preview));
    cancel(&mut c);
    assert!(c.view.controls.draining_trial);
    release.send(()).unwrap();
    c.finish(Outcome::Cancelled);
    assert!(view(&c).failure.is_none() && view(&c).trial.is_none());
    assert_eq!(view(&c).stage, Stage::Ready);
    let old = step(&c, Trial);
    c.ok(old.clone());
    c.reattach();
    assert!(c.view.controls.vapor_design.is_none() && c.view.controls.draining_trial);
    c.finish(Outcome::Cancelled);
    assert_eq!(c.view.result, prior);
    c.reject(old);
}

#[test]
fn failed_search_explains_location_and_drift_invalidates_a_preview() {
    let (mut c, task) = example();
    let prior = c.view.clone();
    c.ok(open(&task, None));
    for (target, high, reason) in [
        ("6", "40 kW", "no_bracket"),
        ("10", "40 kW", "flow"),
        ("5", "180 kW", "phase"),
    ] {
        check(&mut c, target, high);
        c.ok(step(&c, Trial));
        let d = c.finish(Outcome::Rejected).unwrap();
        let failure = view(&c).failure.as_ref().unwrap();
        assert!(d.code.ends_with(reason));
        assert_eq!(failure.diagnostic, d);
        assert!(d.stream_ids.contains(&view(&c).stream_id));
        assert!(d.unit_ids.contains(&view(&c).heater_id));
        assert!(failure.samples.is_some());
        assert_eq!(c.view.result, prior.result);
        c.ok(step(&c, Edit));
        assert!(view(&c).failure.is_none());
    }
    check(&mut c, "5", "40 kW");
    c.ok(step(&c, Trial));
    c.finish(Outcome::Accepted);
    c.ok(step(&c, Preview));
    let path =
        c.w.project
            .as_ref()
            .unwrap()
            .binding
            .as_ref()
            .unwrap()
            .package()
            .files()
            .payload
            .clone();
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"{}").unwrap();
    c.reject(step(&c, Adopt));
    fs::write(&path, bytes).unwrap();
    assert_eq!(view(&c).stage, Stage::Blocked);
    assert!(view(&c).trial.is_none());
    assert_eq!(c.view.graph, prior.graph);
    c.reject(step(&c, Adopt));
}
