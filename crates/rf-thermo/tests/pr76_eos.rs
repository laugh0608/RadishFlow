//! Mathematical and thermodynamic consistency tests for the PR76 cubic EOS kernel.
//!
//! All component parameters below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`)
//! used to verify exact cubic root finding, Gibbs root selection, pure-component limits,
//! permutation invariance, Euler homogeneity and the Gibbs-Duhem identity.

use std::collections::BTreeMap;

use rf_thermo::pr76::{
    GasConstantSpec, PR76_OMEGA_A, PR76_OMEGA_B, ParameterBasisKind, ParameterProvenance, Pr76Eos,
    Pr76ParameterSet, Pr76PhaseEvaluation, PrBinaryInteractionRecord, PrEquationVariant,
    PrMixingRule, PrPhaseRootPreference, PrPureComponentParameters, ValidityDomain, pr76_kappa,
};
use rf_types::{ComponentId, ErrorCode};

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

fn pr_pressure_from_volume(temperature_k: f64, r: f64, a_mix: f64, b_mix: f64, v: f64) -> f64 {
    r * temperature_k / (v - b_mix) - a_mix / (v * v + 2.0 * b_mix * v - b_mix * b_mix)
}

fn assert_evaluation_satisfies_eos_and_euler(
    eos: &Pr76Eos,
    eval: &Pr76PhaseEvaluation,
    mole_fractions: &[f64],
) {
    let r = eos.parameters().gas_constant().value_j_per_mol_k;
    let p_check = pr_pressure_from_volume(
        eval.temperature_k,
        r,
        eval.mixture_a_pa_m6_per_mol2,
        eval.mixture_b_m3_per_mol,
        eval.molar_volume_m3_per_mol,
    );
    let rel_p_err = (p_check - eval.pressure_pa).abs() / eval.pressure_pa;
    assert!(
        rel_p_err < 1e-11,
        "explicit P(T,v) mismatch: rel_err={rel_p_err:e}, P={}, P_check={p_check}",
        eval.pressure_pa
    );

    let euler_sum: f64 = mole_fractions
        .iter()
        .zip(eval.ln_fugacity_coefficients.iter())
        .map(|(&x, &ln_phi)| x * ln_phi)
        .sum();
    let euler_err = (euler_sum - eval.residual_gibbs_over_rt).abs();
    assert!(
        euler_err < 1e-12,
        "Euler homogeneity mismatch: sum(x_i ln phi_i)={euler_sum}, G^res/RT={}, err={euler_err:e}",
        eval.residual_gibbs_over_rt
    );

    for (&ln_phi, &phi) in eval
        .ln_fugacity_coefficients
        .iter()
        .zip(eval.fugacity_coefficients.iter())
    {
        assert!((ln_phi.exp() - phi).abs() <= 1e-13 * phi.max(1.0));
    }
}

fn three_component_eos() -> Pr76Eos {
    let components = vec![
        synthetic_component(
            "comp-a",
            "Synthetic Light",
            195.0,
            4_550_000.0,
            0.015,
            0.016,
        ),
        synthetic_component("comp-b", "Synthetic Mid", 310.0, 4_800_000.0, 0.105, 0.030),
        synthetic_component(
            "comp-c",
            "Synthetic Heavy",
            420.0,
            3_800_000.0,
            0.200,
            0.058,
        ),
    ];
    let binaries = vec![
        PrBinaryInteractionRecord::cited(
            "comp-a",
            "comp-b",
            0.012,
            synthetic_provenance("synthetic-kij"),
        ),
        PrBinaryInteractionRecord::cited(
            "comp-a",
            "comp-c",
            0.028,
            synthetic_provenance("synthetic-kij"),
        ),
        PrBinaryInteractionRecord::explicit_zero_assumption(
            "comp-b",
            "comp-c",
            "synthetic baseline",
            "synthetic-v1",
        ),
    ];
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        components,
        binaries,
    )
    .expect("valid synthetic ternary parameter set");
    Pr76Eos::new(set).expect("complete binary pairs should build EOS")
}

#[test]
fn critical_constants_and_pure_critical_point_match_pr76_analytical_solution() {
    let cubic_b =
        64.0 * PR76_OMEGA_B.powi(3) + 6.0 * PR76_OMEGA_B.powi(2) + 12.0 * PR76_OMEGA_B - 1.0;
    assert!(cubic_b.abs() < 1e-15, "Omega_b residual={cubic_b:e}");

    let omega_a_from_b = (1.0 + 4.0 * PR76_OMEGA_B + 10.0 * PR76_OMEGA_B.powi(2)) / 3.0;
    assert!(
        (PR76_OMEGA_A - omega_a_from_b).abs() < 1e-15,
        "Omega_a mismatch"
    );

    let z_c_exact = (1.0 - PR76_OMEGA_B) / 3.0;
    let tc = 350.0;
    let pc = 4_200_000.0;
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![synthetic_component("pure-x", "Pure X", tc, pc, 0.15, 0.044)],
        vec![],
    )
    .expect("single-component set");
    let eos = Pr76Eos::new(set).expect("single-component EOS");

    let eval = eos
        .evaluate_phase(tc, pc, &[1.0], PrPhaseRootPreference::MinimumGibbs)
        .expect("critical point evaluation");
    assert_eq!(eval.physical_roots.len(), 1);
    // At the exact critical triple root, IEEE-754 f64 rounding perturbs Z by O(eps^(1/3)) ~ 6e-6.
    assert!(
        (eval.compressibility_factor - z_c_exact).abs() < 1e-5,
        "expected Z_c={z_c_exact}, got {}",
        eval.compressibility_factor
    );
    assert_evaluation_satisfies_eos_and_euler(&eos, &eval, &[1.0]);
}

#[test]
fn subcritical_pure_component_selects_liquid_and_vapor_roots_by_gibbs_energy() {
    let tc = 370.0;
    let pc = 4_250_000.0;
    let omega = 0.152;
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![synthetic_component(
            "pure-c", "Pure C", tc, pc, omega, 0.044,
        )],
        vec![],
    )
    .expect("single-component set");
    let eos = Pr76Eos::new(set).expect("single-component EOS");

    // Reduced temperature Tr = 0.7 is the definition point of the acentric factor.
    let t_eval = 0.7 * tc;
    let p_sat_est = pc * 10.0_f64.powf(-(omega + 1.0));

    // Bisect pure vapor pressure where G^res_L == G^res_V (equivalently ln phi_L == ln phi_V).
    let mut low = 0.8 * p_sat_est;
    let mut high = 1.2 * p_sat_est;
    for _ in 0..80 {
        let mid = 0.5 * (low + high);
        let liq = eos
            .evaluate_phase(t_eval, mid, &[1.0], PrPhaseRootPreference::LiquidLike)
            .expect("liquid branch");
        let vap = eos
            .evaluate_phase(t_eval, mid, &[1.0], PrPhaseRootPreference::VaporLike)
            .expect("vapor branch");
        assert_eq!(liq.physical_roots.len(), 3);
        assert!(liq.compressibility_factor < vap.compressibility_factor);
        if liq.residual_gibbs_over_rt > vap.residual_gibbs_over_rt {
            low = mid;
        } else {
            high = mid;
        }
    }
    let p_sat = 0.5 * (low + high);
    let recovered_omega = -(p_sat / pc).log10() - 1.0;
    assert!(
        (recovered_omega - omega).abs() < 0.015,
        "PR76 Tr=0.7 saturation pressure should closely reflect acentric factor: expected ~{omega}, got {recovered_omega}"
    );

    // Above saturation pressure: liquid-like root has lower Gibbs energy.
    let p_above = p_sat * 1.05;
    let min_above = eos
        .evaluate_phase(t_eval, p_above, &[1.0], PrPhaseRootPreference::MinimumGibbs)
        .expect("above saturation");
    let liq_above = eos
        .evaluate_phase(t_eval, p_above, &[1.0], PrPhaseRootPreference::LiquidLike)
        .expect("liquid above");
    let vap_above = eos
        .evaluate_phase(t_eval, p_above, &[1.0], PrPhaseRootPreference::VaporLike)
        .expect("vapor above");
    assert_eq!(min_above.physical_roots.len(), 3);
    assert_eq!(min_above.selected_root, liq_above.selected_root);
    assert!(liq_above.residual_gibbs_over_rt < vap_above.residual_gibbs_over_rt);
    assert_evaluation_satisfies_eos_and_euler(&eos, &liq_above, &[1.0]);
    assert_evaluation_satisfies_eos_and_euler(&eos, &vap_above, &[1.0]);

    // Below saturation pressure: vapor-like root has lower Gibbs energy.
    let p_below = p_sat * 0.95;
    let min_below = eos
        .evaluate_phase(t_eval, p_below, &[1.0], PrPhaseRootPreference::MinimumGibbs)
        .expect("below saturation");
    let vap_below = eos
        .evaluate_phase(t_eval, p_below, &[1.0], PrPhaseRootPreference::VaporLike)
        .expect("vapor below");
    assert_eq!(min_below.physical_roots.len(), 3);
    assert_eq!(min_below.selected_root, vap_below.selected_root);
}

#[test]
fn ternary_mixture_satisfies_euler_and_gibbs_duhem_identities() {
    let eos = three_component_eos();
    let x = [0.25, 0.45, 0.30];
    let states = [
        (300.0, 1_200_000.0, PrPhaseRootPreference::LiquidLike),
        (300.0, 1_200_000.0, PrPhaseRootPreference::VaporLike),
        (360.0, 8_000_000.0, PrPhaseRootPreference::MinimumGibbs),
    ];

    let h = 1e-6;
    for (temperature_k, pressure_pa, preference) in states {
        let base = eos
            .evaluate_phase(temperature_k, pressure_pa, &x, preference)
            .expect("base evaluation");
        assert_evaluation_satisfies_eos_and_euler(&eos, &base, &x);

        // Check Gibbs-Duhem along two independent zero-sum composition directions.
        for direction in [[1.0, 0.0, -1.0], [0.0, 1.0, -1.0]] {
            let x_plus = [
                x[0] + h * direction[0],
                x[1] + h * direction[1],
                x[2] + h * direction[2],
            ];
            let x_minus = [
                x[0] - h * direction[0],
                x[1] - h * direction[1],
                x[2] - h * direction[2],
            ];
            let eval_plus = eos
                .evaluate_phase(temperature_k, pressure_pa, &x_plus, preference)
                .expect("plus evaluation");
            let eval_minus = eos
                .evaluate_phase(temperature_k, pressure_pa, &x_minus, preference)
                .expect("minus evaluation");

            let gibbs_duhem_residual: f64 = (0..3)
                .map(|i| {
                    let d_ln_phi = (eval_plus.ln_fugacity_coefficients[i]
                        - eval_minus.ln_fugacity_coefficients[i])
                        / (2.0 * h);
                    x[i] * d_ln_phi
                })
                .sum();
            assert!(
                gibbs_duhem_residual.abs() < 1e-8,
                "Gibbs-Duhem residual too large at T={temperature_k}, P={pressure_pa}, pref={preference:?}: {gibbs_duhem_residual:e}"
            );
        }
    }
}

#[test]
fn pure_component_limit_inside_mixture_matches_standalone_pure_eos() {
    let mixture_eos = three_component_eos();
    let pure_b = mixture_eos
        .parameters()
        .component(&ComponentId::new("comp-b"))
        .expect("comp-b exists")
        .clone();
    let pure_eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            synthetic_gas_constant(),
            vec![pure_b],
            vec![],
        )
        .expect("pure parameter set"),
    )
    .expect("pure EOS");

    let mix_eval = mixture_eos
        .evaluate_phase(
            290.0,
            2_500_000.0,
            &[0.0, 1.0, 0.0],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("mixture pure limit");
    let pure_eval = pure_eos
        .evaluate_phase(
            290.0,
            2_500_000.0,
            &[1.0],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("standalone pure evaluation");

    assert!((mix_eval.compressibility_factor - pure_eval.compressibility_factor).abs() < 1e-13);
    assert!((mix_eval.molar_volume_m3_per_mol - pure_eval.molar_volume_m3_per_mol).abs() < 1e-16);
    assert!((mix_eval.mass_density_kg_per_m3 - pure_eval.mass_density_kg_per_m3).abs() < 1e-11);
    assert!((mix_eval.residual_gibbs_over_rt - pure_eval.residual_gibbs_over_rt).abs() < 1e-13);
    assert!(
        (mix_eval.ln_fugacity_coefficients[1] - pure_eval.ln_fugacity_coefficients[0]).abs()
            < 1e-13
    );
    // Infinite-dilution fugacity coefficients of absent components must remain finite.
    assert!(mix_eval.ln_fugacity_coefficients[0].is_finite());
    assert!(mix_eval.ln_fugacity_coefficients[2].is_finite());
}

#[test]
fn evaluation_is_invariant_under_component_and_binary_pair_permutation() {
    let eos_abc = three_component_eos();
    let eval_abc = eos_abc
        .evaluate_phase(
            315.0,
            3_200_000.0,
            &[0.2, 0.5, 0.3],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("abc evaluation");

    // Reorder components as [comp-c, comp-a, comp-b] and reverse binary pair declaration orders.
    let components_cab = vec![
        synthetic_component(
            "comp-c",
            "Synthetic Heavy",
            420.0,
            3_800_000.0,
            0.200,
            0.058,
        ),
        synthetic_component(
            "comp-a",
            "Synthetic Light",
            195.0,
            4_550_000.0,
            0.015,
            0.016,
        ),
        synthetic_component("comp-b", "Synthetic Mid", 310.0, 4_800_000.0, 0.105, 0.030),
    ];
    let binaries_cab = vec![
        PrBinaryInteractionRecord::explicit_zero_assumption(
            "comp-c",
            "comp-b",
            "synthetic baseline",
            "synthetic-v1",
        ),
        PrBinaryInteractionRecord::cited(
            "comp-c",
            "comp-a",
            0.028,
            synthetic_provenance("synthetic-kij"),
        ),
        PrBinaryInteractionRecord::cited(
            "comp-b",
            "comp-a",
            0.012,
            synthetic_provenance("synthetic-kij"),
        ),
    ];
    let eos_cab = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            synthetic_gas_constant(),
            components_cab,
            binaries_cab,
        )
        .expect("permuted parameter set"),
    )
    .expect("permuted EOS");

    let eval_cab = eos_cab
        .evaluate_phase(
            315.0,
            3_200_000.0,
            &[0.3, 0.2, 0.5],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("cab evaluation");

    assert!((eval_abc.compressibility_factor - eval_cab.compressibility_factor).abs() < 1e-13);
    assert!((eval_abc.molar_volume_m3_per_mol - eval_cab.molar_volume_m3_per_mol).abs() < 1e-16);
    assert!((eval_abc.mass_density_kg_per_m3 - eval_cab.mass_density_kg_per_m3).abs() < 1e-11);
    assert!((eval_abc.residual_gibbs_over_rt - eval_cab.residual_gibbs_over_rt).abs() < 1e-13);

    let map_abc: BTreeMap<_, _> = eos_abc
        .parameters()
        .components()
        .iter()
        .map(|c| c.id.clone())
        .zip(eval_abc.ln_fugacity_coefficients.iter().copied())
        .collect();
    let map_cab: BTreeMap<_, _> = eos_cab
        .parameters()
        .components()
        .iter()
        .map(|c| c.id.clone())
        .zip(eval_cab.ln_fugacity_coefficients.iter().copied())
        .collect();
    for (id, value_abc) in map_abc {
        let value_cab = map_cab[&id];
        assert!(
            (value_abc - value_cab).abs() < 1e-13,
            "component `{id}` ln_phi diverged under permutation: {value_abc} vs {value_cab}"
        );
    }
}

#[test]
fn low_pressure_limit_approaches_ideal_gas() {
    let eos = three_component_eos();
    let eval = eos
        .evaluate_phase(
            400.0,
            1.0,
            &[0.4, 0.35, 0.25],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("low pressure evaluation");
    assert_eq!(eval.physical_roots.len(), 1);
    assert!((eval.compressibility_factor - 1.0).abs() < 1e-5);
    for &phi in &eval.fugacity_coefficients {
        assert!((phi - 1.0).abs() < 1e-5);
    }
    assert_evaluation_satisfies_eos_and_euler(&eos, &eval, &[0.4, 0.35, 0.25]);
}

#[test]
fn vanishing_mixture_a_remains_regular_and_satisfies_euler_identity() {
    // Choose a temperature where alpha_i(T) = 0 for a synthetic single-component state
    // (1 + kappa * (1 - sqrt(T/Tc)) = 0 => sqrt(T/Tc) = 1 + 1/kappa).
    let tc = 200.0;
    let omega = 0.2;
    let kappa = pr76_kappa(omega);
    let t_zero_a = tc * (1.0 + 1.0 / kappa).powi(2);

    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![synthetic_component(
            "pure-z",
            "Pure Z",
            tc,
            4_000_000.0,
            omega,
            0.02,
        )],
        vec![],
    )
    .expect("valid single-component set");
    let eos = Pr76Eos::new(set).expect("valid EOS");

    let eval = eos
        .evaluate_phase(
            t_zero_a,
            1_000_000.0,
            &[1.0],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect("a_mix == 0 must stay regular");
    assert!(eval.mixture_a_pa_m6_per_mol2.abs() < 1e-20);
    // With a = 0, PR reduces to the hard-sphere van der Waals repulsion: Z = 1 + B.
    assert!((eval.compressibility_factor - (1.0 + eval.dimensionless_b)).abs() < 1e-12);
    assert_evaluation_satisfies_eos_and_euler(&eos, &eval, &[1.0]);
}

#[test]
fn rejects_incomplete_binary_pairs_and_invalid_state_inputs() {
    let incomplete_set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![
            synthetic_component("comp-a", "A", 195.0, 4_550_000.0, 0.015, 0.016),
            synthetic_component("comp-b", "B", 310.0, 4_800_000.0, 0.105, 0.030),
        ],
        vec![],
    )
    .expect("parameter set without pairs");
    let missing_err = Pr76Eos::new(incomplete_set)
        .expect_err("EOS construction must reject missing binary pairs");
    assert_eq!(missing_err.code(), ErrorCode::Thermo);
    assert_eq!(
        missing_err.context().diagnostic_code(),
        Some("thermo.pr76.missing_binary_parameter")
    );

    let eos = three_component_eos();
    let bad_t = eos
        .evaluate_phase(
            0.0,
            100_000.0,
            &[0.5, 0.3, 0.2],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect_err("zero temperature must fail");
    assert_eq!(
        bad_t.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );

    let bad_p = eos
        .evaluate_phase(
            300.0,
            -1.0,
            &[0.5, 0.3, 0.2],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect_err("negative pressure must fail");
    assert_eq!(
        bad_p.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );

    let bad_len = eos
        .evaluate_phase(
            300.0,
            100_000.0,
            &[0.5, 0.5],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect_err("wrong composition length must fail");
    assert_eq!(
        bad_len.context().diagnostic_code(),
        Some("thermo.pr76.invalid_composition")
    );

    let bad_sum = eos
        .evaluate_phase(
            300.0,
            100_000.0,
            &[0.5, 0.5, 0.5],
            PrPhaseRootPreference::MinimumGibbs,
        )
        .expect_err("unnormalized composition must fail");
    assert_eq!(
        bad_sum.context().diagnostic_code(),
        Some("thermo.pr76.invalid_composition")
    );
}

#[test]
fn declared_axes_apply_to_zero_members_and_canonical_pairs_at_exact_si_endpoints() {
    let pref = PrPhaseRootPreference::MinimumGibbs;
    for reversed in [false, true] {
        let mut components = vec![
            synthetic_component("a", "A", 195.0, 4.55e6, 0.015, 0.016),
            synthetic_component("b", "B", 310.0, 4.8e6, 0.105, 0.030).with_validity_domain(
                ValidityDomain::undeclared().with_temperature_range_k(300.0..=350.0),
            ),
        ];
        let (a, b, z) = if reversed {
            components.reverse();
            ("b", "a", [0.0, 1.0])
        } else {
            ("a", "b", [1.0, 0.0])
        };
        let pair = PrBinaryInteractionRecord::explicit_zero_assumption(a, b, "synthetic", "v1")
            .with_validity_domain(ValidityDomain::undeclared().with_pressure_range_pa(1e5..=2e5));
        let eos = Pr76Eos::new(
            Pr76ParameterSet::new(
                PrEquationVariant::Pr1976,
                PrMixingRule::ClassicVanDerWaals,
                synthetic_gas_constant(),
                components,
                vec![pair],
            )
            .unwrap(),
        )
        .unwrap();
        for (t, p) in [(300.0, 1e5), (350.0, 2e5)] {
            let eval = eos.evaluate_phase(t, p, &z, pref).unwrap();
            assert!(eos.evaluate_residual_enthalpy(&eval, &z).is_ok());
        }
        for t in [300.0_f64.next_down(), 350.0_f64.next_up()] {
            let err = eos.evaluate_phase(t, 1e5, &z, pref).unwrap_err();
            assert_eq!(err.code(), ErrorCode::Thermo);
            assert_eq!(
                err.context().diagnostic_code(),
                Some("thermo.pr76.invalid_state")
            );
            assert_eq!(
                err.context().related_component_ids(),
                &[ComponentId::from("b")]
            );
            assert!(err.message().contains("[300, 350] K"));
            assert!(err.message().contains(&t.to_string()));
        }
        for p in [1e5_f64.next_down(), 2e5_f64.next_up()] {
            let err = eos.evaluate_phase(300.0, p, &z, pref).unwrap_err();
            assert_eq!(err.code(), ErrorCode::Thermo);
            assert_eq!(
                err.context().related_component_ids(),
                &[ComponentId::from("a"), ComponentId::from("b")]
            );
            assert!(err.message().contains("[100000, 200000] Pa"));
            assert!(err.message().contains(&p.to_string()));
            let mut prior = eos.evaluate_phase(300.0, 1e5, &z, pref).unwrap();
            prior.pressure_pa = p;
            assert_eq!(eos.evaluate_residual_enthalpy(&prior, &z).unwrap_err(), err);
        }
        for (t, p) in [(f64::NAN, 1e5), (300.0, 0.0)] {
            let err = eos.evaluate_phase(t, p, &z, pref).unwrap_err();
            assert_eq!(err.code(), ErrorCode::InvalidInput);
            assert!(err.context().related_component_ids().is_empty());
        }
    }
}
