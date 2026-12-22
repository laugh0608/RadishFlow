//! Piecewise ideal-gas heat capacity integration and total molar enthalpy for PR76.
//!
//! Enforces explicit temperature validity intervals, seam continuity checks,
//! explicit reference states and strict no-extrapolation boundaries.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use rf_types::{ComponentId, RfError, RfResult};

use super::{ParameterProvenance, Pr76Eos, Pr76PhaseEvaluation, PrPhaseRootPreference};
use crate::MOLE_FRACTION_SUM_TOLERANCE;

const DEFAULT_SEAM_CONTINUITY_TOLERANCE_J_PER_MOL_K: f64 = 1e-3;

/// Reference temperature and reference ideal-gas molar enthalpy (`J / mol`) for a component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnthalpyReferenceState {
    pub reference_temperature_k: f64,
    pub reference_enthalpy_j_per_mol: f64,
}

impl EnthalpyReferenceState {
    pub fn zero_at(reference_temperature_k: f64) -> Self {
        Self {
            reference_temperature_k,
            reference_enthalpy_j_per_mol: 0.0,
        }
    }

    pub fn new(reference_temperature_k: f64, reference_enthalpy_j_per_mol: f64) -> Self {
        Self {
            reference_temperature_k,
            reference_enthalpy_j_per_mol,
        }
    }
}

/// One temperature segment of an ideal-gas molar heat capacity correlation in SI units:
/// `Cp^ig(T) = c_{-2}*T^-2 + c_{-1}*T^-1 + c0 + c1*T + c2*T^2 + c3*T^3 + c4*T^4`
/// (`J / (mol * K)`), covering both standard 5-term polynomials (`c_{-2} = c_{-1} = 0`)
/// and NASA Glenn CEA 9-coefficient ideal-gas `Cp` intervals.
#[derive(Debug, Clone, PartialEq)]
pub struct IdealGasCpSegment {
    pub temperature_range_k: RangeInclusive<f64>,
    pub negative_power_coefficients: [f64; 2],
    pub coefficients: [f64; 5],
}

impl IdealGasCpSegment {
    pub fn polynomial(temperature_range_k: RangeInclusive<f64>, coefficients: [f64; 5]) -> Self {
        Self {
            temperature_range_k,
            negative_power_coefficients: [0.0, 0.0],
            coefficients,
        }
    }

    pub fn constant(temperature_range_k: RangeInclusive<f64>, cp_j_per_mol_k: f64) -> Self {
        Self {
            temperature_range_k,
            negative_power_coefficients: [0.0, 0.0],
            coefficients: [cp_j_per_mol_k, 0.0, 0.0, 0.0, 0.0],
        }
    }

    /// Construct a NASA-9 style segment directly in SI units (`J / (mol * K)`):
    /// `[c_{-2}, c_{-1}, c0, c1, c2, c3, c4]`.
    pub fn nasa9_si(temperature_range_k: RangeInclusive<f64>, coefficients: [f64; 7]) -> Self {
        let [c_neg2, c_neg1, c0, c1, c2, c3, c4] = coefficients;
        Self {
            temperature_range_k,
            negative_power_coefficients: [c_neg2, c_neg1],
            coefficients: [c0, c1, c2, c3, c4],
        }
    }

    /// Construct a segment from dimensionless NASA Glenn CEA 9-coefficient `Cp^ig(T) / R`
    /// parameters `[a1, a2, a3, a4, a5, a6, a7]` multiplied by a validated gas constant `R`
    /// (`J / (mol * K)`).
    pub fn nasa9_dimensionless(
        temperature_range_k: RangeInclusive<f64>,
        dimensionless_coefficients: [f64; 7],
        gas_constant_j_per_mol_k: f64,
    ) -> RfResult<Self> {
        if !gas_constant_j_per_mol_k.is_finite() || gas_constant_j_per_mol_k <= 0.0 {
            return Err(RfError::invalid_input(
                "gas constant for dimensionless NASA9 Cp conversion must be finite and positive",
            )
            .with_diagnostic_code("thermo.pr76.invalid_gas_constant"));
        }
        let mut scaled = [0.0_f64; 7];
        for (dst, src) in scaled.iter_mut().zip(dimensionless_coefficients) {
            if !src.is_finite() {
                return Err(RfError::invalid_input(
                    "dimensionless NASA9 Cp coefficients must be finite",
                )
                .with_diagnostic_code("thermo.pr76.invalid_cp_model"));
            }
            *dst = src * gas_constant_j_per_mol_k;
        }
        Ok(Self::nasa9_si(temperature_range_k, scaled))
    }

    pub fn cp_j_per_mol_k(&self, temperature_k: f64) -> f64 {
        let [c_neg2, c_neg1] = self.negative_power_coefficients;
        let [c0, c1, c2, c3, c4] = self.coefficients;
        let poly = (((c4 * temperature_k + c3) * temperature_k + c2) * temperature_k + c1)
            * temperature_k
            + c0;
        if c_neg2 == 0.0 && c_neg1 == 0.0 {
            poly
        } else {
            let inv_t = 1.0 / temperature_k;
            (c_neg2 * inv_t + c_neg1) * inv_t + poly
        }
    }

    /// Exact analytical integral `int_{t_from}^{t_to} Cp^ig(T) dT` in `J / mol`.
    pub fn integrate_enthalpy_j_per_mol(&self, t_from_k: f64, t_to_k: f64) -> f64 {
        let poly_integral = self.poly_antiderivative(t_to_k) - self.poly_antiderivative(t_from_k);
        let [c_neg2, c_neg1] = self.negative_power_coefficients;
        if c_neg2 == 0.0 && c_neg1 == 0.0 {
            poly_integral
        } else {
            let neg2_integral = c_neg2 * (t_to_k - t_from_k) / (t_from_k * t_to_k);
            let neg1_integral = c_neg1 * (t_to_k / t_from_k).ln();
            neg2_integral + neg1_integral + poly_integral
        }
    }

    fn poly_antiderivative(&self, t: f64) -> f64 {
        let [c0, c1, c2, c3, c4] = self.coefficients;
        t * (c0 + t * (0.5 * c1 + t * ((1.0 / 3.0) * c2 + t * (0.25 * c3 + t * (0.2 * c4)))))
    }
}

/// Validated piecewise ideal-gas enthalpy model for a single component.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentIdealGasEnthalpyModel {
    component_id: ComponentId,
    segments: Vec<IdealGasCpSegment>,
    reference: EnthalpyReferenceState,
    provenance: ParameterProvenance,
    max_seam_discontinuity_j_per_mol_k: f64,
}

impl ComponentIdealGasEnthalpyModel {
    pub fn new(
        component_id: impl Into<ComponentId>,
        segments: Vec<IdealGasCpSegment>,
        reference: EnthalpyReferenceState,
        provenance: ParameterProvenance,
    ) -> RfResult<Self> {
        Self::with_seam_tolerance(
            component_id,
            segments,
            reference,
            provenance,
            DEFAULT_SEAM_CONTINUITY_TOLERANCE_J_PER_MOL_K,
        )
    }

    pub fn with_seam_tolerance(
        component_id: impl Into<ComponentId>,
        segments: Vec<IdealGasCpSegment>,
        reference: EnthalpyReferenceState,
        provenance: ParameterProvenance,
        max_allowed_seam_discontinuity_j_per_mol_k: f64,
    ) -> RfResult<Self> {
        let component_id = component_id.into();
        if component_id.as_str().trim().is_empty() {
            return Err(RfError::invalid_input(
                "ideal-gas enthalpy component ID must not be empty",
            )
            .with_diagnostic_code("thermo.pr76.invalid_component_id"));
        }
        if provenance.source_id.trim().is_empty() || provenance.dataset_version.trim().is_empty() {
            return Err(RfError::invalid_input(format!(
                "ideal-gas enthalpy provenance for `{component_id}` requires non-empty source_id and dataset_version"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_provenance")
            .with_related_component_id(component_id));
        }
        if !max_allowed_seam_discontinuity_j_per_mol_k.is_finite()
            || max_allowed_seam_discontinuity_j_per_mol_k < 0.0
        {
            return Err(RfError::invalid_input(
                "ideal-gas Cp seam continuity tolerance must be finite and non-negative",
            )
            .with_diagnostic_code("thermo.pr76.invalid_cp_model")
            .with_related_component_id(component_id));
        }
        if !reference.reference_temperature_k.is_finite()
            || reference.reference_temperature_k <= 0.0
            || !reference.reference_enthalpy_j_per_mol.is_finite()
        {
            return Err(RfError::invalid_input(format!(
                "ideal-gas enthalpy reference state for `{component_id}` requires positive finite reference temperature and finite reference enthalpy"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_reference_state")
            .with_related_component_id(component_id));
        }
        if segments.is_empty() {
            return Err(RfError::invalid_input(format!(
                "ideal-gas enthalpy model for `{component_id}` requires at least one Cp segment"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_cp_model")
            .with_related_component_id(component_id));
        }

        let mut max_seam_discontinuity = 0.0_f64;
        for (idx, segment) in segments.iter().enumerate() {
            let start = *segment.temperature_range_k.start();
            let end = *segment.temperature_range_k.end();
            if !start.is_finite() || !end.is_finite() || start <= 0.0 || start >= end {
                return Err(RfError::invalid_input(format!(
                    "ideal-gas Cp segment #{idx} for `{component_id}` requires an increasing positive finite temperature range"
                ))
                .with_diagnostic_code("thermo.pr76.invalid_cp_model")
                .with_related_component_id(component_id));
            }
            if segment
                .negative_power_coefficients
                .iter()
                .any(|c| !c.is_finite())
                || segment.coefficients.iter().any(|c| !c.is_finite())
            {
                return Err(RfError::invalid_input(format!(
                    "ideal-gas Cp segment #{idx} for `{component_id}` contains non-finite coefficients"
                ))
                .with_diagnostic_code("thermo.pr76.invalid_cp_model")
                .with_related_component_id(component_id));
            }
            // Check physical positivity across endpoints and interior quartiles.
            let span = end - start;
            for sample_t in [
                start,
                start + 0.25 * span,
                0.5 * (start + end),
                start + 0.75 * span,
                end,
            ] {
                let cp = segment.cp_j_per_mol_k(sample_t);
                if !cp.is_finite() || cp <= 0.0 {
                    return Err(RfError::thermo(format!(
                        "ideal-gas Cp for `{component_id}` is non-positive ({cp}) at {sample_t} K in segment #{idx}"
                    ))
                    .with_diagnostic_code("thermo.pr76.invalid_cp_model")
                    .with_related_component_id(component_id));
                }
            }
            if idx > 0 {
                let prev = &segments[idx - 1];
                let prev_end = *prev.temperature_range_k.end();
                if prev_end != start {
                    return Err(RfError::invalid_input(format!(
                        "ideal-gas Cp segments #{} and #{idx} for `{component_id}` must meet contiguously without gaps or overlaps ({prev_end} K vs {start} K)",
                        idx - 1
                    ))
                    .with_diagnostic_code("thermo.pr76.cp_segment_gap_or_overlap")
                    .with_related_component_id(component_id));
                }
                let cp_left = prev.cp_j_per_mol_k(prev_end);
                let cp_right = segment.cp_j_per_mol_k(start);
                let seam_jump = (cp_left - cp_right).abs();
                if seam_jump > max_allowed_seam_discontinuity_j_per_mol_k {
                    return Err(RfError::thermo(format!(
                        "ideal-gas Cp seam discontinuity for `{component_id}` at {start} K is {seam_jump:e} J/(mol*K), exceeding tolerance {:e}",
                        max_allowed_seam_discontinuity_j_per_mol_k
                    ))
                    .with_diagnostic_code("thermo.pr76.cp_seam_discontinuity")
                    .with_related_component_id(component_id));
                }
                max_seam_discontinuity = max_seam_discontinuity.max(seam_jump);
            }
        }

        let overall_min = *segments[0].temperature_range_k.start();
        let overall_max = *segments[segments.len() - 1].temperature_range_k.end();
        if !(overall_min..=overall_max).contains(&reference.reference_temperature_k) {
            return Err(RfError::invalid_input(format!(
                "reference temperature {} K for `{component_id}` lies outside declared Cp domain [{overall_min}, {overall_max}] K; extrapolation is forbidden",
                reference.reference_temperature_k
            ))
            .with_diagnostic_code("thermo.pr76.reference_temperature_outside_cp_domain")
            .with_related_component_id(component_id));
        }

        Ok(Self {
            component_id,
            segments,
            reference,
            provenance,
            max_seam_discontinuity_j_per_mol_k: max_seam_discontinuity,
        })
    }

    pub fn component_id(&self) -> &ComponentId {
        &self.component_id
    }

    pub fn segments(&self) -> &[IdealGasCpSegment] {
        &self.segments
    }

    pub fn reference(&self) -> EnthalpyReferenceState {
        self.reference
    }

    pub fn provenance(&self) -> &ParameterProvenance {
        &self.provenance
    }

    pub fn max_seam_discontinuity_j_per_mol_k(&self) -> f64 {
        self.max_seam_discontinuity_j_per_mol_k
    }

    pub fn temperature_domain_k(&self) -> RangeInclusive<f64> {
        let start = *self.segments[0].temperature_range_k.start();
        let end = *self.segments[self.segments.len() - 1]
            .temperature_range_k
            .end();
        start..=end
    }

    /// Evaluate ideal-gas heat capacity `Cp^ig(T)` in `J / (mol * K)`, rejecting out-of-domain temperatures.
    pub fn cp_j_per_mol_k(&self, temperature_k: f64) -> RfResult<f64> {
        let idx = self.locate_segment(temperature_k)?;
        let cp = self.segments[idx].cp_j_per_mol_k(temperature_k);
        if !cp.is_finite() || cp <= 0.0 {
            return Err(RfError::thermo(format!(
                "ideal-gas Cp for `{}` became non-positive or non-finite at {temperature_k} K",
                self.component_id
            ))
            .with_diagnostic_code("thermo.pr76.invalid_cp_model")
            .with_related_component_id(self.component_id.clone()));
        }
        Ok(cp)
    }

    /// Evaluate ideal-gas molar enthalpy `h^ig(T) = h_ref + int_{T_ref}^{T} Cp^ig(u) du` in `J / mol`.
    pub fn molar_enthalpy_j_per_mol(&self, temperature_k: f64) -> RfResult<f64> {
        let target_idx = self.locate_segment(temperature_k)?;
        let ref_t = self.reference.reference_temperature_k;
        let ref_idx = self.locate_segment(ref_t)?;

        let integral = if target_idx == ref_idx {
            self.segments[target_idx].integrate_enthalpy_j_per_mol(ref_t, temperature_k)
        } else if target_idx > ref_idx {
            let mut sum = self.segments[ref_idx].integrate_enthalpy_j_per_mol(
                ref_t,
                *self.segments[ref_idx].temperature_range_k.end(),
            );
            for seg in &self.segments[(ref_idx + 1)..target_idx] {
                sum += seg.integrate_enthalpy_j_per_mol(
                    *seg.temperature_range_k.start(),
                    *seg.temperature_range_k.end(),
                );
            }
            sum += self.segments[target_idx].integrate_enthalpy_j_per_mol(
                *self.segments[target_idx].temperature_range_k.start(),
                temperature_k,
            );
            sum
        } else {
            let mut sum = self.segments[ref_idx].integrate_enthalpy_j_per_mol(
                ref_t,
                *self.segments[ref_idx].temperature_range_k.start(),
            );
            for seg in self.segments[(target_idx + 1)..ref_idx].iter().rev() {
                sum += seg.integrate_enthalpy_j_per_mol(
                    *seg.temperature_range_k.end(),
                    *seg.temperature_range_k.start(),
                );
            }
            sum += self.segments[target_idx].integrate_enthalpy_j_per_mol(
                *self.segments[target_idx].temperature_range_k.end(),
                temperature_k,
            );
            sum
        };

        let enthalpy = self.reference.reference_enthalpy_j_per_mol + integral;
        if !enthalpy.is_finite() {
            return Err(RfError::thermo(format!(
                "ideal-gas molar enthalpy for `{}` became non-finite at {temperature_k} K",
                self.component_id
            ))
            .with_diagnostic_code("thermo.pr76.non_finite_evaluation")
            .with_related_component_id(self.component_id.clone()));
        }
        Ok(enthalpy)
    }

    fn locate_segment(&self, temperature_k: f64) -> RfResult<usize> {
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return Err(RfError::invalid_input(
                "temperature must be a finite value greater than zero kelvin",
            )
            .with_diagnostic_code("thermo.pr76.invalid_state"));
        }
        for (idx, seg) in self.segments.iter().enumerate() {
            if seg.temperature_range_k.contains(&temperature_k) {
                return Ok(idx);
            }
        }
        let domain = self.temperature_domain_k();
        Err(RfError::thermo(format!(
            "temperature {temperature_k} K is outside declared ideal-gas Cp domain [{}, {}] K for `{}`; extrapolation is forbidden",
            domain.start(),
            domain.end(),
            self.component_id
        ))
        .with_diagnostic_code("thermo.pr76.temperature_outside_cp_domain")
        .with_related_component_id(self.component_id.clone()))
    }
}

/// Complete single-phase enthalpy evaluation combining ideal-gas and PR76 residual enthalpy.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76PhaseEnthalpyEvaluation {
    pub eos_evaluation: Pr76PhaseEvaluation,
    pub ideal_gas_molar_enthalpy_j_per_mol: f64,
    pub residual_molar_enthalpy_j_per_mol: f64,
    pub molar_enthalpy_j_per_mol: f64,
}

/// Complete PR76 enthalpy model pairing a validated `Pr76Eos` with per-component
/// piecewise ideal-gas enthalpy models.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76EnthalpyModel {
    eos: Pr76Eos,
    ideal_gas_models: Vec<ComponentIdealGasEnthalpyModel>,
    common_temperature_domain_k: RangeInclusive<f64>,
}

impl Pr76EnthalpyModel {
    pub fn new(
        eos: Pr76Eos,
        component_models: Vec<ComponentIdealGasEnthalpyModel>,
    ) -> RfResult<Self> {
        let mut by_id = BTreeMap::new();
        for model in component_models {
            let id = model.component_id().clone();
            if eos.parameters().component(&id).is_none() {
                return Err(RfError::missing_entity("PR76 component", &id)
                    .with_diagnostic_code("thermo.pr76.unknown_cp_component")
                    .with_related_component_id(id));
            }
            if by_id.insert(id.clone(), model).is_some() {
                return Err(RfError::duplicate_id("PR76 ideal-gas Cp component", &id)
                    .with_diagnostic_code("thermo.pr76.duplicate_cp_component")
                    .with_related_component_id(id));
            }
        }

        let mut ordered = Vec::with_capacity(eos.parameters().components().len());
        let mut common_low = f64::NEG_INFINITY;
        let mut common_high = f64::INFINITY;

        for component in eos.parameters().components() {
            let model = by_id.remove(&component.id).ok_or_else(|| {
                RfError::thermo(format!(
                    "component `{}` is missing an ideal-gas Cp enthalpy model",
                    component.id
                ))
                .with_diagnostic_code("thermo.pr76.missing_cp_model")
                .with_related_component_id(component.id.clone())
            })?;
            let domain = model.temperature_domain_k();
            common_low = common_low.max(*domain.start());
            common_high = common_high.min(*domain.end());
            ordered.push(model);
        }

        if !common_low.is_finite() || !common_high.is_finite() || common_low >= common_high {
            return Err(RfError::invalid_input(format!(
                "PR76 component ideal-gas Cp temperature domains have no positive overlapping interval ({common_low} K ..= {common_high} K)"
            ))
            .with_diagnostic_code("thermo.pr76.empty_common_cp_domain"));
        }

        Ok(Self {
            eos,
            ideal_gas_models: ordered,
            common_temperature_domain_k: common_low..=common_high,
        })
    }

    pub fn eos(&self) -> &Pr76Eos {
        &self.eos
    }

    pub fn ideal_gas_models(&self) -> &[ComponentIdealGasEnthalpyModel] {
        &self.ideal_gas_models
    }

    pub fn common_temperature_domain_k(&self) -> RangeInclusive<f64> {
        self.common_temperature_domain_k.clone()
    }

    /// Mixture ideal-gas molar enthalpy `sum_i x_i h_i^ig(T)` in `J / mol`.
    pub fn ideal_gas_molar_enthalpy_j_per_mol(
        &self,
        temperature_k: f64,
        mole_fractions: &[f64],
    ) -> RfResult<f64> {
        validate_composition(mole_fractions, self.ideal_gas_models.len())?;
        let mut total = 0.0;
        for (model, &x_i) in self.ideal_gas_models.iter().zip(mole_fractions.iter()) {
            if x_i == 0.0 {
                continue;
            }
            total += x_i * model.molar_enthalpy_j_per_mol(temperature_k)?;
        }
        if !total.is_finite() {
            return Err(
                RfError::thermo("mixture ideal-gas molar enthalpy became non-finite")
                    .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
            );
        }
        Ok(total)
    }

    /// Evaluate total molar enthalpy `h = h^ig(T, x) + h^res(T, P, x; Z)` from an existing EOS evaluation.
    pub fn total_molar_enthalpy_from_eos_evaluation(
        &self,
        eval: &Pr76PhaseEvaluation,
        mole_fractions: &[f64],
    ) -> RfResult<Pr76PhaseEnthalpyEvaluation> {
        let h_ig = self.ideal_gas_molar_enthalpy_j_per_mol(eval.temperature_k, mole_fractions)?;
        let h_res = self.eos.evaluate_residual_enthalpy(eval, mole_fractions)?;
        let h_total = h_ig + h_res;
        if !h_total.is_finite() {
            return Err(
                RfError::thermo("PR76 total phase molar enthalpy became non-finite")
                    .with_diagnostic_code("thermo.pr76.non_finite_evaluation"),
            );
        }
        Ok(Pr76PhaseEnthalpyEvaluation {
            eos_evaluation: eval.clone(),
            ideal_gas_molar_enthalpy_j_per_mol: h_ig,
            residual_molar_enthalpy_j_per_mol: h_res,
            molar_enthalpy_j_per_mol: h_total,
        })
    }

    /// Evaluate phase EOS state and total molar enthalpy in one step.
    pub fn evaluate_phase_enthalpy(
        &self,
        temperature_k: f64,
        pressure_pa: f64,
        mole_fractions: &[f64],
        root_preference: PrPhaseRootPreference,
    ) -> RfResult<Pr76PhaseEnthalpyEvaluation> {
        let eval =
            self.eos
                .evaluate_phase(temperature_k, pressure_pa, mole_fractions, root_preference)?;
        self.total_molar_enthalpy_from_eos_evaluation(&eval, mole_fractions)
    }
}

fn validate_composition(mole_fractions: &[f64], expected_count: usize) -> RfResult<()> {
    if mole_fractions.len() != expected_count {
        return Err(RfError::invalid_input(format!(
            "expected {expected_count} mole fractions, received {}",
            mole_fractions.len()
        ))
        .with_diagnostic_code("thermo.pr76.invalid_composition"));
    }
    if mole_fractions.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(
            RfError::invalid_input("mole fractions must be finite non-negative values")
                .with_diagnostic_code("thermo.pr76.invalid_composition"),
        );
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
