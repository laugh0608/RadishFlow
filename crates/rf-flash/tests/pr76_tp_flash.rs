//! Algorithmic and thermodynamic consistency tests for PR76 Michelsen TPD stability
//! analysis and composition-dependent two-phase TP flash.
//!
//! All component parameters below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`)
//! and do not represent frozen experimental or production property datasets.

use std::collections::BTreeMap;

use rf_flash::FlashPhaseRegion;
use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76SinglePhaseKind, Pr76StabilityOptions,
    analyze_pr76_phase_stability, solve_pr76_tp_flash,
};
use rf_thermo::pr76::{
    GasConstantSpec, ParameterBasisKind, ParameterProvenance, Pr76Eos, Pr76ParameterSet,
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

fn binary_eos() -> Pr76Eos {
    let set = Pr76ParameterSet::new(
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
    .expect("valid synthetic binary set");
    Pr76Eos::new(set).expect("complete binary set")
}

fn quaternary_eos() -> Pr76Eos {
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![
            synthetic_component("comp-1", "Synthetic C1", 195.0, 4_550_000.0, 0.015, 0.016),
            synthetic_component("comp-2", "Synthetic C2", 305.0, 4_850_000.0, 0.100, 0.030),
            synthetic_component("comp-3", "Synthetic C3", 370.0, 4_250_000.0, 0.155, 0.044),
            synthetic_component("comp-4", "Synthetic C4", 425.0, 3_800_000.0, 0.200, 0.058),
        ],
        vec![
            PrBinaryInteractionRecord::cited(
                "comp-1",
                "comp-2",
                0.005,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-1",
                "comp-3",
                0.014,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-1",
                "comp-4",
                0.020,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-2",
                "comp-3",
                "synthetic baseline",
                "synthetic-v1",
            ),
            PrBinaryInteractionRecord::cited(
                "comp-2",
                "comp-4",
                0.006,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-3",
                "comp-4",
                "synthetic baseline",
                "synthetic-v1",
            ),
        ],
    )
    .expect("valid synthetic quaternary set");
    Pr76Eos::new(set).expect("complete quaternary set")
}

#[test]
fn binary_two_phase_flash_closes_fugacity_mass_balance_and_matches_unaccelerated_ss() {
    let eos = binary_eos();
    let z = [0.45, 0.55];
    let t = 280.0;
    let p = 2_000_000.0;

    let accel_result = solve_pr76_tp_flash(&eos, t, p, &z, &Pr76FlashOptions::default())
        .expect("accelerated PR76 flash should converge");
    assert_eq!(accel_result.phase_region, FlashPhaseRegion::TwoPhase);
    assert!(!accel_result.stability.is_stable);
    assert!(accel_result.stability.min_tpd < -1e-6);
    assert!(accel_result.gibbs_energy_change_over_rt < 0.0);
    assert!(accel_result.max_fugacity_residual <= 1e-10);
    assert!(accel_result.max_material_balance_residual <= 1e-10);

    let Pr76FlashPhaseState::TwoPhase(two_phase) = &accel_result.phase_state else {
        panic!("expected two-phase state");
    };
    assert!((two_phase.liquid_fraction + two_phase.vapor_fraction - 1.0).abs() < 1e-14);
    assert!(
        two_phase.liquid.eos_evaluation.molar_density_mol_per_m3
            > two_phase.vapor.eos_evaluation.molar_density_mol_per_m3
    );
    // Light component enriches in vapor; heavy component enriches in liquid.
    assert!(two_phase.vapor.mole_fractions[0] > z[0]);
    assert!(two_phase.liquid.mole_fractions[0] < z[0]);
    assert!(two_phase.liquid.mole_fractions[1] > z[1]);

    // Compare against pure successive substitution (no GDEM) to verify identical physical solution.
    let ss_options = Pr76FlashOptions {
        enable_gdem_acceleration: false,
        ..Pr76FlashOptions::default()
    };
    let ss_result = solve_pr76_tp_flash(&eos, t, p, &z, &ss_options)
        .expect("unaccelerated SS PR76 flash should converge");
    assert_eq!(ss_result.acceleration_steps_accepted, 0);
    let Pr76FlashPhaseState::TwoPhase(ss_two_phase) = &ss_result.phase_state else {
        panic!("expected two-phase state from SS");
    };
    assert!((two_phase.vapor_fraction - ss_two_phase.vapor_fraction).abs() < 1e-9);
    for i in 0..2 {
        assert!(
            (two_phase.liquid.mole_fractions[i] - ss_two_phase.liquid.mole_fractions[i]).abs()
                < 1e-9
        );
        assert!(
            (two_phase.vapor.mole_fractions[i] - ss_two_phase.vapor.mole_fractions[i]).abs() < 1e-9
        );
    }
}

#[test]
fn tie_line_lever_rule_and_microphase_boundaries_recover_exact_phase_fractions() {
    let eos = binary_eos();
    let t = 280.0;
    let p = 2_000_000.0;
    let base = solve_pr76_tp_flash(&eos, t, p, &[0.45, 0.55], &Pr76FlashOptions::default())
        .expect("base two-phase flash");
    let Pr76FlashPhaseState::TwoPhase(base_tp) = &base.phase_state else {
        panic!("expected base two-phase state");
    };
    let x_star = &base_tp.liquid.mole_fractions;
    let y_star = &base_tp.vapor.mole_fractions;

    // Every feed along the equilibrium tie-line z(alpha) = (1-alpha)*x* + alpha*y*
    // must reproduce vapor fraction == alpha and the exact same x*, y*, including microphases.
    for alpha in [1e-5, 0.1, 0.5, 0.9, 1.0 - 1e-5] {
        let z_line = [
            (1.0 - alpha) * x_star[0] + alpha * y_star[0],
            (1.0 - alpha) * x_star[1] + alpha * y_star[1],
        ];
        let result = solve_pr76_tp_flash(&eos, t, p, &z_line, &Pr76FlashOptions::default())
            .expect("tie-line flash should converge");
        assert_eq!(result.phase_region, FlashPhaseRegion::TwoPhase);
        let Pr76FlashPhaseState::TwoPhase(tp) = &result.phase_state else {
            panic!("expected two-phase state for alpha={alpha}");
        };
        assert!(
            (tp.vapor_fraction - alpha).abs() < 1e-8,
            "lever rule mismatch at alpha={alpha}: got beta={}",
            tp.vapor_fraction
        );
        assert!((tp.liquid.mole_fractions[0] - x_star[0]).abs() < 1e-8);
        assert!((tp.vapor.mole_fractions[0] - y_star[0]).abs() < 1e-8);
        assert!(result.max_fugacity_residual <= 1e-10);
        assert!(result.max_material_balance_residual <= 1e-10);
    }
}

#[test]
fn multicomponent_flash_handles_zero_composition_and_produces_tangent_plane_stable_phases() {
    let eos = quaternary_eos();
    // Component 2 is absent (zero mole fraction); remaining three are active with nonzero k_ij.
    let z = [0.35, 0.0, 0.35, 0.30];
    let t = 300.0;
    let p = 2_500_000.0;

    let result = solve_pr76_tp_flash(&eos, t, p, &z, &Pr76FlashOptions::default())
        .expect("quaternary flash with zero component should converge");
    assert_eq!(result.phase_region, FlashPhaseRegion::TwoPhase);
    let Pr76FlashPhaseState::TwoPhase(tp) = &result.phase_state else {
        panic!("expected two-phase state");
    };

    assert_eq!(tp.liquid.mole_fractions[1], 0.0);
    assert_eq!(tp.vapor.mole_fractions[1], 0.0);
    assert!(result.max_fugacity_residual <= 1e-10);
    assert!(result.max_material_balance_residual <= 1e-10);

    // At equilibrium, neither equilibrium phase should have a significantly negative TPD.
    let liq_stability = analyze_pr76_phase_stability(
        &eos,
        t,
        p,
        &tp.liquid.mole_fractions,
        &Pr76StabilityOptions::default(),
    )
    .expect("equilibrium liquid stability check");
    assert!(
        liq_stability.min_tpd >= -1e-7,
        "equilibrium liquid should lie on tangent plane, min_tpd={:e}",
        liq_stability.min_tpd
    );
}

#[test]
fn single_phase_liquid_vapor_and_supercritical_states_report_stable() {
    let eos = binary_eos();
    let z = [0.40, 0.60];
    let opts = Pr76FlashOptions::default();

    let liquid =
        solve_pr76_tp_flash(&eos, 220.0, 5_000_000.0, &z, &opts).expect("subcooled liquid flash");
    assert_eq!(liquid.phase_region, FlashPhaseRegion::LiquidOnly);
    assert!(liquid.stability.is_stable);
    assert!(matches!(
        liquid.phase_state,
        Pr76FlashPhaseState::SinglePhase(ref s) if s.kind == Pr76SinglePhaseKind::LiquidLike
    ));

    let vapor =
        solve_pr76_tp_flash(&eos, 380.0, 200_000.0, &z, &opts).expect("superheated vapor flash");
    assert_eq!(vapor.phase_region, FlashPhaseRegion::VaporOnly);
    assert!(vapor.stability.is_stable);
    assert!(matches!(
        vapor.phase_state,
        Pr76FlashPhaseState::SinglePhase(ref s) if s.kind == Pr76SinglePhaseKind::VaporLike
    ));

    let supercritical = solve_pr76_tp_flash(&eos, 500.0, 12_000_000.0, &z, &opts)
        .expect("supercritical fluid flash");
    assert!(supercritical.stability.is_stable);
    assert!(matches!(
        supercritical.phase_state,
        Pr76FlashPhaseState::SinglePhase(ref s) if s.kind == Pr76SinglePhaseKind::SupercriticalFluid
    ));
}

#[test]
fn flash_solution_is_invariant_under_component_permutation() {
    let eos_orig = quaternary_eos();
    let z_orig = [0.30, 0.25, 0.25, 0.20];
    let res_orig = solve_pr76_tp_flash(
        &eos_orig,
        295.0,
        2_200_000.0,
        &z_orig,
        &Pr76FlashOptions::default(),
    )
    .expect("original order flash");
    let Pr76FlashPhaseState::TwoPhase(tp_orig) = &res_orig.phase_state else {
        panic!("expected two-phase state");
    };

    // Reverse component order and binary pair declarations.
    let set_rev = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![
            synthetic_component("comp-4", "Synthetic C4", 425.0, 3_800_000.0, 0.200, 0.058),
            synthetic_component("comp-3", "Synthetic C3", 370.0, 4_250_000.0, 0.155, 0.044),
            synthetic_component("comp-2", "Synthetic C2", 305.0, 4_850_000.0, 0.100, 0.030),
            synthetic_component("comp-1", "Synthetic C1", 195.0, 4_550_000.0, 0.015, 0.016),
        ],
        vec![
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-4",
                "comp-3",
                "synthetic baseline",
                "synthetic-v1",
            ),
            PrBinaryInteractionRecord::cited(
                "comp-4",
                "comp-2",
                0.006,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-4",
                "comp-1",
                0.020,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-3",
                "comp-2",
                "synthetic baseline",
                "synthetic-v1",
            ),
            PrBinaryInteractionRecord::cited(
                "comp-3",
                "comp-1",
                0.014,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-2",
                "comp-1",
                0.005,
                synthetic_provenance("synthetic-kij"),
            ),
        ],
    )
    .expect("valid reversed set");
    let eos_rev = Pr76Eos::new(set_rev).expect("valid reversed EOS");
    let z_rev = [0.20, 0.25, 0.25, 0.30];
    let res_rev = solve_pr76_tp_flash(
        &eos_rev,
        295.0,
        2_200_000.0,
        &z_rev,
        &Pr76FlashOptions::default(),
    )
    .expect("reversed order flash");
    let Pr76FlashPhaseState::TwoPhase(tp_rev) = &res_rev.phase_state else {
        panic!("expected two-phase state");
    };

    assert!((tp_orig.vapor_fraction - tp_rev.vapor_fraction).abs() < 1e-9);
    assert!(
        (res_orig.gibbs_energy_change_over_rt - res_rev.gibbs_energy_change_over_rt).abs() < 1e-11
    );

    let orig_y: BTreeMap<_, _> = eos_orig
        .parameters()
        .components()
        .iter()
        .map(|c| c.id.clone())
        .zip(tp_orig.vapor.mole_fractions.iter().copied())
        .collect();
    let rev_y: BTreeMap<_, _> = eos_rev
        .parameters()
        .components()
        .iter()
        .map(|c| c.id.clone())
        .zip(tp_rev.vapor.mole_fractions.iter().copied())
        .collect();
    for (id, y_val) in orig_y {
        assert!((y_val - rev_y[&id]).abs() < 1e-9);
    }
}

#[test]
fn pure_component_distinguishes_liquid_vapor_and_rejects_exact_saturation_indeterminacy() {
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
        .expect("single-component set"),
    )
    .expect("single-component EOS");

    let t = 0.7 * tc;
    let p_est = pc * 10.0_f64.powf(-(omega + 1.0));
    let mut low = 0.8 * p_est;
    let mut high = 1.2 * p_est;
    for _ in 0..90 {
        let mid = 0.5 * (low + high);
        let liq = eos
            .evaluate_phase(t, mid, &[1.0], PrPhaseRootPreference::LiquidLike)
            .expect("liq");
        let vap = eos
            .evaluate_phase(t, mid, &[1.0], PrPhaseRootPreference::VaporLike)
            .expect("vap");
        if liq.residual_gibbs_over_rt > vap.residual_gibbs_over_rt {
            low = mid;
        } else {
            high = mid;
        }
    }
    let p_sat = 0.5 * (low + high);

    let above = solve_pr76_tp_flash(&eos, t, p_sat * 1.05, &[1.0], &Pr76FlashOptions::default())
        .expect("pure liquid above saturation");
    assert_eq!(above.phase_region, FlashPhaseRegion::LiquidOnly);

    let below = solve_pr76_tp_flash(&eos, t, p_sat * 0.95, &[1.0], &Pr76FlashOptions::default())
        .expect("pure vapor below saturation");
    assert_eq!(below.phase_region, FlashPhaseRegion::VaporOnly);

    let sat_err = solve_pr76_tp_flash(&eos, t, p_sat, &[1.0], &Pr76FlashOptions::default())
        .expect_err("pure saturation TP must be rejected as indeterminate");
    assert_eq!(
        sat_err.context().diagnostic_code(),
        Some("flash.pr76.pure_saturation_indeterminate")
    );
}

#[test]
fn rejects_invalid_flash_and_stability_options() {
    let eos = binary_eos();
    let bad_flash = Pr76FlashOptions {
        max_iterations: 0,
        ..Pr76FlashOptions::default()
    };
    let err = solve_pr76_tp_flash(&eos, 280.0, 2_000_000.0, &[0.5, 0.5], &bad_flash)
        .expect_err("zero max_iterations must fail");
    assert_eq!(
        err.context().diagnostic_code(),
        Some("flash.pr76.invalid_options")
    );

    let bad_stability = Pr76FlashOptions {
        stability: Pr76StabilityOptions {
            instability_tpd_threshold: 0.0,
            ..Pr76StabilityOptions::default()
        },
        ..Pr76FlashOptions::default()
    };
    let stab_err = solve_pr76_tp_flash(&eos, 280.0, 2_000_000.0, &[0.5, 0.5], &bad_stability)
        .expect_err("non-negative instability threshold must fail");
    assert_eq!(
        stab_err.context().diagnostic_code(),
        Some("flash.pr76.invalid_options")
    );
}
