mod background;
mod desktop;

use super::*;
use crate::design_specifications::heater::{
    trial::{TrialError, TrialPhase},
    vapor::{FLOW_TOLERANCE_MOL_S, VaporError, VaporIssue, VaporProbeError, VaporTask},
};
use rf_app::FlowRunId;
use rf_solver::{bounded::Stop, pr76_execution::Pr76FlowExecutionOutcome};
use std::ops::ControlFlow::{Break, Continue};

fn example() -> (Client, VaporTask) {
    let (c, heater) = trials::full_train();
    let flash =
        c.w.design_workspace()
            .unwrap()
            .document
            .flowsheet
            .units
            .values()
            .find(|u| u.kind == "flash_drum")
            .unwrap()
            .id
            .clone();
    let mut task = c.w.vapor_task(heater.as_str().into(), flash).unwrap();
    task.edit(|s| {
        s.target_mol_s = Some(5.);
        s.bounds_w = Some((35000., 40000.));
    });
    (c, task)
}

fn run(c: &mut Client, task: &VaporTask) -> Result<FlowRunId, VaporError> {
    let checked = task.preflight(&c.w).into_checked().unwrap();
    c.w.run_vapor_trial(task, checked, |_, _| Continue(()))
}

#[test]
fn bounded_vapor_trial_replays_adopts_once_and_verifies_the_real_product() {
    let (mut c, task) = example();
    let before = c.view.clone();
    let id = run(&mut c, &task).unwrap();
    let report = c.w.vapor_candidate(&task, &id).unwrap();
    let q = report.duty_w();
    // Independent fixed-vapor-fraction balance, without an outer duty search.
    assert!((q - 38160.353089).abs() <= 0.001, "{q}");
    assert_eq!(report.method, "radishflow.acyclic-pr76/1");
    assert_eq!(
        report.provenance().payload_fingerprint,
        files::PAYLOAD_FINGERPRINT
    );
    assert!(report.residual_mol_s().abs() <= FLOW_TOLERANCE_MOL_S);
    assert!(report.search.root.residual.abs() <= FLOW_TOLERANCE_MOL_S);
    assert_eq!(report.replay.duty_w, q);
    assert!(
        report
            .search
            .samples
            .iter()
            .all(|v| (35000.0..=40000.).contains(&v.input))
    );
    assert!(report.search.samples.len() <= 73);
    let preview = c.w.preview_vapor(&task, &id).unwrap();
    assert_eq!(preview.difference().after_w, q);
    assert_eq!(preview.difference().before_w, 35000.);
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
    let diff = c.w.adopt_vapor(&task, &preview).unwrap();
    assert_eq!(&diff, preview.difference());
    assert!(c.w.adopt_vapor(&task, &preview).is_err());
    assert!(c.w.vapor_candidate(&task, &id).is_none());
    c.ok(GetSnapshot);
    assert!(c.view.result.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    let formal = c.w.start_heater_forward(&id).unwrap();
    assert_ne!(formal, id);
    c.ok(GetSnapshot);
    c.settle();
    check_duty(&c, task.settings().heater.as_str(), q);
    let review = c.w.vapor_forward_review(&formal).unwrap();
    assert_eq!(review.trial, id);
    assert_eq!(review.goal, diff.goal);
    assert_eq!(review.met(), Some(true));
    assert_eq!(review.evidence.unwrap().1, diff.actual_mol_s);
    let Some(Pr76FlowExecutionOutcome::Acyclic(formal_result)) = &c.w.session.state().result else {
        panic!("expected a formal acyclic result")
    };
    for id in [&review.goal.outlet.vapor, &review.goal.outlet.liquid] {
        let stream = formal_result.stream(id).unwrap();
        assert!((stream.temperature_k - 332.85844465).abs() <= 1e-6);
        assert_eq!(stream.pressure_pa, 2_000_000.);
    }
    assert!(c.w.heater_forward_review(&formal).is_none());
    c.back();
    assert!(c.w.vapor_forward_review(&formal).is_none());
    assert_eq!(c.view.graph, before.graph);
    c.forward();
    assert!(c.w.preview_vapor(&task, &id).is_err());
}

#[test]
fn exact_endpoints_and_rounded_display_are_distinct_targets() {
    let (mut c, task) = example();
    let cfg = task.settings();
    for q in [35000., 40000.] {
        if q == 40000. {
            change_duty(&mut c, cfg.heater.as_str(), "40 kW");
            c.settle();
        }
        let key = check_duty(&c, cfg.heater.as_str(), q);
        let read = |c: &Client, key: &str| {
            c.w.vapor_task_from_result(key, cfg.heater.clone(), cfg.flash.clone())
        };
        assert!(read(&c, "stale").is_err());
        let (mut selected, actual) = read(&c, &key).unwrap();
        assert_eq!(selected.settings().target_mol_s, None);
        selected.edit(|s| {
            s.target_mol_s = Some(actual);
            s.bounds_w = cfg.bounds_w;
        });
        let id = run(&mut c, &selected).unwrap();
        let report = c.w.vapor_candidate(&selected, &id).unwrap();
        assert_eq!(report.duty_w(), q);
        assert_eq!(report.actual_mol_s, actual);
        assert_eq!(report.search.samples.len(), 9);
        if q == 35000. {
            assert_eq!(format!("{actual:.6}"), "4.878461");
            selected.edit(|s| s.target_mol_s = Some(4.878461));
            let Err(VaporError::Search(failed)) = run(&mut c, &selected) else {
                panic!("rounded lower endpoint was accepted")
            };
            assert_eq!(failed.samples.len(), 9);
            assert!(matches!(failed.reason, Stop::NoBracket));
            assert!(c.w.preview_vapor(&selected, &id).is_err());
        }
    }
}

#[test]
fn unsupported_dependency_conflicting_strategy_and_invalid_values_never_solve() {
    let (mut c, mut task) = example();
    let heater = task.settings().heater.clone();
    let flash = task.settings().flash.clone();
    assert_eq!(task.preflight(&c.w).model(), DesignModel::Pr76FlashVapor);
    task.edit(|s| s.strategy = Strategy::EquationOriented);
    assert!(matches!(
        task.preflight(&c.w).into_checked(),
        Err(VaporIssue::Heater(HeaterIssue::UnsupportedStrategy(_)))
    ));
    task.edit(|s| s.strategy = Strategy::SequentialModular);
    for v in [0., -1., f64::INFINITY, f64::NAN] {
        task.edit(|s| s.target_mol_s = Some(v));
        assert!(matches!(
            task.preflight(&c.w).into_checked(),
            Err(VaporIssue::InvalidTarget)
        ));
    }
    for b in [(0., 0.), (2., 1.), (0., f64::INFINITY), (f64::NAN, 1.)] {
        task.edit(|s| {
            s.target_mol_s = Some(5.);
            s.bounds_w = Some(b);
        });
        assert!(matches!(
            task.preflight(&c.w).into_checked(),
            Err(VaporIssue::InvalidBounds)
        ));
    }
    task.edit(|s| {
        s.bounds_w = Some((35000., 40000.));
        s.flash = heater.clone();
    });
    assert!(matches!(
        task.preflight(&c.w).into_checked(),
        Err(VaporIssue::InvalidFlash(_))
    ));
    c.ok(PauseAuto);
    let side = c.place(PlacementKind::Feed, 0., 250.);
    let other = c.place(Heater, 300., 250.);
    c.commit_edit(wire(&side, &other));
    c.commit_edit(outlet(&other));
    c.specify(&side, RECIPE);
    c.choose(&other, Mode::Duty);
    change_duty(&mut c, &other, "25 kW");
    let unrelated = c.w.vapor_task(other.as_str().into(), flash).unwrap();
    assert!(matches!(
        unrelated.preflight(&c.w).into_checked(),
        Err(VaporIssue::UnsupportedPath)
    ));
}

#[test]
fn single_phase_outside_flow_and_inner_failure_stop_at_the_failing_duty() {
    let (mut c, mut task) = example();
    let before = c.view.clone();
    for (lo, hi, target) in [
        (35000., 40000., 10.),
        (180000., 190000., 5.),
        (-1000000., 35000., 5.),
    ] {
        task.edit(|s| {
            s.bounds_w = Some((lo, hi));
            s.target_mol_s = Some(target);
        });
        let Err(VaporError::Search(failed)) = run(&mut c, &task) else {
            panic!("unexpected trial result")
        };
        let Stop::Evaluation { input, error } = failed.reason else {
            panic!("{failed:?}")
        };
        assert_eq!(input, lo);
        assert!(failed.samples.is_empty());
        match error {
            VaporProbeError::TargetOutsideFlow { inlet_mol_s } => assert_eq!(inlet_mol_s, target),
            VaporProbeError::NotTwoPhase => assert_eq!(lo, 180000.),
            VaporProbeError::Inner(error) => {
                assert_eq!(lo, -1000000.);
                assert!(matches!(*error, TrialError::Solve { .. }), "{error:?}");
            }
            other => panic!("{other:?}"),
        }
        c.ok(GetSnapshot);
        assert_eq!(c.view, before);
    }
}

#[test]
fn later_phase_loss_invalidates_a_bracket_in_the_same_interval() {
    let (mut c, mut task) = example();
    let before = c.view.clone();
    task.edit(|s| s.bounds_w = Some((35000., 180000.)));
    let Err(VaporError::Search(failed)) = run(&mut c, &task) else {
        panic!("an early bracket cannot authorize a partial scan")
    };
    let Stop::Evaluation {
        input,
        error: VaporProbeError::NotTwoPhase,
    } = failed.reason
    else {
        panic!("{failed:?}")
    };
    assert!(failed.samples[0].residual < 0.);
    assert!(failed.samples[1].residual > 0.);
    assert!(failed.samples.iter().all(|s| s.input < input));
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
}

#[test]
fn cancelling_a_probe_and_revising_a_task_revoke_old_authority() {
    let (mut c, mut task) = example();
    let original = c.view.clone();
    let prior = run(&mut c, &task).unwrap();
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let mut probes = 0;
    let stopped = c.w.run_vapor_trial(&task, checked, |phase, event| {
        if phase == TrialPhase::Duty && event.is_none() {
            probes += 1;
        }
        if probes == 4 && event.is_some() {
            Break(())
        } else {
            Continue(())
        }
    });
    assert!(matches!(stopped, Err(VaporError::Cancelled)));
    assert_eq!(probes, 4);
    assert!(c.w.preview_vapor(&task, &prior).is_err());
    let id = run(&mut c, &task).unwrap();
    let preview = c.w.preview_vapor(&task, &id).unwrap();
    let old = task.preflight(&c.w).into_checked().unwrap();
    task.edit(|s| s.target_mol_s = Some(5.01));
    task.edit(|s| s.target_mol_s = Some(5.));
    assert!(old.recheck(&task, &c.w).is_err());
    assert!(c.w.adopt_vapor(&task, &preview).is_err());
    c.ok(GetSnapshot);
    assert_eq!(original, c.view);
}

#[test]
fn package_drift_before_replay_and_after_preview_cannot_publish() {
    let (mut c, task) = example();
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
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let result = c.w.run_vapor_trial(&task, checked, |phase, event| {
        if phase == TrialPhase::Verify && event.is_none() {
            fs::write(&path, b"{}").unwrap();
        }
        Continue(())
    });
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(result, Err(VaporError::Package(_))));
    let id = run(&mut c, &task).unwrap();
    let preview = c.w.preview_vapor(&task, &id).unwrap();
    fs::write(&path, b"{}").unwrap();
    let changed = c.w.adopt_vapor(&task, &preview);
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(changed, Err(HeaterActionError::Package(_))));
    assert!(c.w.preview_vapor(&task, &id).is_err());
    check_duty(&c, task.settings().heater.as_str(), 35000.);
}
