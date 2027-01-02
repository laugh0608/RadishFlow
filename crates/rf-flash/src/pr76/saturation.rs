//! Composition-dependent Peng-Robinson (1976) saturation solvers:
//! bubble-point pressure (`BubbleP`), dew-point pressure (`DewP`),
//! bubble-point temperature (`BubbleT`), and dew-point temperature (`DewT`).
//!
//! Pure-component saturation solves `ln(phi_L(T, P)) = ln(phi_V(T, P))` directly
//! in the subcritical two-root domain. Multicomponent saturation solves
//! `ln(y_i * phi_i^V) = ln(x_i * phi_i^L)` with safeguarded Wilson initialization,
//! successive composition updates, and bracketed secant / Clausius-Clapeyron steps,
//! rejecting trivial single-phase roots and supercritical states explicitly.

use rf_thermo::pr76::{Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use rf_types::{RfError, RfResult};

mod search;
use self::search::{pressure_window, pure_temperature_at_fixed_pressure, temperature_window};
use super::stability::wilson_k_values;
pub(super) use search::pure_saturation_delta_g;

const MIN_EXP_ARG: f64 = -700.0;
const MAX_EXP_ARG: f64 = 700.0;
const TRIVIAL_COMPOSITION_TOLERANCE: f64 = 1e-6;
const TRIVIAL_COMPRESSIBILITY_TOLERANCE: f64 = 1e-6;
const MAX_LN_P_STEP: f64 = 0.7;
const MAX_TEMP_RATIO_STEP: f64 = 0.15;
const MIN_SEARCH_PRESSURE_PA: f64 = 1e-6;
const MAX_SEARCH_PRESSURE_PA: f64 = 1e10;
const MIN_SEARCH_TEMPERATURE_K: f64 = 1.0;

/// Kind of PR76 saturation boundary calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pr76SaturationKind {
    /// Bubble-point pressure at specified `(T, x)`.
    BubblePressure,
    /// Dew-point pressure at specified `(T, y)`.
    DewPressure,
    /// Bubble-point temperature at specified `(P, x)`.
    BubbleTemperature,
    /// Dew-point temperature at specified `(P, y)`.
    DewTemperature,
}

/// Configuration and tolerances for PR76 bubble-point and dew-point solvers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pr76SaturationOptions {
    /// Maximum outer iterations for saturation convergence.
    pub max_iterations: usize,
    /// Convergence tolerance on `max_{i: active} |ln(y_i * phi_i^V) - ln(x_i * phi_i^L)|`
    /// and `|sum(incipient) - 1|`.
    pub equilibrium_tolerance: f64,
    /// Relative step tolerance on the solved pressure (Pa) or temperature (K).
    pub variable_relative_tolerance: f64,
    /// Optional caller-supplied initial pressure guess (Pa) for `BubbleP` / `DewP`.
    pub initial_pressure_pa: Option<f64>,
    /// Optional caller-supplied initial temperature guess (K) for `BubbleT` / `DewT`.
    pub initial_temperature_k: Option<f64>,
}

impl Default for Pr76SaturationOptions {
    fn default() -> Self {
        Self {
            max_iterations: 200,
            equilibrium_tolerance: 1e-10,
            variable_relative_tolerance: 1e-11,
            initial_pressure_pa: None,
            initial_temperature_k: None,
        }
    }
}

/// Converged PR76 bubble-point or dew-point state.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76SaturationResult {
    pub kind: Pr76SaturationKind,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub liquid_mole_fractions: Vec<f64>,
    pub vapor_mole_fractions: Vec<f64>,
    pub liquid_evaluation: Pr76PhaseEvaluation,
    pub vapor_evaluation: Pr76PhaseEvaluation,
    pub k_values: Vec<f64>,
    pub iterations: usize,
    pub max_fugacity_residual: f64,
    pub incipient_sum_residual: f64,
}

/// Solve PR76 bubble-point pressure `P_bubble` and incipient vapor composition `y`
/// at given `temperature_k` and `liquid_mole_fractions` (`x`).
pub fn solve_pr76_bubble_pressure(
    eos: &Pr76Eos,
    temperature_k: f64,
    liquid_mole_fractions: &[f64],
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    validate_options(options)?;
    validate_positive_scalar("temperature_k", temperature_k)?;
    eos.validate_temperature_k(temperature_k)?;
    let active_indices = validate_composition(eos, liquid_mole_fractions)?;

    if active_indices.len() == 1 {
        return solve_pure_saturation_pressure(
            eos,
            temperature_k,
            liquid_mole_fractions,
            active_indices[0],
            Pr76SaturationKind::BubblePressure,
            options,
        );
    }

    solve_multicomponent_saturation_pressure(
        eos,
        temperature_k,
        liquid_mole_fractions,
        &active_indices,
        Pr76SaturationKind::BubblePressure,
        options,
    )
}

/// Solve PR76 dew-point pressure `P_dew` and incipient liquid composition `x`
/// at given `temperature_k` and `vapor_mole_fractions` (`y`).
pub fn solve_pr76_dew_pressure(
    eos: &Pr76Eos,
    temperature_k: f64,
    vapor_mole_fractions: &[f64],
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    validate_options(options)?;
    validate_positive_scalar("temperature_k", temperature_k)?;
    eos.validate_temperature_k(temperature_k)?;
    let active_indices = validate_composition(eos, vapor_mole_fractions)?;

    if active_indices.len() == 1 {
        return solve_pure_saturation_pressure(
            eos,
            temperature_k,
            vapor_mole_fractions,
            active_indices[0],
            Pr76SaturationKind::DewPressure,
            options,
        );
    }

    solve_multicomponent_saturation_pressure(
        eos,
        temperature_k,
        vapor_mole_fractions,
        &active_indices,
        Pr76SaturationKind::DewPressure,
        options,
    )
}

/// Solve PR76 bubble-point temperature `T_bubble` and incipient vapor composition `y`
/// at given `pressure_pa` and `liquid_mole_fractions` (`x`).
pub fn solve_pr76_bubble_temperature(
    eos: &Pr76Eos,
    pressure_pa: f64,
    liquid_mole_fractions: &[f64],
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    validate_options(options)?;
    validate_positive_scalar("pressure_pa", pressure_pa)?;
    eos.validate_pressure_pa(pressure_pa)?;
    let active_indices = validate_composition(eos, liquid_mole_fractions)?;

    if active_indices.len() == 1 {
        return solve_pure_saturation_temperature(
            eos,
            pressure_pa,
            liquid_mole_fractions,
            active_indices[0],
            Pr76SaturationKind::BubbleTemperature,
            options,
        );
    }

    solve_multicomponent_saturation_temperature(
        eos,
        pressure_pa,
        liquid_mole_fractions,
        &active_indices,
        Pr76SaturationKind::BubbleTemperature,
        options,
    )
}

/// Solve PR76 dew-point temperature `T_dew` and incipient liquid composition `x`
/// at given `pressure_pa` and `vapor_mole_fractions` (`y`).
pub fn solve_pr76_dew_temperature(
    eos: &Pr76Eos,
    pressure_pa: f64,
    vapor_mole_fractions: &[f64],
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    validate_options(options)?;
    validate_positive_scalar("pressure_pa", pressure_pa)?;
    eos.validate_pressure_pa(pressure_pa)?;
    let active_indices = validate_composition(eos, vapor_mole_fractions)?;

    if active_indices.len() == 1 {
        return solve_pure_saturation_temperature(
            eos,
            pressure_pa,
            vapor_mole_fractions,
            active_indices[0],
            Pr76SaturationKind::DewTemperature,
            options,
        );
    }

    solve_multicomponent_saturation_temperature(
        eos,
        pressure_pa,
        vapor_mole_fractions,
        &active_indices,
        Pr76SaturationKind::DewTemperature,
        options,
    )
}

fn validate_options(options: &Pr76SaturationOptions) -> RfResult<()> {
    if options.max_iterations == 0
        || !options.equilibrium_tolerance.is_finite()
        || options.equilibrium_tolerance <= 0.0
        || !options.variable_relative_tolerance.is_finite()
        || options.variable_relative_tolerance <= 0.0
    {
        return Err(RfError::invalid_input(
            "PR76 saturation options require positive max_iterations and finite positive tolerances",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    if let Some(p) = options.initial_pressure_pa
        && (!p.is_finite() || p <= 0.0)
    {
        return Err(RfError::invalid_input(
            "PR76 saturation initial_pressure_pa must be finite and positive",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    if let Some(t) = options.initial_temperature_k
        && (!t.is_finite() || t <= 0.0)
    {
        return Err(RfError::invalid_input(
            "PR76 saturation initial_temperature_k must be finite and positive",
        )
        .with_diagnostic_code("flash.pr76.invalid_options"));
    }
    Ok(())
}

fn validate_positive_scalar(name: &str, value: f64) -> RfResult<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(RfError::invalid_input(format!(
            "PR76 saturation requires finite positive `{name}`, got {value}"
        ))
        .with_diagnostic_code("flash.pr76.invalid_state"));
    }
    Ok(())
}

fn validate_composition(eos: &Pr76Eos, composition: &[f64]) -> RfResult<Vec<usize>> {
    eos.validate_composition(composition)?;
    let active: Vec<usize> = composition
        .iter()
        .enumerate()
        .filter_map(|(idx, &z_i)| (z_i > 0.0).then_some(idx))
        .collect();
    if active.is_empty() {
        return Err(RfError::invalid_input(
            "PR76 saturation requires at least one component with positive mole fraction",
        )
        .with_diagnostic_code("flash.pr76.invalid_composition"));
    }
    Ok(active)
}

fn wilson_vapor_pressure_pa(tc_k: f64, pc_pa: f64, omega: f64, temperature_k: f64) -> f64 {
    let exponent =
        (5.373 * (1.0 + omega) * (1.0 - tc_k / temperature_k)).clamp(MIN_EXP_ARG, MAX_EXP_ARG);
    (pc_pa * exponent.exp()).clamp(MIN_SEARCH_PRESSURE_PA, MAX_SEARCH_PRESSURE_PA)
}

fn solve_pure_saturation_pressure(
    eos: &Pr76Eos,
    temperature_k: f64,
    composition: &[f64],
    active_index: usize,
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    let comp = &eos.parameters().components()[active_index];
    if temperature_k >= comp.critical_temperature_k {
        return Err(RfError::flash(format!(
            "pure component `{}` at T={temperature_k} K is at or above critical temperature Tc={} K; no subcritical saturation pressure exists",
            comp.id, comp.critical_temperature_k
        ))
        .with_diagnostic_code("flash.pr76.supercritical_saturation")
        .with_related_component_id(comp.id.clone()));
    }

    let mut pressure_pa = options.initial_pressure_pa.unwrap_or_else(|| {
        wilson_vapor_pressure_pa(
            comp.critical_temperature_k,
            comp.critical_pressure_pa,
            comp.acentric_factor,
            temperature_k,
        )
    });
    // Subcritical pure saturation pressure is strictly bounded above by Pc.
    let (p_min, p_max) = pressure_window(eos, comp.critical_pressure_pa * 0.999_999)?;
    pressure_pa = if eos.common_validity_domain().pressure_range_pa.is_some() {
        pressure_pa.clamp(p_min, p_max)
    } else {
        pressure_pa.min(p_max)
    };

    let mut p_low: Option<f64> = None;
    let mut p_high: Option<f64> = Some(comp.critical_pressure_pa);

    for iteration in 1..=options.max_iterations {
        let eval_l = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            composition,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let eval_v = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            composition,
            PrPhaseRootPreference::VaporLike,
        )?;

        if eval_l.physical_roots.len() < 2
            || (eval_v.compressibility_factor - eval_l.compressibility_factor).abs()
                <= TRIVIAL_COMPRESSIBILITY_TOLERANCE
        {
            // Single physical root: determine which side of the spinodal envelope we are on.
            // Dense liquid-like root => P is above vapor spinodal (too high);
            // light vapor-like root => P is below liquid spinodal (too low).
            let is_liquid_like = eval_l.compressibility_factor < 3.5 * eval_l.dimensionless_b;
            if is_liquid_like {
                p_high = Some(p_high.map_or(pressure_pa, |cur| cur.min(pressure_pa)));
                pressure_pa = match p_low {
                    Some(lo) => (lo * pressure_pa).sqrt(),
                    None => (pressure_pa * 0.5).max(MIN_SEARCH_PRESSURE_PA),
                };
            } else {
                p_low = Some(p_low.map_or(pressure_pa, |cur| cur.max(pressure_pa)));
                pressure_pa = match p_high {
                    Some(hi) => (pressure_pa * hi).sqrt(),
                    None => (pressure_pa * 2.0).min(comp.critical_pressure_pa * 0.999_999),
                };
            }
            if eos.common_validity_domain().pressure_range_pa.is_some() {
                pressure_pa = pressure_pa.clamp(p_min, p_max);
            }
            continue;
        }

        let diff = eval_l.ln_fugacity_coefficients[active_index]
            - eval_v.ln_fugacity_coefficients[active_index];
        let residual = diff.abs();

        // Update rigorous monotone bracket: d(ln phi_L - ln phi_V)/dP = (v_L - v_V)/(RT) < 0.
        if diff > 0.0 {
            p_low = Some(p_low.map_or(pressure_pa, |cur| cur.max(pressure_pa)));
        } else {
            p_high = Some(p_high.map_or(pressure_pa, |cur| cur.min(pressure_pa)));
        }

        let delta_z = eval_v.compressibility_factor - eval_l.compressibility_factor;
        let raw_dln_p = (diff / delta_z).clamp(-MAX_LN_P_STEP, MAX_LN_P_STEP);
        let rel_step = (raw_dln_p.exp() - 1.0).abs();

        if residual <= options.equilibrium_tolerance
            && rel_step <= options.variable_relative_tolerance.max(1e-12)
        {
            let k_values = compute_k_values(&eval_l, &eval_v);
            return Ok(Pr76SaturationResult {
                kind,
                temperature_k,
                pressure_pa,
                liquid_mole_fractions: composition.to_vec(),
                vapor_mole_fractions: composition.to_vec(),
                liquid_evaluation: eval_l,
                vapor_evaluation: eval_v,
                k_values,
                iterations: iteration,
                max_fugacity_residual: residual,
                incipient_sum_residual: (diff.exp() - 1.0).abs(),
            });
        }

        let mut next_p = pressure_pa * raw_dln_p.exp();
        if let (Some(lo), Some(hi)) = (p_low, p_high)
            && (next_p <= lo || next_p >= hi)
        {
            next_p = (lo * hi).sqrt();
        }
        pressure_pa = next_p.clamp(p_min, p_max);
    }

    Err(RfError::flash(format!(
        "PR76 pure saturation pressure did not converge within {} iterations",
        options.max_iterations
    ))
    .with_diagnostic_code("flash.pr76.saturation_not_converged"))
}

fn solve_pure_saturation_temperature(
    eos: &Pr76Eos,
    pressure_pa: f64,
    composition: &[f64],
    active_index: usize,
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    let comp = &eos.parameters().components()[active_index];
    if pressure_pa >= comp.critical_pressure_pa {
        return Err(RfError::flash(format!(
            "pure component `{}` at P={pressure_pa} Pa is at or above critical pressure Pc={} Pa; no subcritical saturation temperature exists",
            comp.id, comp.critical_pressure_pa
        ))
        .with_diagnostic_code("flash.pr76.supercritical_saturation")
        .with_related_component_id(comp.id.clone()));
    }

    // Invert Wilson correlation for initial subcritical temperature guess.
    let wilson_t = {
        let ln_pr = (pressure_pa / comp.critical_pressure_pa).ln();
        let denom = 1.0 - ln_pr / (5.373 * (1.0 + comp.acentric_factor));
        if denom > 0.0 && denom.is_finite() {
            (comp.critical_temperature_k / denom).clamp(
                MIN_SEARCH_TEMPERATURE_K,
                comp.critical_temperature_k * 0.9999,
            )
        } else {
            comp.critical_temperature_k * 0.7
        }
    };
    let mut t_cur = options.initial_temperature_k.unwrap_or(wilson_t).clamp(
        MIN_SEARCH_TEMPERATURE_K,
        comp.critical_temperature_k * 0.9999,
    );

    let (t_min, t_max) = temperature_window(eos, comp.critical_temperature_k * 0.999_999)?;
    t_cur = t_cur.clamp(t_min, t_max);
    if eos.common_validity_domain().pressure_range_pa.is_some() {
        return pure_temperature_at_fixed_pressure(
            eos,
            pressure_pa,
            composition,
            active_index,
            kind,
            options,
            t_cur,
        );
    }
    let inner_opts = Pr76SaturationOptions {
        max_iterations: options.max_iterations,
        equilibrium_tolerance: options.equilibrium_tolerance.min(1e-12),
        variable_relative_tolerance: options.variable_relative_tolerance.min(1e-12),
        initial_pressure_pa: Some(pressure_pa),
        initial_temperature_k: None,
    };

    // Solve g(T) = ln(P_sat(T) / P) = 0, which is strictly increasing in T on (0, Tc).
    let mut t_low: Option<f64> = None;
    let mut t_high: Option<f64> = Some(comp.critical_temperature_k);
    let mut prev: Option<(f64, f64)> = None; // (1/T, g)

    for iteration in 1..=options.max_iterations {
        let sat_p = solve_pure_saturation_pressure(
            eos,
            t_cur,
            composition,
            active_index,
            Pr76SaturationKind::BubblePressure,
            &inner_opts,
        )?;
        let g = (sat_p.pressure_pa / pressure_pa).ln();

        if g < 0.0 {
            t_low = Some(t_low.map_or(t_cur, |cur| cur.max(t_cur)));
        } else {
            t_high = Some(t_high.map_or(t_cur, |cur| cur.min(t_cur)));
        }

        // Check equilibrium directly at the requested pressure_pa.
        let eval_l = eos.evaluate_phase(
            t_cur,
            pressure_pa,
            composition,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let eval_v = eos.evaluate_phase(
            t_cur,
            pressure_pa,
            composition,
            PrPhaseRootPreference::VaporLike,
        )?;
        let fug_res = (eval_l.ln_fugacity_coefficients[active_index]
            - eval_v.ln_fugacity_coefficients[active_index])
            .abs();
        let has_two_roots = eval_l.physical_roots.len() >= 2
            && (eval_v.compressibility_factor - eval_l.compressibility_factor).abs()
                > TRIVIAL_COMPRESSIBILITY_TOLERANCE;

        if has_two_roots
            && fug_res <= options.equilibrium_tolerance
            && g.abs() <= options.variable_relative_tolerance.max(1e-11)
        {
            let k_values = compute_k_values(&eval_l, &eval_v);
            return Ok(Pr76SaturationResult {
                kind,
                temperature_k: t_cur,
                pressure_pa,
                liquid_mole_fractions: composition.to_vec(),
                vapor_mole_fractions: composition.to_vec(),
                liquid_evaluation: eval_l,
                vapor_evaluation: eval_v,
                k_values,
                iterations: iteration,
                max_fugacity_residual: fug_res,
                incipient_sum_residual: (g.exp() - 1.0).abs(),
            });
        }

        let inv_t = 1.0 / t_cur;
        let d_inv_t = if let Some((prev_inv_t, prev_g)) = prev
            && (g - prev_g).abs() > 1e-14
        {
            -g * (inv_t - prev_inv_t) / (g - prev_g)
        } else {
            // Clausius-Clapeyron initial slope: d(ln Psat)/d(1/T) ~ -5.373*(1+w)*Tc.
            let slope = -5.373 * (1.0 + comp.acentric_factor) * comp.critical_temperature_k;
            -g / slope
        };

        prev = Some((inv_t, g));
        let raw_next_t = if inv_t + d_inv_t > 0.0 {
            1.0 / (inv_t + d_inv_t)
        } else {
            t_cur * (1.0 + MAX_TEMP_RATIO_STEP)
        };
        let clamped_next_t = raw_next_t.clamp(
            t_cur * (1.0 - MAX_TEMP_RATIO_STEP),
            t_cur * (1.0 + MAX_TEMP_RATIO_STEP),
        );

        t_cur = match (t_low, t_high) {
            (Some(lo), Some(hi)) if clamped_next_t <= lo || clamped_next_t >= hi => 0.5 * (lo + hi),
            (_, Some(hi)) if clamped_next_t >= hi => 0.5 * (t_cur + hi),
            (Some(lo), _) if clamped_next_t <= lo => 0.5 * (lo + t_cur),
            _ => clamped_next_t,
        }
        .clamp(t_min, t_max);
    }

    Err(RfError::flash(format!(
        "PR76 pure saturation temperature did not converge within {} iterations",
        options.max_iterations
    ))
    .with_diagnostic_code("flash.pr76.saturation_not_converged"))
}

fn solve_multicomponent_saturation_pressure(
    eos: &Pr76Eos,
    temperature_k: f64,
    known_composition: &[f64],
    active_indices: &[usize],
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    let is_bubble = matches!(kind, Pr76SaturationKind::BubblePressure);
    let components = eos.parameters().components();

    let wilson_p = if is_bubble {
        active_indices
            .iter()
            .map(|&i| {
                known_composition[i]
                    * wilson_vapor_pressure_pa(
                        components[i].critical_temperature_k,
                        components[i].critical_pressure_pa,
                        components[i].acentric_factor,
                        temperature_k,
                    )
            })
            .sum::<f64>()
            .clamp(MIN_SEARCH_PRESSURE_PA, MAX_SEARCH_PRESSURE_PA)
    } else {
        let inv_p: f64 = active_indices
            .iter()
            .map(|&i| {
                known_composition[i]
                    / wilson_vapor_pressure_pa(
                        components[i].critical_temperature_k,
                        components[i].critical_pressure_pa,
                        components[i].acentric_factor,
                        temperature_k,
                    )
            })
            .sum();
        (1.0 / inv_p).clamp(MIN_SEARCH_PRESSURE_PA, MAX_SEARCH_PRESSURE_PA)
    };

    if let Some(caller_p) = options.initial_pressure_pa {
        return solve_multicomponent_saturation_pressure_from_seed(
            eos,
            temperature_k,
            known_composition,
            active_indices,
            kind,
            options,
            caller_p,
        );
    }

    // For mixtures containing supercritical light components (e.g., CH4 above Tc),
    // Wilson's linear pressure estimate can overshoot above the mixture critical
    // pressure and collapse onto a trivial single-phase root. Retry from progressively
    // lower subcritical pressures before declaring a trivial/supercritical state.
    let mut last_err = None;
    for &scale in &[1.0_f64, 0.80, 0.70, 0.55, 0.35, 0.15] {
        let seed_p = (wilson_p * scale).clamp(MIN_SEARCH_PRESSURE_PA, MAX_SEARCH_PRESSURE_PA);
        match solve_multicomponent_saturation_pressure_from_seed(
            eos,
            temperature_k,
            known_composition,
            active_indices,
            kind,
            options,
            seed_p,
        ) {
            Ok(result) => return Ok(result),
            Err(err) => {
                let retryable = matches!(
                    err.context().diagnostic_code(),
                    Some("flash.pr76.saturation_trivial_root")
                        | Some("flash.pr76.saturation_not_converged")
                );
                last_err = Some(err);
                if !retryable {
                    break;
                }
            }
        }
    }

    Err(last_err.expect("at least one saturation pressure attempt must run"))
}

fn solve_multicomponent_saturation_pressure_from_seed(
    eos: &Pr76Eos,
    temperature_k: f64,
    known_composition: &[f64],
    active_indices: &[usize],
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
    initial_pressure_pa: f64,
) -> RfResult<Pr76SaturationResult> {
    let is_bubble = matches!(kind, Pr76SaturationKind::BubblePressure);
    let (p_min, p_max) = pressure_window(eos, MAX_SEARCH_PRESSURE_PA)?;
    let mut pressure_pa = initial_pressure_pa.clamp(p_min, p_max);

    // Seed incipient composition from Wilson K-values at initial pressure estimate.
    let wilson_k = wilson_k_values(eos, temperature_k, pressure_pa)?;
    let mut incipient =
        normalize_incipient_from_k(known_composition, active_indices, &wilson_k, is_bubble)?;

    let mut prev_secant: Option<(f64, f64)> = None; // (ln P, g)
    let mut bracket_low: Option<f64> = None; // P where objective implies P is too low
    let mut bracket_high: Option<f64> = None; // P where objective implies P is too high
    let mut last_nontrivial: Option<(f64, Vec<f64>)> = None;
    let mut trivial_streak = 0usize;

    for iteration in 1..=options.max_iterations {
        let (x_ref, y_ref): (&[f64], &[f64]) = if is_bubble {
            (known_composition, &incipient)
        } else {
            (&incipient, known_composition)
        };

        let eval_l = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            x_ref,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let eval_v = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            y_ref,
            PrPhaseRootPreference::VaporLike,
        )?;

        let k_values = compute_k_values(&eval_l, &eval_v);
        let (incipient_sum, next_incipient) =
            update_incipient(known_composition, active_indices, &k_values, is_bubble)?;

        let comp_step = max_abs_diff(&incipient, &next_incipient);
        let sum_res = (incipient_sum - 1.0).abs();

        // Check triviality before accepting convergence.
        let is_trivial = is_trivial_pair(x_ref, y_ref, &eval_l, &eval_v);
        if is_trivial {
            trivial_streak += 1;
            if trivial_streak >= 8 {
                return Err(RfError::flash(
                    "PR76 saturation pressure collapsed to a trivial single-phase root (state may be above cricondentherm or outside two-phase envelope)",
                )
                .with_diagnostic_code("flash.pr76.saturation_trivial_root"));
            }
            // Distinguish high-pressure dense-fluid collapse (P too high) from
            // low-pressure vapor-like collapse (P too low) using the covolume ratio Z / B.
            let is_dense_side = eval_l.compressibility_factor < 3.5 * eval_l.dimensionless_b;
            prev_secant = None;
            if is_dense_side {
                bracket_high = Some(bracket_high.map_or(pressure_pa, |cur| cur.min(pressure_pa)));
                pressure_pa = match (bracket_low, last_nontrivial.as_ref()) {
                    (_, Some((good_p, _))) if *good_p < pressure_pa => {
                        (good_p * pressure_pa).sqrt()
                    }
                    (Some(lo), _) if lo < pressure_pa => (lo * pressure_pa).sqrt(),
                    _ => (pressure_pa * 0.75).max(MIN_SEARCH_PRESSURE_PA),
                };
            } else {
                bracket_low = Some(bracket_low.map_or(pressure_pa, |cur| cur.max(pressure_pa)));
                pressure_pa = match (bracket_high, last_nontrivial.as_ref()) {
                    (_, Some((good_p, _))) if *good_p > pressure_pa => {
                        (good_p * pressure_pa).sqrt()
                    }
                    (Some(hi), _) if hi > pressure_pa => (pressure_pa * hi).sqrt(),
                    _ => (pressure_pa * 1.25).min(MAX_SEARCH_PRESSURE_PA),
                };
            }
            pressure_pa = pressure_pa.clamp(p_min, p_max);
            incipient = if let Some((_, ref good_incipient)) = last_nontrivial {
                good_incipient.clone()
            } else {
                let retry_k = wilson_k_values(eos, temperature_k, pressure_pa)?;
                normalize_incipient_from_k(known_composition, active_indices, &retry_k, is_bubble)?
            };
            continue;
        }
        trivial_streak = 0;
        last_nontrivial = Some((pressure_pa, next_incipient.clone()));

        let fug_res = compute_max_fugacity_residual(
            active_indices,
            x_ref,
            y_ref,
            &eval_l.ln_fugacity_coefficients,
            &eval_v.ln_fugacity_coefficients,
        );

        // Standard objective g(ln P):
        // - BubbleP: g = ln(sum x_i K_i) decreases with P => g > 0 means P too low.
        // - DewP:    g = -ln(sum y_i / K_i) decreases with P (normal lower branch) => g > 0 means P too low.
        let ln_s = incipient_sum.ln();
        let g = if is_bubble { ln_s } else { -ln_s };

        if comp_step < 1e-4 {
            if g > 0.0 {
                bracket_low = Some(bracket_low.map_or(pressure_pa, |cur| cur.max(pressure_pa)));
            } else {
                bracket_high = Some(bracket_high.map_or(pressure_pa, |cur| cur.min(pressure_pa)));
            }
        }

        let ln_p = pressure_pa.ln();
        let d_ln_p = if comp_step < 1e-2
            && let Some((prev_ln_p, prev_g)) = prev_secant
            && (g - prev_g).abs() > 1e-14
            && (ln_p - prev_ln_p).abs() > 1e-14
        {
            let slope = (g - prev_g) / (ln_p - prev_ln_p);
            if slope < -1e-6 {
                (-g / slope).clamp(-MAX_LN_P_STEP, MAX_LN_P_STEP)
            } else {
                (0.5 * g).clamp(-0.25, 0.25)
            }
        } else {
            // While incipient composition is still settling (especially near-critical
            // with supercritical light components), damp pressure moves to avoid
            // overshooting into the single-phase supercritical dome.
            let step_limit = if comp_step >= 1e-2 {
                0.20
            } else {
                MAX_LN_P_STEP
            };
            (0.5 * g).clamp(-step_limit, step_limit)
        };

        let rel_p_step = (d_ln_p.exp() - 1.0).abs();
        if fug_res <= options.equilibrium_tolerance
            && sum_res <= options.equilibrium_tolerance
            && comp_step
                <= options
                    .equilibrium_tolerance
                    .min(options.variable_relative_tolerance)
            && rel_p_step <= options.variable_relative_tolerance
            && eval_l.molar_density_mol_per_m3 > eval_v.molar_density_mol_per_m3
        {
            return Ok(Pr76SaturationResult {
                kind,
                temperature_k,
                pressure_pa,
                liquid_mole_fractions: x_ref.to_vec(),
                vapor_mole_fractions: y_ref.to_vec(),
                liquid_evaluation: eval_l,
                vapor_evaluation: eval_v,
                k_values,
                iterations: iteration,
                max_fugacity_residual: fug_res,
                incipient_sum_residual: sum_res,
            });
        }

        prev_secant = Some((ln_p, g));

        let mut next_p = (ln_p + d_ln_p).exp();
        if let (Some(lo), Some(hi)) = (bracket_low, bracket_high)
            && lo < hi
            && (next_p <= lo || next_p >= hi)
        {
            next_p = (lo * hi).sqrt();
        }

        incipient = next_incipient;
        pressure_pa = next_p.clamp(p_min, p_max);
    }

    Err(RfError::flash(format!(
        "PR76 multicomponent saturation pressure did not converge within {} iterations",
        options.max_iterations
    ))
    .with_diagnostic_code("flash.pr76.saturation_not_converged"))
}

fn solve_multicomponent_saturation_temperature(
    eos: &Pr76Eos,
    pressure_pa: f64,
    known_composition: &[f64],
    active_indices: &[usize],
    kind: Pr76SaturationKind,
    options: &Pr76SaturationOptions,
) -> RfResult<Pr76SaturationResult> {
    let is_bubble = matches!(kind, Pr76SaturationKind::BubbleTemperature);
    let components = eos.parameters().components();

    let mut temperature_k = options.initial_temperature_k.unwrap_or_else(|| {
        estimate_wilson_saturation_temperature_k(
            components,
            known_composition,
            active_indices,
            pressure_pa,
            is_bubble,
        )
    });

    let (t_min, t_max) = temperature_window(eos, f64::MAX)?;
    temperature_k = temperature_k.clamp(t_min, t_max);
    let wilson_k = wilson_k_values(eos, temperature_k, pressure_pa)?;
    let mut incipient =
        normalize_incipient_from_k(known_composition, active_indices, &wilson_k, is_bubble)?;

    let mut prev_secant: Option<(f64, f64)> = None; // (1/T, g)
    let mut bracket_low: Option<f64> = None; // T too low
    let mut bracket_high: Option<f64> = None; // T too high
    let mut trivial_streak = 0usize;

    for iteration in 1..=options.max_iterations {
        let (x_ref, y_ref): (&[f64], &[f64]) = if is_bubble {
            (known_composition, &incipient)
        } else {
            (&incipient, known_composition)
        };

        let eval_l = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            x_ref,
            PrPhaseRootPreference::LiquidLike,
        )?;
        let eval_v = eos.evaluate_phase(
            temperature_k,
            pressure_pa,
            y_ref,
            PrPhaseRootPreference::VaporLike,
        )?;

        let k_values = compute_k_values(&eval_l, &eval_v);
        let (incipient_sum, next_incipient) =
            update_incipient(known_composition, active_indices, &k_values, is_bubble)?;

        let comp_step = max_abs_diff(&incipient, &next_incipient);
        let sum_res = (incipient_sum - 1.0).abs();

        let is_trivial = is_trivial_pair(x_ref, y_ref, &eval_l, &eval_v);
        if is_trivial {
            trivial_streak += 1;
            if trivial_streak >= 8 {
                return Err(RfError::flash(
                    "PR76 saturation temperature collapsed to a trivial single-phase root (pressure may be above cricondenbar or outside two-phase envelope)",
                )
                .with_diagnostic_code("flash.pr76.saturation_trivial_root"));
            }
        } else {
            trivial_streak = 0;
        }

        let fug_res = compute_max_fugacity_residual(
            active_indices,
            x_ref,
            y_ref,
            &eval_l.ln_fugacity_coefficients,
            &eval_v.ln_fugacity_coefficients,
        );

        // Standard objective g(1/T):
        // - BubbleT: g = ln(sum x_i K_i) increases with T (decreases with 1/T); g < 0 => T too low.
        // - DewT:    g = -ln(sum y_i / K_i) increases with T (decreases with 1/T); g < 0 => T too low.
        let ln_s = incipient_sum.ln();
        let g = if is_bubble { ln_s } else { -ln_s };

        if !is_trivial && comp_step < 1e-4 {
            if g < 0.0 {
                bracket_low = Some(bracket_low.map_or(temperature_k, |cur| cur.max(temperature_k)));
            } else {
                bracket_high =
                    Some(bracket_high.map_or(temperature_k, |cur| cur.min(temperature_k)));
            }
        }

        let inv_t = 1.0 / temperature_k;
        // Clausius-Clapeyron slope dg/d(1/T) < 0 weighted by incipient phase composition.
        let cc_slope: f64 = -active_indices
            .iter()
            .map(|&i| {
                next_incipient[i]
                    * 5.373
                    * (1.0 + components[i].acentric_factor)
                    * components[i].critical_temperature_k
            })
            .sum::<f64>();

        let d_inv_t = if !is_trivial
            && comp_step < 1e-2
            && let Some((prev_inv_t, prev_g)) = prev_secant
            && (g - prev_g).abs() > 1e-14
            && (inv_t - prev_inv_t).abs() > 1e-14
        {
            let slope = (g - prev_g) / (inv_t - prev_inv_t);
            if slope < -10.0 {
                -g / slope
            } else {
                -g / cc_slope
            }
        } else {
            -g / cc_slope
        };

        let raw_next_t = if inv_t + d_inv_t > 0.0 {
            1.0 / (inv_t + d_inv_t)
        } else {
            temperature_k * (1.0 + MAX_TEMP_RATIO_STEP)
        };
        let mut next_t = raw_next_t.clamp(
            temperature_k * (1.0 - MAX_TEMP_RATIO_STEP),
            temperature_k * (1.0 + MAX_TEMP_RATIO_STEP),
        );

        let rel_t_step = (next_t - temperature_k).abs() / temperature_k;
        if !is_trivial
            && fug_res <= options.equilibrium_tolerance
            && sum_res <= options.equilibrium_tolerance
            && comp_step
                <= options
                    .equilibrium_tolerance
                    .min(options.variable_relative_tolerance)
            && rel_t_step <= options.variable_relative_tolerance
            && eval_l.molar_density_mol_per_m3 > eval_v.molar_density_mol_per_m3
        {
            return Ok(Pr76SaturationResult {
                kind,
                temperature_k,
                pressure_pa,
                liquid_mole_fractions: x_ref.to_vec(),
                vapor_mole_fractions: y_ref.to_vec(),
                liquid_evaluation: eval_l,
                vapor_evaluation: eval_v,
                k_values,
                iterations: iteration,
                max_fugacity_residual: fug_res,
                incipient_sum_residual: sum_res,
            });
        }

        prev_secant = if !is_trivial { Some((inv_t, g)) } else { None };

        if let (Some(lo), Some(hi)) = (bracket_low, bracket_high)
            && lo < hi
            && (next_t <= lo || next_t >= hi)
        {
            next_t = 0.5 * (lo + hi);
        }

        incipient = next_incipient;
        temperature_k = next_t.clamp(t_min, t_max);
    }

    Err(RfError::flash(format!(
        "PR76 multicomponent saturation temperature did not converge within {} iterations",
        options.max_iterations
    ))
    .with_diagnostic_code("flash.pr76.saturation_not_converged"))
}

fn estimate_wilson_saturation_temperature_k(
    components: &[rf_thermo::pr76::PrPureComponentParameters],
    known_composition: &[f64],
    active_indices: &[usize],
    pressure_pa: f64,
    is_bubble: bool,
) -> f64 {
    // Weighted Wilson inversion for a robust initial guess, refined with 12 guarded Newton steps
    // on the monotone Wilson sum so BubbleT/DewT starts within a few K of the PR76 boundary.
    let mut t: f64 = active_indices
        .iter()
        .map(|&i| {
            let c = &components[i];
            let ln_pr = (pressure_pa / c.critical_pressure_pa).ln();
            let denom = 1.0 - ln_pr / (5.373 * (1.0 + c.acentric_factor));
            let t_i = if denom > 0.1 && denom.is_finite() {
                c.critical_temperature_k / denom
            } else {
                0.7 * c.critical_temperature_k
            };
            known_composition[i] * t_i
        })
        .sum::<f64>()
        .max(20.0);

    for _ in 0..16 {
        let mut sum = 0.0;
        let mut dsum_dt = 0.0;
        for &i in active_indices {
            let c = &components[i];
            let b = 5.373 * (1.0 + c.acentric_factor) * c.critical_temperature_k;
            let k_i = wilson_vapor_pressure_pa(
                c.critical_temperature_k,
                c.critical_pressure_pa,
                c.acentric_factor,
                t,
            ) / pressure_pa;
            if is_bubble {
                let term = known_composition[i] * k_i;
                sum += term;
                dsum_dt += term * (b / (t * t));
            } else {
                let term = known_composition[i] / k_i;
                sum += term;
                dsum_dt -= term * (b / (t * t));
            }
        }
        if !sum.is_finite() || sum <= 0.0 || !dsum_dt.is_finite() || dsum_dt == 0.0 {
            break;
        }
        let g = sum.ln();
        if g.abs() < 1e-8 {
            break;
        }
        let dg_dt = dsum_dt / sum;
        let dt = (-g / dg_dt).clamp(-0.25 * t, 0.25 * t);
        t = (t + dt).max(MIN_SEARCH_TEMPERATURE_K);
    }

    t
}

fn compute_k_values(eval_l: &Pr76PhaseEvaluation, eval_v: &Pr76PhaseEvaluation) -> Vec<f64> {
    eval_l
        .ln_fugacity_coefficients
        .iter()
        .zip(eval_v.ln_fugacity_coefficients.iter())
        .map(|(&ln_phi_l, &ln_phi_v)| (ln_phi_l - ln_phi_v).clamp(MIN_EXP_ARG, MAX_EXP_ARG).exp())
        .collect()
}

fn normalize_incipient_from_k(
    known_composition: &[f64],
    active_indices: &[usize],
    k_values: &[f64],
    is_bubble: bool,
) -> RfResult<Vec<f64>> {
    let (_, normalized) = update_incipient(known_composition, active_indices, k_values, is_bubble)?;
    Ok(normalized)
}

fn update_incipient(
    known_composition: &[f64],
    active_indices: &[usize],
    k_values: &[f64],
    is_bubble: bool,
) -> RfResult<(f64, Vec<f64>)> {
    let mut raw = vec![0.0; known_composition.len()];
    let mut sum = 0.0;
    for &i in active_indices {
        let k_i = k_values[i];
        if !k_i.is_finite() || k_i <= 0.0 {
            return Err(RfError::flash(
                "PR76 saturation encountered non-positive or non-finite K-value",
            )
            .with_diagnostic_code("flash.pr76.invalid_k_estimate"));
        }
        let val = if is_bubble {
            known_composition[i] * k_i
        } else {
            known_composition[i] / k_i
        };
        if !val.is_finite() || val < 0.0 {
            return Err(
                RfError::flash("PR76 saturation incipient composition became non-finite")
                    .with_diagnostic_code("flash.pr76.saturation_not_converged"),
            );
        }
        raw[i] = val;
        sum += val;
    }

    if !sum.is_finite() || sum <= 0.0 {
        return Err(RfError::flash(
            "PR76 saturation incipient composition sum collapsed to zero or non-finite",
        )
        .with_diagnostic_code("flash.pr76.saturation_not_converged"));
    }

    for &i in active_indices {
        raw[i] /= sum;
    }
    Ok((sum, raw))
}

fn compute_max_fugacity_residual(
    active_indices: &[usize],
    x: &[f64],
    y: &[f64],
    ln_phi_l: &[f64],
    ln_phi_v: &[f64],
) -> f64 {
    active_indices
        .iter()
        .map(|&i| {
            let ln_f_l = x[i].ln() + ln_phi_l[i];
            let ln_f_v = y[i].ln() + ln_phi_v[i];
            (ln_f_v - ln_f_l).abs()
        })
        .fold(0.0_f64, f64::max)
}

fn is_trivial_pair(
    x: &[f64],
    y: &[f64],
    eval_l: &Pr76PhaseEvaluation,
    eval_v: &Pr76PhaseEvaluation,
) -> bool {
    max_abs_diff(x, y) <= TRIVIAL_COMPOSITION_TOLERANCE
        && (eval_l.compressibility_factor - eval_v.compressibility_factor).abs()
            <= TRIVIAL_COMPRESSIBILITY_TOLERANCE
}

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(&u, &v)| (u - v).abs())
        .fold(0.0_f64, f64::max)
}
