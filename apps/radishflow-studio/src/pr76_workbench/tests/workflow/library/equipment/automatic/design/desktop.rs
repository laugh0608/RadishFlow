//! Exercise the same serialized actions and full/delta reconstruction as the page.
use super::*;
use HeaterStage as Stage;
use HeaterStep::*;

fn wire_request(op: HeaterOperation) -> Command {
    let json = serde_json::to_value(HeaterDesign(op)).unwrap();
    assert_eq!(json["command"], "heater_design");
    serde_json::from_value(json).unwrap()
}

fn open(id: &str, reading: Option<HeaterReading>) -> Command {
    wire_request(HeaterOperation::Open {
        unit_id: id.into(),
        reading,
    })
}

fn dialog(c: &Client) -> &HeaterDesignView {
    c.view.controls.heater_design.as_deref().unwrap()
}

fn step(c: &Client, step: HeaterStep) -> Command {
    wire_request(HeaterOperation::Step {
        action_id: dialog(c).action_id.clone(),
        step,
    })
}

fn check(c: &mut Client, target: &str, upper: &str) {
    c.ok(wire_request(HeaterOperation::Check {
        action_id: dialog(c).action_id.clone(),
        fields: HeaterFields {
            target: target.into(),
            lower: "0 W".into(),
            upper: upper.into(),
        },
    }));
}

#[test]
fn result_reference_is_not_an_input_and_preview_cannot_be_forged_or_reused() {
    let (mut c, _, heater, _) = paused_train();
    c.ok(ResumeAuto);
    c.settle();
    let result = check_duty(&c, &heater, 35_000.);
    let stream = product(&c, &heater).stream.to_string();
    for (result_id, stream_id) in [
        (result.clone(), "wrong".into()),
        ("old".into(), stream.clone()),
    ] {
        c.reject(open(
            &heater,
            Some(HeaterReading {
                result_id,
                stream_id,
            }),
        ));
        assert!(c.view.controls.heater_design.is_none());
    }
    c.ok(open(
        &heater,
        Some(HeaterReading {
            result_id: result.clone(),
            stream_id: stream,
        }),
    ));
    assert_eq!(dialog(&c).fields.target, "");
    assert!(dialog(&c).observed_k.is_some());
    check(&mut c, "357 K", "50 kW");
    let launch = step(&c, Trial);
    c.ok(launch.clone());
    c.reject(launch);
    c.reject(step(&c, Close));
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert_eq!(check_duty(&c, &heater, 35_000.), result);
    c.finish(Outcome::Accepted);
    assert_eq!(dialog(&c).stage, Stage::Candidate);
    let trial = dialog(&c).trial.as_ref().unwrap().clone();
    assert!(trial.evidence.residual_k.abs() <= 1e-4);
    c.ok(step(&c, Preview));
    let old = step(&c, Adopt);
    let mut forged = serde_json::to_value(&old).unwrap();
    forged["payload"]["dutyW"] = serde_json::json!(1.);
    assert!(serde_json::from_value::<Command>(forged).is_err());
    c.ok(step(&c, Dismiss));
    c.ok(step(&c, Preview));
    c.reject(old);
    c.reject(ResumeAuto);
    assert_eq!(dialog(&c).stage, Stage::Preview);
    let commit = step(&c, Adopt);
    c.ok(commit.clone());
    c.reject(commit);
    assert_eq!(dialog(&c).stage, Stage::Adopted);
    assert!(c.view.result.is_none() && c.w.worker.is_none());
    c.ok(step(&c, Forward));
    c.finish(Outcome::Accepted);
    assert_eq!(dialog(&c).stage, Stage::Forward);
    assert!(dialog(&c).forward.is_none());
    c.finish(Outcome::Accepted);
    let verdict = dialog(&c).forward.as_ref().unwrap();
    assert_eq!(verdict.met, Some(true));
    assert_eq!(verdict.result_id, check_duty(&c, &heater, trial.duty_w));
    assert_ne!(verdict.result_id, result);
    assert_eq!(dialog(&c).stage, Stage::Reviewed);
    c.ok(step(&c, Close));
    assert!(c.view.controls.heater_design.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    c.ok(ResumeAuto);
    assert_eq!(
        check_duty(&c, &heater, trial.duty_w),
        c.view.result.as_ref().unwrap().result_id
    );
}

#[test]
fn invalid_drafts_and_failed_trials_keep_the_form_and_allow_an_explicit_retry() {
    let (mut c, _, heater, _) = paused_train();
    c.ok(open(&heater, None));
    for (target, upper) in [("1e-", "50 kW"), ("299 K", "50 kW"), ("357 K", "0 W")] {
        check(&mut c, target, upper);
        assert_eq!(dialog(&c).stage, Stage::Draft);
        assert!(dialog(&c).message.is_some());
        assert_eq!(dialog(&c).fields.target, target);
        c.reject(step(&c, Trial));
    }
    check(&mut c, "357 K", "1 W");
    c.ok(step(&c, Trial));
    c.finish(Outcome::Rejected);
    assert!(dialog(&c).message.as_deref().unwrap().contains("超出"));
    c.ok(step(&c, Edit));
    check(&mut c, "357 K", "50 kW");
    c.ok(step(&c, Trial));
    wait_for_worker(&c, Phase::Solving);
    c.ok(CancelRun {
        run_id: c.view.controls.run_id.clone().unwrap(),
    });
    assert!(c.view.controls.draining_trial);
    c.reject(step(&c, Trial));
    c.finish(Outcome::Cancelled);
    assert!(!c.view.controls.draining_trial);
    assert_eq!(dialog(&c).stage, Stage::Ready);
    c.ok(step(&c, Trial));
    c.finish(Outcome::Accepted);
    c.ok(step(&c, Preview));
    c.ok(step(&c, Adopt));
    c.ok(step(&c, Forward));
    c.finish(Outcome::Accepted);
    wait_for_worker(&c, Phase::Verifying);
    c.ok(CancelRun {
        run_id: c.view.controls.run_id.clone().unwrap(),
    });
    assert!(!c.view.controls.draining_trial);
    c.finish(Outcome::Cancelled);
    assert_eq!(dialog(&c).stage, Stage::Adopted);
    assert!(c.view.result.is_none());
    c.ok(step(&c, Forward));
    c.settle();
    assert_eq!(dialog(&c).forward.as_ref().unwrap().met, Some(true));
}

#[test]
fn reconnect_while_draining_keeps_the_prior_result_but_never_the_old_grant() {
    let (mut c, _, heater, _) = paused_train();
    c.ok(ResumeAuto);
    c.settle();
    let result = check_duty(&c, &heater, 35_000.);
    c.ok(open(&heater, None));
    check(&mut c, "357 K", "50 kW");
    let old = step(&c, Trial);
    c.ok(old.clone());
    c.reattach();
    assert!(c.view.controls.heater_design.is_none() && c.view.controls.draining_trial);
    assert_eq!(check_duty(&c, &heater, 35_000.), result);
    c.finish(Outcome::Cancelled);
    c.ok(open(&heater, None));
    c.reject(old);
    assert_eq!(dialog(&c).stage, Stage::Draft);
    assert_eq!(check_duty(&c, &heater, 35_000.), result);
}
