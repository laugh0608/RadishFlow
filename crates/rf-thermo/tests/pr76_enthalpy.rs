//! Thermodynamic consistency tests for PR76 residual molar enthalpy and piecewise
//! ideal-gas heat capacity integration.
//!
//! All numeric values below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`).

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

fn ternary_eos() -> Pr76Eos {
    let set = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        synthetic_gas_constant(),
        vec![
            synthetic_component("comp-a", "Light", 195.0, 4_550_000.0, 0.015, 0.016),
            synthetic_component("comp-b", "Mid", 310.0, 4_800_000.0, 0.105, 0.030),
            synthetic_component("comp-c", "Heavy", 420.0, 3_800_000.0, 0.200, 0.058),
        ],
        vec![
            PrBinaryInteractionRecord::cited(
                "comp-a",
                "comp-b",
                0.012,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::cited(
                "comp-a",
                "comp-c",
                0.025,
                synthetic_provenance("synthetic-kij"),
            ),
            PrBinaryInteractionRecord::explicit_zero_assumption(
                "comp-b",
                "comp-c",
                "synthetic baseline",
                "synthetic-v1",
            ),
        ],
    )
    .expect("valid ternary set");
    Pr76Eos::new(set).expect("complete ternary set")
}

#[test]
fn residual_enthalpy_matches_gibbs_helmholtz_numerical_derivative() {
    let eos = ternary_eos();
    let r = eos.parameters().gas_constant().value_j_per_mol_k;
    let x = [0.30, 0.45, 0.25];
    let h_step = 1e-4;

    let cases = [
        (260.0, 3_000_000.0, PrPhaseRootPreference::LiquidLike),
        (330.0, 1_500_000.0, PrPhaseRootPreference::VaporLike),
        (420.0, 9_000_000.0, PrPhaseRootPreference::MinimumGibbs),
    ];

    for (t, p, pref) in cases {
        let eval_mid = eos.evaluate_phase(t, p, &x, pref).expect("mid evaluation");
        let h_res_analytic = eos
            .evaluate_residual_enthalpy(&eval_mid, &x)
            .expect("analytic residual enthalpy");

        let eval_plus = eos
            .evaluate_phase(t + h_step, p, &x, pref)
            .expect("plus evaluation");
        let eval_minus = eos
            .evaluate_phase(t - h_step, p, &x, pref)
            .expect("minus evaluation");

        let d_g_over_rt_dt =
            (eval_plus.residual_gibbs_over_rt - eval_minus.residual_gibbs_over_rt) / (2.0 * h_step);
        let h_res_numeric = -r * t * t * d_g_over_rt_dt;

        let rel_err = (h_res_analytic - h_res_numeric).abs() / h_res_numeric.abs().max(1.0);
        assert!(
            rel_err < 1e-7,
            "Gibbs-Helmholtz mismatch at T={t}, P={p}, pref={pref:?}: analytic={h_res_analytic}, numeric={h_res_numeric}, rel_err={rel_err:e}"
        );
    }

    // Low-pressure ideal-gas limit: h^res -> 0.
    let low_p_eval = eos
        .evaluate_phase(350.0, 1.0, &x, PrPhaseRootPreference::MinimumGibbs)
        .expect("low pressure");
    let low_p_h_res = eos
        .evaluate_residual_enthalpy(&low_p_eval, &x)
        .expect("low pressure h_res");
    assert!(
        low_p_h_res.abs() < 1e-2,
        "expected h^res ~ 0 at 1 Pa, got {low_p_h_res}"
    );
}

#[test]
fn piecewise_ideal_gas_cp_integrates_smoothly_across_seams_and_forbids_extrapolation() {
    // Two contiguous segments meeting at 350 K with continuous Cp:
    // Segment 1 [150, 350]: Cp(T) = 20 + 0.08 * T  => Cp(350) = 48.0
    // Segment 2 [350, 600]: Cp(T) = 30.5 + 0.05 * T => Cp(350) = 48.0
    let seg1 = IdealGasCpSegment::polynomial(150.0..=350.0, [20.0, 0.08, 0.0, 0.0, 0.0]);
    let seg2 = IdealGasCpSegment::polynomial(350.0..=600.0, [30.5, 0.05, 0.0, 0.0, 0.0]);

    let model = ComponentIdealGasEnthalpyModel::new(
        "comp-a",
        vec![seg1, seg2],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("continuous two-segment Cp model should validate");
    assert!(model.max_seam_discontinuity_j_per_mol_k() < 1e-12);
    assert_eq!(model.temperature_domain_k(), 150.0..=600.0);

    // At reference temperature: h^ig(T_ref) == h_ref == 0.
    assert!(
        model
            .molar_enthalpy_j_per_mol(298.15)
            .expect("at T_ref")
            .abs()
            < 1e-12
    );

    // Cross-seam integration from 298.15 K to 450 K:
    // int_{298.15}^{350} (20 + 0.08 T) dT + int_{350}^{450} (30.5 + 0.05 T) dT
    let expected_seg1 = 20.0 * (350.0 - 298.15) + 0.04 * (350.0_f64.powi(2) - 298.15_f64.powi(2));
    let expected_seg2 = 30.5 * (450.0 - 350.0) + 0.025 * (450.0_f64.powi(2) - 350.0_f64.powi(2));
    let expected_total = expected_seg1 + expected_seg2;
    let actual = model.molar_enthalpy_j_per_mol(450.0).expect("at 450 K");
    assert!((actual - expected_total).abs() < 1e-9);

    // Numerical derivative dh^ig/dT == Cp^ig(T) on both sides of the seam.
    let dt = 1e-4;
    for sample_t in [220.0, 349.0, 351.0, 500.0] {
        let h_plus = model.molar_enthalpy_j_per_mol(sample_t + dt).expect("h+");
        let h_minus = model.molar_enthalpy_j_per_mol(sample_t - dt).expect("h-");
        let dh_dt = (h_plus - h_minus) / (2.0 * dt);
        let cp = model.cp_j_per_mol_k(sample_t).expect("cp");
        assert!((dh_dt - cp).abs() < 1e-7);
    }

    // Strict no-extrapolation checks below and above domain.
    let low_err = model
        .molar_enthalpy_j_per_mol(149.9)
        .expect_err("below domain must fail");
    assert_eq!(
        low_err.context().diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
    let high_err = model
        .molar_enthalpy_j_per_mol(600.1)
        .expect_err("above domain must fail");
    assert_eq!(
        high_err.context().diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );
}

#[test]
fn rejects_reference_outside_domain_segment_gaps_seam_jumps_and_missing_component_cp() {
    // Reference temperature 298.15 K outside [300, 600] K must be rejected (no extrapolation).
    let ref_err = ComponentIdealGasEnthalpyModel::new(
        "comp-a",
        vec![IdealGasCpSegment::constant(300.0..=600.0, 40.0)],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect_err("reference outside domain must be rejected");
    assert_eq!(
        ref_err.context().diagnostic_code(),
        Some("thermo.pr76.reference_temperature_outside_cp_domain")
    );

    // Gap between segments must be rejected.
    let gap_err = ComponentIdealGasEnthalpyModel::new(
        "comp-a",
        vec![
            IdealGasCpSegment::constant(150.0..=300.0, 35.0),
            IdealGasCpSegment::constant(310.0..=500.0, 35.0),
        ],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect_err("gap between segments must be rejected");
    assert_eq!(
        gap_err.context().diagnostic_code(),
        Some("thermo.pr76.cp_segment_gap_or_overlap")
    );

    // Discontinuous Cp jump at seam must be rejected.
    let seam_err = ComponentIdealGasEnthalpyModel::new(
        "comp-a",
        vec![
            IdealGasCpSegment::constant(150.0..=350.0, 35.0),
            IdealGasCpSegment::constant(350.0..=500.0, 42.0),
        ],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect_err("large seam discontinuity must be rejected");
    assert_eq!(
        seam_err.context().diagnostic_code(),
        Some("thermo.pr76.cp_seam_discontinuity")
    );

    // Missing component Cp model in Pr76EnthalpyModel must be rejected.
    let eos = ternary_eos();
    let missing_err = Pr76EnthalpyModel::new(
        eos.clone(),
        vec![
            ComponentIdealGasEnthalpyModel::new(
                "comp-a",
                vec![IdealGasCpSegment::constant(150.0..=500.0, 35.0)],
                EnthalpyReferenceState::zero_at(298.15),
                synthetic_provenance("synthetic-cp"),
            )
            .expect("valid a"),
            ComponentIdealGasEnthalpyModel::new(
                "comp-b",
                vec![IdealGasCpSegment::constant(150.0..=500.0, 50.0)],
                EnthalpyReferenceState::zero_at(298.15),
                synthetic_provenance("synthetic-cp"),
            )
            .expect("valid b"),
        ],
    )
    .expect_err("missing component Cp must be rejected");
    assert_eq!(
        missing_err.context().diagnostic_code(),
        Some("thermo.pr76.missing_cp_model")
    );

    // Disjoint component Cp temperature domains must be rejected.
    let empty_domain_err = Pr76EnthalpyModel::new(
        eos,
        vec![
            ComponentIdealGasEnthalpyModel::new(
                "comp-a",
                vec![IdealGasCpSegment::constant(150.0..=300.0, 35.0)],
                EnthalpyReferenceState::zero_at(250.0),
                synthetic_provenance("synthetic-cp"),
            )
            .expect("valid a"),
            ComponentIdealGasEnthalpyModel::new(
                "comp-b",
                vec![IdealGasCpSegment::constant(320.0..=500.0, 50.0)],
                EnthalpyReferenceState::zero_at(350.0),
                synthetic_provenance("synthetic-cp"),
            )
            .expect("valid b"),
            ComponentIdealGasEnthalpyModel::new(
                "comp-c",
                vec![IdealGasCpSegment::constant(150.0..=500.0, 70.0)],
                EnthalpyReferenceState::zero_at(298.15),
                synthetic_provenance("synthetic-cp"),
            )
            .expect("valid c"),
        ],
    )
    .expect_err("disjoint Cp domains must be rejected");
    assert_eq!(
        empty_domain_err.context().diagnostic_code(),
        Some("thermo.pr76.empty_common_cp_domain")
    );
}

#[test]
fn nasa9_negative_power_segments_integrate_analytically_and_support_300k_reference() {
    let r = 8.314_462_618_f64;
    // Synthetic two-segment NASA-9 dimensionless Cp/R correlation meeting continuously at 600 K.
    // Segment 1 [300, 600]: a = [2.5e4, -40.0, 3.8, 0.008, -1.5e-6, 0.0, 0.0]
    let a_low = [2.5e4, -40.0, 3.8, 0.008, -1.5e-6, 0.0, 0.0];
    let seg_low = IdealGasCpSegment::nasa9_dimensionless(300.0..=600.0, a_low, r)
        .expect("valid dimensionless NASA9 low segment");

    // Match Cp exactly at seam T = 600 K with distinct negative-power terms on [600, 1200].
    let seam_t = 600.0;
    let cp_at_seam = seg_low.cp_j_per_mol_k(seam_t);
    let c_neg2_hi = 1.2e5;
    let c_neg1_hi = -180.0;
    let c1_hi = 0.045;
    let c2_hi = -1.2e-5;
    let c3_hi = 1.0e-9;
    let c4_hi = 0.0;
    let c0_hi = cp_at_seam
        - (c_neg2_hi / (seam_t * seam_t)
            + c_neg1_hi / seam_t
            + c1_hi * seam_t
            + c2_hi * seam_t.powi(2)
            + c3_hi * seam_t.powi(3));
    let seg_high = IdealGasCpSegment::nasa9_si(
        600.0..=1200.0,
        [c_neg2_hi, c_neg1_hi, c0_hi, c1_hi, c2_hi, c3_hi, c4_hi],
    );

    // Reference at 300.0 K (e.g., NASA CEA lower bound for heavier alkanes); 298.15 K must fail.
    let reject_298 = ComponentIdealGasEnthalpyModel::new(
        "comp-nasa",
        vec![seg_low.clone(), seg_high.clone()],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-nasa9"),
    )
    .expect_err("298.15 K reference outside [300, 1200] K must be rejected");
    assert_eq!(
        reject_298.context().diagnostic_code(),
        Some("thermo.pr76.reference_temperature_outside_cp_domain")
    );

    let model = ComponentIdealGasEnthalpyModel::new(
        "comp-nasa",
        vec![seg_low, seg_high],
        EnthalpyReferenceState::new(300.0, 1250.0),
        synthetic_provenance("synthetic-nasa9"),
    )
    .expect("continuous NASA9 model with 300 K reference should validate");
    assert!(model.max_seam_discontinuity_j_per_mol_k() < 1e-11);
    assert_eq!(model.temperature_domain_k(), 300.0..=1200.0);

    // Exact value at reference temperature.
    assert!((model.molar_enthalpy_j_per_mol(300.0).expect("at 300 K") - 1250.0).abs() < 1e-12);

    // Strict no-extrapolation at 298.15 K.
    let out_err = model
        .molar_enthalpy_j_per_mol(298.15)
        .expect_err("298.15 K query below [300, 1200] K must be rejected");
    assert_eq!(
        out_err.context().diagnostic_code(),
        Some("thermo.pr76.temperature_outside_cp_domain")
    );

    // Verify exact analytical derivative dH^ig/dT == Cp^ig(T) on both segments and near seam.
    let dt = 1e-4;
    for sample_t in [320.0, 450.0, 599.0, 601.0, 900.0, 1150.0] {
        let h_plus = model.molar_enthalpy_j_per_mol(sample_t + dt).expect("h+");
        let h_minus = model.molar_enthalpy_j_per_mol(sample_t - dt).expect("h-");
        let dh_dt = (h_plus - h_minus) / (2.0 * dt);
        let cp = model.cp_j_per_mol_k(sample_t).expect("cp");
        let rel_err = (dh_dt - cp).abs() / cp.abs().max(1.0);
        assert!(
            rel_err < 1e-8,
            "NASA9 derivative mismatch at {sample_t} K: dh_dt={dh_dt}, cp={cp}, rel_err={rel_err:e}"
        );
    }

    // Reject non-finite negative-power coefficients and invalid R.
    let bad_r = IdealGasCpSegment::nasa9_dimensionless(300.0..=600.0, a_low, 0.0)
        .expect_err("zero gas constant must fail");
    assert_eq!(
        bad_r.context().diagnostic_code(),
        Some("thermo.pr76.invalid_gas_constant")
    );
    let bad_neg = ComponentIdealGasEnthalpyModel::new(
        "comp-nasa",
        vec![IdealGasCpSegment::nasa9_si(
            300.0..=600.0,
            [f64::NAN, 0.0, 40.0, 0.0, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(300.0),
        synthetic_provenance("synthetic-nasa9"),
    )
    .expect_err("NaN negative-power coefficient must fail");
    assert_eq!(
        bad_neg.context().diagnostic_code(),
        Some("thermo.pr76.invalid_cp_model")
    );
}
