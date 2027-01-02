//! Saturation search bounds apply to provisional seeds and updates only.
//! The independent temperature or pressure must pass validation unchanged.

use std::ops::RangeInclusive;

use rf_thermo::pr76::{Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use rf_types::{RfError, RfResult};

use super::{
    MIN_SEARCH_PRESSURE_PA, MIN_SEARCH_TEMPERATURE_K, Pr76SaturationKind, Pr76SaturationOptions,
    Pr76SaturationResult, TRIVIAL_COMPRESSIBILITY_TOLERANCE, compute_k_values,
};

pub(super) fn pressure_window(eos: &Pr76Eos, max: f64) -> RfResult<(f64, f64)> {
    intersect(
        MIN_SEARCH_PRESSURE_PA,
        max,
        &eos.common_validity_domain().pressure_range_pa,
        "Pa",
    )
}

pub(super) fn temperature_window(eos: &Pr76Eos, max: f64) -> RfResult<(f64, f64)> {
    intersect(
        MIN_SEARCH_TEMPERATURE_K,
        max,
        &eos.common_validity_domain().temperature_range_k,
        "K",
    )
}

fn intersect(
    min: f64,
    max: f64,
    declared: &Option<RangeInclusive<f64>>,
    unit: &str,
) -> RfResult<(f64, f64)> {
    let Some(range) = declared else {
        return Ok((min, max));
    };
    let low = min.max(*range.start());
    let high = max.min(*range.end());
    if low > high {
        return Err(RfError::flash(format!(
            "PR76 saturation search has no admissible state: EOS lower limit {}, upper limit {} {unit}, search [{min}, {max}] {unit}",
            range.start(), range.end()
        )).with_diagnostic_code("flash.pr76.saturation_not_converged"));
    }
    Ok((low, high))
}

/// Relative Gibbs energy of the two extreme roots, or a one-root sign
/// for bracketing only. PH and pressure-constrained saturation share this test.
pub(in crate::pr76) fn pure_saturation_delta_g(eval: &Pr76PhaseEvaluation) -> f64 {
    if eval.physical_roots.len() >= 2 {
        let g_l = eval.physical_roots[0].residual_gibbs_over_rt;
        let g_v = eval.physical_roots[eval.physical_roots.len() - 1].residual_gibbs_over_rt;
        g_l - g_v
    } else if eval.compressibility_factor < 3.5 * eval.dimensionless_b {
        -1.0
    } else {
        1.0
    }
}

// A constrained pressure axis may exclude Psat(T_trial) even when Tsat(P)
// exists. Use the pure PH branch's fixed-pressure two-root criterion and
// bracket in temperature. Never accept a single root as equilibrium.
pub(super) fn pure_temperature_at_fixed_pressure(
    eos: &Pr76Eos,
    pressure_pa: f64,
    composition: &[f64],
    active_index: usize,
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
    initial_k: f64,
) -> RfResult<Pr76SaturationResult> {
    let tc = eos.parameters().components()[active_index].critical_temperature_k;
    let (mut low, mut high) = temperature_window(eos, tc * 0.999_999)?;
    let mut t = initial_k.clamp(low, high);
    for iteration in 1..=options.max_iterations {
        let liquid = eos.evaluate_phase(
            t,
            pressure_pa,
            composition,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let vapor = eos.evaluate_phase(
            t,
            pressure_pa,
            composition,
            PrPhaseRootPreference::VaporLike,
        )?;
        let two_roots = (vapor.compressibility_factor - liquid.compressibility_factor).abs()
            > TRIVIAL_COMPRESSIBILITY_TOLERANCE;
        let diff = liquid.ln_fugacity_coefficients[active_index]
            - vapor.ln_fugacity_coefficients[active_index];
        let below = pure_saturation_delta_g(&liquid) <= 0.0;
        if two_roots
            && diff.abs() <= options.equilibrium_tolerance
            && (diff == 0.0 || (high - low) / t <= options.variable_relative_tolerance)
        {
            return Ok(Pr76SaturationResult {
                kind,
                temperature_k: t,
                pressure_pa,
                liquid_mole_fractions: composition.to_vec(),
                vapor_mole_fractions: composition.to_vec(),
                k_values: compute_k_values(&liquid, &vapor),
                liquid_evaluation: liquid,
                vapor_evaluation: vapor,
                iterations: iteration,
                max_fugacity_residual: diff.abs(),
                incipient_sum_residual: diff.exp_m1().abs(),
            });
        }
        if below {
            low = t;
        } else {
            high = t;
        }
        t = low.midpoint(high);
    }
    Err(RfError::flash(format!(
        "PR76 pure saturation at fixed {pressure_pa} Pa did not converge within {} iterations on [{low}, {high}] K",
        options.max_iterations
    )).with_diagnostic_code("flash.pr76.saturation_not_converged"))
}
