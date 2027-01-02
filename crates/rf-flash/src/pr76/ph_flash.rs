//! Composition-dependent Peng-Robinson (1976) two-phase PH flash solver.
//!
//! Solves for equilibrium temperature `T`, phase state, and phase compositions given
//! `(P, H_target, z)` strictly within the declared EOS and ideal-gas Cp domains
//! without extrapolation. Handles both multicomponent vapor-liquid mixtures and
//! pure-component latent-heat phase transitions uniquely.

use std::ops::RangeInclusive;

use rf_thermo::pr76::{Pr76EnthalpyModel, Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use rf_types::{RfError, RfResult};

use super::stability::{Pr76StabilityAnalysis, analyze_pr76_phase_stability};
use super::tp_flash::{
    Pr76FlashOptions, Pr76FlashPhase, Pr76FlashPhaseState, Pr76SinglePhaseKind,
    Pr76SinglePhaseResult, Pr76TpFlashResult, Pr76TwoPhaseResult, solve_pr76_tp_flash,
};
use crate::FlashPhaseRegion;

#[cfg(test)]
mod tests;

const PURE_SATURATION_BISECTION_ITERS: usize = 90;
const PURE_ROOT_SEPARATION_TOLERANCE: f64 = 1e-6;
// Unit energy budgets can require 1e-9 J/mol closure even for two-phase streams.
const PH_INNER_FUGACITY_TOLERANCE: f64 = 1e-14;

/// Configuration and tolerances for PR76 PH flash.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76PhFlashOptions {
    pub tp_flash: Pr76FlashOptions,
    /// Optional explicit temperature search window (intersected with EOS and Cp domains).
    pub temperature_bounds_k: Option<RangeInclusive<f64>>,
    /// Maximum outer temperature iterations.
    pub max_outer_iterations: usize,
    /// Convergence tolerance on `|H_computed - H_target|` in `J / mol`.
    pub enthalpy_tolerance_j_per_mol: f64,
    /// Bracket width tolerance in `K`. For mixtures this triggers at most one
    /// TP refinement within the iteration budget. Enthalpy closure is required.
    pub temperature_tolerance_k: f64,
}

impl Default for Pr76PhFlashOptions {
    fn default() -> Self {
        Self {
            tp_flash: Pr76FlashOptions::default(),
            temperature_bounds_k: None,
            max_outer_iterations: 120,
            enthalpy_tolerance_j_per_mol: 1e-7,
            temperature_tolerance_k: 1e-11,
        }
    }
}

/// Complete, auditable PR76 PH flash result including energy closure and phase enthalpies.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76PhFlashResult {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub target_molar_enthalpy_j_per_mol: f64,
    pub computed_molar_enthalpy_j_per_mol: f64,
    pub enthalpy_residual_j_per_mol: f64,
    pub liquid_molar_enthalpy_j_per_mol: Option<f64>,
    pub vapor_molar_enthalpy_j_per_mol: Option<f64>,
    pub phase_region: FlashPhaseRegion,
    pub phase_state: Pr76FlashPhaseState,
    pub outer_iterations: usize,
    pub tp_flash_result: Option<Pr76TpFlashResult>,
}

/// Evaluate total equilibrium mixture molar enthalpy at `(T, P, z)` using PR76 TP flash.
pub fn evaluate_pr76_mixture_enthalpy_at_tp(
    model: &Pr76EnthalpyModel,
    temperature_k: f64,
    pressure_pa: f64,
    overall_mole_fractions: &[f64],
    tp_options: &Pr76FlashOptions,
) -> RfResult<Pr76PhFlashResult> {
    let tp = solve_pr76_tp_flash(
        model.eos(),
        temperature_k,
        pressure_pa,
        overall_mole_fractions,
        tp_options,
    )?;
    let (h_total, h_liq, h_vap) = compute_tp_result_enthalpy(model, &tp)?;
    Ok(Pr76PhFlashResult {
        temperature_k,
        pressure_pa,
        target_molar_enthalpy_j_per_mol: h_total,
        computed_molar_enthalpy_j_per_mol: h_total,
        enthalpy_residual_j_per_mol: 0.0,
        liquid_molar_enthalpy_j_per_mol: h_liq,
        vapor_molar_enthalpy_j_per_mol: h_vap,
        phase_region: tp.phase_region,
        phase_state: tp.phase_state.clone(),
        outer_iterations: 0,
        tp_flash_result: Some(tp),
    })
}

/// Solve composition-dependent PR76 PH flash for `(pressure_pa, target_molar_enthalpy_j_per_mol, z)`.
///
/// Strictly enforces the declared EOS and ideal-gas Cp domains without extrapolation.
/// For single-component feeds inside the latent-heat window at `T_sat(P)`, uniquely determines
/// `vapor_fraction = (H_target - h_L) / (h_V - h_L)`.
pub fn solve_pr76_ph_flash(
    model: &Pr76EnthalpyModel,
    pressure_pa: f64,
    target_molar_enthalpy_j_per_mol: f64,
    overall_mole_fractions: &[f64],
    options: &Pr76PhFlashOptions,
) -> RfResult<Pr76PhFlashResult> {
    validate_ph_options(pressure_pa, target_molar_enthalpy_j_per_mol, options)?;
    model.eos().validate_pressure_pa(pressure_pa)?;
    let (t_min, t_max) = resolve_temperature_search_window(model, options)?;

    // Validate composition length/normalization up front via ideal-gas enthalpy at t_min.
    let _ = model.ideal_gas_molar_enthalpy_j_per_mol(t_min, overall_mole_fractions)?;

    let active_indices: Vec<usize> = overall_mole_fractions
        .iter()
        .enumerate()
        .filter_map(|(i, &z_i)| (z_i > 0.0).then_some(i))
        .collect();

    if active_indices.len() == 1 {
        return solve_pure_component_ph(
            model,
            active_indices[0],
            pressure_pa,
            target_molar_enthalpy_j_per_mol,
            overall_mole_fractions,
            t_min,
            t_max,
            options,
        );
    }

    solve_multicomponent_ph(
        model,
        pressure_pa,
        target_molar_enthalpy_j_per_mol,
        overall_mole_fractions,
        t_min,
        t_max,
        options,
    )
}

fn validate_ph_options(
    pressure_pa: f64,
    target_molar_enthalpy_j_per_mol: f64,
    options: &Pr76PhFlashOptions,
) -> RfResult<()> {
    if !pressure_pa.is_finite() || pressure_pa <= 0.0 {
        return Err(RfError::invalid_input(
            "PH flash pressure must be a positive finite value in Pa",
        )
        .with_diagnostic_code("flash.pr76.invalid_state"));
    }
    if !target_molar_enthalpy_j_per_mol.is_finite() {
        return Err(
            RfError::invalid_input("PH flash target molar enthalpy must be finite")
                .with_diagnostic_code("flash.pr76.invalid_state"),
        );
    }
    if options.max_outer_iterations == 0
        || !options.enthalpy_tolerance_j_per_mol.is_finite()
        || options.enthalpy_tolerance_j_per_mol <= 0.0
        || !options.temperature_tolerance_k.is_finite()
        || options.temperature_tolerance_k <= 0.0
    {
        return Err(RfError::invalid_input(
            "PH flash options require positive max_outer_iterations and positive finite tolerances",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    Ok(())
}

fn resolve_temperature_search_window(
    model: &Pr76EnthalpyModel,
    options: &Pr76PhFlashOptions,
) -> RfResult<(f64, f64)> {
    let cp = model.common_temperature_domain_k();
    let (mut low, mut high) = (*cp.start(), *cp.end());
    if let Some(bounds) = &options.temperature_bounds_k {
        let req_low = *bounds.start();
        let req_high = *bounds.end();
        if !req_low.is_finite() || !req_high.is_finite() || req_low <= 0.0 || req_low >= req_high {
            return Err(RfError::invalid_input(
                "PH flash temperature_bounds_k must be an increasing positive finite interval",
            )
            .with_diagnostic_code("flash.pr76.invalid_options"));
        }
        low = low.max(req_low);
        high = high.min(req_high);
    }
    if let Some(eos) = &model.eos().common_validity_domain().temperature_range_k {
        low = low.max(*eos.start());
        high = high.min(*eos.end());
    }
    if low >= high {
        return Err(ph_domain_error(
            model,
            options,
            PhLimit::Empty,
            "PR76 PH search has no positive-width temperature interval".to_owned(),
        ));
    }
    Ok((low, high))
}

enum PhLimit {
    Empty,
    Lower(f64),
    Upper(f64),
}

// A target past a caller/Cp endpoint is not evidence of an EOS violation.
// Attach source IDs only for EOS records that actually narrowed that side.
fn ph_domain_error(
    model: &Pr76EnthalpyModel,
    options: &Pr76PhFlashOptions,
    limit: PhLimit,
    mut message: String,
) -> RfError {
    let cp = model.common_temperature_domain_k();
    let (mut low, mut high) = (*cp.start(), *cp.end());
    message.push_str(&format!(", Cp [{low}, {high}] K"));
    if let Some(bounds) = &options.temperature_bounds_k {
        message.push_str(&format!(
            ", requested [{}, {}] K",
            bounds.start(),
            bounds.end()
        ));
        low = low.max(*bounds.start());
        high = high.min(*bounds.end());
    }

    let mut ids = Vec::new();
    for (first, second, declaration) in model.eos().parameters().validity_domains() {
        let Some(range) = &declaration.temperature_range_k else {
            continue;
        };
        let (a, b) = (*range.start(), *range.end());
        let applies = match limit {
            PhLimit::Empty => a > low || b < high,
            PhLimit::Lower(t) => a == t && a > low,
            PhLimit::Upper(t) => b == t && b < high,
        };
        if !applies {
            continue;
        }
        ids.push(first);
        message.push_str(&format!(", EOS [{a}, {b}] K for "));
        if let Some(second) = second {
            ids.push(second);
            message.push_str(&format!("binary pair ({first}, {second})"));
        } else {
            message.push_str(&format!("component {first}"));
        }
    }
    let mut error = match limit {
        PhLimit::Empty => {
            RfError::thermo(message).with_diagnostic_code("flash.pr76.ph_search_domain_empty")
        }
        _ => RfError::flash(message).with_diagnostic_code("flash.pr76.ph_target_outside_domain"),
    };
    for id in ids {
        error = error.with_related_component_id(id.clone());
    }
    error
}

fn compute_tp_result_enthalpy(
    model: &Pr76EnthalpyModel,
    tp: &Pr76TpFlashResult,
) -> RfResult<(f64, Option<f64>, Option<f64>)> {
    match &tp.phase_state {
        Pr76FlashPhaseState::SinglePhase(single) => {
            let h = model
                .total_molar_enthalpy_from_eos_evaluation(
                    &single.phase.eos_evaluation,
                    &single.phase.mole_fractions,
                )?
                .molar_enthalpy_j_per_mol;
            let (h_liq, h_vap) = match single.kind {
                Pr76SinglePhaseKind::LiquidLike => (Some(h), None),
                Pr76SinglePhaseKind::VaporLike | Pr76SinglePhaseKind::SupercriticalFluid => {
                    (None, Some(h))
                }
            };
            Ok((h, h_liq, h_vap))
        }
        Pr76FlashPhaseState::TwoPhase(two) => {
            let h_liq = model
                .total_molar_enthalpy_from_eos_evaluation(
                    &two.liquid.eos_evaluation,
                    &two.liquid.mole_fractions,
                )?
                .molar_enthalpy_j_per_mol;
            let h_vap = model
                .total_molar_enthalpy_from_eos_evaluation(
                    &two.vapor.eos_evaluation,
                    &two.vapor.mole_fractions,
                )?
                .molar_enthalpy_j_per_mol;
            let h_total = two.liquid_fraction * h_liq + two.vapor_fraction * h_vap;
            Ok((h_total, Some(h_liq), Some(h_vap)))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_multicomponent_ph(
    model: &Pr76EnthalpyModel,
    pressure_pa: f64,
    target_h: f64,
    z: &[f64],
    t_min: f64,
    t_max: f64,
    options: &Pr76PhFlashOptions,
) -> RfResult<Pr76PhFlashResult> {
    let eval_at = |t: f64, tp_options: &Pr76FlashOptions| -> RfResult<_> {
        #[cfg(test)]
        tests::record_trial(t, pressure_pa);
        let tp = solve_pr76_tp_flash(model.eos(), t, pressure_pa, z, tp_options)?;
        let (h, h_l, h_v) = compute_tp_result_enthalpy(model, &tp)?;
        Ok((h, h_l, h_v, tp))
    };

    // Preserve exact TP round trips at the caller's temperature bounds and
    // validate the original TP options before tightening any interior trials.
    let (h_low, hl_low, hv_low, tp_low) = eval_at(t_min, &options.tp_flash)?;
    let r_low = h_low - target_h;
    if r_low.abs() <= options.enthalpy_tolerance_j_per_mol {
        return Ok(finalize_ph_from_tp(
            t_min,
            pressure_pa,
            target_h,
            h_low,
            hl_low,
            hv_low,
            tp_low,
            1,
        ));
    }

    let (h_high, hl_high, hv_high, tp_high) = eval_at(t_max, &options.tp_flash)?;
    let r_high = h_high - target_h;
    if r_high.abs() <= options.enthalpy_tolerance_j_per_mol {
        return Ok(finalize_ph_from_tp(
            t_max,
            pressure_pa,
            target_h,
            h_high,
            hl_high,
            hv_high,
            tp_high,
            2,
        ));
    }

    if r_low > 0.0 || r_high < 0.0 {
        let limit = if r_low > 0.0 {
            PhLimit::Lower(t_min)
        } else {
            PhLimit::Upper(t_max)
        };
        return Err(ph_domain_error(
            model,
            options,
            limit,
            format!(
                "target molar enthalpy {target_h} J/mol is not bracketed by [{h_low}, {h_high}] J/mol on [{t_min}, {t_max}] K at {pressure_pa} Pa"
            ),
        ));
    }

    let mut trial_options = options.tp_flash;
    let mut a = t_min;
    let mut b = t_max;
    let mut ra = r_low;
    let mut rb = r_high;

    for iter in 1..=options.max_outer_iterations {
        // Phase-fraction noise can prevent energy closure in a narrow bracket.
        // Refine TP only then: a changed phase split can shift the root outside
        // this bracket, so search the original interval with the remaining budget.
        if (b - a <= options.temperature_tolerance_k || a.next_up() >= b)
            && trial_options.fugacity_tolerance > PH_INNER_FUGACITY_TOLERANCE
        {
            trial_options.fugacity_tolerance = PH_INNER_FUGACITY_TOLERANCE;
            (a, b, ra, rb) = (t_min, t_max, r_low, r_high);
        }
        let width = b - a;
        let secant = if (rb - ra).abs() > 1e-18 {
            a - ra * width / (rb - ra)
        } else {
            0.5 * (a + b)
        };
        let margin = 0.05 * width;
        let t_mid = if width > options.temperature_tolerance_k
            && iter % 3 != 0
            && secant > a + margin
            && secant < b - margin
        {
            secant
        } else {
            0.5 * (a + b)
        };
        if t_mid <= a || t_mid >= b {
            return Err(RfError::flash(format!(
                "PR76 PH flash exhausted temperature resolution on [{a}, {b}] K with enthalpy residuals [{ra:e}, {rb:e}] J/mol"
            ))
            .with_diagnostic_code("flash.pr76.ph_not_converged"));
        }

        let (h_mid, hl_mid, hv_mid, tp_mid) = eval_at(t_mid, &trial_options)?;
        let r_mid = h_mid - target_h;

        if r_mid.abs() <= options.enthalpy_tolerance_j_per_mol {
            return Ok(finalize_ph_from_tp(
                t_mid,
                pressure_pa,
                target_h,
                h_mid,
                hl_mid,
                hv_mid,
                tp_mid,
                iter,
            ));
        }

        if r_mid < 0.0 {
            a = t_mid;
            ra = r_mid;
        } else {
            b = t_mid;
            rb = r_mid;
        }
    }

    Err(RfError::flash(format!(
        "PR76 PH flash did not converge within {} outer iterations",
        options.max_outer_iterations
    ))
    .with_diagnostic_code("flash.pr76.ph_not_converged"))
}

#[allow(clippy::too_many_arguments)]
fn solve_pure_component_ph(
    model: &Pr76EnthalpyModel,
    component_index: usize,
    pressure_pa: f64,
    target_h: f64,
    z: &[f64],
    t_min: f64,
    t_max: f64,
    options: &Pr76PhFlashOptions,
) -> RfResult<Pr76PhFlashResult> {
    let component = &model.eos().parameters().components()[component_index];
    if pressure_pa < component.critical_pressure_pa
        && let Some(t_sat) = find_pure_saturation_temperature(
            model.eos(),
            pressure_pa,
            z,
            t_min,
            t_max.min(component.critical_temperature_k),
        )?
    {
        let liq_eval = model.evaluate_phase_enthalpy(
            t_sat,
            pressure_pa,
            z,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let vap_eval = model.evaluate_phase_enthalpy(
            t_sat,
            pressure_pa,
            z,
            PrPhaseRootPreference::VaporLike,
        )?;

        let h_liq = liq_eval.molar_enthalpy_j_per_mol;
        let h_vap = vap_eval.molar_enthalpy_j_per_mol;
        let latent_heat = h_vap - h_liq;

        if latent_heat > 0.0
            && target_h >= h_liq - options.enthalpy_tolerance_j_per_mol
            && target_h <= h_vap + options.enthalpy_tolerance_j_per_mol
        {
            let beta = ((target_h - h_liq) / latent_heat).clamp(0.0, 1.0);
            let liquid_frac = 1.0 - beta;
            let computed_h = liquid_frac * h_liq + beta * h_vap;
            let k_values = vec![1.0; z.len()];
            return Ok(Pr76PhFlashResult {
                temperature_k: t_sat,
                pressure_pa,
                target_molar_enthalpy_j_per_mol: target_h,
                computed_molar_enthalpy_j_per_mol: computed_h,
                enthalpy_residual_j_per_mol: computed_h - target_h,
                liquid_molar_enthalpy_j_per_mol: Some(h_liq),
                vapor_molar_enthalpy_j_per_mol: Some(h_vap),
                phase_region: FlashPhaseRegion::TwoPhase,
                phase_state: Pr76FlashPhaseState::TwoPhase(Box::new(Pr76TwoPhaseResult {
                    liquid_fraction: liquid_frac,
                    vapor_fraction: beta,
                    liquid: Pr76FlashPhase {
                        phase_fraction: liquid_frac,
                        mole_fractions: z.to_vec(),
                        eos_evaluation: liq_eval.eos_evaluation,
                    },
                    vapor: Pr76FlashPhase {
                        phase_fraction: beta,
                        mole_fractions: z.to_vec(),
                        eos_evaluation: vap_eval.eos_evaluation,
                    },
                    k_values,
                })),
                outer_iterations: 1,
                tp_flash_result: None,
            });
        }

        if target_h < h_liq {
            return solve_single_branch_pure_ph(
                model,
                pressure_pa,
                target_h,
                z,
                t_min,
                t_sat,
                PrPhaseRootPreference::LiquidLike,
                Pr76SinglePhaseKind::LiquidLike,
                FlashPhaseRegion::LiquidOnly,
                options,
            );
        }
        return solve_single_branch_pure_ph(
            model,
            pressure_pa,
            target_h,
            z,
            t_sat,
            t_max,
            PrPhaseRootPreference::VaporLike,
            Pr76SinglePhaseKind::VaporLike,
            FlashPhaseRegion::VaporOnly,
            options,
        );
    }

    let kind = if pressure_pa >= component.critical_pressure_pa {
        Pr76SinglePhaseKind::SupercriticalFluid
    } else {
        let mid_eval = model.eos().evaluate_phase(
            0.5 * (t_min + t_max),
            pressure_pa,
            z,
            PrPhaseRootPreference::MinimumGibbs,
        )?;
        if mid_eval.compressibility_factor < 3.5 * mid_eval.dimensionless_b {
            Pr76SinglePhaseKind::LiquidLike
        } else {
            Pr76SinglePhaseKind::VaporLike
        }
    };
    let region = match kind {
        Pr76SinglePhaseKind::LiquidLike => FlashPhaseRegion::LiquidOnly,
        Pr76SinglePhaseKind::VaporLike | Pr76SinglePhaseKind::SupercriticalFluid => {
            FlashPhaseRegion::VaporOnly
        }
    };
    solve_single_branch_pure_ph(
        model,
        pressure_pa,
        target_h,
        z,
        t_min,
        t_max,
        PrPhaseRootPreference::MinimumGibbs,
        kind,
        region,
        options,
    )
}

fn find_pure_saturation_temperature(
    eos: &Pr76Eos,
    pressure_pa: f64,
    z: &[f64],
    t_low_bound: f64,
    t_high_bound: f64,
) -> RfResult<Option<f64>> {
    if t_low_bound >= t_high_bound {
        return Ok(None);
    }
    let delta_g = |t: f64| -> RfResult<f64> {
        let eval = eos.evaluate_phase(t, pressure_pa, z, PrPhaseRootPreference::MinimumGibbs)?;
        Ok(super::saturation::pure_saturation_delta_g(&eval))
    };

    let mut a = t_low_bound;
    let mut b = t_high_bound;
    let dg_a = delta_g(a)?;
    let dg_b = delta_g(b)?;
    if dg_a > 0.0 || dg_b < 0.0 {
        return Ok(None);
    }

    for _ in 0..PURE_SATURATION_BISECTION_ITERS {
        let mid = 0.5 * (a + b);
        let dg_mid = delta_g(mid)?;
        if dg_mid <= 0.0 {
            a = mid;
        } else {
            b = mid;
        }
        if (b - a) <= 1e-11 * mid.max(1.0) {
            break;
        }
    }
    let t_sat = 0.5 * (a + b);
    let check_eval: Pr76PhaseEvaluation =
        eos.evaluate_phase(t_sat, pressure_pa, z, PrPhaseRootPreference::MinimumGibbs)?;
    if check_eval.physical_roots.len() >= 2 {
        let z_l = check_eval.physical_roots[0].compressibility_factor;
        let z_v =
            check_eval.physical_roots[check_eval.physical_roots.len() - 1].compressibility_factor;
        if (z_v - z_l).abs() > PURE_ROOT_SEPARATION_TOLERANCE {
            return Ok(Some(t_sat));
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn solve_single_branch_pure_ph(
    model: &Pr76EnthalpyModel,
    pressure_pa: f64,
    target_h: f64,
    z: &[f64],
    t_min: f64,
    t_max: f64,
    root_preference: PrPhaseRootPreference,
    kind: Pr76SinglePhaseKind,
    region: FlashPhaseRegion,
    options: &Pr76PhFlashOptions,
) -> RfResult<Pr76PhFlashResult> {
    let h_low = model
        .evaluate_phase_enthalpy(t_min, pressure_pa, z, root_preference)?
        .molar_enthalpy_j_per_mol;
    let h_high = model
        .evaluate_phase_enthalpy(t_max, pressure_pa, z, root_preference)?
        .molar_enthalpy_j_per_mol;

    if target_h < h_low - options.enthalpy_tolerance_j_per_mol
        || target_h > h_high + options.enthalpy_tolerance_j_per_mol
    {
        let limit = if target_h < h_low - options.enthalpy_tolerance_j_per_mol {
            PhLimit::Lower(t_min)
        } else {
            PhLimit::Upper(t_max)
        };
        return Err(ph_domain_error(
            model,
            options,
            limit,
            format!(
                "target molar enthalpy {target_h} J/mol is not bracketed by pure-component [{h_low}, {h_high}] J/mol on [{t_min}, {t_max}] K at {pressure_pa} Pa"
            ),
        ));
    }

    let mut a = t_min;
    let mut b = t_max;
    let mut ra = h_low - target_h;
    let mut rb = h_high - target_h;

    let mut chosen_t = 0.5 * (a + b);
    let mut outer_iters = 0;

    for iter in 1..=options.max_outer_iterations {
        outer_iters = iter;
        let width = b - a;
        let secant = if (rb - ra).abs() > 1e-18 {
            a - ra * width / (rb - ra)
        } else {
            0.5 * (a + b)
        };
        let margin = 0.05 * width;
        let t_mid = if iter % 3 != 0 && secant > a + margin && secant < b - margin {
            secant
        } else {
            0.5 * (a + b)
        };

        let eval = model.evaluate_phase_enthalpy(t_mid, pressure_pa, z, root_preference)?;
        let r_mid = eval.molar_enthalpy_j_per_mol - target_h;
        chosen_t = t_mid;

        if r_mid.abs() <= options.enthalpy_tolerance_j_per_mol
            || (b - a) <= options.temperature_tolerance_k
        {
            break;
        }
        if r_mid < 0.0 {
            a = t_mid;
            ra = r_mid;
        } else {
            b = t_mid;
            rb = r_mid;
        }
    }

    let final_eval = model.evaluate_phase_enthalpy(chosen_t, pressure_pa, z, root_preference)?;
    let computed_h = final_eval.molar_enthalpy_j_per_mol;
    let residual = computed_h - target_h;
    if residual.abs() > options.enthalpy_tolerance_j_per_mol * 10.0 {
        return Err(RfError::flash(format!(
            "pure-component PR76 PH flash residual {residual:e} J/mol exceeded tolerance"
        ))
        .with_diagnostic_code("flash.pr76.ph_not_converged"));
    }

    let stability: Pr76StabilityAnalysis = analyze_pr76_phase_stability(
        model.eos(),
        chosen_t,
        pressure_pa,
        z,
        &options.tp_flash.stability,
    )?;
    let (h_liq, h_vap) = match kind {
        Pr76SinglePhaseKind::LiquidLike => (Some(computed_h), None),
        Pr76SinglePhaseKind::VaporLike | Pr76SinglePhaseKind::SupercriticalFluid => {
            (None, Some(computed_h))
        }
    };
    let phase_state = Pr76FlashPhaseState::SinglePhase(Box::new(Pr76SinglePhaseResult {
        kind,
        phase: Pr76FlashPhase {
            phase_fraction: 1.0,
            mole_fractions: z.to_vec(),
            eos_evaluation: final_eval.eos_evaluation,
        },
    }));

    Ok(Pr76PhFlashResult {
        temperature_k: chosen_t,
        pressure_pa,
        target_molar_enthalpy_j_per_mol: target_h,
        computed_molar_enthalpy_j_per_mol: computed_h,
        enthalpy_residual_j_per_mol: residual,
        liquid_molar_enthalpy_j_per_mol: h_liq,
        vapor_molar_enthalpy_j_per_mol: h_vap,
        phase_region: region,
        phase_state: phase_state.clone(),
        outer_iterations: outer_iters,
        tp_flash_result: Some(Pr76TpFlashResult {
            temperature_k: chosen_t,
            pressure_pa,
            phase_region: region,
            phase_state,
            stability,
            iterations: 0,
            acceleration_steps_accepted: 0,
            max_fugacity_residual: 0.0,
            max_material_balance_residual: 0.0,
            gibbs_energy_change_over_rt: 0.0,
        }),
    })
}

#[allow(clippy::too_many_arguments)]
fn finalize_ph_from_tp(
    temperature_k: f64,
    pressure_pa: f64,
    target_h: f64,
    computed_h: f64,
    h_liq: Option<f64>,
    h_vap: Option<f64>,
    tp: Pr76TpFlashResult,
    outer_iterations: usize,
) -> Pr76PhFlashResult {
    Pr76PhFlashResult {
        temperature_k,
        pressure_pa,
        target_molar_enthalpy_j_per_mol: target_h,
        computed_molar_enthalpy_j_per_mol: computed_h,
        enthalpy_residual_j_per_mol: computed_h - target_h,
        liquid_molar_enthalpy_j_per_mol: h_liq,
        vapor_molar_enthalpy_j_per_mol: h_vap,
        phase_region: tp.phase_region,
        phase_state: tp.phase_state.clone(),
        outer_iterations,
        tp_flash_result: Some(tp),
    }
}
