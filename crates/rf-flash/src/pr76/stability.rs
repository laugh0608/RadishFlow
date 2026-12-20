//! Michelsen (1982) tangent-plane distance (TPD) phase stability analysis for PR76.

use rf_thermo::pr76::{Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use rf_types::{RfError, RfResult};

const TRIVIAL_COMPOSITION_TOLERANCE: f64 = 1e-6;
const TRIVIAL_SUM_TOLERANCE: f64 = 1e-7;
const MIN_EXP_ARG: f64 = -700.0;
const MAX_EXP_ARG: f64 = 700.0;

/// Configuration for Michelsen TPD stability trials.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pr76StabilityOptions {
    /// Maximum successive-substitution steps per stability trial.
    pub max_iterations: usize,
    /// Convergence tolerance on `max_i |ln W_i^(m+1) - ln W_i^(m)|`.
    pub stationarity_tolerance: f64,
    /// Negative TPD threshold below which the single-phase feed is certified unstable.
    pub instability_tpd_threshold: f64,
}

impl Default for Pr76StabilityOptions {
    fn default() -> Self {
        Self {
            max_iterations: 200,
            stationarity_tolerance: 1e-10,
            instability_tpd_threshold: -1e-8,
        }
    }
}

/// Initialization strategy used by a single stability trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pr76TrialInitialization {
    WilsonVaporLike,
    WilsonLiquidLike,
    PureComponentLiquidLike(usize),
    PureComponentVaporLike(usize),
}

/// Summary of one converged or terminated Michelsen stability trial.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76StabilityTrialSummary {
    pub initialization: Pr76TrialInitialization,
    pub root_preference: PrPhaseRootPreference,
    pub converged: bool,
    pub trivial: bool,
    pub iterations: usize,
    pub tpd: f64,
    pub trial_composition: Vec<f64>,
    pub trial_evaluation: Pr76PhaseEvaluation,
}

/// Outcome of Michelsen TPD stability analysis for a feed at `(T, P, z)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76StabilityAnalysis {
    pub is_stable: bool,
    pub min_tpd: f64,
    pub feed_evaluation: Pr76PhaseEvaluation,
    pub trials: Vec<Pr76StabilityTrialSummary>,
    pub most_unstable_trial: Option<Pr76StabilityTrialSummary>,
}

/// Estimate initial vapor/liquid K-values using the Wilson correlation in SI units.
pub(crate) fn wilson_k_values(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
) -> RfResult<Vec<f64>> {
    let mut k_values = Vec::with_capacity(eos.parameters().components().len());
    for component in eos.parameters().components() {
        let exponent = (5.373
            * (1.0 + component.acentric_factor)
            * (1.0 - component.critical_temperature_k / temperature_k))
            .clamp(MIN_EXP_ARG, MAX_EXP_ARG);
        let k = (component.critical_pressure_pa / pressure_pa) * exponent.exp();
        if !k.is_finite() || k <= 0.0 {
            return Err(RfError::flash(format!(
                "Wilson K-value estimate became non-positive or non-finite for `{}`",
                component.id
            ))
            .with_diagnostic_code("flash.pr76.invalid_k_estimate")
            .with_related_component_id(component.id.clone()));
        }
        k_values.push(k);
    }
    Ok(k_values)
}

/// Run Michelsen TPD phase stability analysis on a mixture at `(temperature_k, pressure_pa, z)`.
///
/// Uses Wilson vapor-like and liquid-like trial seeds first; if neither certifies
/// instability for a multicomponent feed, supplements with pure-component biased seeds
/// to avoid missing narrow phase splits.
pub fn analyze_pr76_phase_stability(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    overall_mole_fractions: &[f64],
    options: &Pr76StabilityOptions,
) -> RfResult<Pr76StabilityAnalysis> {
    validate_stability_options(options)?;

    let feed_evaluation = eos.evaluate_phase(
        temperature_k,
        pressure_pa,
        overall_mole_fractions,
        PrPhaseRootPreference::MinimumGibbs,
    )?;

    let active_indices: Vec<usize> = overall_mole_fractions
        .iter()
        .enumerate()
        .filter_map(|(index, &z_i)| (z_i > 0.0).then_some(index))
        .collect();

    if active_indices.len() <= 1 {
        return Ok(Pr76StabilityAnalysis {
            is_stable: true,
            min_tpd: 0.0,
            feed_evaluation,
            trials: Vec::new(),
            most_unstable_trial: None,
        });
    }

    let d_feed: Vec<Option<f64>> = overall_mole_fractions
        .iter()
        .zip(feed_evaluation.ln_fugacity_coefficients.iter())
        .map(|(&z_i, &ln_phi)| (z_i > 0.0).then(|| z_i.ln() + ln_phi))
        .collect();

    let wilson_k = wilson_k_values(eos, temperature_k, pressure_pa)?;
    let n = overall_mole_fractions.len();

    let primary_seeds = vec![
        (
            Pr76TrialInitialization::WilsonVaporLike,
            PrPhaseRootPreference::VaporLike,
            build_wilson_seed(overall_mole_fractions, &wilson_k, true),
        ),
        (
            Pr76TrialInitialization::WilsonLiquidLike,
            PrPhaseRootPreference::LiquidLike,
            build_wilson_seed(overall_mole_fractions, &wilson_k, false),
        ),
    ];

    let mut trials = Vec::new();
    let mut min_tpd = 0.0_f64;
    let mut most_unstable_trial: Option<Pr76StabilityTrialSummary> = None;

    for (init, root_pref, seed) in primary_seeds {
        let trial = run_stability_trial(
            eos,
            temperature_k,
            pressure_pa,
            overall_mole_fractions,
            &d_feed,
            init,
            root_pref,
            seed,
            options,
        )?;
        update_best_trial(&trial, options, &mut min_tpd, &mut most_unstable_trial);
        trials.push(trial);
    }

    if most_unstable_trial.is_none() {
        for &k in &active_indices {
            let pure_seed = build_pure_biased_seed(overall_mole_fractions, k, n);
            for (init, root_pref) in [
                (
                    Pr76TrialInitialization::PureComponentLiquidLike(k),
                    PrPhaseRootPreference::LiquidLike,
                ),
                (
                    Pr76TrialInitialization::PureComponentVaporLike(k),
                    PrPhaseRootPreference::VaporLike,
                ),
            ] {
                let trial = run_stability_trial(
                    eos,
                    temperature_k,
                    pressure_pa,
                    overall_mole_fractions,
                    &d_feed,
                    init,
                    root_pref,
                    pure_seed.clone(),
                    options,
                )?;
                update_best_trial(&trial, options, &mut min_tpd, &mut most_unstable_trial);
                trials.push(trial);
            }
        }
    }

    let is_stable = most_unstable_trial.is_none();
    Ok(Pr76StabilityAnalysis {
        is_stable,
        min_tpd,
        feed_evaluation,
        trials,
        most_unstable_trial,
    })
}

fn validate_stability_options(options: &Pr76StabilityOptions) -> RfResult<()> {
    if options.max_iterations == 0
        || !options.stationarity_tolerance.is_finite()
        || options.stationarity_tolerance <= 0.0
        || !options.instability_tpd_threshold.is_finite()
        || options.instability_tpd_threshold >= 0.0
    {
        return Err(RfError::invalid_input(
            "PR76 stability options require positive max_iterations/tolerance and negative instability_tpd_threshold",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    Ok(())
}

fn build_wilson_seed(z: &[f64], wilson_k: &[f64], vapor_like: bool) -> Vec<f64> {
    let raw: Vec<f64> = z
        .iter()
        .zip(wilson_k.iter())
        .map(|(&z_i, &k_i)| {
            if z_i == 0.0 {
                0.0
            } else if vapor_like {
                z_i * k_i
            } else {
                z_i / k_i
            }
        })
        .collect();
    normalize_nonnegative(&raw).unwrap_or_else(|| z.to_vec())
}

fn build_pure_biased_seed(z: &[f64], focus: usize, count: usize) -> Vec<f64> {
    let mut seed = vec![0.0; count];
    for (i, &z_i) in z.iter().enumerate() {
        if z_i > 0.0 {
            seed[i] = 0.1 * z_i;
        }
    }
    seed[focus] += 0.9;
    normalize_nonnegative(&seed).unwrap_or_else(|| z.to_vec())
}

fn normalize_nonnegative(values: &[f64]) -> Option<Vec<f64>> {
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return None;
    }
    let sum: f64 = values.iter().sum();
    if !sum.is_finite() || sum <= 0.0 {
        return None;
    }
    Some(values.iter().map(|&v| v / sum).collect())
}

fn compute_tpd(trial_w: &[f64], trial_ln_phi: &[f64], d_feed: &[Option<f64>]) -> f64 {
    trial_w
        .iter()
        .zip(trial_ln_phi.iter())
        .zip(d_feed.iter())
        .map(|((&w_i, &ln_phi_i), d_i)| match d_i {
            Some(d) if w_i > 0.0 => w_i * (w_i.ln() + ln_phi_i - d),
            _ => 0.0,
        })
        .sum()
}

fn update_best_trial(
    trial: &Pr76StabilityTrialSummary,
    options: &Pr76StabilityOptions,
    min_tpd: &mut f64,
    most_unstable: &mut Option<Pr76StabilityTrialSummary>,
) {
    if !trial.trivial && trial.tpd < *min_tpd {
        *min_tpd = trial.tpd;
    }
    if !trial.trivial
        && trial.tpd < options.instability_tpd_threshold
        && most_unstable
            .as_ref()
            .is_none_or(|current| trial.tpd < current.tpd)
    {
        *most_unstable = Some(trial.clone());
    }
}

#[allow(clippy::too_many_arguments)]
fn run_stability_trial(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    z_feed: &[f64],
    d_feed: &[Option<f64>],
    initialization: Pr76TrialInitialization,
    root_preference: PrPhaseRootPreference,
    initial_w: Vec<f64>,
    options: &Pr76StabilityOptions,
) -> RfResult<Pr76StabilityTrialSummary> {
    let n = z_feed.len();
    let mut w = initial_w;
    let mut big_w = w.clone();
    let mut converged = false;
    let mut trivial = false;
    let mut iterations = 0;

    let mut latest_eval = eos.evaluate_phase(temperature_k, pressure_pa, &w, root_preference)?;

    for iter in 1..=options.max_iterations {
        iterations = iter;
        let mut next_big_w = vec![0.0; n];
        let mut max_ln_delta = 0.0_f64;

        for i in 0..n {
            if let Some(d_i) = d_feed[i] {
                let ln_next =
                    (d_i - latest_eval.ln_fugacity_coefficients[i]).clamp(MIN_EXP_ARG, MAX_EXP_ARG);
                let val = ln_next.exp();
                next_big_w[i] = val;
                if big_w[i] > 0.0 {
                    let delta = (ln_next - big_w[i].ln()).abs();
                    max_ln_delta = max_ln_delta.max(delta);
                } else {
                    max_ln_delta = f64::INFINITY;
                }
            }
        }

        let sum_w: f64 = next_big_w.iter().sum();
        if !sum_w.is_finite() || sum_w <= 0.0 {
            break;
        }
        let next_w: Vec<f64> = next_big_w.iter().map(|&val| val / sum_w).collect();

        let max_comp_diff = next_w
            .iter()
            .zip(z_feed.iter())
            .map(|(&wi, &zi)| (wi - zi).abs())
            .fold(0.0_f64, f64::max);

        w = next_w;
        big_w = next_big_w;
        latest_eval = eos.evaluate_phase(temperature_k, pressure_pa, &w, root_preference)?;

        if max_comp_diff < TRIVIAL_COMPOSITION_TOLERANCE
            && (1.0 - sum_w).abs() < TRIVIAL_SUM_TOLERANCE
        {
            trivial = true;
            converged = true;
            break;
        }

        if max_ln_delta <= options.stationarity_tolerance {
            converged = true;
            break;
        }
    }

    let max_comp_diff = w
        .iter()
        .zip(z_feed.iter())
        .map(|(&wi, &zi)| (wi - zi).abs())
        .fold(0.0_f64, f64::max);
    let tpd = compute_tpd(&w, &latest_eval.ln_fugacity_coefficients, d_feed);
    if max_comp_diff < TRIVIAL_COMPOSITION_TOLERANCE && tpd.abs() < TRIVIAL_SUM_TOLERANCE {
        trivial = true;
    }

    Ok(Pr76StabilityTrialSummary {
        initialization,
        root_preference,
        converged,
        trivial,
        iterations,
        tpd,
        trial_composition: w,
        trial_evaluation: latest_eval,
    })
}
