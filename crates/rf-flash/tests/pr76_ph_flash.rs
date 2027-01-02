//! Conformance and energy-closure tests for PR76 composition-dependent PH flash.
//!
//! All component parameters below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`).
//! Round-trip TP <-> PH checks verify internal numerical consistency and energy balance closure,
//! separate from independent experimental enthalpy benchmarks.

use rf_flash::FlashPhaseRegion;
use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76PhFlashOptions, Pr76SaturationOptions,
    evaluate_pr76_mixture_enthalpy_at_tp, solve_pr76_bubble_pressure, solve_pr76_ph_flash,
};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPhaseRootPreference,
    PrPureComponentParameters, ValidityDomain,
};

fn synthetic_provenance(source: &str) -> ParameterProvenance {
    ParameterProvenance::new(source, "synthetic-v1", ParameterBasisKind::SyntheticTest)
}

fn synthetic_gas_constant() -> GasConstantSpec {
    GasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r"))
}

fn synthetic_component(
    id: &str,
    name: &str,
    tc: f64,
    pc: f64,
    omega: f64,
    mw: f64,
) -> PrPureComponentParameters {
    PrPureComponentParameters::new(
        id,
        name,
        tc,
        pc,
        omega,
        mw,
        synthetic_provenance("synthetic-pure"),
    )
}

fn binary_enthalpy_model() -> Pr76EnthalpyModel {
    binary_enthalpy_model_at(298.15)
}

fn binary_enthalpy_model_at(reference_temperature_k: f64) -> Pr76EnthalpyModel {
    binary_with_domains(
        reference_temperature_k,
        ValidityDomain::undeclared(),
        ValidityDomain::undeclared(),
    )
}

fn binary_with_domains(
    reference_temperature_k: f64,
    pure: ValidityDomain,
    pair: ValidityDomain,
) -> Pr76EnthalpyModel {
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            synthetic_gas_constant(),
            vec![
                synthetic_component(
                    "comp-light",
                    "Synthetic Light",
                    195.0,
                    4_550_000.0,
                    0.015,
                    0.016,
                )
                .with_validity_domain(pure),
                synthetic_component(
                    "comp-heavy",
                    "Synthetic Heavy",
                    370.0,
                    4_250_000.0,
                    0.155,
                    0.044,
                ),
            ],
            vec![
                PrBinaryInteractionRecord::cited(
                    "comp-light",
                    "comp-heavy",
                    0.014,
                    synthetic_provenance("synthetic-kij"),
                )
                .with_validity_domain(pair),
            ],
        )
        .expect("valid binary set"),
    )
    .expect("valid binary EOS");

    let cp_light = ComponentIdealGasEnthalpyModel::new(
        "comp-light",
        vec![
            IdealGasCpSegment::polynomial(150.0..=350.0, [28.0, 0.03, 0.0, 0.0, 0.0]),
            IdealGasCpSegment::polynomial(350.0..=600.0, [21.0, 0.05, 0.0, 0.0, 0.0]),
        ],
        EnthalpyReferenceState::zero_at(reference_temperature_k),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid light Cp");

    let cp_heavy = ComponentIdealGasEnthalpyModel::new(
        "comp-heavy",
        vec![
            IdealGasCpSegment::polynomial(150.0..=350.0, [42.0, 0.10, 0.0, 0.0, 0.0]),
            IdealGasCpSegment::polynomial(350.0..=600.0, [28.0, 0.14, 0.0, 0.0, 0.0]),
        ],
        EnthalpyReferenceState::zero_at(reference_temperature_k),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid heavy Cp");

    Pr76EnthalpyModel::new(eos, vec![cp_light, cp_heavy]).expect("valid binary enthalpy model")
}

#[test]
fn binary_tp_to_ph_round_trip_recovers_temperature_phase_and_energy_across_all_regions() {
    let model = binary_enthalpy_model();
    let z = [0.45, 0.55];
    let tp_opts = Pr76FlashOptions::default();
    let ph_opts = Pr76PhFlashOptions::default();

    let cases = [
        (210.0, 5_000_000.0, FlashPhaseRegion::LiquidOnly),
        (280.0, 2_000_000.0, FlashPhaseRegion::TwoPhase),
        (410.0, 500_000.0, FlashPhaseRegion::VaporOnly),
        (500.0, 12_000_000.0, FlashPhaseRegion::VaporOnly),
    ];

    for (t_expected, p, expected_region) in cases {
        let forward = evaluate_pr76_mixture_enthalpy_at_tp(&model, t_expected, p, &z, &tp_opts)
            .expect("forward TP enthalpy");
        assert_eq!(forward.phase_region, expected_region);

        let ph = solve_pr76_ph_flash(
            &model,
            p,
            forward.computed_molar_enthalpy_j_per_mol,
            &z,
            &ph_opts,
        )
        .expect("PH flash should converge");

        assert_eq!(ph.phase_region, expected_region);
        assert!(
            (ph.temperature_k - t_expected).abs() < 1e-4,
            "round-trip T mismatch at expected {t_expected} K, P={p}: got {}",
            ph.temperature_k
        );
        assert!(
            ph.enthalpy_residual_j_per_mol.abs() <= ph_opts.enthalpy_tolerance_j_per_mol,
            "energy closure residual too large: {:e}",
            ph.enthalpy_residual_j_per_mol
        );

        if let (Pr76FlashPhaseState::TwoPhase(fwd_tp), Pr76FlashPhaseState::TwoPhase(ph_tp)) =
            (&forward.phase_state, &ph.phase_state)
        {
            assert!((fwd_tp.vapor_fraction - ph_tp.vapor_fraction).abs() < 1e-6);
            assert!(
                ph.vapor_molar_enthalpy_j_per_mol.expect("vapor h")
                    > ph.liquid_molar_enthalpy_j_per_mol.expect("liquid h")
            );
        }
    }
}

#[test]
fn narrow_binary_ph_bracket_cannot_substitute_for_enthalpy_closure() {
    let model = binary_enthalpy_model();
    let z = [0.45, 0.55];
    let p = 500_000.0;
    let mut options = Pr76PhFlashOptions {
        temperature_bounds_k: Some(410.0..=410.005),
        temperature_tolerance_k: 0.01,
        max_outer_iterations: 1,
        ..Default::default()
    };
    let enthalpy = |t| {
        evaluate_pr76_mixture_enthalpy_at_tp(&model, t, p, &z, &options.tp_flash)
            .unwrap()
            .computed_molar_enthalpy_j_per_mol
    };
    // The first trial bisects the interval. Curvature leaves a small but
    // measurable energy imbalance even though the temperature bracket is narrow.
    let target = 0.5 * (enthalpy(410.0) + enthalpy(410.005));
    let gap = (enthalpy(410.0025) - target).abs();
    assert!(gap > options.enthalpy_tolerance_j_per_mol);
    assert!(gap < 10.0 * options.enthalpy_tolerance_j_per_mol);

    let error = solve_pr76_ph_flash(&model, p, target, &z, &options)
        .expect_err("one trial cannot close the enthalpy balance");
    assert_eq!(
        error.context().diagnostic_code(),
        Some("flash.pr76.ph_not_converged")
    );
    options.max_outer_iterations = Pr76PhFlashOptions::default().max_outer_iterations;
    let result = solve_pr76_ph_flash(&model, p, target, &z, &options).unwrap();
    assert!(result.outer_iterations > 1);
    assert!(result.enthalpy_residual_j_per_mol.abs() <= options.enthalpy_tolerance_j_per_mol);
}

#[test]
fn binary_gas_heating_and_finite_throttling_match_pressure_integrals_of_volume() {
    let model = binary_enthalpy_model_at(300.0);
    let z = [0.65, 0.35];
    let (cold, hot) = (390.0, 450.0);
    let (high, low) = (6_000_000.0, 500_000.0);
    // J/mol. Leave room for both endpoint integrals and the PH solve.
    let drift_limit = 1e-6;
    let energy_limit = 10.0 * drift_limit;

    // At fixed composition, dH/dP|T = V - T dV/dT|P. Integrate from the
    // ideal-gas limit using two Gauss nodes per panel to avoid P = 0.
    let departure = |t: f64, p: f64, panels: u32, dt: f64| {
        let width = p / f64::from(panels);
        let integrand = |pressure| {
            let volume = |temp| {
                let state = model
                    .eos()
                    .evaluate_phase(temp, pressure, &z, PrPhaseRootPreference::VaporLike)
                    .expect("single gas root on pressure path");
                assert_eq!(state.physical_roots.len(), 1);
                state.molar_volume_m3_per_mol
            };
            let slope = |h| (volume(t + h) - volume(t - h)) / (2.0 * h);
            volume(t) - t * (4.0 * slope(dt / 2.0) - slope(dt)) / 3.0
        };
        let offset = width / (2.0 * 3.0_f64.sqrt());
        (0..panels)
            .map(|i| {
                let mid = (f64::from(i) + 0.5) * width;
                (integrand(mid - offset) + integrand(mid + offset)) * width / 2.0
            })
            .sum::<f64>()
    };

    let reference_h = |t: f64, p: f64| {
        assert!((cold..=hot).contains(&t));
        // Exact integrals of both linear Cp segments from 300 K, split at 350 K.
        let light = 50.0 * (28.0 + 0.03 * 325.0) + (t - 350.0) * (21.0 + 0.025 * (t + 350.0));
        let heavy = 50.0 * (42.0 + 0.10 * 325.0) + (t - 350.0) * (28.0 + 0.07 * (t + 350.0));
        let residual = departure(t, p, 32, 0.5);
        // Refine pressure and temperature independently before comparing enthalpies.
        let dp_drift = (residual - departure(t, p, 16, 0.5)).abs();
        let dt_drift = (residual - departure(t, p, 32, 1.0)).abs();
        println!(
            "T={t} K, P={p} Pa, pressure drift={dp_drift:e}, temperature drift={dt_drift:e} J/mol"
        );
        assert!(dp_drift < drift_limit && dt_drift < drift_limit);
        z[0] * light + z[1] * heavy + residual
    };
    let gas_h = |t| {
        let tp =
            evaluate_pr76_mixture_enthalpy_at_tp(&model, t, high, &z, &Pr76FlashOptions::default())
                .expect("isobaric heating");
        assert_eq!(tp.phase_region, FlashPhaseRegion::VaporOnly);
        tp.computed_molar_enthalpy_j_per_mol
    };
    let inlet_h = reference_h(hot, high);
    let increment = inlet_h - reference_h(cold, high);
    assert!(increment > 0.0);
    let hot_h = gas_h(hot);
    assert!((hot_h - inlet_h).abs() < energy_limit);
    let increment_error = hot_h - gas_h(cold) - increment;
    assert!(increment_error.abs() < energy_limit);

    let options = Pr76PhFlashOptions::default();
    let outlet = solve_pr76_ph_flash(&model, low, inlet_h, &z, &options).expect("gas throttle");
    assert_eq!(outlet.phase_region, FlashPhaseRegion::VaporOnly);
    assert_eq!(outlet.pressure_pa, low);
    assert!(outlet.temperature_k < hot);
    assert!(outlet.enthalpy_residual_j_per_mol.abs() <= options.enthalpy_tolerance_j_per_mol);
    let closure = reference_h(outlet.temperature_k, low) - inlet_h;
    println!(
        "increment={increment} J/mol, difference={increment_error:e} J/mol, outlet={} K, closure={closure:e} J/mol",
        outlet.temperature_k
    );
    assert!(closure.abs() < energy_limit);
}

#[test]
fn isenthalpic_throttling_flashes_pressurized_liquid_with_cooling_and_energy_conservation() {
    let model = binary_enthalpy_model();
    let z = [0.25, 0.75];
    let inlet = evaluate_pr76_mixture_enthalpy_at_tp(
        &model,
        280.0,
        6_000_000.0,
        &z,
        &Pr76FlashOptions::default(),
    )
    .expect("pressurized liquid inlet");
    assert_eq!(inlet.phase_region, FlashPhaseRegion::LiquidOnly);

    // Isenthalpic pressure drop across a valve into the two-phase region.
    let outlet = solve_pr76_ph_flash(
        &model,
        1_000_000.0,
        inlet.computed_molar_enthalpy_j_per_mol,
        &z,
        &Pr76PhFlashOptions::default(),
    )
    .expect("isenthalpic throttle PH flash");

    assert_eq!(outlet.phase_region, FlashPhaseRegion::TwoPhase);
    assert!(
        outlet.temperature_k < inlet.temperature_k,
        "throttling flashing liquid should cool: inlet={} K, outlet={} K",
        inlet.temperature_k,
        outlet.temperature_k
    );
    assert!(outlet.enthalpy_residual_j_per_mol.abs() <= 1e-4);
}

#[test]
fn heater_duty_sweep_increases_temperature_monotonically_through_phase_change() {
    let model = binary_enthalpy_model();
    let z = [0.25, 0.75];
    let p = 2_000_000.0;
    let start =
        evaluate_pr76_mixture_enthalpy_at_tp(&model, 180.0, p, &z, &Pr76FlashOptions::default())
            .expect("cold liquid start");
    let end =
        evaluate_pr76_mixture_enthalpy_at_tp(&model, 420.0, p, &z, &Pr76FlashOptions::default())
            .expect("hot vapor end");
    assert_eq!(start.phase_region, FlashPhaseRegion::LiquidOnly);
    assert_eq!(end.phase_region, FlashPhaseRegion::VaporOnly);

    let mut prev_t = 0.0;
    let mut saw_liquid = false;
    let mut saw_two_phase = false;
    let mut saw_vapor = false;

    for step in 0..=8 {
        let frac = f64::from(step) / 8.0;
        let h_target = start.computed_molar_enthalpy_j_per_mol
            + frac
                * (end.computed_molar_enthalpy_j_per_mol - start.computed_molar_enthalpy_j_per_mol);
        let res = solve_pr76_ph_flash(&model, p, h_target, &z, &Pr76PhFlashOptions::default())
            .expect("duty sweep point");
        assert!(res.temperature_k > prev_t);
        assert!(res.enthalpy_residual_j_per_mol.abs() <= 1e-4);
        prev_t = res.temperature_k;
        match res.phase_region {
            FlashPhaseRegion::LiquidOnly => saw_liquid = true,
            FlashPhaseRegion::TwoPhase => saw_two_phase = true,
            FlashPhaseRegion::VaporOnly => saw_vapor = true,
        }
    }
    assert!(saw_liquid && saw_two_phase && saw_vapor);
}

fn pure_enthalpy_model(reference_temperature_k: f64) -> Pr76EnthalpyModel {
    pure_with_domain(reference_temperature_k, ValidityDomain::undeclared())
}

fn pure_with_domain(reference_temperature_k: f64, domain: ValidityDomain) -> Pr76EnthalpyModel {
    let tc = 370.0;
    let pc = 4_250_000.0;
    let omega = 0.155;
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            synthetic_gas_constant(),
            vec![
                synthetic_component("pure-c", "Pure C", tc, pc, omega, 0.044)
                    .with_validity_domain(domain),
            ],
            vec![],
        )
        .expect("pure set"),
    )
    .expect("pure EOS");
    let cp = ComponentIdealGasEnthalpyModel::new(
        "pure-c",
        vec![IdealGasCpSegment::polynomial(
            180.0..=500.0,
            [40.0, 0.08, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(reference_temperature_k),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("pure Cp");
    Pr76EnthalpyModel::new(eos, vec![cp]).expect("pure enthalpy model")
}

#[test]
fn pure_component_ph_uniquely_resolves_latent_heat_two_phase_vapor_fraction() {
    let model = pure_enthalpy_model(298.15);
    let tc = model.eos().parameters().components()[0].critical_temperature_k;

    // Pick a subcritical pressure well inside [180, 370] K saturation range.
    let p = 500_000.0;
    let t_est = 0.75 * tc;
    // Use PH flash at midpoint between cold liquid (200 K) and hot vapor (400 K).
    let h_cold = model
        .evaluate_phase_enthalpy(200.0, p, &[1.0], PrPhaseRootPreference::LiquidLike)
        .expect("cold liquid")
        .molar_enthalpy_j_per_mol;
    let h_hot = model
        .evaluate_phase_enthalpy(400.0, p, &[1.0], PrPhaseRootPreference::VaporLike)
        .expect("hot vapor")
        .molar_enthalpy_j_per_mol;
    let mid_res = solve_pr76_ph_flash(
        &model,
        p,
        0.5 * (h_cold + h_hot),
        &[1.0],
        &Pr76PhFlashOptions::default(),
    )
    .expect("pure two-phase PH flash");
    assert_eq!(mid_res.phase_region, FlashPhaseRegion::TwoPhase);
    let t_sat = mid_res.temperature_k;
    assert!(t_sat > 200.0 && t_sat < tc && (t_sat - t_est).abs() < 60.0);

    let h_liq_sat = mid_res
        .liquid_molar_enthalpy_j_per_mol
        .expect("h_L at T_sat");
    let h_vap_sat = mid_res
        .vapor_molar_enthalpy_j_per_mol
        .expect("h_V at T_sat");
    assert!(h_vap_sat > h_liq_sat);

    for expected_beta in [0.25, 0.70] {
        let h_target = (1.0 - expected_beta) * h_liq_sat + expected_beta * h_vap_sat;
        let res = solve_pr76_ph_flash(&model, p, h_target, &[1.0], &Pr76PhFlashOptions::default())
            .expect("pure latent heat point");
        assert_eq!(res.phase_region, FlashPhaseRegion::TwoPhase);
        assert!((res.temperature_k - t_sat).abs() < 1e-9);
        assert!(res.enthalpy_residual_j_per_mol.abs() < 1e-8);
        let Pr76FlashPhaseState::TwoPhase(tp) = &res.phase_state else {
            panic!("expected two-phase state");
        };
        assert!((tp.vapor_fraction - expected_beta).abs() < 1e-10);
    }

    // Subcooled liquid and superheated vapor outside the latent-heat window.
    let subcooled = solve_pr76_ph_flash(
        &model,
        p,
        h_cold + 500.0,
        &[1.0],
        &Pr76PhFlashOptions::default(),
    )
    .expect("pure subcooled");
    assert_eq!(subcooled.phase_region, FlashPhaseRegion::LiquidOnly);
    assert!(subcooled.temperature_k < t_sat);

    let superheated = solve_pr76_ph_flash(
        &model,
        p,
        h_hot - 500.0,
        &[1.0],
        &Pr76PhFlashOptions::default(),
    )
    .expect("pure superheated");
    assert_eq!(superheated.phase_region, FlashPhaseRegion::VaporOnly);
    assert!(superheated.temperature_k > t_sat);
}

#[test]
fn pure_ph_matches_clapeyron_latent_heat_and_gibbs_helmholtz_liquid_anchor() {
    // Synthetic EOS identity check. Neither the PH solver nor its enthalpy evaluator
    // contributes to the target, and no experimental accuracy is inferred.
    let t = 320.0;
    let t_ref = 300.0;
    let model = pure_enthalpy_model(t_ref);
    let eos = model.eos();
    let z = [1.0];
    let sat_opts = Pr76SaturationOptions {
        equilibrium_tolerance: 1e-12,
        variable_relative_tolerance: 1e-12,
        ..Default::default()
    };
    let saturation = |temperature| {
        let sat = solve_pr76_bubble_pressure(eos, temperature, &z, &sat_opts)
            .expect("subcritical pure saturation");
        assert!(sat.max_fugacity_residual <= sat_opts.equilibrium_tolerance);
        assert!(
            sat.vapor_evaluation.molar_volume_m3_per_mol
                > sat.liquid_evaluation.molar_volume_m3_per_mol
        );
        sat
    };
    let sat = saturation(t);
    let p = sat.pressure_pa;

    // Central differences have O(h²) error. Check the factor of four on halving h.
    // For O(h⁴) Richardson estimates the fine truncation error is about 1/15 of
    // the drift. Bound the full drift to leave room for saturation solver noise.
    let relative_tolerance = 1e-8;
    let slope = |name: &str, sample: &dyn Fn(f64) -> f64| {
        let [a, b, c] = [1.0, 0.5, 0.25].map(|h| (sample(t + h) - sample(t - h)) / (2.0 * h));
        let ratio = (a - b) / (b - c);
        let coarse = (4.0 * b - a) / 3.0;
        let fine = (4.0 * c - b) / 3.0;
        let drift = ((coarse - fine) / fine).abs();
        println!("{name}: ratio={ratio}, relative Richardson drift={drift:e}, slope={fine}");
        assert!((3.8..4.2).contains(&ratio), "{name}: slope ratio {ratio}");
        assert!(
            drift < relative_tolerance,
            "{name}: relative slope drift {drift:e}"
        );
        fine
    };
    let dp_dt = slope("Psat", &|temp| saturation(temp).pressure_pa);
    let dv = sat.vapor_evaluation.molar_volume_m3_per_mol
        - sat.liquid_evaluation.molar_volume_m3_per_mol;
    let latent = t * dv * dp_dt;
    assert!(latent > 0.0);

    // Hold P fixed for the liquid Gibbs-Helmholtz derivative.
    let dg_dt = slope("Gres_L/RT", &|temp| {
        let liquid = eos
            .evaluate_phase(temp, p, &z, PrPhaseRootPreference::LiquidLike)
            .unwrap();
        assert!(liquid.physical_roots.len() >= 2);
        assert_eq!(liquid.selected_root, liquid.physical_roots[0]);
        liquid.residual_gibbs_over_rt
    });
    // Analytic integral of the fixture's Cp = 40 + 0.08 T in J/(mol K).
    let ideal_h = (t - t_ref) * (40.0 + 0.04 * (t + t_ref));
    let liquid_h = ideal_h - eos.parameters().gas_constant().value_j_per_mol_k * t * t * dg_dt;
    let beta = 0.4;
    let target = liquid_h + beta * latent;
    let opts = Pr76PhFlashOptions::default();
    let ph =
        solve_pr76_ph_flash(&model, p, target, &z, &opts).expect("pure PH from independent target");
    assert_eq!(ph.phase_region, FlashPhaseRegion::TwoPhase);
    let Pr76FlashPhaseState::TwoPhase(split) = &ph.phase_state else {
        panic!("expected pure liquid and vapor");
    };
    assert_eq!(split.liquid.mole_fractions, z);
    assert_eq!(split.vapor.mole_fractions, z);
    let h_l = ph.liquid_molar_enthalpy_j_per_mol.unwrap();
    let h_v = ph.vapor_molar_enthalpy_j_per_mol.unwrap();
    let latent_error = ((h_v - h_l) / latent - 1.0).abs();
    println!(
        "Psat={p} Pa, latent={latent} J/mol, relative latent error={latent_error:e}, liquid difference={:e} J/mol, T={:.12} K, beta={:.12}",
        h_l - liquid_h,
        ph.temperature_k,
        split.vapor_fraction
    );
    assert!(
        latent_error < relative_tolerance,
        "relative latent heat error {latent_error:e}"
    );
    // Scale enthalpy discrepancies by the latent heat that sets the lever rule.
    assert!((h_l - liquid_h).abs() < relative_tolerance * latent);
    // Pure PH bisects to 1e-11 times T (3.2e-9 K here) and inverts a numerical Psat.
    assert!((ph.temperature_k - t).abs() < 1e-8);
    assert!((split.vapor_fraction - beta).abs() < relative_tolerance);
    assert!((split.liquid_fraction - (1.0 - beta)).abs() < relative_tolerance);
    assert!(
        (ph.computed_molar_enthalpy_j_per_mol - target).abs() <= opts.enthalpy_tolerance_j_per_mol
    );
}

#[test]
fn rejects_out_of_domain_target_enthalpy_without_extrapolation() {
    let model = binary_enthalpy_model();
    let z = [0.45, 0.55];
    let p = 2_000_000.0;

    let too_low = solve_pr76_ph_flash(&model, p, -1_000_000.0, &z, &Pr76PhFlashOptions::default())
        .expect_err("target enthalpy below T_min must be rejected");
    assert_eq!(
        too_low.context().diagnostic_code(),
        Some("flash.pr76.ph_target_outside_domain")
    );

    let too_high = solve_pr76_ph_flash(&model, p, 1_000_000.0, &z, &Pr76PhFlashOptions::default())
        .expect_err("target enthalpy above T_max must be rejected");
    assert_eq!(
        too_high.context().diagnostic_code(),
        Some("flash.pr76.ph_target_outside_domain")
    );
}

#[test]
fn ph_intersects_declared_eos_cp_and_request_before_tp_evaluations() {
    let model = binary_with_domains(
        298.15,
        ValidityDomain::undeclared().with_temperature_range_k(275.0..=480.0),
        ValidityDomain::undeclared()
            .with_temperature_range_k(260.0..=300.0)
            .with_pressure_range_pa(1e6..=2e6),
    );
    let p = 2e6;
    let z = [0.45, 0.55];
    let options = Pr76PhFlashOptions {
        temperature_bounds_k: Some(270.0..=310.0),
        ..Default::default()
    };
    let tp = |t| evaluate_pr76_mixture_enthalpy_at_tp(&model, t, p, &z, &options.tp_flash);
    let solve = |h| solve_pr76_ph_flash(&model, p, h, &z, &options);
    let low = tp(275.0).unwrap().computed_molar_enthalpy_j_per_mol;
    let high = tp(300.0).unwrap().computed_molar_enthalpy_j_per_mol;
    // Both endpoint probes must match the exact TP enthalpies on the
    // intersection, even though the Cp window extends from 150 to 600 K.
    for (h, t, n) in [(low, 275.0, 1), (high, 300.0, 2)] {
        let result = solve(h).unwrap();
        assert_eq!(result.temperature_k, t);
        assert_eq!(result.outer_iterations, n);
    }
    let target = tp(280.0).unwrap().computed_molar_enthalpy_j_per_mol;
    let result = solve(target).unwrap();
    assert!((result.temperature_k - 280.0).abs() < 1e-5);
    assert!(result.enthalpy_residual_j_per_mol.abs() <= options.enthalpy_tolerance_j_per_mol);
    assert!(result.outer_iterations > 2);
    for (h, ids) in [
        (low - 1.0, vec!["comp-light"]),
        (high + 1.0, vec!["comp-heavy", "comp-light"]),
    ] {
        let err = solve(h).unwrap_err();
        assert_eq!(err.code(), rf_types::ErrorCode::Flash);
        assert_eq!(
            err.context().diagnostic_code(),
            Some("flash.pr76.ph_target_outside_domain")
        );
        assert!(err.message().contains("EOS"));
        assert!(err.message().contains("[275, 300] K"));
        assert_eq!(
            err.context()
                .related_component_ids()
                .iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>(),
            ids
        );
    }
    let only_request = Pr76PhFlashOptions {
        temperature_bounds_k: Some(276.0..=299.0),
        ..Default::default()
    };
    let err = solve_pr76_ph_flash(&model, p, high, &z, &only_request).unwrap_err();
    assert_eq!(
        err.context().diagnostic_code(),
        Some("flash.pr76.ph_target_outside_domain")
    );
    assert!(err.context().related_component_ids().is_empty());
    let err = solve_pr76_ph_flash(&model, p.next_up(), low, &z, &options).unwrap_err();
    assert_eq!(
        err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );
    assert!(err.message().contains("[1000000, 2000000] Pa"));
    let err = tp(300.0_f64.next_up()).unwrap_err();
    assert_eq!(
        err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );
}

#[test]
fn ph_requires_positive_width_but_tp_allows_a_shared_endpoint() {
    for pair_low in [300.0, 301.0] {
        let model = binary_with_domains(
            298.15,
            ValidityDomain::undeclared().with_temperature_range_k(270.0..=300.0),
            ValidityDomain::undeclared().with_temperature_range_k(pair_low..=350.0),
        );
        let opts = Pr76PhFlashOptions {
            temperature_bounds_k: Some(260.0..=360.0),
            ..Default::default()
        };
        let z = [0.45, 0.55];
        let tp = evaluate_pr76_mixture_enthalpy_at_tp(&model, 300.0, 2e6, &z, &opts.tp_flash);
        assert_eq!(tp.is_ok(), pair_low == 300.0);
        let err = solve_pr76_ph_flash(&model, 2e6, 0.0, &z, &opts).unwrap_err();
        assert_eq!(
            err.context().diagnostic_code(),
            Some("flash.pr76.ph_search_domain_empty")
        );
        for expected in [
            "Cp [150, 600] K",
            "requested [260, 360] K",
            "EOS",
            "comp-light",
            "comp-heavy",
        ] {
            assert!(err.message().contains(expected), "{err}");
        }
    }
}

#[test]
fn pure_ph_and_saturation_use_only_the_declared_search_interval() {
    use rf_flash::pr76::{
        solve_pr76_bubble_temperature, solve_pr76_dew_pressure, solve_pr76_dew_temperature,
    };
    let reference = pure_enthalpy_model(298.15);
    let opts = Pr76SaturationOptions::default();
    let z = [1.0];
    let t = 320.0;
    let baseline = solve_pr76_bubble_pressure(reference.eos(), t, &z, &opts).unwrap();
    let p = baseline.pressure_pa;
    // At the Wilson seed the nested Psat search needs a state outside the
    // pressure interval, even though the requested P admits a valid solution.
    let component = &reference.eos().parameters().components()[0];
    let seed_k = component.critical_temperature_k
        / (1.0
            - (p / component.critical_pressure_pa).ln()
                / (5.373 * (1.0 + component.acentric_factor)));
    assert!((316.0..=325.0).contains(&seed_k));
    let nested = solve_pr76_bubble_pressure(reference.eos(), seed_k, &z, &opts).unwrap();
    assert!((nested.pressure_pa - p).abs() > 1.0);
    let model = pure_with_domain(
        298.15,
        ValidityDomain::undeclared()
            .with_temperature_range_k(316.0..=325.0)
            .with_pressure_range_pa(p - 1.0..=p + 1.0),
    );
    let eos = model.eos();
    let h = |pref| {
        model
            .evaluate_phase_enthalpy(t, p, &z, pref)
            .unwrap()
            .molar_enthalpy_j_per_mol
    };
    let target = 0.5 * (h(PrPhaseRootPreference::LiquidLike) + h(PrPhaseRootPreference::VaporLike));
    let result =
        solve_pr76_ph_flash(&model, p, target, &z, &Pr76PhFlashOptions::default()).unwrap();
    assert_eq!(result.phase_region, FlashPhaseRegion::TwoPhase);
    assert!((result.temperature_k - t).abs() < 1e-7);
    assert!(result.enthalpy_residual_j_per_mol.abs() < 1e-7);
    for solve in [solve_pr76_bubble_pressure, solve_pr76_dew_pressure] {
        let found = solve(eos, t, &z, &opts).unwrap();
        assert!((found.pressure_pa - p).abs() < 1e-3);
        let err = solve(eos, 315.0, &z, &opts).unwrap_err();
        assert_eq!(
            err.context().diagnostic_code(),
            Some("thermo.pr76.invalid_state")
        );
    }
    for solve in [solve_pr76_bubble_temperature, solve_pr76_dew_temperature] {
        let found = solve(eos, p, &z, &opts).unwrap();
        assert!((found.temperature_k - t).abs() < 1e-7);
        assert!(found.max_fugacity_residual <= opts.equilibrium_tolerance);
        let err = solve(eos, p + 2.0, &z, &opts).unwrap_err();
        assert_eq!(
            err.context().diagnostic_code(),
            Some("thermo.pr76.invalid_state")
        );
    }
}
