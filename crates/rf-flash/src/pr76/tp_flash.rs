//! Composition-dependent PR76 two-phase TP flash using Michelsen TPD stability,
//! certified Rachford-Rice phase fractions, and Gibbs-guarded SS + GDEM updates.

use rf_thermo::pr76::{Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use rf_types::{RfError, RfResult};

use super::stability::{
    Pr76StabilityAnalysis, Pr76StabilityOptions, analyze_pr76_phase_stability, wilson_k_values,
};
use crate::phase_fraction::{self, PhaseSplit};
use crate::{FlashPhaseRegion, phase_fraction_error};

const PURE_SATURATION_FUGACITY_TOLERANCE: f64 = 1e-9;
const TRIVIAL_PHASE_COMPOSITION_TOLERANCE: f64 = 1e-7;
const TRIVIAL_COMPRESSIBILITY_TOLERANCE: f64 = 1e-7;
const GDEM_INTERVAL: usize = 5;
const MIN_K_VALUE: f64 = 1e-30;
const MAX_K_VALUE: f64 = 1e30;

/// Configuration and tolerances for composition-dependent PR76 two-phase TP flash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pr76FlashOptions {
    pub stability: Pr76StabilityOptions,
    /// Maximum outer K-value iterations for two-phase equilibrium.
    pub max_iterations: usize,
    /// Convergence tolerance on `max_{i: z_i > 0} |ln(y_i * phi_i^V) - ln(x_i * phi_i^L)|`.
    pub fugacity_tolerance: f64,
    /// Maximum allowed per-component material balance residual `|z_i - (L * x_i + V * y_i)|`.
    pub material_balance_tolerance: f64,
    /// Enable Gibbs-guarded GDEM acceleration steps during successive substitution.
    pub enable_gdem_acceleration: bool,
}

impl Default for Pr76FlashOptions {
    fn default() -> Self {
        Self {
            stability: Pr76StabilityOptions::default(),
            max_iterations: 400,
            fugacity_tolerance: 1e-10,
            material_balance_tolerance: 1e-10,
            enable_gdem_acceleration: true,
        }
    }
}

/// Phase characterization for a single-phase PR76 state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pr76SinglePhaseKind {
    LiquidLike,
    VaporLike,
    SupercriticalFluid,
}

/// Detailed state of one equilibrium phase returned by PR76 TP flash.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76FlashPhase {
    pub phase_fraction: f64,
    pub mole_fractions: Vec<f64>,
    pub eos_evaluation: Pr76PhaseEvaluation,
}

/// Single-phase TP flash outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76SinglePhaseResult {
    pub kind: Pr76SinglePhaseKind,
    pub phase: Pr76FlashPhase,
}

/// Two-phase vapor-liquid TP flash outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76TwoPhaseResult {
    pub liquid_fraction: f64,
    pub vapor_fraction: f64,
    pub liquid: Pr76FlashPhase,
    pub vapor: Pr76FlashPhase,
    pub k_values: Vec<f64>,
}

/// Phase outcome of PR76 TP flash.
#[derive(Debug, Clone, PartialEq)]
pub enum Pr76FlashPhaseState {
    SinglePhase(Box<Pr76SinglePhaseResult>),
    TwoPhase(Box<Pr76TwoPhaseResult>),
}

/// Full, auditable PR76 TP flash result including stability evidence and closure residuals.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76TpFlashResult {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub phase_region: FlashPhaseRegion,
    pub phase_state: Pr76FlashPhaseState,
    pub stability: Pr76StabilityAnalysis,
    pub iterations: usize,
    pub acceleration_steps_accepted: usize,
    pub max_fugacity_residual: f64,
    pub max_material_balance_residual: f64,
    pub gibbs_energy_change_over_rt: f64,
}

/// Solve composition-dependent two-phase TP equilibrium for PR76.
///
/// 1. Evaluates single-phase feed stability via Michelsen TPD analysis.
/// 2. Rejects pure-component exact saturation points where TP does not uniquely determine `beta`.
/// 3. When unstable, solves two-phase VLE via certified Rachford-Rice + Gibbs-guarded SS/GDEM
///    and verifies fugacity equality, component mass balance, and Gibbs energy decrease.
pub fn solve_pr76_tp_flash(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    overall_mole_fractions: &[f64],
    options: &Pr76FlashOptions,
) -> RfResult<Pr76TpFlashResult> {
    validate_flash_options(options)?;

    let stability = analyze_pr76_phase_stability(
        eos,
        temperature_k,
        pressure_pa,
        overall_mole_fractions,
        &options.stability,
    )?;

    let active_count = overall_mole_fractions
        .iter()
        .filter(|&&z_i| z_i > 0.0)
        .count();
    if active_count == 1 {
        check_pure_component_saturation_indeterminacy(&stability.feed_evaluation)?;
        return Ok(build_single_phase_result(
            eos,
            temperature_k,
            pressure_pa,
            overall_mole_fractions,
            stability,
            0,
            0,
        ));
    }

    if stability.is_stable {
        return Ok(build_single_phase_result(
            eos,
            temperature_k,
            pressure_pa,
            overall_mole_fractions,
            stability,
            0,
            0,
        ));
    }

    let feed_gibbs = mixture_gibbs_over_rt(
        overall_mole_fractions,
        &stability.feed_evaluation.ln_fugacity_coefficients,
    );
    let mut k_values = initial_k_values_from_stability(
        eos,
        temperature_k,
        pressure_pa,
        overall_mole_fractions,
        &stability,
    )?;

    let mut ln_k_history: Vec<Vec<f64>> = Vec::with_capacity(3);
    let mut acceleration_steps_accepted = 0;

    for iteration in 1..=options.max_iterations {
        let PhaseSplit { vapor, liquid } = phase_fraction::solve(overall_mole_fractions, &k_values)
            .map_err(phase_fraction_error)?;

        if vapor == 0.0 || liquid == 0.0 {
            return Err(RfError::flash(
                "PR76 two-phase flash collapsed to a phase boundary after stability predicted phase split",
            )
            .with_diagnostic_code("flash.pr76.phase_split_collapsed"));
        }

        let (x_raw, y_raw) =
            phase_compositions_from_split(overall_mole_fractions, &k_values, liquid, vapor);
        let x = normalize_composition(&x_raw)?;
        let y = normalize_composition(&y_raw)?;

        let eval_l = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            &x,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let eval_v = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            &y,
            PrPhaseRootPreference::VaporLike,
        )?;

        let max_fug_res = max_active_fugacity_residual(
            overall_mole_fractions,
            &x,
            &y,
            &eval_l.ln_fugacity_coefficients,
            &eval_v.ln_fugacity_coefficients,
        );

        let max_phase_diff = x
            .iter()
            .zip(y.iter())
            .map(|(&xi, &yi)| (xi - yi).abs())
            .fold(0.0_f64, f64::max);
        let z_diff = (eval_v.compressibility_factor - eval_l.compressibility_factor).abs();
        if max_phase_diff < TRIVIAL_PHASE_COMPOSITION_TOLERANCE
            && z_diff < TRIVIAL_COMPRESSIBILITY_TOLERANCE
        {
            return Err(RfError::flash(
                "PR76 two-phase flash converged to a trivial single-phase solution despite negative TPD",
            )
            .with_diagnostic_code("flash.pr76.trivial_solution"));
        }

        if max_fug_res <= options.fugacity_tolerance {
            let (
                final_liquid_frac,
                final_vapor_frac,
                final_x,
                final_y,
                final_eval_l,
                final_eval_v,
                final_k,
            ) = order_liquid_and_vapor_phases(liquid, vapor, x, y, eval_l, eval_v);

            let max_mb_res = max_material_balance_residual(
                overall_mole_fractions,
                final_liquid_frac,
                final_vapor_frac,
                &final_x,
                &final_y,
            );
            if max_mb_res > options.material_balance_tolerance {
                return Err(RfError::flash(format!(
                    "PR76 two-phase flash material balance residual {max_mb_res:e} exceeded tolerance {:e}",
                    options.material_balance_tolerance
                ))
                .with_diagnostic_code("flash.pr76.material_balance_not_closed"));
            }

            let two_phase_gibbs = final_liquid_frac
                * mixture_gibbs_over_rt(&final_x, &final_eval_l.ln_fugacity_coefficients)
                + final_vapor_frac
                    * mixture_gibbs_over_rt(&final_y, &final_eval_v.ln_fugacity_coefficients);
            let delta_g = two_phase_gibbs - feed_gibbs;
            if delta_g > 1e-9 {
                return Err(RfError::flash(format!(
                    "PR76 two-phase solution has higher Gibbs energy than single-phase feed (dG/RT = {delta_g:e})"
                ))
                .with_diagnostic_code("flash.pr76.gibbs_energy_not_reduced"));
            }

            return Ok(Pr76TpFlashResult {
                temperature_k,
                pressure_pa,
                phase_region: FlashPhaseRegion::TwoPhase,
                phase_state: Pr76FlashPhaseState::TwoPhase(Box::new(Pr76TwoPhaseResult {
                    liquid_fraction: final_liquid_frac,
                    vapor_fraction: final_vapor_frac,
                    liquid: Pr76FlashPhase {
                        phase_fraction: final_liquid_frac,
                        mole_fractions: final_x,
                        eos_evaluation: final_eval_l,
                    },
                    vapor: Pr76FlashPhase {
                        phase_fraction: final_vapor_frac,
                        mole_fractions: final_y,
                        eos_evaluation: final_eval_v,
                    },
                    k_values: final_k,
                })),
                stability,
                iterations: iteration,
                acceleration_steps_accepted,
                max_fugacity_residual: max_fug_res,
                max_material_balance_residual: max_mb_res,
                gibbs_energy_change_over_rt: delta_g,
            });
        }

        let current_two_phase_gibbs = liquid
            * mixture_gibbs_over_rt(&x, &eval_l.ln_fugacity_coefficients)
            + vapor * mixture_gibbs_over_rt(&y, &eval_v.ln_fugacity_coefficients);

        let ss_ln_k: Vec<f64> = eval_l
            .ln_fugacity_coefficients
            .iter()
            .zip(eval_v.ln_fugacity_coefficients.iter())
            .map(|(&ln_phi_l, &ln_phi_v)| ln_phi_l - ln_phi_v)
            .collect();

        let next_ln_k = if options.enable_gdem_acceleration
            && iteration % GDEM_INTERVAL == 0
            && ln_k_history.len() == 2
        {
            if let Some(promoted_ln_k) =
                propose_gdem_step(&ln_k_history[0], &ln_k_history[1], &ss_ln_k)
            {
                if candidate_improves_gibbs(
                    eos,
                    temperature_k,
                    pressure_pa,
                    overall_mole_fractions,
                    &promoted_ln_k,
                    current_two_phase_gibbs,
                ) {
                    acceleration_steps_accepted += 1;
                    ln_k_history.clear();
                    promoted_ln_k
                } else {
                    push_history(&mut ln_k_history, ss_ln_k.clone());
                    ss_ln_k
                }
            } else {
                push_history(&mut ln_k_history, ss_ln_k.clone());
                ss_ln_k
            }
        } else {
            push_history(&mut ln_k_history, ss_ln_k.clone());
            ss_ln_k
        };

        k_values = ln_k_to_positive_k(&next_ln_k)?;
    }

    Err(RfError::flash(format!(
        "PR76 two-phase TP flash did not converge within {} iterations",
        options.max_iterations
    ))
    .with_diagnostic_code("flash.pr76.not_converged"))
}

fn validate_flash_options(options: &Pr76FlashOptions) -> RfResult<()> {
    if options.max_iterations == 0
        || !options.fugacity_tolerance.is_finite()
        || options.fugacity_tolerance <= 0.0
        || !options.material_balance_tolerance.is_finite()
        || options.material_balance_tolerance <= 0.0
    {
        return Err(RfError::invalid_input(
            "PR76 flash options require positive max_iterations and finite positive tolerances",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    Ok(())
}

fn check_pure_component_saturation_indeterminacy(eval: &Pr76PhaseEvaluation) -> RfResult<()> {
    if eval.physical_roots.len() >= 2 {
        let liq = eval.physical_roots[0];
        let vap = eval.physical_roots[eval.physical_roots.len() - 1];
        if (liq.residual_gibbs_over_rt - vap.residual_gibbs_over_rt).abs()
            <= PURE_SATURATION_FUGACITY_TOLERANCE
        {
            return Err(RfError::flash(
                "pure-component TP conditions lie on the PR76 saturation curve where phase fraction is not uniquely determined",
            )
            .with_diagnostic_code("flash.pr76.pure_saturation_indeterminate"));
        }
    }
    Ok(())
}

fn build_single_phase_result(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    overall_mole_fractions: &[f64],
    stability: Pr76StabilityAnalysis,
    iterations: usize,
    acceleration_steps_accepted: usize,
) -> Pr76TpFlashResult {
    let feed_eval = stability.feed_evaluation.clone();
    let (kind, phase_region) = classify_single_phase(
        eos,
        temperature_k,
        pressure_pa,
        overall_mole_fractions,
        &feed_eval,
    );

    Pr76TpFlashResult {
        temperature_k,
        pressure_pa,
        phase_region,
        phase_state: Pr76FlashPhaseState::SinglePhase(Box::new(Pr76SinglePhaseResult {
            kind,
            phase: Pr76FlashPhase {
                phase_fraction: 1.0,
                mole_fractions: overall_mole_fractions.to_vec(),
                eos_evaluation: feed_eval,
            },
        })),
        stability,
        iterations,
        acceleration_steps_accepted,
        max_fugacity_residual: 0.0,
        max_material_balance_residual: 0.0,
        gibbs_energy_change_over_rt: 0.0,
    }
}

fn classify_single_phase(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    overall_mole_fractions: &[f64],
    eval: &Pr76PhaseEvaluation,
) -> (Pr76SinglePhaseKind, FlashPhaseRegion) {
    if eval.physical_roots.len() >= 2 {
        let liq_z = eval.physical_roots[0].compressibility_factor;
        let vap_z = eval.physical_roots[eval.physical_roots.len() - 1].compressibility_factor;
        if (eval.compressibility_factor - liq_z).abs()
            <= (eval.compressibility_factor - vap_z).abs()
        {
            return (
                Pr76SinglePhaseKind::LiquidLike,
                FlashPhaseRegion::LiquidOnly,
            );
        }
        return (Pr76SinglePhaseKind::VaporLike, FlashPhaseRegion::VaporOnly);
    }

    // Single physical root: distinguish supercritical fluid from clearly liquid-like / vapor-like.
    let pseudo_tc: f64 = eos
        .parameters()
        .components()
        .iter()
        .zip(overall_mole_fractions.iter())
        .map(|(c, &z_i)| z_i * c.critical_temperature_k)
        .sum();
    let pseudo_pc: f64 = eos
        .parameters()
        .components()
        .iter()
        .zip(overall_mole_fractions.iter())
        .map(|(c, &z_i)| z_i * c.critical_pressure_pa)
        .sum();

    if temperature_k >= pseudo_tc && pressure_pa >= pseudo_pc {
        return (
            Pr76SinglePhaseKind::SupercriticalFluid,
            FlashPhaseRegion::VaporOnly,
        );
    }

    // Dense single-root liquid has molar volume close to covolume b_m (typically Z / B < 3.5).
    if eval.compressibility_factor < 3.5 * eval.dimensionless_b {
        (
            Pr76SinglePhaseKind::LiquidLike,
            FlashPhaseRegion::LiquidOnly,
        )
    } else {
        (Pr76SinglePhaseKind::VaporLike, FlashPhaseRegion::VaporOnly)
    }
}

fn initial_k_values_from_stability(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    z: &[f64],
    stability: &Pr76StabilityAnalysis,
) -> RfResult<Vec<f64>> {
    if let Some(trial) = &stability.most_unstable_trial {
        let feed_ln_phi = &stability.feed_evaluation.ln_fugacity_coefficients;
        let trial_ln_phi = &trial.trial_evaluation.ln_fugacity_coefficients;
        let trial_is_vapor_like = trial.trial_evaluation.compressibility_factor
            >= stability.feed_evaluation.compressibility_factor;
        let ln_k: Vec<f64> = feed_ln_phi
            .iter()
            .zip(trial_ln_phi.iter())
            .map(|(&ln_phi_feed, &ln_phi_trial)| {
                if trial_is_vapor_like {
                    ln_phi_feed - ln_phi_trial
                } else {
                    ln_phi_trial - ln_phi_feed
                }
            })
            .collect();
        if let Ok(candidate) = ln_k_to_positive_k(&ln_k)
            && matches!(
                phase_fraction::solve(z, &candidate),
                Ok(PhaseSplit { vapor, liquid }) if vapor > 0.0 && liquid > 0.0
            )
        {
            return Ok(candidate);
        }
    }
    wilson_k_values(eos, temperature_k, pressure_pa)
}

fn phase_compositions_from_split(
    z: &[f64],
    k_values: &[f64],
    liquid: f64,
    vapor: f64,
) -> (Vec<f64>, Vec<f64>) {
    z.iter()
        .zip(k_values.iter())
        .map(|(&z_i, &k_i)| {
            let x_i = z_i / vapor.mul_add(k_i, liquid);
            let y_i = if k_i > 1.0 {
                z_i / (vapor + liquid / k_i)
            } else {
                k_i * x_i
            };
            (x_i, y_i)
        })
        .unzip()
}

fn normalize_composition(values: &[f64]) -> RfResult<Vec<f64>> {
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(RfError::flash(
            "PR76 phase composition contains non-finite or negative values",
        )
        .with_diagnostic_code("flash.pr76.invalid_phase_composition"));
    }
    let sum: f64 = values.iter().sum();
    if !sum.is_finite() || sum <= 0.0 {
        return Err(
            RfError::flash("PR76 phase composition sum must be positive and finite")
                .with_diagnostic_code("flash.pr76.invalid_phase_composition"),
        );
    }
    Ok(values.iter().map(|&v| v / sum).collect())
}

fn max_active_fugacity_residual(
    z: &[f64],
    x: &[f64],
    y: &[f64],
    ln_phi_l: &[f64],
    ln_phi_v: &[f64],
) -> f64 {
    let mut max_res = 0.0_f64;
    for i in 0..z.len() {
        if z[i] > 0.0 && x[i] > 0.0 && y[i] > 0.0 {
            let res = ((y[i].ln() + ln_phi_v[i]) - (x[i].ln() + ln_phi_l[i])).abs();
            max_res = max_res.max(res);
        }
    }
    max_res
}

fn max_material_balance_residual(z: &[f64], liquid: f64, vapor: f64, x: &[f64], y: &[f64]) -> f64 {
    z.iter()
        .zip(x.iter().zip(y.iter()))
        .map(|(&z_i, (&x_i, &y_i))| (z_i - (liquid * x_i + vapor * y_i)).abs())
        .fold(0.0_f64, f64::max)
}

fn mixture_gibbs_over_rt(composition: &[f64], ln_phi: &[f64]) -> f64 {
    composition
        .iter()
        .zip(ln_phi.iter())
        .map(|(&c_i, &ln_phi_i)| {
            if c_i > 0.0 {
                c_i * (c_i.ln() + ln_phi_i)
            } else {
                0.0
            }
        })
        .sum()
}

fn order_liquid_and_vapor_phases(
    liquid: f64,
    vapor: f64,
    x: Vec<f64>,
    y: Vec<f64>,
    eval_l: Pr76PhaseEvaluation,
    eval_v: Pr76PhaseEvaluation,
) -> (
    f64,
    f64,
    Vec<f64>,
    Vec<f64>,
    Pr76PhaseEvaluation,
    Pr76PhaseEvaluation,
    Vec<f64>,
) {
    let (liq_f, vap_f, liq_x, vap_y, liq_eval, vap_eval) =
        if eval_l.molar_density_mol_per_m3 >= eval_v.molar_density_mol_per_m3 {
            (liquid, vapor, x, y, eval_l, eval_v)
        } else {
            (vapor, liquid, y, x, eval_v, eval_l)
        };
    let k_values = liq_eval
        .ln_fugacity_coefficients
        .iter()
        .zip(vap_eval.ln_fugacity_coefficients.iter())
        .map(|(&ln_phi_l, &ln_phi_v)| (ln_phi_l - ln_phi_v).exp())
        .collect();
    (liq_f, vap_f, liq_x, vap_y, liq_eval, vap_eval, k_values)
}

fn push_history(history: &mut Vec<Vec<f64>>, item: Vec<f64>) {
    if history.len() == 2 {
        history.remove(0);
    }
    history.push(item);
}

fn propose_gdem_step(prev_prev: &[f64], prev: &[f64], current: &[f64]) -> Option<Vec<f64>> {
    let n = current.len();
    let mut dot_num = 0.0;
    let mut dot_den = 0.0;
    let mut d_curr = Vec::with_capacity(n);

    for i in 0..n {
        let dm1 = prev[i] - prev_prev[i];
        let d0 = current[i] - prev[i];
        d_curr.push(d0);
        dot_num += d0 * dm1;
        dot_den += dm1 * dm1;
    }

    if !dot_den.is_finite() || dot_den <= 1e-30 {
        return None;
    }
    let lambda = dot_num / dot_den;
    if !lambda.is_finite() || lambda <= 0.0 || lambda >= 0.995 {
        return None;
    }
    let factor = lambda / (1.0 - lambda);
    let promoted: Vec<f64> = current
        .iter()
        .zip(d_curr.iter())
        .map(|(&c, &d)| c + factor * d)
        .collect();
    if promoted.iter().all(|v| v.is_finite()) {
        Some(promoted)
    } else {
        None
    }
}

fn candidate_improves_gibbs(
    eos: &Pr76Eos,
    temperature_k: f64,
    pressure_pa: f64,
    z: &[f64],
    candidate_ln_k: &[f64],
    current_gibbs: f64,
) -> bool {
    let Ok(k) = ln_k_to_positive_k(candidate_ln_k) else {
        return false;
    };
    let Ok(PhaseSplit { vapor, liquid }) = phase_fraction::solve(z, &k) else {
        return false;
    };
    if vapor == 0.0 || liquid == 0.0 {
        return false;
    }
    let (x_raw, y_raw) = phase_compositions_from_split(z, &k, liquid, vapor);
    let (Ok(x), Ok(y)) = (normalize_composition(&x_raw), normalize_composition(&y_raw)) else {
        return false;
    };
    let Ok(eval_l) = eos.evaluate_phase(
        temperature_k,
        pressure_pa,
        &x,
        PrPhaseRootPreference::LiquidLike,
    ) else {
        return false;
    };
    let Ok(eval_v) = eos.evaluate_phase(
        temperature_k,
        pressure_pa,
        &y,
        PrPhaseRootPreference::VaporLike,
    ) else {
        return false;
    };
    let candidate_gibbs = liquid * mixture_gibbs_over_rt(&x, &eval_l.ln_fugacity_coefficients)
        + vapor * mixture_gibbs_over_rt(&y, &eval_v.ln_fugacity_coefficients);
    candidate_gibbs.is_finite() && candidate_gibbs < current_gibbs
}

fn ln_k_to_positive_k(ln_k: &[f64]) -> RfResult<Vec<f64>> {
    let mut k_values = Vec::with_capacity(ln_k.len());
    for &value in ln_k {
        if !value.is_finite() {
            return Err(RfError::flash("PR76 log K-value became non-finite")
                .with_diagnostic_code("flash.pr76.non_finite_k"));
        }
        let k = value.exp().clamp(MIN_K_VALUE, MAX_K_VALUE);
        k_values.push(k);
    }
    Ok(k_values)
}
