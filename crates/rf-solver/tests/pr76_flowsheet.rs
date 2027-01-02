//! End-to-end acyclic flowsheet tests using `SequentialModularSolver::solve_pr76_*`.
//!
//! All numeric values below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`).

use std::collections::BTreeMap;

use rf_flash::pr76::Pr76PhFlashOptions;
use rf_model::{Component, Composition, Flowsheet, MaterialStreamState};
use rf_solver::execution::UncontrolledSolve;
use rf_solver::{ControlledSolveOutcome, SequentialModularSolver};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPureComponentParameters,
    ValidityDomain,
};
use rf_types::{ComponentId, StreamId, UnitId};
use rf_unitops::pr76::pr76_enthalpy_flow_w;
use rf_unitops::{
    build_feed_node, build_flash_drum_node, build_heater_node, build_mixer_node,
    build_splitter_node, build_valve_node,
};

fn synthetic_provenance(source: &str) -> ParameterProvenance {
    ParameterProvenance::new(source, "synthetic-v1", ParameterBasisKind::SyntheticTest)
}

fn synthetic_ternary_model() -> Pr76EnthalpyModel {
    model_with_limits(ValidityDomain::undeclared())
}

fn model_with_limits(domain: ValidityDomain) -> Pr76EnthalpyModel {
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            GasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r")),
            vec![
                PrPureComponentParameters::new(
                    "comp-1",
                    "Light",
                    195.0,
                    4_550_000.0,
                    0.015,
                    0.016,
                    synthetic_provenance("synthetic-pure"),
                ),
                PrPureComponentParameters::new(
                    "comp-2",
                    "Mid",
                    310.0,
                    4_800_000.0,
                    0.105,
                    0.030,
                    synthetic_provenance("synthetic-pure"),
                ),
                PrPureComponentParameters::new(
                    "comp-3",
                    "Heavy",
                    420.0,
                    3_800_000.0,
                    0.200,
                    0.058,
                    synthetic_provenance("synthetic-pure"),
                ),
            ],
            vec![
                PrBinaryInteractionRecord::cited(
                    "comp-1",
                    "comp-2",
                    0.006,
                    synthetic_provenance("synthetic-kij"),
                ),
                PrBinaryInteractionRecord::cited(
                    "comp-1",
                    "comp-3",
                    0.018,
                    synthetic_provenance("synthetic-kij"),
                ),
                PrBinaryInteractionRecord::explicit_zero_assumption(
                    "comp-2",
                    "comp-3",
                    "synthetic baseline",
                    "synthetic-v1",
                )
                .with_validity_domain(domain),
            ],
        )
        .expect("valid ternary set"),
    )
    .expect("valid ternary EOS");

    let cp_1 = ComponentIdealGasEnthalpyModel::new(
        "comp-1",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [28.0, 0.03, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp1");
    let cp_2 = ComponentIdealGasEnthalpyModel::new(
        "comp-2",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [35.0, 0.07, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp2");
    let cp_3 = ComponentIdealGasEnthalpyModel::new(
        "comp-3",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [48.0, 0.12, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp3");

    Pr76EnthalpyModel::new(eos, vec![cp_1, cp_2, cp_3]).expect("valid ternary enthalpy model")
}

fn comp3(c1: f64, c2: f64, c3: f64) -> Composition {
    BTreeMap::from([
        (ComponentId::new("comp-1"), c1),
        (ComponentId::new("comp-2"), c2),
        (ComponentId::new("comp-3"), c3),
    ])
}

fn add_ternary_components(flowsheet: &mut Flowsheet) {
    for (id, name) in [("comp-1", "Light"), ("comp-2", "Mid"), ("comp-3", "Heavy")] {
        flowsheet
            .components
            .insert(ComponentId::new(id), Component::new(id, name));
    }
}

#[test]
fn pr76_effective_feed_and_required_outlets_honor_both_axes_without_using_templates() {
    let model = model_with_limits(
        ValidityDomain::undeclared()
            .with_temperature_range_k(300.0..=340.0)
            .with_pressure_range_pa(1e6..=2e6),
    );
    let mut fs = Flowsheet::new("Effective PR76 limits");
    add_ternary_components(&mut fs);
    for id in ["fresh", "heated", "liquid", "vapor"] {
        fs.streams.insert(
            id.into(),
            MaterialStreamState::from_tpzf(id, id, 280., 3e6, 10., comp3(0.4, 0.6, 0.0)),
        );
    }
    let mut feed = build_feed_node("feed", "Feed", "fresh");
    feed.parameters.outlet_temperature_k = Some(300.);
    feed.parameters.outlet_pressure_pa = Some(2e6);
    let mut heater = build_heater_node("heater", "Heater", "fresh", "heated");
    heater.parameters.outlet_temperature_k = Some(340.);
    let mut flash = build_flash_drum_node("flash", "Drum", "heated", "liquid", "vapor");
    flash.parameters.outlet_temperature_k = Some(320.);
    flash.parameters.outlet_pressure_pa = Some(1e6);
    for unit in [feed, heater, flash] {
        fs.units.insert(unit.id.clone(), unit);
    }

    let solve = |f: &Flowsheet| {
        SequentialModularSolver.solve_pr76_controlled(&model, f, &mut UncontrolledSolve)
    };
    let ControlledSolveOutcome::Completed(snapshot) = solve(&fs).unwrap() else {
        panic!("uncancelled endpoint case must converge");
    };
    let inlet = snapshot.stream(&"fresh".into()).unwrap();
    let heated = snapshot.stream(&"heated".into()).unwrap();
    assert_eq!(inlet.temperature_k, 300.);
    assert_eq!(heated.temperature_k, 340.);
    assert_eq!(heated.pressure_pa, inlet.pressure_pa);
    assert_eq!(heated.pressure_pa, 2e6);
    for (unit, temperature, pressure, stream) in [
        ("feed", None, Some(2e6), "fresh"),
        ("feed", Some(300.), None, "fresh"),
        ("heater", Some(340.0_f64.next_up()), None, "heated"),
        ("heater", Some(340.), Some(1e6_f64.next_down()), "heated"),
        ("flash", Some(300.0_f64.next_down()), Some(1e6), "liquid"),
        ("flash", Some(320.), Some(1e6_f64.next_down()), "vapor"),
    ] {
        let mut broken = fs.clone();
        let params = &mut broken
            .units
            .get_mut(&UnitId::from(unit))
            .unwrap()
            .parameters;
        params.outlet_temperature_k = temperature;
        params.outlet_pressure_pa = pressure;
        let err =
            solve(&broken).expect_err("a required stream is outside a zero-kij pair's declaration");
        assert_eq!(
            err.context().diagnostic_code(),
            Some("thermo.pr76.invalid_state")
        );
        assert_eq!(err.context().related_unit_ids(), &[UnitId::from(unit)]);
        assert!(
            err.context()
                .related_stream_ids()
                .contains(&StreamId::from(stream))
        );
        assert_eq!(
            err.context().related_component_ids(),
            &[ComponentId::from("comp-2"), ComponentId::from("comp-3")]
        );
        assert!(err.message().contains(unit) && err.message().contains(stream));
    }
}

#[test]
fn full_pr76_flowsheet_closes_overall_component_mass_and_energy_balances() {
    let model = synthetic_ternary_model();
    let mut flowsheet = Flowsheet::new("PR76 End-to-End Flowsheet");
    add_ternary_components(&mut flowsheet);

    flowsheet.streams.insert(
        StreamId::new("s-fa"),
        MaterialStreamState::from_tpzf(
            "s-fa",
            "Feed A",
            240.0,
            6_000_000.0,
            4.0,
            comp3(0.20, 0.40, 0.40),
        ),
    );
    flowsheet.streams.insert(
        StreamId::new("s-fb"),
        MaterialStreamState::from_tpzf(
            "s-fb",
            "Feed B",
            290.0,
            5_500_000.0,
            6.0,
            comp3(0.40, 0.35, 0.25),
        ),
    );
    for (id, name, p) in [
        ("s-mix", "Mixed", 5_000_000.0),
        ("s-heated", "Heated", 5_000_000.0),
        ("s-valved", "Throttled", 1_500_000.0),
        ("s-liq", "Flash Liquid", 1_500_000.0),
        ("s-vap", "Flash Vapor", 1_500_000.0),
        ("s-vap-a", "Vapor Product A", 1_500_000.0),
        ("s-vap-b", "Vapor Product B", 1_500_000.0),
    ] {
        flowsheet.streams.insert(
            StreamId::new(id),
            MaterialStreamState::from_tpzf(id, name, 300.0, p, 0.0, comp3(0.3, 0.4, 0.3)),
        );
    }

    let feed_a = build_feed_node("u-fa", "Feed A", "s-fa");
    let feed_b = build_feed_node("u-fb", "Feed B", "s-fb");

    let mut mixer = build_mixer_node("u-mix", "Adiabatic Mixer", "s-fa", "s-fb", "s-mix");
    mixer.parameters.outlet_pressure_pa = Some(5_000_000.0);

    let mut heater = build_heater_node("u-heat", "Duty Heater", "s-mix", "s-heated");
    heater.parameters.outlet_pressure_pa = Some(5_000_000.0);

    let mut valve = build_valve_node("u-valve", "JT Valve", "s-heated", "s-valved");
    valve.parameters.outlet_pressure_pa = Some(1_500_000.0);

    let mut flash = build_flash_drum_node("u-flash", "Separator", "s-valved", "s-liq", "s-vap");
    flash.parameters.outlet_temperature_k = Some(305.0);
    flash.parameters.outlet_pressure_pa = Some(1_500_000.0);

    let mut splitter = build_splitter_node("u-split", "Vapor Split", "s-vap", "s-vap-a", "s-vap-b");
    splitter.parameters.outlet_a_split_fraction = Some(0.4);

    for unit in [feed_a, feed_b, mixer, heater, valve, flash, splitter] {
        flowsheet.units.insert(unit.id.clone(), unit);
    }

    let duties = BTreeMap::from([(UnitId::new("u-heat"), 45_000.0)]);
    let ph_options = Pr76PhFlashOptions::default();
    let outcome = SequentialModularSolver
        .solve_pr76_with_options_controlled(
            &model,
            &flowsheet,
            &duties,
            &ph_options,
            &mut UncontrolledSolve,
        )
        .expect("full PR76 flowsheet should converge");

    let ControlledSolveOutcome::Completed(snapshot) = outcome else {
        panic!("uncontrolled solve must complete");
    };
    assert_eq!(snapshot.steps.len(), 7);

    // Every non-feed unit must emit a closed UnitEnergyBalance and no placeholder bubble/dew window.
    for stream in snapshot.streams.values() {
        assert!(stream.bubble_dew_window.is_none());
    }
    let mut total_duty_w = 0.0;
    for step in &snapshot.steps {
        if step.unit_kind != "feed" {
            let balance = step.energy_balance.as_ref().expect("unit energy balance");
            assert!(balance.residual_w.abs() <= 1e-6);
            assert!(balance.scaled_residual.abs() <= 1e-10);
            total_duty_w += balance.heat_duty_w;
        }
    }

    let s_fa = snapshot.stream(&StreamId::new("s-fa")).expect("s-fa");
    let s_fb = snapshot.stream(&StreamId::new("s-fb")).expect("s-fb");
    let s_heated = snapshot
        .stream(&StreamId::new("s-heated"))
        .expect("s-heated");
    let s_valved = snapshot
        .stream(&StreamId::new("s-valved"))
        .expect("s-valved");
    let s_liq = snapshot.stream(&StreamId::new("s-liq")).expect("s-liq");
    let s_va = snapshot.stream(&StreamId::new("s-vap-a")).expect("s-vap-a");
    let s_vb = snapshot.stream(&StreamId::new("s-vap-b")).expect("s-vap-b");

    // Valve must exhibit real Joule-Thomson cooling on flashing expansion.
    assert!(s_valved.temperature_k < s_heated.temperature_k);
    // Separator must produce two positive phases with light component enriched in vapor.
    assert!(s_liq.total_molar_flow_mol_s > 0.0);
    assert!(s_va.total_molar_flow_mol_s > 0.0 && s_vb.total_molar_flow_mol_s > 0.0);
    assert!(
        s_va.overall_mole_fractions[&ComponentId::new("comp-1")]
            > s_liq.overall_mole_fractions[&ComponentId::new("comp-1")]
    );

    // Overall per-component molar balance across the entire flowsheet boundary.
    for comp_id in ["comp-1", "comp-2", "comp-3"] {
        let id = ComponentId::new(comp_id);
        let in_flow = s_fa.total_molar_flow_mol_s * s_fa.overall_mole_fractions[&id]
            + s_fb.total_molar_flow_mol_s * s_fb.overall_mole_fractions[&id];
        let out_flow = s_liq.total_molar_flow_mol_s * s_liq.overall_mole_fractions[&id]
            + s_va.total_molar_flow_mol_s * s_va.overall_mole_fractions[&id]
            + s_vb.total_molar_flow_mol_s * s_vb.overall_mole_fractions[&id];
        assert!(
            (out_flow - in_flow).abs() < 1e-10,
            "flowsheet component {comp_id} imbalance: in={in_flow}, out={out_flow}"
        );
    }

    // Overall energy balance across the entire flowsheet boundary: H_out - H_in - sum(Q) == 0.
    let h_in =
        pr76_enthalpy_flow_w(s_fa).expect("h_fa") + pr76_enthalpy_flow_w(s_fb).expect("h_fb");
    let h_out = pr76_enthalpy_flow_w(s_liq).expect("h_liq")
        + pr76_enthalpy_flow_w(s_va).expect("h_va")
        + pr76_enthalpy_flow_w(s_vb).expect("h_vb");
    let flowsheet_energy_residual = (h_out - h_in) - total_duty_w;
    let energy_scale = (h_in.abs() + h_out.abs() + total_duty_w.abs()).max(1.0);
    assert!(
        flowsheet_energy_residual.abs() <= 1e-5,
        "flowsheet overall energy residual={flowsheet_energy_residual:e} W"
    );
    assert!(
        (flowsheet_energy_residual / energy_scale).abs() <= 1e-9,
        "flowsheet scaled energy residual={:e}",
        flowsheet_energy_residual / energy_scale
    );
}

#[test]
fn adiabatic_flash_followed_by_isobaric_adiabatic_remix_restores_exact_feed_state() {
    let model = synthetic_ternary_model();
    let mut flowsheet = Flowsheet::new("Adiabatic Flash + Remix");
    add_ternary_components(&mut flowsheet);

    let feed_t = 300.0;
    let p = 2_000_000.0;
    let feed_z = comp3(0.35, 0.35, 0.30);

    flowsheet.streams.insert(
        StreamId::new("s-feed"),
        MaterialStreamState::from_tpzf("s-feed", "Feed", feed_t, p, 10.0, feed_z.clone()),
    );
    for (id, name) in [
        ("s-liq", "Liquid"),
        ("s-vap", "Vapor"),
        ("s-remix", "Remixed"),
    ] {
        flowsheet.streams.insert(
            StreamId::new(id),
            MaterialStreamState::from_tpzf(id, name, feed_t, p, 0.0, feed_z.clone()),
        );
    }

    let feed = build_feed_node("u-feed", "Feed", "s-feed");
    let mut flash = build_flash_drum_node("u-flash", "Adiabatic Flash", "s-feed", "s-liq", "s-vap");
    flash.parameters.outlet_pressure_pa = Some(p);
    let mut remix = build_mixer_node("u-remix", "Adiabatic Remix", "s-liq", "s-vap", "s-remix");
    remix.parameters.outlet_pressure_pa = Some(p);

    for unit in [feed, flash, remix] {
        flowsheet.units.insert(unit.id.clone(), unit);
    }

    let outcome = SequentialModularSolver
        .solve_pr76_controlled(&model, &flowsheet, &mut UncontrolledSolve)
        .expect("adiabatic flash + remix should converge");
    let ControlledSolveOutcome::Completed(snapshot) = outcome else {
        panic!("must complete");
    };

    let s_feed = snapshot.stream(&StreamId::new("s-feed")).expect("feed");
    let s_liq = snapshot.stream(&StreamId::new("s-liq")).expect("liq");
    let s_vap = snapshot.stream(&StreamId::new("s-vap")).expect("vap");
    let s_remix = snapshot.stream(&StreamId::new("s-remix")).expect("remix");

    assert!(s_liq.total_molar_flow_mol_s > 0.0 && s_vap.total_molar_flow_mol_s > 0.0);
    assert!((s_remix.temperature_k - s_feed.temperature_k).abs() < 1e-4);
    assert!((s_remix.total_molar_flow_mol_s - s_feed.total_molar_flow_mol_s).abs() < 1e-12);
    for (id, expected) in &s_feed.overall_mole_fractions {
        assert!((s_remix.overall_mole_fractions[id] - expected).abs() < 1e-12);
    }
    let h_feed = pr76_enthalpy_flow_w(s_feed).expect("h_feed");
    let h_remix = pr76_enthalpy_flow_w(s_remix).expect("h_remix");
    assert!((h_remix - h_feed).abs() < 1e-6);
}
