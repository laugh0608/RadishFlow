//! Use the actual unrounded readings of two formal runs as independent
//! targets. Neither trial may publish its own readings as the formal result.
use super::*;
use crate::design_specifications::heater::trial::{
    HeaterCandidate, TEMPERATURE_TOLERANCE_K, TrialError, TrialPhase,
};
use std::ops::ControlFlow::Continue;

fn solve<'a>(c: &'a mut Client, task: &HeaterTask) -> &'a HeaterCandidate {
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let mut phases = vec![];
    let run =
        c.w.run_heater_trial(task, checked, |phase, event| {
            if event.is_none() {
                phases.push(phase);
            }
            Continue(())
        })
        .unwrap();
    use TrialPhase::*;
    assert_eq!(phases, [Load, Temperature, Duty, Verify]);
    let report = c.w.heater_candidate(task, &run).unwrap();
    assert_eq!(report.run_id(), &run);
    assert_eq!(report.method(), "radishflow.acyclic-pr76/1");
    assert_eq!(report.package_id(), files::PACKAGE_ID);
    assert_eq!(report.package_version(), files::PACKAGE_VERSION);
    assert_eq!(
        report.provenance().payload_fingerprint,
        files::PAYLOAD_FINGERPRINT
    );
    assert_eq!(
        report.by_temperature().temperature_k,
        report.checked().target_k()
    );
    assert_eq!(report.duty_w(), report.by_duty().duty_w);
    assert_eq!(
        report.by_duty().inlet_enthalpy_flow_w,
        report.by_temperature().inlet_enthalpy_flow_w
    );
    assert_eq!(
        report.duty_w(),
        report.target_enthalpy_flow_w() - report.by_temperature().inlet_enthalpy_flow_w
    );
    assert_eq!(
        report.residual_k(),
        report.by_duty().temperature_k - report.checked().target_k()
    );
    assert!(report.residual_k().abs() <= TEMPERATURE_TOLERANCE_K);
    for pass in [report.by_temperature(), report.by_duty()] {
        let q = pass.outlet_enthalpy_flow_w - pass.inlet_enthalpy_flow_w;
        assert!((pass.duty_w - q).abs() <= 1e-6);
        assert!(pass.max_component_residual_mol_s <= 1e-10);
        assert!(pass.max_energy_residual_w <= 1e-6);
        assert!(pass.max_scaled_residual <= 1e-10);
    }
    report
}

fn observation(c: &Client, heater: &str, watts: f64) -> (HeaterTask, f64) {
    let id = check_duty(c, heater, watts);
    c.w.heater_task_from_result(&id, product(c, heater))
        .unwrap()
}

fn cross_check(c: &mut Client, mut task: HeaterTask, original: f64, target: f64, expected: f64) {
    let before = c.view.clone();
    configure(&mut task);
    task.edit(|s| s.replace(Target, &format!("{target} K")));
    let report = solve(c, &task);
    assert_eq!(report.checked().original_duty_w(), original);
    assert_eq!(report.checked().target_k(), target);
    assert!(
        (report.target_enthalpy_flow_w() - report.by_duty().outlet_enthalpy_flow_w).abs() <= 1e-6
    );
    assert!(
        (report.duty_w() - expected).abs() <= 1e-6,
        "{}",
        report.duty_w()
    );
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
    assert!(c.w.worker.is_none());
}

pub(super) fn full_train() -> (Client, String) {
    let (c, heater, _, _) = train_with_valves(&["2 MPa"]);
    (c, heater)
}

pub(super) fn train_with_valves(pressures: &[&str]) -> (Client, String, Vec<String>, String) {
    let mut c = fresh();
    c.create_blank("加热与闪蒸对照");
    let feed = c.place(PlacementKind::Feed, -200., 0.);
    let heater = c.place(Heater, 0., 0.);
    let mut x = 200.;
    let mut valves = Vec::new();
    for _ in pressures {
        valves.push(c.place(Valve, x, 0.));
        x += 200.;
    }
    let flash = c.place(FlashDrum, x, 0.);
    c.commit_edit(wire(&feed, &heater));
    let mut upstream = &heater;
    for next in valves.iter().chain([&flash]) {
        c.commit_edit(wire(upstream, next));
        upstream = next;
    }
    for end in ["liquid", "vapor"] {
        c.commit_edit(TopologyEdit::Connect {
            source: port(&flash, end),
            sink: None,
        });
    }
    c.select_basis(&ALL);
    c.specify(&feed, RECIPE);
    for (valve, pressure) in valves.iter().zip(pressures) {
        c.replace_equipment(valve, Pressure, pressure);
        c.submit_unit(valve);
    }
    c.choose(&flash, Mode::Adiabatic);
    c.replace_equipment(&flash, Pressure, "2 MPa");
    c.submit_unit(&flash);
    c.choose(&heater, Mode::Duty);
    change_duty(&mut c, &heater, "35 kW");
    c.settle();
    (c, heater, valves, flash)
}

#[test]
fn cross_recover_both_duties_through_the_complete_v17_train() {
    let (mut c, heater) = full_train();
    let (_, at_35) = observation(&c, &heater, 35_000.);
    assert_eq!(format!("{at_35:.6}"), "354.382482");
    change_duty(&mut c, &heater, "40 kW");
    c.settle();
    let (task, at_40) = observation(&c, &heater, 40_000.);
    assert_eq!(format!("{at_40:.6}"), "357.577817");
    cross_check(&mut c, task, 40_000., at_35, 35_000.);
    c.back();
    c.settle();
    let (task, restored) = observation(&c, &heater, 35_000.);
    assert_eq!(restored, at_35);
    cross_check(&mut c, task, 35_000., at_40, 40_000.);
}

#[test]
fn zero_and_negative_duties_are_valid_and_a_bound_never_clamps_the_solution() {
    let (mut c, _, heater, _) = paused_train();
    let before = c.view.clone();
    let mut task = manual(&c, &heater).unwrap();
    task.edit(|s| s.replace(Target, "330 K"));
    assert_eq!(solve(&mut c, &task).duty_w(), 0.);
    task.edit(|s| {
        s.replace(Target, "325 K");
        s.replace(Lower, "-50 kW");
    });
    let negative = solve(&mut c, &task).duty_w();
    assert!(negative < 0.);
    task.edit(|s| s.replace(Upper, &format!("{negative} W")));
    let prior = solve(&mut c, &task).run_id().clone();
    task.edit(|s| s.replace(Upper, &format!("{} W", negative.next_down())));
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let mut phases = vec![];
    let result = c.w.run_heater_trial(&task, checked, |phase, event| {
        if event.is_none() {
            phases.push(phase);
        }
        Continue(())
    });
    assert!(
        matches!(result, Err(TrialError::OutsideBounds {duty_w, bounds_w})
        if duty_w == negative && bounds_w.1 == negative.next_down())
    );
    assert_eq!(
        phases,
        [
            TrialPhase::Load,
            TrialPhase::Temperature,
            TrialPhase::Verify
        ]
    );
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    assert!(c.w.project.as_ref().unwrap().heater.candidate.is_none());
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
}

#[test]
fn another_heater_keeps_its_own_plan_and_can_block_a_trial() {
    let (mut c, _, heater, _) = paused_train();
    c.replace_equipment(&heater, Pressure, "4 MPa");
    c.submit_unit(&heater);
    let side = c.place(PlacementKind::Feed, 0., 250.);
    let second = c.place(Heater, 300., 250.);
    c.commit_edit(wire(&side, &second));
    c.commit_edit(outlet(&second));
    c.specify(&side, RECIPE);
    c.choose(&second, Mode::Duty);
    change_duty(&mut c, &second, "25 kW");
    let before = c.view.clone();
    for (id, duty) in [(&heater, 35_000.), (&second, 25_000.)] {
        let task = manual(&c, id).unwrap();
        let expected = product(&c, id);
        let candidate = solve(&mut c, &task);
        assert_eq!(candidate.checked().product(), &expected);
        assert_eq!(candidate.checked().original_duty_w(), duty);
    }
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);

    // A finite, syntactically valid duty on the other branch cannot be
    // realized by its PH solve. Preserve the inner failure and its phase.
    change_duty(&mut c, &second, "1000000 kW");
    let before = c.view.clone();
    let task = manual(&c, &heater).unwrap();
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let failure =
        c.w.run_heater_trial(&task, checked, |_, _| Continue(()))
            .unwrap_err();
    assert!(
        matches!(failure, TrialError::Solve {phase: TrialPhase::Temperature, ref failure}
        if matches!(**failure, crate::pr76_review::Pr76RunFailure::Solve(_))),
        "{failure:?}"
    );
    assert!(c.w.project.as_ref().unwrap().heater.candidate.is_none());
    c.ok(GetSnapshot);
    assert_eq!(c.view, before);
    change_duty(&mut c, &second, "25 kW");
    let fresh = manual(&c, &heater).unwrap();
    solve(&mut c, &fresh);
}

#[test]
fn matching_the_inlet_temperature_with_a_pressure_drop_is_not_isobaric() {
    let (mut c, _, heater, _) = paused_train();
    c.replace_equipment(&heater, Pressure, "4 MPa");
    c.submit_unit(&heater);
    let mut task = manual(&c, &heater).unwrap();
    task.edit(|s| {
        s.replace(Target, "330 K");
        s.replace(Lower, "-50 kW");
    });
    let report = solve(&mut c, &task);
    assert_ne!(report.duty_w(), 0.);
    assert_eq!(
        report.duty_w().signum(),
        report.by_temperature().duty_w.signum()
    );
}
