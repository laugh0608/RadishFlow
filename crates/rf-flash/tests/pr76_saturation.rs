//! Synthetic thermodynamic consistency and contract tests for PR76
//! bubble-point and dew-point pressure/temperature solvers (`rf_flash::pr76`).

use rf_flash::FlashPhaseRegion;
use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76SaturationKind, Pr76SaturationOptions,
    solve_pr76_bubble_pressure, solve_pr76_bubble_temperature, solve_pr76_dew_pressure,
    solve_pr76_dew_temperature, solve_pr76_tp_flash,
};
use rf_thermo::pr76::{
    GasConstantSpec, ParameterBasisKind, ParameterProvenance, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPureComponentParameters,
    ValidityDomain,
};

fn synthetic_provenance() -> ParameterProvenance {
    ParameterProvenance::new(
        "synthetic-pr76-saturation-test",
        "v1",
        ParameterBasisKind::SyntheticTest,
    )
}

fn gas_constant() -> GasConstantSpec {
    GasConstantSpec::new(8.314_462_618_153_24, synthetic_provenance())
}

fn synthetic_components() -> Vec<PrPureComponentParameters> {
    let prov = synthetic_provenance();
    vec![
        PrPureComponentParameters::new("light", "Light", 200.0, 4.6e6, 0.02, 0.018, prov.clone()),
        PrPureComponentParameters::new("mid_a", "MidA", 310.0, 4.8e6, 0.11, 0.032, prov.clone()),
        PrPureComponentParameters::new("mid_b", "MidB", 375.0, 4.2e6, 0.16, 0.046, prov.clone()),
        PrPureComponentParameters::new("heavy", "Heavy", 440.0, 3.6e6, 0.22, 0.062, prov.clone()),
        PrPureComponentParameters::new("inert", "Inert", 500.0, 3.0e6, 0.28, 0.078, prov),
    ]
}

fn synthetic_five_component_eos() -> Pr76Eos {
    five_component_eos_with_inert_domain(ValidityDomain::undeclared())
}

fn five_component_eos_with_inert_domain(domain: ValidityDomain) -> Pr76Eos {
    let mut comps = synthetic_components();
    comps[4].validity_domain = domain;
    let prov = synthetic_provenance();
    let mut pairs = Vec::new();
    let ids = ["light", "mid_a", "mid_b", "heavy", "inert"];
    let kij_matrix = [
        [0.0, 0.015, 0.025, 0.04, 0.03],
        [0.015, 0.0, 0.008, 0.018, 0.012],
        [0.025, 0.008, 0.0, 0.006, 0.01],
        [0.04, 0.018, 0.006, 0.0, 0.005],
        [0.03, 0.012, 0.01, 0.005, 0.0],
    ];
    for i in 0..ids.len() {
        for j in (i + 1)..ids.len() {
            pairs.push(PrBinaryInteractionRecord::cited(
                ids[i],
                ids[j],
                kij_matrix[i][j],
                prov.clone(),
            ));
        }
    }
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant(),
        comps,
        pairs,
    )
    .expect("synthetic 5-component parameter set must validate");
    Pr76Eos::new(set).expect("synthetic 5-component PR76 EOS must construct")
}

fn synthetic_ternary_eos(reversed: bool) -> Pr76Eos {
    let prov = synthetic_provenance();
    let mut comps = vec![
        PrPureComponentParameters::new("c1", "C1", 210.0, 4.6e6, 0.015, 0.018, prov.clone()),
        PrPureComponentParameters::new("c2", "C2", 340.0, 4.4e6, 0.13, 0.040, prov.clone()),
        PrPureComponentParameters::new("c3", "C3", 430.0, 3.7e6, 0.21, 0.060, prov.clone()),
    ];
    let mut pairs = vec![
        PrBinaryInteractionRecord::cited("c1", "c2", 0.02, prov.clone()),
        PrBinaryInteractionRecord::cited("c1", "c3", 0.035, prov.clone()),
        PrBinaryInteractionRecord::cited("c2", "c3", 0.01, prov),
    ];
    if reversed {
        comps.reverse();
        pairs.reverse();
    }
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant(),
        comps,
        pairs,
    )
    .expect("synthetic ternary parameter set must validate");
    Pr76Eos::new(set).expect("synthetic ternary EOS must construct")
}

#[test]
fn pure_component_saturation_round_trips_and_rejects_supercritical_states() {
    let prov = synthetic_provenance();
    let comp = PrPureComponentParameters::new("pure_a", "PureA", 370.0, 4.25e6, 0.152, 0.044, prov);
    let tc = comp.critical_temperature_k;
    let pc = comp.critical_pressure_pa;
    let omega = comp.acentric_factor;
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant(),
        vec![comp],
        vec![],
    )
    .expect("pure parameter set must validate");
    let eos = Pr76Eos::new(set).expect("pure EOS must construct");
    let opts = Pr76SaturationOptions::default();

    let t_tr07 = 0.7 * tc;
    let bub_p = solve_pr76_bubble_pressure(&eos, t_tr07, &[1.0], &opts)
        .expect("pure bubble pressure at Tr=0.7 must converge");
    let dew_p = solve_pr76_dew_pressure(&eos, t_tr07, &[1.0], &opts)
        .expect("pure dew pressure at Tr=0.7 must converge");

    assert_eq!(bub_p.kind, Pr76SaturationKind::BubblePressure);
    assert_eq!(dew_p.kind, Pr76SaturationKind::DewPressure);
    assert!(
        (bub_p.pressure_pa - dew_p.pressure_pa).abs() / bub_p.pressure_pa < 1e-12,
        "pure bubble and dew pressures must coincide"
    );
    assert!(bub_p.max_fugacity_residual <= 1e-10);
    assert!(
        bub_p.liquid_evaluation.molar_density_mol_per_m3
            > bub_p.vapor_evaluation.molar_density_mol_per_m3
    );

    // PR76 kappa(omega) reproduces the input acentric factor to ~0.002 at Tr = 0.7.
    let recovered_omega = -(bub_p.pressure_pa / pc).log10() - 1.0;
    assert!(
        (recovered_omega - omega).abs() < 3e-3,
        "PR76 Tr=0.7 acentric factor mismatch: recovered={recovered_omega}, input={omega}"
    );

    // BubbleT and DewT at P_sat must invert back to T = 0.7 * Tc.
    let bub_t = solve_pr76_bubble_temperature(&eos, bub_p.pressure_pa, &[1.0], &opts)
        .expect("pure bubble temperature must converge");
    let dew_t = solve_pr76_dew_temperature(&eos, bub_p.pressure_pa, &[1.0], &opts)
        .expect("pure dew temperature must converge");
    assert!((bub_t.temperature_k - t_tr07).abs() < 1e-9);
    assert!((dew_t.temperature_k - t_tr07).abs() < 1e-9);
    assert!(bub_t.max_fugacity_residual <= 1e-10);
    assert!(dew_t.max_fugacity_residual <= 1e-10);

    // Supercritical pure temperature / pressure must be rejected cleanly.
    let err_t = solve_pr76_bubble_pressure(&eos, tc * 1.05, &[1.0], &opts)
        .expect_err("supercritical pure BubbleP must fail");
    assert_eq!(
        err_t.context().diagnostic_code(),
        Some("flash.pr76.supercritical_saturation")
    );
    let err_p = solve_pr76_dew_temperature(&eos, pc * 1.05, &[1.0], &opts)
        .expect_err("supercritical pure DewT must fail");
    assert_eq!(
        err_p.context().diagnostic_code(),
        Some("flash.pr76.supercritical_saturation")
    );
}

#[test]
fn multicomponent_saturation_satisfies_round_trip_conjugate_duality_and_tp_flash_brackets() {
    let eos = synthetic_five_component_eos();
    let opts = Pr76SaturationOptions::default();
    let flash_opts = Pr76FlashOptions::default();

    // Fifth component ("inert") has exact zero composition and must stay zero in incipient phases.
    let z = [0.15, 0.25, 0.35, 0.25, 0.0];
    let t = 300.0;

    let bub_p = solve_pr76_bubble_pressure(&eos, t, &z, &opts)
        .expect("multicomponent BubbleP must converge");
    let dew_p =
        solve_pr76_dew_pressure(&eos, t, &z, &opts).expect("multicomponent DewP must converge");

    assert!(bub_p.pressure_pa > dew_p.pressure_pa);
    assert_eq!(bub_p.vapor_mole_fractions[4], 0.0);
    assert_eq!(dew_p.liquid_mole_fractions[4], 0.0);
    assert!(bub_p.max_fugacity_residual <= 1e-10);
    assert!(dew_p.max_fugacity_residual <= 1e-10);
    assert!(bub_p.incipient_sum_residual <= 1e-10);
    assert!(dew_p.incipient_sum_residual <= 1e-10);
    assert!(bub_p.k_values[4].is_finite() && bub_p.k_values[4] > 0.0);

    // 1) Inverse T-P round-trips: BubbleT(P_b, z) == T and DewT(P_d, z) == T.
    let bub_t = solve_pr76_bubble_temperature(&eos, bub_p.pressure_pa, &z, &opts)
        .expect("BubbleT at P_bubble must converge");
    let dew_t = solve_pr76_dew_temperature(&eos, dew_p.pressure_pa, &z, &opts)
        .expect("DewT at P_dew must converge");
    assert!(
        (bub_t.temperature_k - t).abs() < 1e-8,
        "BubbleT round-trip drift: got {}, expected {t}",
        bub_t.temperature_k
    );
    assert!(
        (dew_t.temperature_k - t).abs() < 1e-8,
        "DewT round-trip drift: got {}, expected {t}",
        dew_t.temperature_k
    );
    for i in 0..5 {
        assert!((bub_t.vapor_mole_fractions[i] - bub_p.vapor_mole_fractions[i]).abs() < 1e-9);
        assert!((dew_t.liquid_mole_fractions[i] - dew_p.liquid_mole_fractions[i]).abs() < 1e-9);
    }

    // 2) Conjugate duality:
    //    DewP(T, y_bubble) == (P_bubble, x=z) and BubbleP(T, x_dew) == (P_dew, y=z).
    let conj_dew = solve_pr76_dew_pressure(&eos, t, &bub_p.vapor_mole_fractions, &opts)
        .expect("conjugate DewP at y_bubble must converge");
    let conj_bub = solve_pr76_bubble_pressure(&eos, t, &dew_p.liquid_mole_fractions, &opts)
        .expect("conjugate BubbleP at x_dew must converge");
    assert!(
        (conj_dew.pressure_pa - bub_p.pressure_pa).abs() / bub_p.pressure_pa < 1e-8,
        "conjugate DewP(y_bubble) failed to match P_bubble"
    );
    assert!(
        (conj_bub.pressure_pa - dew_p.pressure_pa).abs() / dew_p.pressure_pa < 1e-8,
        "conjugate BubbleP(x_dew) failed to match P_dew"
    );
    for (i, &z_i) in z.iter().enumerate() {
        assert!((conj_dew.liquid_mole_fractions[i] - z_i).abs() < 1e-8);
        assert!((conj_bub.vapor_mole_fractions[i] - z_i).abs() < 1e-8);
    }

    // 3) TP flash phase-region agreement immediately outside and inside both saturation boundaries.
    let above_bub = solve_pr76_tp_flash(&eos, t, bub_p.pressure_pa * 1.001, &z, &flash_opts)
        .expect("slightly subcooled liquid flash");
    let below_bub = solve_pr76_tp_flash(&eos, t, bub_p.pressure_pa * 0.999, &z, &flash_opts)
        .expect("slightly flashed below bubble point");
    let above_dew = solve_pr76_tp_flash(&eos, t, dew_p.pressure_pa * 1.001, &z, &flash_opts)
        .expect("slightly condensed above dew point");
    let below_dew = solve_pr76_tp_flash(&eos, t, dew_p.pressure_pa * 0.999, &z, &flash_opts)
        .expect("slightly superheated vapor flash");

    assert_eq!(above_bub.phase_region, FlashPhaseRegion::LiquidOnly);
    assert_eq!(below_bub.phase_region, FlashPhaseRegion::TwoPhase);
    assert_eq!(above_dew.phase_region, FlashPhaseRegion::TwoPhase);
    assert_eq!(below_dew.phase_region, FlashPhaseRegion::VaporOnly);

    if let Pr76FlashPhaseState::TwoPhase(tp) = below_bub.phase_state {
        assert!(tp.vapor.phase_fraction > 0.0 && tp.vapor.phase_fraction < 0.05);
    }
    if let Pr76FlashPhaseState::TwoPhase(tp) = above_dew.phase_state {
        assert!(tp.vapor.phase_fraction > 0.95 && tp.vapor.phase_fraction < 1.0);
    }
}

#[test]
fn saturation_solvers_are_permutation_invariant_and_reject_trivial_or_invalid_inputs() {
    let eos_fwd = synthetic_ternary_eos(false);
    let eos_rev = synthetic_ternary_eos(true);
    let opts = Pr76SaturationOptions::default();

    let z_fwd = [0.20, 0.50, 0.30];
    let z_rev = [0.30, 0.50, 0.20];
    let t = 310.0;
    let p = 1_200_000.0;

    let bp_f = solve_pr76_bubble_pressure(&eos_fwd, t, &z_fwd, &opts).expect("bp fwd");
    let bp_r = solve_pr76_bubble_pressure(&eos_rev, t, &z_rev, &opts).expect("bp rev");
    assert!((bp_f.pressure_pa - bp_r.pressure_pa).abs() / bp_f.pressure_pa < 1e-11);

    let dp_f = solve_pr76_dew_pressure(&eos_fwd, t, &z_fwd, &opts).expect("dp fwd");
    let dp_r = solve_pr76_dew_pressure(&eos_rev, t, &z_rev, &opts).expect("dp rev");
    assert!((dp_f.pressure_pa - dp_r.pressure_pa).abs() / dp_f.pressure_pa < 1e-11);

    let bt_f = solve_pr76_bubble_temperature(&eos_fwd, p, &z_fwd, &opts).expect("bt fwd");
    let bt_r = solve_pr76_bubble_temperature(&eos_rev, p, &z_rev, &opts).expect("bt rev");
    assert!((bt_f.temperature_k - bt_r.temperature_k).abs() < 1e-10);

    let dt_f = solve_pr76_dew_temperature(&eos_fwd, p, &z_fwd, &opts).expect("dt fwd");
    let dt_r = solve_pr76_dew_temperature(&eos_rev, p, &z_rev, &opts).expect("dt rev");
    assert!((dt_f.temperature_k - dt_r.temperature_k).abs() < 1e-10);

    for i in 0..3 {
        let j = 2 - i;
        assert!((bp_f.vapor_mole_fractions[i] - bp_r.vapor_mole_fractions[j]).abs() < 1e-11);
        assert!((dp_f.liquid_mole_fractions[i] - dp_r.liquid_mole_fractions[j]).abs() < 1e-11);
        assert!((bt_f.vapor_mole_fractions[i] - bt_r.vapor_mole_fractions[j]).abs() < 1e-11);
        assert!((dt_f.liquid_mole_fractions[i] - dt_r.liquid_mole_fractions[j]).abs() < 1e-11);
    }

    // Far above cricondentherm / cricondenbar: must never silently return a trivial root.
    let supercrit_err = solve_pr76_bubble_pressure(&eos_fwd, 700.0, &z_fwd, &opts)
        .expect_err("mixture above cricondentherm must fail rather than return trivial root");
    assert!(matches!(
        supercrit_err.context().diagnostic_code(),
        Some("flash.pr76.saturation_trivial_root") | Some("flash.pr76.saturation_not_converged")
    ));

    // Invalid state / options rejections.
    assert!(solve_pr76_bubble_pressure(&eos_fwd, -10.0, &z_fwd, &opts).is_err());
    assert!(solve_pr76_bubble_temperature(&eos_fwd, 0.0, &z_fwd, &opts).is_err());
    let bad_opts = Pr76SaturationOptions {
        max_iterations: 0,
        ..Pr76SaturationOptions::default()
    };
    let opt_err = solve_pr76_dew_pressure(&eos_fwd, t, &z_fwd, &bad_opts)
        .expect_err("zero max_iterations must fail");
    assert_eq!(
        opt_err.context().diagnostic_code(),
        Some("flash.pr76.invalid_options")
    );
}

#[test]
fn bubble_pressure_recovers_near_critical_states_with_supercritical_light_component() {
    // Synthetic light/heavy binary where T = 245 K is well above the light component's Tc (190 K),
    // so Wilson's initial linear bubble-pressure estimate overshoots above the mixture critical
    // pressure. The solver must recover the genuine non-trivial bubble boundary without collapsing.
    let prov = synthetic_provenance();
    let comps = vec![
        PrPureComponentParameters::new("light", "Light", 190.0, 4.6e6, 0.012, 0.016, prov.clone()),
        PrPureComponentParameters::new("heavy", "Heavy", 305.0, 4.85e6, 0.100, 0.030, prov.clone()),
    ];
    let pair = PrBinaryInteractionRecord::explicit_zero_assumption(
        "light",
        "heavy",
        "synthetic near-critical recovery test",
        "v1",
    );
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant(),
        comps,
        vec![pair],
    )
    .expect("synthetic binary parameter set must validate");
    let eos = Pr76Eos::new(set).expect("synthetic binary EOS must construct");
    let opts = Pr76SaturationOptions::default();
    let flash_opts = Pr76FlashOptions::default();

    for x_light in [0.45, 0.55, 0.60] {
        let x = [x_light, 1.0 - x_light];
        let res = solve_pr76_bubble_pressure(&eos, 245.0, &x, &opts)
            .unwrap_or_else(|e| panic!("near-critical BubbleP failed at x_light={x_light}: {e}"));
        assert!(res.max_fugacity_residual <= 1e-10);
        assert!(res.incipient_sum_residual <= 1e-10);
        assert!(res.vapor_mole_fractions[0] > x_light);
        assert!(
            res.liquid_evaluation.molar_density_mol_per_m3
                > res.vapor_evaluation.molar_density_mol_per_m3
        );

        let slightly_above =
            solve_pr76_tp_flash(&eos, 245.0, res.pressure_pa * 1.005, &x, &flash_opts)
                .expect("flash above near-critical bubble pressure");
        let slightly_below =
            solve_pr76_tp_flash(&eos, 245.0, res.pressure_pa * 0.995, &x, &flash_opts)
                .expect("flash below near-critical bubble pressure");
        // Above the near-critical bubble pressure the fluid is a stable single phase
        // (liquid-like or dense supercritical fluid when T > pseudo-Tc and P > pseudo-Pc),
        // while immediately below it splits into two phases.
        assert!(matches!(
            slightly_above.phase_state,
            Pr76FlashPhaseState::SinglePhase(_)
        ));
        assert!(slightly_above.stability.is_stable);
        assert_eq!(slightly_below.phase_region, FlashPhaseRegion::TwoPhase);
    }
}

#[test]
fn saturation_probes_respect_the_inactive_component_domain_without_testing_the_first_critical_point()
 {
    let base = synthetic_five_component_eos();
    let z = [0.15, 0.25, 0.35, 0.25, 0.0];
    let t = 300.0;
    let options = Pr76SaturationOptions::default();
    for (pressure, temperature) in [solve_pr76_bubble_pressure, solve_pr76_dew_pressure]
        .into_iter()
        .zip([solve_pr76_bubble_temperature, solve_pr76_dew_temperature])
    {
        let p = pressure(&base, t, &z, &options).unwrap().pressure_pa;
        let eos = five_component_eos_with_inert_domain(
            ValidityDomain::undeclared()
                .with_temperature_range_k(295.0..=305.0)
                .with_pressure_range_pa(0.9 * p..=1.1 * p),
        );
        let seeds = Pr76SaturationOptions {
            initial_temperature_k: Some(360.0),
            initial_pressure_pa: Some(0.5 * p),
            ..options
        };
        let solved_p = pressure(&eos, t, &z, &seeds).unwrap();
        assert!((solved_p.pressure_pa - p).abs() / p < 1e-8);
        let solved_t = temperature(&eos, p, &z, &seeds).unwrap();
        assert!((solved_t.temperature_k - t).abs() < 1e-6);
        let error = pressure(&eos, t, &[0.5; 5], &options).unwrap_err();
        assert_eq!(
            error.context().diagnostic_code(),
            Some("thermo.pr76.invalid_composition")
        );
    }
}
