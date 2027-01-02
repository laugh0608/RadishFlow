//! DS1-Q. Obtain targets from a distinct formal run. Follow the material
//! ports in the desktop reply, without using the trial's balance evaluator.
use super::*;
use rf_types::PhaseLabel;

fn stream<'a>(c: &'a Client, unit: &str, port: &str) -> &'a StreamResult {
    let id = c.bound(unit, port).unwrap();
    c.view
        .result
        .as_ref()
        .unwrap()
        .readings
        .streams
        .iter()
        .find(|s| s.id == id)
        .unwrap()
}

fn balance(input: &StreamResult, outputs: &[&StreamResult], watts: f64) {
    let molar =
        |s: &StreamResult, id: &str| s.total_molar_flow_mol_s * s.overall_mole_fractions[id];
    let enthalpy =
        |s: &StreamResult| s.total_molar_flow_mol_s * s.overall_molar_enthalpy_j_per_mol.unwrap();
    for id in ALL {
        let out: f64 = outputs.iter().map(|s| molar(s, id)).sum();
        assert!(
            (out - molar(input, id)).abs() <= 1e-10,
            "{id} at {}",
            input.id
        );
    }
    let out: f64 = outputs.iter().map(|s| enthalpy(s)).sum();
    assert!(
        (out - enthalpy(input) - watts).abs() <= 1e-6,
        "energy at {}",
        input.id
    );
}

fn check_train(c: &Client, heater: &str, valves: &[String], flash: &str, watts: f64) -> f64 {
    check_duty(c, heater, watts);
    let feed = stream(c, heater, "inlet");
    let mut upstream = stream(c, heater, "outlet");
    assert_eq!(feed.total_molar_flow_mol_s, 10.);
    assert_eq!(feed.pressure_pa, 5_000_000.);
    assert_eq!(upstream.pressure_pa, 5_000_000.);
    balance(feed, &[upstream], watts);
    for (i, valve) in valves.iter().enumerate() {
        assert_eq!(stream(c, valve, "inlet").id, upstream.id);
        let outlet = stream(c, valve, "outlet");
        assert_eq!(outlet.pressure_pa, [3_500_000., 2_000_000.][i]);
        balance(upstream, &[outlet], 0.);
        upstream = outlet;
    }
    assert_eq!(stream(c, flash, "inlet").id, upstream.id);
    let gas = stream(c, flash, "vapor");
    let liquid = stream(c, flash, "liquid");
    assert_ne!(gas.id, liquid.id);
    assert_eq!(gas.temperature_k, liquid.temperature_k);
    for (s, label) in [(gas, PhaseLabel::Vapor), (liquid, PhaseLabel::Liquid)] {
        assert_eq!(s.pressure_pa, 2_000_000.);
        assert!(s.total_molar_flow_mol_s > 0.);
        assert!(
            s.phases
                .iter()
                .any(|p| p.label == label && p.phase_fraction == 1.)
        );
    }
    assert!((gas.total_molar_flow_mol_s + liquid.total_molar_flow_mol_s - 10.).abs() <= 1e-10);
    balance(upstream, &[gas, liquid], 0.);
    balance(feed, &[gas, liquid], watts);
    gas.total_molar_flow_mol_s
}

fn preview(c: &mut Client, heater: &str, flash: &str, before_w: f64, target: f64) -> f64 {
    let old = c.view.result.clone().unwrap();
    let graph = c.model().clone();
    let gas = stream(c, flash, "vapor").clone();
    let liquid = stream(c, flash, "liquid").id.clone();
    c.ok(VaporDesign(HeaterOperation::Open {
        unit_id: flash.to_owned(),
        reading: Some(HeaterReading {
            result_id: old.result_id.clone(),
            stream_id: gas.id.clone(),
        }),
    }));
    let draft = view(c);
    assert_eq!(draft.stage, Stage::Draft);
    assert_eq!(draft.heater_id, heater);
    assert_eq!(draft.stream_id, gas.id);
    assert_eq!(draft.liquid_id, liquid);
    assert_eq!(draft.observed_mol_s, Some(gas.total_molar_flow_mol_s));
    assert!(draft.fields.target.is_empty());
    check(c, &format!("{target} mol/s"), "40 kW");
    let spec = view(c).check.as_ref().unwrap();
    assert_eq!(spec.target_mol_s, target);
    assert_eq!(spec.before_w, before_w);
    c.ok(step(c, Trial));
    c.finish(Outcome::Accepted);
    assert_eq!(view(c).stage, Stage::Candidate, "{:?}", view(c).failure);
    c.ok(step(c, Preview));
    assert_eq!(view(c).stage, Stage::Preview);
    assert_eq!(c.model(), &graph);
    assert_eq!(c.view.result.as_ref(), Some(&old));
    let trial = view(c).trial.as_ref().unwrap();
    assert!(trial.search_residual_mol_s.abs() <= FLOW_TOLERANCE_MOL_S);
    assert!((trial.evidence.actual_mol_s - target).abs() <= FLOW_TOLERANCE_MOL_S);
    trial.duty_w
}

fn adopt_once(c: &mut Client) {
    let adopt = step(c, Adopt);
    c.ok(adopt.clone());
    c.reject(adopt);
    assert_eq!(view(c).stage, Stage::Adopted);
    assert!(view(c).forward.is_none() && c.w.worker.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
}

fn verify_forward(c: &mut Client, heater: &str, watts: f64, old_id: &str) {
    c.ok(step(c, Forward));
    assert_eq!(view(c).stage, Stage::Forward);
    assert!(view(c).forward.is_none());
    c.settle();
    let new_id = check_duty(c, heater, watts);
    assert_ne!(new_id, old_id);
    assert_eq!(view(c).stage, Stage::Reviewed);
    let verdict = view(c).forward.as_ref().unwrap();
    assert_eq!(verdict.result_id, new_id);
    assert_eq!(verdict.met, Some(true));
    let evidence = verdict.evidence.as_ref().unwrap();
    assert!(evidence.residual_mol_s.abs() <= FLOW_TOLERANCE_MOL_S);
    assert_eq!(
        evidence.actual_mol_s,
        stream(c, &view(c).unit_id, "vapor").total_molar_flow_mol_s
    );
    c.ok(step(c, Close));
}

fn recover(pressures: &[&str]) {
    let (mut c, heater, valves, flash) = trials::train_with_valves(pressures);
    assert_eq!(valves.len(), pressures.len());
    assert_eq!(c.model().units.len(), 3 + valves.len());
    // 38 kW lies between the initial sampling nodes of the 35–40 kW search.
    change_duty(&mut c, &heater, "38 kW");
    c.settle();
    let target = check_train(&c, &heater, &valves, &flash, 38_000.);
    let reference = c.view.result.as_ref().unwrap().result_id.clone();
    change_duty(&mut c, &heater, "35 kW");
    c.settle();
    let old = check_duty(&c, &heater, 35_000.);
    assert!(check_train(&c, &heater, &valves, &flash, 35_000.) < target - FLOW_TOLERANCE_MOL_S);
    let before = c.model().clone();
    let watts = preview(&mut c, &heater, &flash, 35_000., target);
    assert!((watts - 38_000.).abs() <= 0.001, "{watts}");
    let samples = view(&c).trial.as_ref().unwrap().samples;
    assert!((10..=73).contains(&samples));
    adopt_once(&mut c);
    assert!(c.view.result.is_none());
    let mut expected = before.clone();
    expected
        .units
        .iter_mut()
        .find(|u| u.id == heater)
        .unwrap()
        .heat_duty_w = Some(watts);
    assert_eq!(c.model(), &expected);
    verify_forward(&mut c, &heater, watts, &old);
    assert_ne!(c.view.result.as_ref().unwrap().result_id, reference);
    let actual = check_train(&c, &heater, &valves, &flash, watts);
    assert!(
        (actual - target).abs() <= FLOW_TOLERANCE_MOL_S,
        "valves={pressures:?} target={target} watts={watts} samples={samples} actual={actual}"
    );
    c.back();
    assert_eq!(c.model(), &before);
}

#[test]
fn direct_heater_to_flash_recovers_a_known_duty() {
    recover(&[]);
}

#[test]
fn two_isenthalpic_valves_preserve_the_upstream_duty_dependency() {
    recover(&["3.5 MPa", "2 MPa"]);
}

fn same_duty(endpoint: f64, other: f64) {
    let (mut c, task) = example();
    let heater = task.settings().heater.as_str();
    let flash = task.settings().flash.as_str();
    if endpoint != 35_000. {
        change_duty(&mut c, heater, &format!("{endpoint} W"));
        c.settle();
    }
    c.ok(PauseAuto);
    c.freeze_model_version();
    change_duty(&mut c, heater, &format!("{other} W"));
    c.back();
    c.ok(ResumeAuto);
    c.settle();
    c.ok(PauseAuto);
    let old_id = check_duty(&c, heater, endpoint);
    assert!(c.model_versions().current_equals_saved && !c.view.controls.dirty);
    assert!(c.view.controls.save_id.is_none());
    let target = stream(&c, flash, "vapor").total_molar_flow_mol_s;
    let history = c.w.design_workspace().unwrap().command_history.clone();
    assert_eq!(history.entries.len(), history.cursor + 1);
    let before = c.view.clone();
    let watts = preview(&mut c, heater, flash, endpoint, target);
    assert_eq!(watts, endpoint, "target={target}");
    assert_eq!(view(&c).trial.as_ref().unwrap().samples, 9);
    adopt_once(&mut c);
    assert_eq!(c.view.graph, before.graph);
    assert_eq!(c.view.result, before.result);
    assert!(!c.view.controls.dirty && c.view.controls.save_id.is_none());
    assert_eq!(c.w.design_workspace().unwrap().command_history, history);
    verify_forward(&mut c, heater, watts, &old_id);
    assert_eq!(
        c.view.result.as_ref().unwrap().readings,
        before.result.unwrap().readings
    );
    assert_eq!(c.w.design_workspace().unwrap().command_history, history);
    assert!(c.model_versions().current_equals_saved && c.view.controls.save_id.is_none());
    assert_eq!(c.view.controls.saved_sha256, before.controls.saved_sha256);
    c.forward();
    assert!(c.view.result.is_none() && c.view.controls.dirty);
    assert_eq!(
        c.w.design_workspace().unwrap().command_history.cursor,
        history.cursor + 1
    );
    c.ok(ResumeAuto);
    c.settle();
    check_duty(&c, heater, other);
}

#[test]
fn exact_endpoint_adoption_preserves_redo_and_requires_a_fresh_result() {
    same_duty(35_000., 40_000.);
    same_duty(40_000., 35_000.);
}
