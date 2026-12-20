//! Conformance and energy-closure tests for PR76 composition-dependent PH flash.
//!
//! All component parameters below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`).
//! Round-trip TP <-> PH checks verify internal numerical consistency and energy balance closure,
//! separate from independent experimental enthalpy benchmarks.

use rf_flash::FlashPhaseRegion;
use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76PhFlashOptions,
    evaluate_pr76_mixture_enthalpy_at_tp, solve_pr76_ph_flash,
};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPhaseRootPreference,
    PrPureComponentParameters,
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
                ),
                synthetic_component(
                    "comp-heavy",
                    "Synthetic Heavy",
                    370.0,
                    4_250_000.0,
                    0.155,
                    0.044,
                ),
            ],
            vec![PrBinaryInteractionRecord::cited(
                "comp-light",
                "comp-heavy",
                0.014,
                synthetic_provenance("synthetic-kij"),
            )],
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
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid light Cp");

    let cp_heavy = ComponentIdealGasEnthalpyModel::new(
        "comp-heavy",
        vec![
            IdealGasCpSegment::polynomial(150.0..=350.0, [42.0, 0.10, 0.0, 0.0, 0.0]),
            IdealGasCpSegment::polynomial(350.0..=600.0, [28.0, 0.14, 0.0, 0.0, 0.0]),
        ],
        EnthalpyReferenceState::zero_at(298.15),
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

#[test]
fn pure_component_ph_uniquely_resolves_latent_heat_two_phase_vapor_fraction() {
    let tc = 370.0;
    let pc = 4_250_000.0;
    let omega = 0.155;
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            synthetic_gas_constant(),
            vec![synthetic_component(
                "pure-c", "Pure C", tc, pc, omega, 0.044,
            )],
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
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("pure Cp");
    let model = Pr76EnthalpyModel::new(eos, vec![cp]).expect("pure enthalpy model");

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
