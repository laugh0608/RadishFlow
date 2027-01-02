//! Peng-Robinson (1976) cubic equation-of-state evaluation kernel.
//!
//! Computes pure-component and classic van der Waals mixture parameters, solves
//! the compressibility-factor cubic equation with guarded Newton polishing,
//! selects roots by minimum residual Gibbs energy or phase preference, and
//! evaluates analytical component fugacity coefficients in SI units.

use std::f64::consts::PI;

use rf_types::{RfError, RfResult};

use super::{Pr76ParameterSet, ValidityDomain};
use crate::MOLE_FRACTION_SUM_TOLERANCE;

/// Exact critical-point constant `Omega_a` for Peng-Robinson (1976), derived from
/// `64 * Omega_b^3 + 6 * Omega_b^2 + 12 * Omega_b - 1 = 0` and
/// `Omega_a = (1 + 4 * Omega_b + 10 * Omega_b^2) / 3`.
pub const PR76_OMEGA_A: f64 = 0.457_235_528_921_382_2;

/// Exact critical-point constant `Omega_b` for Peng-Robinson (1976).
pub const PR76_OMEGA_B: f64 = 0.077_796_073_903_888_46;

const SQRT_2: f64 = std::f64::consts::SQRT_2;
const ROOT_DEDUP_TOLERANCE: f64 = 1e-10;
const MAX_ROOT_POLISH_ITERATIONS: usize = 24;

/// Root selection rule when multiple physical compressibility roots (`Z > B`) exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrPhaseRootPreference {
    /// Select the physical root with minimum residual molar Gibbs energy (`G^res / (R * T)`).
    MinimumGibbs,
    /// Prefer the smallest physical root (liquid-like) when multiple physical roots exist.
    LiquidLike,
    /// Prefer the largest physical root (vapor-like) when multiple physical roots exist.
    VaporLike,
}

/// One physical compressibility root (`Z > B`) of the PR76 cubic equation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pr76RootCandidate {
    pub compressibility_factor: f64,
    pub residual_gibbs_over_rt: f64,
    pub molar_volume_m3_per_mol: f64,
}

/// Complete single-phase evaluation result from the PR76 cubic EOS at `(T, P, x)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76PhaseEvaluation {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub selected_root: Pr76RootCandidate,
    pub physical_roots: Vec<Pr76RootCandidate>,
    pub compressibility_factor: f64,
    pub molar_volume_m3_per_mol: f64,
    pub molar_density_mol_per_m3: f64,
    pub mass_density_kg_per_m3: f64,
    pub residual_gibbs_over_rt: f64,
    pub ln_fugacity_coefficients: Vec<f64>,
    pub fugacity_coefficients: Vec<f64>,
    pub dimensionless_a: f64,
    pub dimensionless_b: f64,
    pub mixture_a_pa_m6_per_mol2: f64,
    pub mixture_b_m3_per_mol: f64,
}

/// Immutable, validated Peng-Robinson (1976) cubic EOS evaluator.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76Eos {
    parameters: Pr76ParameterSet,
    common_validity_domain: ValidityDomain,
    k_ij_matrix: Vec<f64>,
}

impl Pr76Eos {
    /// Construct a PR76 evaluator from a validated parameter set.
    ///
    /// Requires every unordered binary component pair to have an explicit entry
    /// (cited parameter or explicit zero assumption). Missing pairs are rejected.
    pub fn new(parameters: Pr76ParameterSet) -> RfResult<Self> {
        parameters.validate_complete_binary_pairs()?;

        let count = parameters.components().len();
        let mut k_ij_matrix = vec![0.0; count * count];
        for i in 0..count {
            let id_i = &parameters.components()[i].id;
            for j in (i + 1)..count {
                let id_j = &parameters.components()[j].id;
                let k_ij = parameters.require_binary_interaction(id_i, id_j)?.k_ij();
                k_ij_matrix[i * count + j] = k_ij;
                k_ij_matrix[j * count + i] = k_ij;
            }
        }

        Ok(Self {
            common_validity_domain: parameters.common_validity_domain(),
            parameters,
            k_ij_matrix,
        })
    }

    pub fn parameters(&self) -> &Pr76ParameterSet {
        &self.parameters
    }

    /// Common EOS constraints, independent of composition and ideal-gas Cp.
    /// An absent axis is undeclared. A reversed intersection has no valid states.
    pub fn common_validity_domain(&self) -> &ValidityDomain {
        &self.common_validity_domain
    }

    /// Validate a composition without constructing a fictitious TP state.
    pub fn validate_composition(&self, mole_fractions: &[f64]) -> RfResult<()> {
        let expected_count = self.parameters.components().len();
        if mole_fractions.len() != expected_count {
            return Err(RfError::invalid_input(format!(
                "expected {expected_count} mole fractions, received {}",
                mole_fractions.len()
            ))
            .with_diagnostic_code("thermo.pr76.invalid_composition"));
        }
        if mole_fractions
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(RfError::invalid_input(
                "mole fractions must be finite non-negative values",
            )
            .with_diagnostic_code("thermo.pr76.invalid_composition"));
        }
        let sum: f64 = mole_fractions.iter().sum();
        if !sum.is_finite() || (sum - 1.0).abs() > MOLE_FRACTION_SUM_TOLERANCE {
            return Err(RfError::invalid_input(format!(
                "mole fractions must sum to one within tolerance {MOLE_FRACTION_SUM_TOLERANCE}, received {sum}"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_composition"));
        }
        Ok(())
    }

    /// Evaluate the PR76 residual molar enthalpy `h^res(T, P, x; Z)` in `J / mol`
    /// for an already evaluated phase state at `(eval.temperature_k, eval.pressure_pa)`.
    ///
    /// Uses the analytical temperature derivative `da_m / dT` without `1 / sqrt(a_i)`
    /// singularities:
    /// `h^res = R * T * (Z - 1) + (T * da_m/dT - a_m) / (2 * sqrt(2) * b_m) * ln((Z + (1 + sqrt(2)) B) / (Z + (1 - sqrt(2)) B))`.
    pub fn evaluate_residual_enthalpy(
        &self,
        eval: &Pr76PhaseEvaluation,
        mole_fractions: &[f64],
    ) -> RfResult<f64> {
        self.validate_temperature_k(eval.temperature_k)?;
        self.validate_pressure_pa(eval.pressure_pa)?;
        self.validate_composition(mole_fractions)?;

        let r = self.parameters.gas_constant().value_j_per_mol_k;
        let t = eval.temperature_k;
        let components = self.parameters.components();
        let count = components.len();

        let mut s_values = Vec::with_capacity(count);
        let mut ds_dt_values = Vec::with_capacity(count);

        for component in components {
            let kappa = pr76_kappa(component.acentric_factor);
            let sqrt_ac = (PR76_OMEGA_A / component.critical_pressure_pa).sqrt()
                * r
                * component.critical_temperature_k;
            let sqrt_tr = (t / component.critical_temperature_k).sqrt();
            let alpha_root = 1.0 + kappa * (1.0 - sqrt_tr);
            let s_i = sqrt_ac * alpha_root.abs();
            let raw_ds_dt =
                -sqrt_ac * kappa / (2.0 * (t * component.critical_temperature_k).sqrt());
            let ds_dt_i = if alpha_root >= 0.0 {
                raw_ds_dt
            } else {
                -raw_ds_dt
            };
            if !s_i.is_finite() || !ds_dt_i.is_finite() {
                return Err(RfError::thermo(format!(
                    "PR76 temperature derivative da_i/dT became non-finite for `{}`",
                    component.id
                ))
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
                .with_related_component_id(component.id.clone()));
            }
            s_values.push(s_i);
            ds_dt_values.push(ds_dt_i);
        }

        let mut da_mix_dt = 0.0;
        for i in 0..count {
            let x_i = mole_fractions[i];
            if x_i == 0.0 {
                continue;
            }
            for j in 0..count {
                let x_j = mole_fractions[j];
                if x_j == 0.0 {
                    continue;
                }
                let k_ij = self.k_ij_matrix[i * count + j];
                da_mix_dt += x_i
                    * x_j
                    * (1.0 - k_ij)
                    * (ds_dt_values[i] * s_values[j] + s_values[i] * ds_dt_values[j]);
            }
        }

        let log_term = log_root_term(eval.compressibility_factor, eval.dimensionless_b)?;
        let h_res = r * t * (eval.compressibility_factor - 1.0)
            + ((t * da_mix_dt - eval.mixture_a_pa_m6_per_mol2)
                / (2.0 * SQRT_2 * eval.mixture_b_m3_per_mol))
                * log_term;
        if !h_res.is_finite() {
            return Err(
                RfError::thermo("PR76 residual molar enthalpy became non-finite")
                    .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
            );
        }
        Ok(h_res)
    }

    /// Evaluate the PR76 cubic EOS at `(temperature_k, pressure_pa, mole_fractions)`
    /// using the requested root selection rule.
    pub fn evaluate_phase(
        &self,
        temperature_k: f64,
        pressure_pa: f64,
        mole_fractions: &[f64],
        root_preference: PrPhaseRootPreference,
    ) -> RfResult<Pr76PhaseEvaluation> {
        self.validate_temperature_k(temperature_k)?;
        self.validate_pressure_pa(pressure_pa)?;
        self.validate_composition(mole_fractions)?;

        let r = self.parameters.gas_constant().value_j_per_mol_k;
        let rt = r * temperature_k;
        let components = self.parameters.components();
        let count = components.len();

        let mut a_pure = Vec::with_capacity(count);
        let mut b_pure = Vec::with_capacity(count);
        let mut molar_mass_mixture = 0.0;

        for (component, &x_i) in components.iter().zip(mole_fractions.iter()) {
            let kappa = pr76_kappa(component.acentric_factor);
            let sqrt_tr = (temperature_k / component.critical_temperature_k).sqrt();
            let alpha_root = 1.0 + kappa * (1.0 - sqrt_tr);
            let alpha = alpha_root * alpha_root;
            let a_i = PR76_OMEGA_A * (r * component.critical_temperature_k).powi(2) * alpha
                / component.critical_pressure_pa;
            let b_i = PR76_OMEGA_B * r * component.critical_temperature_k
                / component.critical_pressure_pa;

            if !a_i.is_finite() || a_i < 0.0 || !b_i.is_finite() || b_i <= 0.0 {
                return Err(RfError::thermo(format!(
                    "PR76 pure-component parameters for `{}` produced non-physical a_i or b_i at {temperature_k} K",
                    component.id
                ))
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
                .with_related_component_id(component.id.clone()));
            }
            a_pure.push(a_i);
            b_pure.push(b_i);
            molar_mass_mixture += x_i * component.molar_mass_kg_per_mol;
        }

        let mut a_sqrt = Vec::with_capacity(count);
        for &a_i in &a_pure {
            a_sqrt.push(a_i.sqrt());
        }

        let mut b_mix = 0.0;
        let mut a_mix = 0.0;
        let mut sum_x_aij = vec![0.0; count];

        for i in 0..count {
            b_mix += mole_fractions[i] * b_pure[i];
            let mut row_sum = 0.0;
            for j in 0..count {
                let k_ij = self.k_ij_matrix[i * count + j];
                let a_ij = a_sqrt[i] * a_sqrt[j] * (1.0 - k_ij);
                row_sum += mole_fractions[j] * a_ij;
            }
            sum_x_aij[i] = row_sum;
            a_mix += mole_fractions[i] * row_sum;
        }

        if !b_mix.is_finite() || b_mix <= 0.0 || !a_mix.is_finite() {
            return Err(RfError::thermo(
                "PR76 mixture parameters a_m or b_m are non-physical or non-finite",
            )
            .with_diagnostic_code("thermo.pr76.invalid_mixture_parameter"));
        }

        let dimensionless_a = a_mix * pressure_pa / (rt * rt);
        let dimensionless_b = b_mix * pressure_pa / rt;
        if !dimensionless_a.is_finite() || !dimensionless_b.is_finite() || dimensionless_b <= 0.0 {
            return Err(RfError::thermo(
                "PR76 dimensionless parameters A or B are non-finite or non-positive",
            )
            .with_diagnostic_code("thermo.pr76.non_finite_evaluation"));
        }

        let raw_roots = solve_pr_cubic_real_roots(dimensionless_a, dimensionless_b)?;
        let mut physical_roots = Vec::with_capacity(raw_roots.len());
        for z in raw_roots {
            if z > dimensionless_b {
                let molar_volume = z * rt / pressure_pa;
                let residual_gibbs = residual_gibbs_over_rt(z, dimensionless_a, dimensionless_b)?;
                if molar_volume.is_finite() && molar_volume > 0.0 && residual_gibbs.is_finite() {
                    physical_roots.push(Pr76RootCandidate {
                        compressibility_factor: z,
                        residual_gibbs_over_rt: residual_gibbs,
                        molar_volume_m3_per_mol: molar_volume,
                    });
                }
            }
        }

        if physical_roots.is_empty() {
            return Err(RfError::thermo(format!(
                "PR76 cubic equation yielded no physical root with Z > B at {temperature_k} K and {pressure_pa} Pa"
            ))
            .with_diagnostic_code("thermo.pr76.no_physical_root"));
        }

        let selected_root = select_physical_root(&physical_roots, root_preference);
        let z = selected_root.compressibility_factor;
        let ln_phi = compute_ln_fugacity_coefficients(
            z,
            dimensionless_b,
            rt,
            a_mix,
            b_mix,
            &b_pure,
            &sum_x_aij,
        )?;

        let mut fugacity_coefficients = Vec::with_capacity(count);
        for &ln_value in &ln_phi {
            let phi = ln_value.exp();
            if !phi.is_finite() || phi <= 0.0 {
                return Err(RfError::thermo(
                    "PR76 fugacity coefficient overflowed or became non-positive",
                )
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation"));
            }
            fugacity_coefficients.push(phi);
        }

        let molar_volume_m3_per_mol = selected_root.molar_volume_m3_per_mol;
        let molar_density_mol_per_m3 = 1.0 / molar_volume_m3_per_mol;
        let mass_density_kg_per_m3 = molar_density_mol_per_m3 * molar_mass_mixture;
        if !molar_density_mol_per_m3.is_finite()
            || molar_density_mol_per_m3 <= 0.0
            || !mass_density_kg_per_m3.is_finite()
            || mass_density_kg_per_m3 <= 0.0
        {
            return Err(RfError::thermo(
                "PR76 density evaluation produced non-finite or non-positive values",
            )
            .with_diagnostic_code("thermo.pr76.non_finite_evaluation"));
        }

        Ok(Pr76PhaseEvaluation {
            temperature_k,
            pressure_pa,
            selected_root,
            physical_roots,
            compressibility_factor: z,
            molar_volume_m3_per_mol,
            molar_density_mol_per_m3,
            mass_density_kg_per_m3,
            residual_gibbs_over_rt: selected_root.residual_gibbs_over_rt,
            ln_fugacity_coefficients: ln_phi,
            fugacity_coefficients,
            dimensionless_a,
            dimensionless_b,
            mixture_a_pa_m6_per_mol2: a_mix,
            mixture_b_m3_per_mol: b_mix,
        })
    }
}

/// Peng-Robinson (1976) acentric factor polynomial:
/// `kappa = 0.37464 + 1.54226 * omega - 0.26992 * omega^2`.
pub fn pr76_kappa(acentric_factor: f64) -> f64 {
    0.37464 + 1.54226 * acentric_factor - 0.26992 * acentric_factor * acentric_factor
}

/// Solve `Z^3 + c2 * Z^2 + c1 * Z + c0 = 0` for all distinct real roots (sorted ascending),
/// polishing each root against the original cubic polynomial.
fn solve_pr_cubic_real_roots(dimensionless_a: f64, dimensionless_b: f64) -> RfResult<Vec<f64>> {
    let c2 = dimensionless_b - 1.0;
    let c1 = dimensionless_a - 3.0 * dimensionless_b * dimensionless_b - 2.0 * dimensionless_b;
    let c0 = dimensionless_b.powi(3) + dimensionless_b.powi(2) - dimensionless_a * dimensionless_b;

    if !c2.is_finite() || !c1.is_finite() || !c0.is_finite() {
        return Err(
            RfError::thermo("PR76 cubic polynomial coefficients became non-finite")
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
        );
    }

    let shift = c2 / 3.0;
    let p = c1 - c2 * c2 / 3.0;
    let q = (2.0 * c2.powi(3)) / 27.0 - (c2 * c1) / 3.0 + c0;
    let half_q = 0.5 * q;
    let third_p = p / 3.0;
    let discriminant = half_q * half_q + third_p.powi(3);

    let mut roots = Vec::with_capacity(3);
    if discriminant > 0.0 {
        let sqrt_disc = discriminant.sqrt();
        let u = (-half_q + sqrt_disc).cbrt();
        let v = (-half_q - sqrt_disc).cbrt();
        roots.push(u + v - shift);
    } else if p >= 0.0 {
        // Triple root at t = 0 (only occurs when p == 0 and q == 0 up to rounding).
        roots.push(-shift);
    } else {
        let radius = (-third_p).sqrt();
        let denom = radius * radius * radius;
        let cos_arg = if denom > 0.0 {
            (-half_q / denom).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let theta = cos_arg.acos();
        let two_r = 2.0 * radius;
        roots.push(two_r * (theta / 3.0).cos() - shift);
        roots.push(two_r * ((theta + 2.0 * PI) / 3.0).cos() - shift);
        roots.push(two_r * ((theta + 4.0 * PI) / 3.0).cos() - shift);
    }

    let mut polished = Vec::with_capacity(roots.len());
    for initial in roots {
        if initial.is_finite() {
            polished.push(polish_cubic_root(initial, c2, c1, c0));
        }
    }
    polished.sort_by(|a, b| a.total_cmp(b));

    let mut unique: Vec<f64> = Vec::with_capacity(polished.len());
    for root in polished {
        let duplicate = unique.last().is_some_and(|&prev| {
            let scale = 1.0_f64.max(prev.abs()).max(root.abs());
            (root - prev).abs() <= ROOT_DEDUP_TOLERANCE * scale
        });
        if !duplicate {
            unique.push(root);
        }
    }

    Ok(unique)
}

fn eval_cubic_and_derivative(z: f64, c2: f64, c1: f64, c0: f64) -> (f64, f64) {
    let f = ((z + c2) * z + c1) * z + c0;
    let df = (3.0 * z + 2.0 * c2) * z + c1;
    (f, df)
}

fn polish_cubic_root(initial: f64, c2: f64, c1: f64, c0: f64) -> f64 {
    let mut z = initial;
    let (mut best_f, _) = eval_cubic_and_derivative(z, c2, c1, c0);
    let mut best_z = z;

    for _ in 0..MAX_ROOT_POLISH_ITERATIONS {
        let (f, df) = eval_cubic_and_derivative(z, c2, c1, c0);
        let z_abs = z.abs();
        let term_scale = z_abs.powi(3) + c2.abs() * z_abs * z_abs + c1.abs() * z_abs + c0.abs();
        if f.abs() <= 4.0 * f64::EPSILON * term_scale.max(f64::MIN_POSITIVE) {
            return best_z;
        }
        if !df.is_finite() || df.abs() <= f64::MIN_POSITIVE {
            break;
        }
        let next = z - f / df;
        if !next.is_finite() {
            break;
        }
        let (next_f, _) = eval_cubic_and_derivative(next, c2, c1, c0);
        if next_f.abs() < best_f.abs() {
            best_f = next_f;
            best_z = next;
        }
        if (next - z).abs() <= 4.0 * f64::EPSILON * next.abs().max(f64::MIN_POSITIVE) {
            return best_z;
        }
        z = next;
    }

    best_z
}

fn log_root_term(z: f64, dimensionless_b: f64) -> RfResult<f64> {
    let numerator = z + (1.0 + SQRT_2) * dimensionless_b;
    let denominator = z + (1.0 - SQRT_2) * dimensionless_b;
    if !numerator.is_finite() || !denominator.is_finite() || numerator <= 0.0 || denominator <= 0.0
    {
        return Err(RfError::thermo(
            "PR76 logarithmic volume factor is non-positive for candidate root",
        )
        .with_diagnostic_code("thermo.pr76.non_finite_evaluation"));
    }
    let ratio = numerator / denominator;
    let value = ratio.ln();
    if !value.is_finite() {
        return Err(
            RfError::thermo("PR76 logarithmic volume factor produced a non-finite value")
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
        );
    }
    Ok(value)
}

fn residual_gibbs_over_rt(z: f64, dimensionless_a: f64, dimensionless_b: f64) -> RfResult<f64> {
    let z_minus_b = z - dimensionless_b;
    if !z_minus_b.is_finite() || z_minus_b <= 0.0 {
        return Err(RfError::thermo("PR76 residual Gibbs energy requires Z > B")
            .with_diagnostic_code("thermo.pr76.no_physical_root"));
    }
    let log_term = log_root_term(z, dimensionless_b)?;
    let value = (z - 1.0)
        - z_minus_b.ln()
        - (dimensionless_a / (2.0 * SQRT_2 * dimensionless_b)) * log_term;
    if !value.is_finite() {
        return Err(
            RfError::thermo("PR76 residual Gibbs energy became non-finite")
                .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
        );
    }
    Ok(value)
}

fn select_physical_root(
    physical_roots: &[Pr76RootCandidate],
    preference: PrPhaseRootPreference,
) -> Pr76RootCandidate {
    debug_assert!(!physical_roots.is_empty());
    if physical_roots.len() == 1 {
        return physical_roots[0];
    }
    let liquid_like = physical_roots[0];
    let vapor_like = physical_roots[physical_roots.len() - 1];
    match preference {
        PrPhaseRootPreference::LiquidLike => liquid_like,
        PrPhaseRootPreference::VaporLike => vapor_like,
        PrPhaseRootPreference::MinimumGibbs => {
            if liquid_like.residual_gibbs_over_rt <= vapor_like.residual_gibbs_over_rt {
                liquid_like
            } else {
                vapor_like
            }
        }
    }
}

fn compute_ln_fugacity_coefficients(
    z: f64,
    dimensionless_b: f64,
    rt: f64,
    a_mix: f64,
    b_mix: f64,
    b_pure: &[f64],
    sum_x_aij: &[f64],
) -> RfResult<Vec<f64>> {
    let z_minus_b = z - dimensionless_b;
    let ln_z_minus_b = z_minus_b.ln();
    let log_term = log_root_term(z, dimensionless_b)?;
    let denominator = 2.0 * SQRT_2 * b_mix * rt;

    let mut result = Vec::with_capacity(b_pure.len());
    for (&b_i, &sum_aij) in b_pure.iter().zip(sum_x_aij.iter()) {
        let b_ratio = b_i / b_mix;
        let attractive_term = ((2.0 * sum_aij - a_mix * b_ratio) / denominator) * log_term;

        let ln_phi_i = b_ratio * (z - 1.0) - ln_z_minus_b - attractive_term;
        if !ln_phi_i.is_finite() {
            return Err(
                RfError::thermo("PR76 log fugacity coefficient became non-finite")
                    .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
            );
        }
        result.push(ln_phi_i);
    }

    Ok(result)
}
