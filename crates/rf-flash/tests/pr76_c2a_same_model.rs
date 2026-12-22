//! Offline same-model verification of `rf-thermo::pr76` and `rf-flash::pr76`
//! against the frozen independent CoolProp 8.0.0 PR76 reference dataset in
//! `tests/thermo-validation/c2a-pr76/`.
//!
//! IMPORTANT SCIENTIFIC SCOPE BOUNDARY:
//! Passing this test suite proves **implementation fidelity to PR76**
//! (classical van der Waals mixing, `k_ij = 0`, exact critical constants
//! `Omega_a`, `Omega_b`) against an independent reference implementation.
//! It does **NOT** prove physical accuracy or overturn the frozen C2-A
//! findings (liquid density error > 5% vs experimental data; C2-B / C3 remain
//! gated until independent physical evidence and parameter governance are
//! completed).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rf_flash::FlashPhaseRegion;
use rf_flash::pr76::{
    Pr76FlashOptions, Pr76FlashPhaseState, Pr76SaturationOptions, Pr76SinglePhaseKind,
    solve_pr76_bubble_pressure, solve_pr76_bubble_temperature, solve_pr76_dew_pressure,
    solve_pr76_dew_temperature, solve_pr76_tp_flash,
};
use rf_thermo::pr76::{
    ComponentIdentityMetadata, GasConstantSpec, PR76_OMEGA_A, PR76_OMEGA_B, ParameterBasisKind,
    ParameterProvenance, Pr76Eos, Pr76ParameterSet, Pr76PhaseEvaluation, PrBinaryInteractionRecord,
    PrEquationVariant, PrMixingRule, PrPhaseRootPreference, PrPureComponentParameters,
};
use serde::Deserialize;

const SAME_MODEL_DENSITY_AND_Z_REL_TOL: f64 = 1e-6;
const SAME_MODEL_BETA_AND_COMP_ABS_TOL: f64 = 1e-7;
const CONSERVATION_NORM_TOL: f64 = 1e-10;
const FUGACITY_RESIDUAL_TOL: f64 = 1e-8;
const PURE_SATURATION_PRESSURE_REL_TOL: f64 = 1e-7;
const PURE_SATURATION_FUGACITY_TOL: f64 = 1e-7;
const PURE_SATURATION_COOLPROP_PRESSURE_LAG_REL_TOL: f64 = 2e-5;
const PURE_SATURATION_CONSISTENT_BRANCH_RHO_REL_TOL: f64 = 1e-11;
const PERMUTATION_ABS_TOL: f64 = 1e-12;
const REFERENCE_TOTAL_MOLAR_FLOW_MOL_S: f64 = 10.0;

#[derive(Debug, Deserialize)]
struct C2aParametersFile {
    coolprop_version: String,
    gas_constant_j_mol_k: f64,
    components: Vec<C2aComponentEntry>,
    pr_constants: C2aPrConstants,
}

#[derive(Debug, Deserialize)]
struct C2aComponentEntry {
    coolprop_name: String,
    cas: String,
    molar_mass_kg_mol: f64,
    critical_temperature_k: f64,
    critical_pressure_pa: f64,
    acentric_factor: f64,
}

#[derive(Debug, Deserialize)]
struct C2aPrConstants {
    omega_a: f64,
    omega_b: f64,
}

#[derive(Debug, Deserialize)]
struct C2aReferenceResultsFile {
    coolprop_version: String,
    states: Vec<C2aBinaryState>,
    pure: Vec<C2aPureState>,
}

#[derive(Debug, Deserialize)]
struct C2aBinaryState {
    id: String,
    temperature_k: f64,
    pressure_pa: f64,
    z_propane: f64,
    group: String,
    results: C2aBackendResults,
    phase_audits: C2aPhaseAudits,
}

#[derive(Debug, Deserialize)]
struct C2aBackendResults {
    #[serde(rename = "PR")]
    pr: C2aPrTpResult,
}

#[derive(Debug, Deserialize)]
struct C2aPrTpResult {
    status: String,
    region: String,
    beta_molar: f64,
    phases: BTreeMap<String, C2aPrPhaseRecord>,
}

#[derive(Debug, Deserialize)]
struct C2aPrPhaseRecord {
    mole_fractions: Vec<f64>,
    molar_fraction: f64,
    molar_density_mol_m3: f64,
    molar_volume_m3_mol: f64,
    molar_mass_kg_mol: f64,
    mass_density_kg_m3: f64,
    compressibility_factor: f64,
    actual_volume_flow_m3_s: f64,
}

#[derive(Debug, Deserialize)]
struct C2aPhaseAudits {
    #[serde(rename = "PR")]
    pr: C2aPrPhaseAudit,
}

#[derive(Debug, Deserialize)]
struct C2aPrEnvelopePoint {
    status: String,
    pressure_pa: f64,
    x: Vec<f64>,
    y: Vec<f64>,
    liquid_density_kg_m3: f64,
    vapor_density_kg_m3: f64,
}

#[derive(Debug, Deserialize)]
struct C2aPrPhaseAudit {
    consistent: bool,
    envelope_region: String,
    bubble: Option<C2aPrEnvelopePoint>,
    dew: Option<C2aPrEnvelopePoint>,
}

#[derive(Debug, Deserialize)]
struct C2aPureState {
    id: String,
    kind: String,
    fluid: String,
    temperature_k: f64,
    pressure_pa: Option<f64>,
    results: C2aPureBackendResults,
    phase_audits: Option<C2aPhaseAudits>,
}

#[derive(Debug, Deserialize)]
struct C2aPureBackendResults {
    #[serde(rename = "PR")]
    pr: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct C2aPureSaturationPrResult {
    status: String,
    pressure_pa: f64,
    liquid_density_kg_m3: f64,
    vapor_density_kg_m3: f64,
}

fn c2a_fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/thermo-validation/c2a-pr76")
}

fn load_frozen_c2a_fixtures() -> (C2aParametersFile, C2aReferenceResultsFile) {
    let dir = c2a_fixture_dir();
    let params_raw = fs::read_to_string(dir.join("parameters.json"))
        .expect("frozen c2a-pr76/parameters.json must be readable");
    let results_raw = fs::read_to_string(dir.join("reference-results.json"))
        .expect("frozen c2a-pr76/reference-results.json must be readable");

    let params: C2aParametersFile =
        serde_json::from_str(&params_raw).expect("parameters.json must parse");
    let results: C2aReferenceResultsFile =
        serde_json::from_str(&results_raw).expect("reference-results.json must parse");

    assert_eq!(params.coolprop_version, "8.0.0");
    assert_eq!(results.coolprop_version, "8.0.0");
    assert_eq!(params.components.len(), 2);
    assert_eq!(results.states.len(), 84);
    assert_eq!(results.pure.len(), 24);
    assert!((params.pr_constants.omega_a - PR76_OMEGA_A).abs() < 1e-13);
    assert!((params.pr_constants.omega_b - PR76_OMEGA_B).abs() < 1e-13);

    (params, results)
}

fn build_component(entry: &C2aComponentEntry, version: &str) -> PrPureComponentParameters {
    let id = match entry.coolprop_name.as_str() {
        "Propane" => "propane",
        "n-Butane" => "n-butane",
        other => panic!("unexpected component in frozen c2a fixture: {other}"),
    };
    PrPureComponentParameters::new(
        id,
        entry.coolprop_name.clone(),
        entry.critical_temperature_k,
        entry.critical_pressure_pa,
        entry.acentric_factor,
        entry.molar_mass_kg_mol,
        ParameterProvenance::new(
            "tests/thermo-validation/c2a-pr76/parameters.json",
            format!("CoolProp {version}"),
            ParameterBasisKind::Cited,
        ),
    )
    .with_identity(ComponentIdentityMetadata::default().with_cas(entry.cas.clone()))
}

fn build_eos_models(params: &C2aParametersFile) -> (Pr76Eos, Pr76Eos, Pr76Eos, Pr76Eos) {
    let gas_constant = GasConstantSpec::new(
        params.gas_constant_j_mol_k,
        ParameterProvenance::new(
            "CODATA-2018",
            format!("CoolProp {}", params.coolprop_version),
            ParameterBasisKind::Cited,
        ),
    );
    let propane = build_component(&params.components[0], &params.coolprop_version);
    let n_butane = build_component(&params.components[1], &params.coolprop_version);

    let binary_pair = PrBinaryInteractionRecord::explicit_zero_assumption(
        "propane",
        "n-butane",
        "Frozen C2-A same-model PR76 baseline assumes explicit k_ij = 0",
        "c2a-pr76/v1",
    );

    let binary_params = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant.clone(),
        vec![propane.clone(), n_butane.clone()],
        vec![binary_pair.clone()],
    )
    .expect("frozen C2-A binary parameters must validate");

    let reversed_params = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant.clone(),
        vec![n_butane.clone(), propane.clone()],
        vec![binary_pair],
    )
    .expect("reversed C2-A binary parameters must validate");

    let propane_params = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant.clone(),
        vec![propane],
        vec![],
    )
    .expect("frozen C2-A propane parameters must validate");

    let n_butane_params = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        gas_constant,
        vec![n_butane],
        vec![],
    )
    .expect("frozen C2-A n-butane parameters must validate");

    (
        Pr76Eos::new(binary_params).expect("binary PR76 EOS must construct"),
        Pr76Eos::new(reversed_params).expect("reversed PR76 EOS must construct"),
        Pr76Eos::new(propane_params).expect("propane PR76 EOS must construct"),
        Pr76Eos::new(n_butane_params).expect("n-butane PR76 EOS must construct"),
    )
}

fn rel_diff(actual: f64, expected: f64) -> f64 {
    assert!(
        expected.is_finite() && expected != 0.0,
        "reference value must be finite and non-zero, got {expected}"
    );
    (actual - expected).abs() / expected.abs()
}

#[allow(clippy::too_many_arguments)]
fn assert_phase_matches_reference(
    state_id: &str,
    phase_label: &str,
    eval: &Pr76PhaseEvaluation,
    phase_fraction: f64,
    mole_fractions: &[f64],
    reference: &C2aPrPhaseRecord,
    max_z_rel: &mut f64,
    max_density_rel: &mut f64,
    max_vol_flow_rel: &mut f64,
    max_comp_abs: &mut f64,
) {
    assert_eq!(mole_fractions.len(), reference.mole_fractions.len());
    let norm_residual = (mole_fractions.iter().sum::<f64>() - 1.0).abs();
    assert!(
        norm_residual <= CONSERVATION_NORM_TOL,
        "{state_id} ({phase_label}): composition normalization residual {norm_residual:e} exceeded {CONSERVATION_NORM_TOL:e}"
    );

    for (idx, (&actual_x, &ref_x)) in mole_fractions
        .iter()
        .zip(reference.mole_fractions.iter())
        .enumerate()
    {
        let diff = (actual_x - ref_x).abs();
        *max_comp_abs = max_comp_abs.max(diff);
        assert!(
            diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL,
            "{state_id} ({phase_label}) comp[{idx}]: actual={actual_x:.12} ref={ref_x:.12} abs_diff={diff:e}"
        );
    }

    let z_rel = rel_diff(
        eval.compressibility_factor,
        reference.compressibility_factor,
    );
    let molar_rho_rel = rel_diff(
        eval.molar_density_mol_per_m3,
        reference.molar_density_mol_m3,
    );
    let molar_vol_rel = rel_diff(eval.molar_volume_m3_per_mol, reference.molar_volume_m3_mol);
    let mass_rho_rel = rel_diff(eval.mass_density_kg_per_m3, reference.mass_density_kg_m3);
    let phase_molar_mass = eval.mass_density_kg_per_m3 / eval.molar_density_mol_per_m3;
    let molar_mass_rel = rel_diff(phase_molar_mass, reference.molar_mass_kg_mol);
    let actual_vol_flow =
        REFERENCE_TOTAL_MOLAR_FLOW_MOL_S * phase_fraction * eval.molar_volume_m3_per_mol;
    let vol_flow_rel = rel_diff(actual_vol_flow, reference.actual_volume_flow_m3_s);

    *max_z_rel = max_z_rel.max(z_rel);
    *max_density_rel = max_density_rel
        .max(molar_rho_rel)
        .max(molar_vol_rel)
        .max(mass_rho_rel)
        .max(molar_mass_rel);
    *max_vol_flow_rel = max_vol_flow_rel.max(vol_flow_rel);

    assert!(
        z_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
        "{state_id} ({phase_label}): Z rel diff {z_rel:e} exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e} (actual={}, ref={})",
        eval.compressibility_factor,
        reference.compressibility_factor
    );
    assert!(
        molar_rho_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
            && molar_vol_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
            && mass_rho_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
            && molar_mass_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
            && vol_flow_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
        "{state_id} ({phase_label}): volumetric/density rel diff exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e} \
         (molar_rho={molar_rho_rel:e}, molar_vol={molar_vol_rel:e}, mass_rho={mass_rho_rel:e}, molar_mass={molar_mass_rel:e}, vol_flow={vol_flow_rel:e})"
    );
    assert!(
        (phase_fraction - reference.molar_fraction).abs() <= SAME_MODEL_BETA_AND_COMP_ABS_TOL,
        "{state_id} ({phase_label}): phase fraction actual={phase_fraction} ref={}",
        reference.molar_fraction
    );
}

fn solve_exact_pure_saturation_pressure_pa(
    eos: &Pr76Eos,
    temperature_k: f64,
    initial_p_pa: f64,
) -> f64 {
    let mut pressure_pa = initial_p_pa;
    for _ in 0..80 {
        let liq = eos
            .evaluate_phase(
                temperature_k,
                pressure_pa,
                &[1.0],
                PrPhaseRootPreference::LiquidLike,
            )
            .expect("pure liquid branch must evaluate");
        let vap = eos
            .evaluate_phase(
                temperature_k,
                pressure_pa,
                &[1.0],
                PrPhaseRootPreference::VaporLike,
            )
            .expect("pure vapor branch must evaluate");
        let diff = liq.ln_fugacity_coefficients[0] - vap.ln_fugacity_coefficients[0];
        if diff.abs() <= 1e-14 {
            return pressure_pa;
        }
        pressure_pa *= diff.exp();
    }
    panic!("pure saturation pressure did not converge at T={temperature_k} K");
}

fn explicit_pr76_pressure_from_mass_density(
    eos: &Pr76Eos,
    temperature_k: f64,
    mass_density_kg_m3: f64,
) -> f64 {
    let comp = &eos.parameters().components()[0];
    let r = eos.parameters().gas_constant().value_j_per_mol_k;
    let kappa = rf_thermo::pr76::pr76_kappa(comp.acentric_factor);
    let alpha =
        (1.0 + kappa * (1.0 - (temperature_k / comp.critical_temperature_k).sqrt())).powi(2);
    let a = PR76_OMEGA_A * (r * comp.critical_temperature_k).powi(2) / comp.critical_pressure_pa
        * alpha;
    let b = PR76_OMEGA_B * r * comp.critical_temperature_k / comp.critical_pressure_pa;
    let v = comp.molar_mass_kg_per_mol / mass_density_kg_m3;
    r * temperature_k / (v - b) - a / (v * (v + b) + b * (v - b))
}

#[test]
fn c2a_binary_tp_states_match_coolprop_pr76_same_model_and_fix_phase_labels() {
    let (params, reference) = load_frozen_c2a_fixtures();
    let (binary_eos, _, _, _) = build_eos_models(&params);
    let options = Pr76FlashOptions::default();

    let mut consistent_count = 0usize;
    let mut coolprop_mislabeled_count = 0usize;
    let mut two_phase_count = 0usize;
    let mut single_liquid_count = 0usize;
    let mut single_vapor_count = 0usize;
    let mut boundary_count = 0usize;

    let mut max_z_rel = 0.0_f64;
    let mut max_density_rel = 0.0_f64;
    let mut max_vol_flow_rel = 0.0_f64;
    let mut max_beta_abs = 0.0_f64;
    let mut max_comp_abs = 0.0_f64;
    let mut max_fugacity_res = 0.0_f64;
    let mut max_component_flow_res = 0.0_f64;

    for state in &reference.states {
        assert_eq!(state.results.pr.status, "ok");
        if state.group == "boundary" {
            boundary_count += 1;
        }
        if state.phase_audits.pr.consistent {
            consistent_count += 1;
        } else {
            coolprop_mislabeled_count += 1;
        }

        let z = [state.z_propane, 1.0 - state.z_propane];
        let result = solve_pr76_tp_flash(
            &binary_eos,
            state.temperature_k,
            state.pressure_pa,
            &z,
            &options,
        )
        .unwrap_or_else(|err| panic!("binary state {} failed to solve: {err}", state.id));

        let expected_region = state.phase_audits.pr.envelope_region.as_str();
        match expected_region {
            "two_phase" => {
                two_phase_count += 1;
                assert!(
                    state.phase_audits.pr.consistent && state.results.pr.region == "two_phase",
                    "{}: expected consistent two_phase reference",
                    state.id
                );
                assert_eq!(
                    result.phase_region,
                    FlashPhaseRegion::TwoPhase,
                    "{}: expected TwoPhase",
                    state.id
                );
                let Pr76FlashPhaseState::TwoPhase(two_phase) = &result.phase_state else {
                    panic!("{}: expected TwoPhase state", state.id);
                };

                let beta_diff =
                    (two_phase.vapor.phase_fraction - state.results.pr.beta_molar).abs();
                max_beta_abs = max_beta_abs.max(beta_diff);
                assert!(
                    beta_diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL,
                    "{}: beta actual={:.12} ref={:.12} abs_diff={beta_diff:e}",
                    state.id,
                    two_phase.vapor.phase_fraction,
                    state.results.pr.beta_molar
                );

                let ref_liq = state
                    .results
                    .pr
                    .phases
                    .get("liquid")
                    .expect("two-phase reference must include liquid phase");
                let ref_vap = state
                    .results
                    .pr
                    .phases
                    .get("vapor")
                    .expect("two-phase reference must include vapor phase");

                assert_phase_matches_reference(
                    &state.id,
                    "liquid",
                    &two_phase.liquid.eos_evaluation,
                    two_phase.liquid.phase_fraction,
                    &two_phase.liquid.mole_fractions,
                    ref_liq,
                    &mut max_z_rel,
                    &mut max_density_rel,
                    &mut max_vol_flow_rel,
                    &mut max_comp_abs,
                );
                assert_phase_matches_reference(
                    &state.id,
                    "vapor",
                    &two_phase.vapor.eos_evaluation,
                    two_phase.vapor.phase_fraction,
                    &two_phase.vapor.mole_fractions,
                    ref_vap,
                    &mut max_z_rel,
                    &mut max_density_rel,
                    &mut max_vol_flow_rel,
                    &mut max_comp_abs,
                );

                // Conservation and equilibrium checks per mvp-model.md.
                max_fugacity_res = max_fugacity_res.max(result.max_fugacity_residual);
                assert!(
                    result.max_fugacity_residual <= FUGACITY_RESIDUAL_TOL,
                    "{}: fugacity residual {:e} exceeded {:e}",
                    state.id,
                    result.max_fugacity_residual,
                    FUGACITY_RESIDUAL_TOL
                );

                let flow_tol = CONSERVATION_NORM_TOL.max(1e-8 * REFERENCE_TOTAL_MOLAR_FLOW_MOL_S);
                for (idx, &z_i) in z.iter().enumerate() {
                    let feed_i = REFERENCE_TOTAL_MOLAR_FLOW_MOL_S * z_i;
                    let recon_i = REFERENCE_TOTAL_MOLAR_FLOW_MOL_S
                        * (two_phase.liquid.phase_fraction * two_phase.liquid.mole_fractions[idx]
                            + two_phase.vapor.phase_fraction * two_phase.vapor.mole_fractions[idx]);
                    let res = (recon_i - feed_i).abs();
                    max_component_flow_res = max_component_flow_res.max(res);
                    assert!(
                        res <= flow_tol,
                        "{}: component[{idx}] molar flow residual {res:e} exceeded {flow_tol:e}",
                        state.id
                    );
                }
            }
            "liquid" => {
                single_liquid_count += 1;
                assert!(state.phase_audits.pr.consistent);
                assert_eq!(
                    result.phase_region,
                    FlashPhaseRegion::LiquidOnly,
                    "{}: expected LiquidOnly",
                    state.id
                );
                let Pr76FlashPhaseState::SinglePhase(single) = &result.phase_state else {
                    panic!("{}: expected SinglePhase liquid state", state.id);
                };
                assert_eq!(single.kind, Pr76SinglePhaseKind::LiquidLike);
                assert!(result.stability.is_stable);

                let ref_phase = state
                    .results
                    .pr
                    .phases
                    .get("liquid")
                    .expect("single-phase liquid reference must include liquid branch");
                assert_phase_matches_reference(
                    &state.id,
                    "single-liquid",
                    &single.phase.eos_evaluation,
                    single.phase.phase_fraction,
                    &single.phase.mole_fractions,
                    ref_phase,
                    &mut max_z_rel,
                    &mut max_density_rel,
                    &mut max_vol_flow_rel,
                    &mut max_comp_abs,
                );
            }
            "vapor" => {
                single_vapor_count += 1;
                // In frozen CoolProp 8.0.0 PR outputs, all 18 vapor-envelope binary states
                // carried the known `region = "liquid"` phase-label anomaly while still
                // reporting the exact vapor-branch root Z and density under `phases["liquid"]`.
                assert!(
                    !state.phase_audits.pr.consistent && state.results.pr.region == "liquid",
                    "{}: expected known CoolProp PR vapor-as-liquid label anomaly",
                    state.id
                );
                assert_eq!(
                    result.phase_region,
                    FlashPhaseRegion::VaporOnly,
                    "{}: Rust PR76 must classify envelope-vapor state as VaporOnly",
                    state.id
                );
                let Pr76FlashPhaseState::SinglePhase(single) = &result.phase_state else {
                    panic!("{}: expected SinglePhase vapor state", state.id);
                };
                assert_eq!(single.kind, Pr76SinglePhaseKind::VaporLike);
                assert!(result.stability.is_stable);

                let ref_phase = state
                    .results
                    .pr
                    .phases
                    .values()
                    .next()
                    .expect("single-phase reference must contain one phase record");
                assert_phase_matches_reference(
                    &state.id,
                    "single-vapor-root",
                    &single.phase.eos_evaluation,
                    single.phase.phase_fraction,
                    &single.phase.mole_fractions,
                    ref_phase,
                    &mut max_z_rel,
                    &mut max_density_rel,
                    &mut max_vol_flow_rel,
                    &mut max_comp_abs,
                );
            }
            other => panic!("{}: unexpected envelope_region `{other}`", state.id),
        }
    }

    assert_eq!(consistent_count, 66);
    assert_eq!(coolprop_mislabeled_count, 18);
    assert_eq!(boundary_count, 36);
    assert_eq!(two_phase_count, 40);
    assert_eq!(single_liquid_count, 26);
    assert_eq!(single_vapor_count, 18);
    assert_eq!(
        two_phase_count + single_liquid_count + single_vapor_count,
        84
    );

    println!(
        "c2a binary same-model summary (84 states: 40 two-phase, 26 liquid, 18 vapor [all 18 CoolProp mislabels resolved]): \
         max_z_rel={max_z_rel:.3e}, max_density_rel={max_density_rel:.3e}, max_vol_flow_rel={max_vol_flow_rel:.3e}, \
         max_beta_abs={max_beta_abs:.3e}, max_comp_abs={max_comp_abs:.3e}, \
         max_fugacity_res={max_fugacity_res:.3e}, max_component_flow_res={max_component_flow_res:.3e}"
    );
}

#[test]
fn c2a_pure_saturation_and_tp_states_match_coolprop_pr76_same_model() {
    let (params, reference) = load_frozen_c2a_fixtures();
    let (_, _, propane_eos, n_butane_eos) = build_eos_models(&params);
    let options = Pr76FlashOptions::default();

    let mut sat_count = 0usize;
    let mut tp_count = 0usize;
    let mut tp_coolprop_mislabeled = 0usize;
    let mut max_sat_p_rel = 0.0_f64;
    let mut max_sat_fugacity_diff = 0.0_f64;
    let mut max_sat_coolprop_p_lag_rel = 0.0_f64;
    let mut max_sat_consistent_rho_rel = 0.0_f64;
    let mut max_tp_z_rel = 0.0_f64;
    let mut max_tp_density_rel = 0.0_f64;
    let mut max_tp_vol_flow_rel = 0.0_f64;

    for pure in &reference.pure {
        let eos = match pure.fluid.as_str() {
            "Propane" => &propane_eos,
            "n-Butane" => &n_butane_eos,
            other => panic!("unexpected pure fluid `{other}`"),
        };

        match pure.kind.as_str() {
            "saturation" => {
                sat_count += 1;
                let sat: C2aPureSaturationPrResult =
                    serde_json::from_value(pure.results.pr.clone())
                        .expect("pure saturation PR record must parse");
                assert_eq!(sat.status, "ok");

                // 1) Exact PR76 saturation pressure agrees with CoolProp's reported P_sat to < 1e-7.
                let exact_p_sat = solve_exact_pure_saturation_pressure_pa(
                    eos,
                    pure.temperature_k,
                    sat.pressure_pa,
                );
                let p_sat_rel = rel_diff(exact_p_sat, sat.pressure_pa);
                max_sat_p_rel = max_sat_p_rel.max(p_sat_rel);
                assert!(
                    p_sat_rel <= PURE_SATURATION_PRESSURE_REL_TOL,
                    "{}: exact P_sat rel diff {p_sat_rel:e} exceeded {PURE_SATURATION_PRESSURE_REL_TOL:e}",
                    pure.id
                );

                // 2) At CoolProp's reported P_sat, liquid and vapor fugacity equality holds within 1e-7.
                let liq_at_cp_p = eos
                    .evaluate_phase(
                        pure.temperature_k,
                        sat.pressure_pa,
                        &[1.0],
                        PrPhaseRootPreference::LiquidLike,
                    )
                    .expect("pure saturated liquid evaluation must succeed");
                let vap_at_cp_p = eos
                    .evaluate_phase(
                        pure.temperature_k,
                        sat.pressure_pa,
                        &[1.0],
                        PrPhaseRootPreference::VaporLike,
                    )
                    .expect("pure saturated vapor evaluation must succeed");
                let ln_phi_diff = (liq_at_cp_p.ln_fugacity_coefficients[0]
                    - vap_at_cp_p.ln_fugacity_coefficients[0])
                    .abs();
                max_sat_fugacity_diff = max_sat_fugacity_diff.max(ln_phi_diff);
                assert!(
                    ln_phi_diff <= PURE_SATURATION_FUGACITY_TOL,
                    "{}: pure saturation |ln(phi_L)-ln(phi_V)|={ln_phi_diff:e} exceeded {PURE_SATURATION_FUGACITY_TOL:e}",
                    pure.id
                );

                // 3) CoolProp 8.0.0's pure QT_INPUTS cubic loop updates `state.p()` on its final
                // step without re-solving `_rhomolar_satL/_rhomolar_satV`, leaving both reported
                // saturation densities at the previous pressure iterate (up to ~1.2e-5 rel lag).
                // Verify both CoolProp densities evaluate to the exact same EOS pressure and match
                // our Rust PR76 EOS roots at that pressure to <= 1e-11.
                let p_from_cp_liq = explicit_pr76_pressure_from_mass_density(
                    eos,
                    pure.temperature_k,
                    sat.liquid_density_kg_m3,
                );
                let p_from_cp_vap = explicit_pr76_pressure_from_mass_density(
                    eos,
                    pure.temperature_k,
                    sat.vapor_density_kg_m3,
                );
                assert!(
                    rel_diff(p_from_cp_liq, p_from_cp_vap) <= 1e-9,
                    "{}: CoolProp saturated liquid/vapor densities must correspond to one EOS pressure (Pl={p_from_cp_liq}, Pv={p_from_cp_vap})",
                    pure.id
                );
                let p_lag_rel = rel_diff(p_from_cp_vap, sat.pressure_pa);
                max_sat_coolprop_p_lag_rel = max_sat_coolprop_p_lag_rel.max(p_lag_rel);
                assert!(
                    p_lag_rel <= PURE_SATURATION_COOLPROP_PRESSURE_LAG_REL_TOL,
                    "{}: CoolProp QT_INPUTS pressure lag {p_lag_rel:e} exceeded expected bound",
                    pure.id
                );

                let liq_at_rho_p = eos
                    .evaluate_phase(
                        pure.temperature_k,
                        p_from_cp_vap,
                        &[1.0],
                        PrPhaseRootPreference::LiquidLike,
                    )
                    .expect("liquid branch at CoolProp density pressure must evaluate");
                let vap_at_rho_p = eos
                    .evaluate_phase(
                        pure.temperature_k,
                        p_from_cp_vap,
                        &[1.0],
                        PrPhaseRootPreference::VaporLike,
                    )
                    .expect("vapor branch at CoolProp density pressure must evaluate");
                let liq_rho_rel = rel_diff(
                    liq_at_rho_p.mass_density_kg_per_m3,
                    sat.liquid_density_kg_m3,
                );
                let vap_rho_rel =
                    rel_diff(vap_at_rho_p.mass_density_kg_per_m3, sat.vapor_density_kg_m3);
                max_sat_consistent_rho_rel =
                    max_sat_consistent_rho_rel.max(liq_rho_rel).max(vap_rho_rel);
                assert!(
                    liq_rho_rel <= PURE_SATURATION_CONSISTENT_BRANCH_RHO_REL_TOL
                        && vap_rho_rel <= PURE_SATURATION_CONSISTENT_BRANCH_RHO_REL_TOL,
                    "{}: branch density rel diff at CoolProp's density pressure exceeded {PURE_SATURATION_CONSISTENT_BRANCH_RHO_REL_TOL:e} (liq={liq_rho_rel:e}, vap={vap_rho_rel:e})",
                    pure.id
                );

                // 4) Per mvp-model.md: pure-component TP on the exact saturation curve must not
                // fabricate an arbitrary vapor fraction.
                let err = solve_pr76_tp_flash(eos, pure.temperature_k, exact_p_sat, &[1.0], &options)
                    .expect_err("pure-component TP on saturation curve must return explicit indeterminacy error");
                assert_eq!(
                    err.context().diagnostic_code(),
                    Some("flash.pr76.pure_saturation_indeterminate"),
                    "{}: unexpected diagnostic code on pure saturation curve",
                    pure.id
                );
            }
            "TP" => {
                tp_count += 1;
                let pressure_pa = pure
                    .pressure_pa
                    .expect("pure TP state must carry pressure_pa");
                let pr_tp: C2aPrTpResult = serde_json::from_value(pure.results.pr.clone())
                    .expect("pure TP PR record must parse");
                assert_eq!(pr_tp.status, "ok");

                let audit = &pure
                    .phase_audits
                    .as_ref()
                    .expect("pure TP state must carry phase_audits")
                    .pr;
                if !audit.consistent {
                    tp_coolprop_mislabeled += 1;
                }

                let result =
                    solve_pr76_tp_flash(eos, pure.temperature_k, pressure_pa, &[1.0], &options)
                        .unwrap_or_else(|err| panic!("pure TP state {} failed: {err}", pure.id));
                let Pr76FlashPhaseState::SinglePhase(single) = &result.phase_state else {
                    panic!(
                        "{}: pure TP state off saturation must be SinglePhase",
                        pure.id
                    );
                };
                assert!(result.stability.is_stable);

                match audit.envelope_region.as_str() {
                    "liquid" => {
                        assert_eq!(result.phase_region, FlashPhaseRegion::LiquidOnly);
                        assert_eq!(single.kind, Pr76SinglePhaseKind::LiquidLike);
                    }
                    "vapor" => {
                        assert_eq!(result.phase_region, FlashPhaseRegion::VaporOnly);
                        assert_eq!(single.kind, Pr76SinglePhaseKind::VaporLike);
                    }
                    other => panic!("{}: unexpected pure envelope_region `{other}`", pure.id),
                }

                let ref_phase = pr_tp
                    .phases
                    .values()
                    .next()
                    .expect("pure TP reference must include one phase record");
                let mut dummy_comp = 0.0;
                assert_phase_matches_reference(
                    &pure.id,
                    "pure-tp",
                    &single.phase.eos_evaluation,
                    single.phase.phase_fraction,
                    &single.phase.mole_fractions,
                    ref_phase,
                    &mut max_tp_z_rel,
                    &mut max_tp_density_rel,
                    &mut max_tp_vol_flow_rel,
                    &mut dummy_comp,
                );
            }
            other => panic!("unexpected pure state kind `{other}`"),
        }
    }

    assert_eq!(sat_count, 6);
    assert_eq!(tp_count, 18);
    assert_eq!(tp_coolprop_mislabeled, 9);

    println!(
        "c2a pure same-model summary (6 saturation + 18 TP [all 9 CoolProp mislabels resolved]): \
         max_sat_p_rel={max_sat_p_rel:.3e}, max_sat_ln_phi_diff={max_sat_fugacity_diff:.3e}, \
         max_sat_coolprop_p_lag_rel={max_sat_coolprop_p_lag_rel:.3e}, max_sat_consistent_rho_rel={max_sat_consistent_rho_rel:.3e}, \
         max_tp_z_rel={max_tp_z_rel:.3e}, max_tp_density_rel={max_tp_density_rel:.3e}, max_tp_vol_flow_rel={max_tp_vol_flow_rel:.3e}"
    );
}

#[test]
fn c2a_binary_tp_states_are_permutation_invariant_and_flow_scale_invariant() {
    let (params, reference) = load_frozen_c2a_fixtures();
    let (binary_eos, reversed_eos, _, _) = build_eos_models(&params);
    let options = Pr76FlashOptions::default();

    let mut max_beta_perm_diff = 0.0_f64;
    let mut max_comp_perm_diff = 0.0_f64;
    let mut max_rho_perm_rel = 0.0_f64;
    let mut scaled_two_phase_checks = 0usize;

    for state in &reference.states {
        let z_fwd = [state.z_propane, 1.0 - state.z_propane];
        let z_rev = [1.0 - state.z_propane, state.z_propane];

        let fwd = solve_pr76_tp_flash(
            &binary_eos,
            state.temperature_k,
            state.pressure_pa,
            &z_fwd,
            &options,
        )
        .expect("forward order must solve");
        let rev = solve_pr76_tp_flash(
            &reversed_eos,
            state.temperature_k,
            state.pressure_pa,
            &z_rev,
            &options,
        )
        .expect("reversed order must solve");

        assert_eq!(
            fwd.phase_region, rev.phase_region,
            "{}: phase_region mismatch",
            state.id
        );

        match (&fwd.phase_state, &rev.phase_state) {
            (Pr76FlashPhaseState::TwoPhase(a), Pr76FlashPhaseState::TwoPhase(b)) => {
                let beta_diff = (a.vapor.phase_fraction - b.vapor.phase_fraction).abs();
                let x_diff = (a.liquid.mole_fractions[0] - b.liquid.mole_fractions[1]).abs();
                let y_diff = (a.vapor.mole_fractions[0] - b.vapor.mole_fractions[1]).abs();
                let rho_l_rel = rel_diff(
                    a.liquid.eos_evaluation.mass_density_kg_per_m3,
                    b.liquid.eos_evaluation.mass_density_kg_per_m3,
                );
                let rho_v_rel = rel_diff(
                    a.vapor.eos_evaluation.mass_density_kg_per_m3,
                    b.vapor.eos_evaluation.mass_density_kg_per_m3,
                );

                max_beta_perm_diff = max_beta_perm_diff.max(beta_diff);
                max_comp_perm_diff = max_comp_perm_diff.max(x_diff).max(y_diff);
                max_rho_perm_rel = max_rho_perm_rel.max(rho_l_rel).max(rho_v_rel);

                assert!(
                    beta_diff <= PERMUTATION_ABS_TOL
                        && x_diff <= PERMUTATION_ABS_TOL
                        && y_diff <= PERMUTATION_ABS_TOL
                        && rho_l_rel <= PERMUTATION_ABS_TOL
                        && rho_v_rel <= PERMUTATION_ABS_TOL,
                    "{}: permutation drift exceeded {PERMUTATION_ABS_TOL:e} \
                     (beta={beta_diff:e}, x={x_diff:e}, y={y_diff:e}, rho_l={rho_l_rel:e}, rho_v={rho_v_rel:e})",
                    state.id
                );

                // Flow scaling check (0.1x / 1x / 10x of 10 mol/s) per mvp-model.md.
                let base_q_l = REFERENCE_TOTAL_MOLAR_FLOW_MOL_S
                    * a.liquid.phase_fraction
                    * a.liquid.eos_evaluation.molar_volume_m3_per_mol;
                let base_q_v = REFERENCE_TOTAL_MOLAR_FLOW_MOL_S
                    * a.vapor.phase_fraction
                    * a.vapor.eos_evaluation.molar_volume_m3_per_mol;
                for scale in [0.1_f64, 1.0, 10.0] {
                    let scaled_flow = REFERENCE_TOTAL_MOLAR_FLOW_MOL_S * scale;
                    let q_l = scaled_flow
                        * a.liquid.phase_fraction
                        * a.liquid.eos_evaluation.molar_volume_m3_per_mol;
                    let q_v = scaled_flow
                        * a.vapor.phase_fraction
                        * a.vapor.eos_evaluation.molar_volume_m3_per_mol;
                    assert!(rel_diff(q_l, base_q_l * scale) <= PERMUTATION_ABS_TOL);
                    assert!(rel_diff(q_v, base_q_v * scale) <= PERMUTATION_ABS_TOL);
                }
                scaled_two_phase_checks += 1;
            }
            (Pr76FlashPhaseState::SinglePhase(a), Pr76FlashPhaseState::SinglePhase(b)) => {
                assert_eq!(a.kind, b.kind);
                let rho_rel = rel_diff(
                    a.phase.eos_evaluation.mass_density_kg_per_m3,
                    b.phase.eos_evaluation.mass_density_kg_per_m3,
                );
                let z_rel = rel_diff(
                    a.phase.eos_evaluation.compressibility_factor,
                    b.phase.eos_evaluation.compressibility_factor,
                );
                max_rho_perm_rel = max_rho_perm_rel.max(rho_rel).max(z_rel);
                assert!(rho_rel <= PERMUTATION_ABS_TOL && z_rel <= PERMUTATION_ABS_TOL);
            }
            _ => panic!("{}: phase state kind diverged under permutation", state.id),
        }
    }

    assert_eq!(scaled_two_phase_checks, 40);
    println!(
        "c2a permutation & scale invariance summary (84 states): \
         max_beta_perm_diff={max_beta_perm_diff:.3e}, max_comp_perm_diff={max_comp_perm_diff:.3e}, \
         max_rho_perm_rel={max_rho_perm_rel:.3e}"
    );
}

#[test]
fn c2a_binary_bubble_and_dew_envelope_matches_coolprop_pr76_same_model() {
    let (params, reference) = load_frozen_c2a_fixtures();
    let (binary_eos, _, propane_eos, n_butane_eos) = build_eos_models(&params);
    let sat_opts = Pr76SaturationOptions::default();

    // Collect the 13 unique binary (T, z_propane) saturation pairs from frozen CoolProp PR phase audits.
    let mut unique_pairs: BTreeMap<
        (u64, u64),
        (f64, f64, &C2aPrEnvelopePoint, &C2aPrEnvelopePoint),
    > = BTreeMap::new();
    for state in &reference.states {
        let key = (state.temperature_k.to_bits(), state.z_propane.to_bits());
        unique_pairs.entry(key).or_insert_with(|| {
            let bubble = state
                .phase_audits
                .pr
                .bubble
                .as_ref()
                .expect("binary PR audit must include bubble point");
            let dew = state
                .phase_audits
                .pr
                .dew
                .as_ref()
                .expect("binary PR audit must include dew point");
            (state.temperature_k, state.z_propane, bubble, dew)
        });
    }
    assert_eq!(unique_pairs.len(), 13);

    let mut max_p_rel = 0.0_f64;
    let mut max_comp_abs = 0.0_f64;
    let mut max_rho_rel = 0.0_f64;
    let mut max_t_roundtrip_k = 0.0_f64;
    let mut max_fugacity_res = 0.0_f64;

    for &(t, z_c3, ref_bub, ref_dew) in unique_pairs.values() {
        assert_eq!(ref_bub.status, "ok");
        assert_eq!(ref_dew.status, "ok");
        let z = [z_c3, 1.0 - z_c3];

        // 1) Bubble pressure at (T, x = z)
        let bub = solve_pr76_bubble_pressure(&binary_eos, t, &z, &sat_opts)
            .unwrap_or_else(|e| panic!("BubbleP failed at T={t}, z={z_c3}: {e}"));
        let bub_p_rel = rel_diff(bub.pressure_pa, ref_bub.pressure_pa);
        let bub_y_diff = (bub.vapor_mole_fractions[0] - ref_bub.y[0]).abs();
        let bub_x_diff = (bub.liquid_mole_fractions[0] - ref_bub.x[0]).abs();
        let bub_rhol_rel = rel_diff(
            bub.liquid_evaluation.mass_density_kg_per_m3,
            ref_bub.liquid_density_kg_m3,
        );
        let bub_rhov_rel = rel_diff(
            bub.vapor_evaluation.mass_density_kg_per_m3,
            ref_bub.vapor_density_kg_m3,
        );

        max_p_rel = max_p_rel.max(bub_p_rel);
        max_comp_abs = max_comp_abs.max(bub_y_diff).max(bub_x_diff);
        max_rho_rel = max_rho_rel.max(bub_rhol_rel).max(bub_rhov_rel);
        max_fugacity_res = max_fugacity_res.max(bub.max_fugacity_residual);

        assert!(
            bub_p_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
            "BubbleP (T={t}, z={z_c3}): P rel diff {bub_p_rel:e} exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e}"
        );
        assert!(
            bub_y_diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL
                && bub_x_diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL,
            "BubbleP (T={t}, z={z_c3}): comp diff exceeded {SAME_MODEL_BETA_AND_COMP_ABS_TOL:e} (y={bub_y_diff:e}, x={bub_x_diff:e})"
        );
        assert!(
            bub_rhol_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
                && bub_rhov_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
            "BubbleP (T={t}, z={z_c3}): density rel diff exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e} (liq={bub_rhol_rel:e}, vap={bub_rhov_rel:e})"
        );
        assert!(bub.max_fugacity_residual <= FUGACITY_RESIDUAL_TOL);

        // 2) Bubble temperature round-trip at (P_bubble, x = z)
        let bub_t = solve_pr76_bubble_temperature(&binary_eos, bub.pressure_pa, &z, &sat_opts)
            .unwrap_or_else(|e| panic!("BubbleT failed at P={}, z={z_c3}: {e}", bub.pressure_pa));
        let bub_t_err = (bub_t.temperature_k - t).abs();
        max_t_roundtrip_k = max_t_roundtrip_k.max(bub_t_err);
        assert!(
            bub_t_err <= 1e-7,
            "BubbleT round-trip (T={t}, z={z_c3}): |T_rt - T| = {bub_t_err:e}"
        );

        // 3) Dew pressure at (T, y = z)
        let dew = solve_pr76_dew_pressure(&binary_eos, t, &z, &sat_opts)
            .unwrap_or_else(|e| panic!("DewP failed at T={t}, z={z_c3}: {e}"));
        let dew_p_rel = rel_diff(dew.pressure_pa, ref_dew.pressure_pa);
        let dew_x_diff = (dew.liquid_mole_fractions[0] - ref_dew.x[0]).abs();
        let dew_y_diff = (dew.vapor_mole_fractions[0] - ref_dew.y[0]).abs();
        let dew_rhol_rel = rel_diff(
            dew.liquid_evaluation.mass_density_kg_per_m3,
            ref_dew.liquid_density_kg_m3,
        );
        let dew_rhov_rel = rel_diff(
            dew.vapor_evaluation.mass_density_kg_per_m3,
            ref_dew.vapor_density_kg_m3,
        );

        max_p_rel = max_p_rel.max(dew_p_rel);
        max_comp_abs = max_comp_abs.max(dew_x_diff).max(dew_y_diff);
        max_rho_rel = max_rho_rel.max(dew_rhol_rel).max(dew_rhov_rel);
        max_fugacity_res = max_fugacity_res.max(dew.max_fugacity_residual);

        assert!(
            dew_p_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
            "DewP (T={t}, z={z_c3}): P rel diff {dew_p_rel:e} exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e}"
        );
        assert!(
            dew_x_diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL
                && dew_y_diff <= SAME_MODEL_BETA_AND_COMP_ABS_TOL,
            "DewP (T={t}, z={z_c3}): comp diff exceeded {SAME_MODEL_BETA_AND_COMP_ABS_TOL:e} (x={dew_x_diff:e}, y={dew_y_diff:e})"
        );
        assert!(
            dew_rhol_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL
                && dew_rhov_rel <= SAME_MODEL_DENSITY_AND_Z_REL_TOL,
            "DewP (T={t}, z={z_c3}): density rel diff exceeded {SAME_MODEL_DENSITY_AND_Z_REL_TOL:e} (liq={dew_rhol_rel:e}, vap={dew_rhov_rel:e})"
        );
        assert!(dew.max_fugacity_residual <= FUGACITY_RESIDUAL_TOL);

        // 4) Dew temperature round-trip at (P_dew, y = z)
        let dew_t = solve_pr76_dew_temperature(&binary_eos, dew.pressure_pa, &z, &sat_opts)
            .unwrap_or_else(|e| panic!("DewT failed at P={}, z={z_c3}: {e}", dew.pressure_pa));
        let dew_t_err = (dew_t.temperature_k - t).abs();
        max_t_roundtrip_k = max_t_roundtrip_k.max(dew_t_err);
        assert!(
            dew_t_err <= 1e-7,
            "DewT round-trip (T={t}, z={z_c3}): |T_rt - T| = {dew_t_err:e}"
        );
    }

    // 5) Also cross-check all 6 pure saturation points via public `solve_pr76_bubble_pressure` / `bubble_temperature`.
    let mut pure_sat_checked = 0usize;
    let mut max_pure_p_rel = 0.0_f64;
    let mut max_pure_t_err = 0.0_f64;
    for pure in &reference.pure {
        if pure.kind != "saturation" {
            continue;
        }
        pure_sat_checked += 1;
        let eos = match pure.fluid.as_str() {
            "Propane" => &propane_eos,
            "n-Butane" => &n_butane_eos,
            other => panic!("unexpected pure fluid `{other}`"),
        };
        let sat: C2aPureSaturationPrResult = serde_json::from_value(pure.results.pr.clone())
            .expect("pure saturation PR record must parse");
        let bub = solve_pr76_bubble_pressure(eos, pure.temperature_k, &[1.0], &sat_opts)
            .unwrap_or_else(|e| panic!("pure BubbleP failed for {}: {e}", pure.id));
        let p_rel = rel_diff(bub.pressure_pa, sat.pressure_pa);
        max_pure_p_rel = max_pure_p_rel.max(p_rel);
        assert!(p_rel <= PURE_SATURATION_PRESSURE_REL_TOL);

        let bt = solve_pr76_bubble_temperature(eos, bub.pressure_pa, &[1.0], &sat_opts)
            .unwrap_or_else(|e| panic!("pure BubbleT failed for {}: {e}", pure.id));
        let t_err = (bt.temperature_k - pure.temperature_k).abs();
        max_pure_t_err = max_pure_t_err.max(t_err);
        assert!(t_err <= 1e-8);
    }
    assert_eq!(pure_sat_checked, 6);

    println!(
        "c2a bubble/dew same-model summary (26 binary + 6 pure saturation points): \
         max_binary_p_rel={max_p_rel:.3e}, max_binary_comp_abs={max_comp_abs:.3e}, \
         max_binary_rho_rel={max_rho_rel:.3e}, max_binary_t_roundtrip_k={max_t_roundtrip_k:.3e}, \
         max_fugacity_res={max_fugacity_res:.3e}, max_pure_p_rel={max_pure_p_rel:.3e}, \
         max_pure_t_roundtrip_k={max_pure_t_err:.3e}"
    );
}
