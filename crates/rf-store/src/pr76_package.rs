//! Version-2 stored property package payload contract for Peng-Robinson 1976 (PR76).
//!
//! Coexists with v1 [`crate::StoredPropertyPackagePayload`] without modifying any v1 wire
//! bytes, manifest schema, or legacy ideal-solution package path.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use rf_types::{ComponentId, RfError, RfResult};
use serde::{Deserialize, Serialize};

use crate::integrity::{
    StoredPropertyPackagePayloadIntegrity, pr76_property_package_payload_integrity,
};
use crate::package_cache::{
    StoredPackageError, StoredPackageFailureStage, StoredPropertyPackageManifest,
};
use crate::staged_file::{FileOverwritePolicy, map_io_error, write_staged_file};

pub const STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND: &str =
    "radishflow.pr76-property-package-payload";
pub const STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StoredPrEquationVariant {
    #[serde(rename = "PR76")]
    Pr1976,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StoredPrMixingRule {
    #[serde(rename = "classic_van_der_waals")]
    ClassicVanDerWaals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StoredParameterBasisKind {
    Cited,
    SyntheticTest,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredParameterProvenance {
    pub source_id: String,
    pub dataset_version: String,
    pub basis: StoredParameterBasisKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl StoredParameterProvenance {
    pub fn new(
        source_id: impl Into<String>,
        dataset_version: impl Into<String>,
        basis: StoredParameterBasisKind,
    ) -> Self {
        Self {
            source_id: source_id.into(),
            dataset_version: dataset_version.into(),
            basis,
            note: None,
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    fn validate(&self, label: &str) -> RfResult<()> {
        if self.source_id.trim().is_empty() {
            return Err(RfError::invalid_input(format!(
                "{label} provenance must contain a non-empty sourceId"
            )));
        }
        if self.dataset_version.trim().is_empty() {
            return Err(RfError::invalid_input(format!(
                "{label} provenance must contain a non-empty datasetVersion"
            )));
        }
        if let Some(note) = &self.note
            && note.trim().is_empty()
        {
            return Err(RfError::invalid_input(format!(
                "{label} provenance note must not be blank when present"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredGasConstantSpec {
    pub value_j_per_mol_k: f64,
    pub provenance: StoredParameterProvenance,
}

impl StoredGasConstantSpec {
    pub fn new(value_j_per_mol_k: f64, provenance: StoredParameterProvenance) -> Self {
        Self {
            value_j_per_mol_k,
            provenance,
        }
    }

    fn validate(&self) -> RfResult<()> {
        if !is_positive_finite(self.value_j_per_mol_k) {
            return Err(RfError::invalid_input(
                "stored PR76 gas constant must be a positive finite value in J/(mol*K)",
            ));
        }
        self.provenance.validate("stored PR76 gas constant")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredTemperatureRangeK {
    pub min_k: f64,
    pub max_k: f64,
}

impl StoredTemperatureRangeK {
    pub fn new(min_k: f64, max_k: f64) -> Self {
        Self { min_k, max_k }
    }

    fn validate(&self, label: &str) -> RfResult<()> {
        if !is_positive_finite(self.min_k)
            || !is_positive_finite(self.max_k)
            || self.min_k > self.max_k
        {
            return Err(RfError::invalid_input(format!(
                "{label} temperature range must satisfy 0 < minK <= maxK with finite values"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPressureRangePa {
    pub min_pa: f64,
    pub max_pa: f64,
}

impl StoredPressureRangePa {
    pub fn new(min_pa: f64, max_pa: f64) -> Self {
        Self { min_pa, max_pa }
    }

    fn validate(&self, label: &str) -> RfResult<()> {
        if !is_positive_finite(self.min_pa)
            || !is_positive_finite(self.max_pa)
            || self.min_pa > self.max_pa
        {
            return Err(RfError::invalid_input(format!(
                "{label} pressure range must satisfy 0 < minPa <= maxPa with finite values"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredValidityDomain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_range_k: Option<StoredTemperatureRangeK>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_range_pa: Option<StoredPressureRangePa>,
}

impl StoredValidityDomain {
    pub fn undeclared() -> Self {
        Self::default()
    }

    pub fn with_temperature_range_k(mut self, min_k: f64, max_k: f64) -> Self {
        self.temperature_range_k = Some(StoredTemperatureRangeK::new(min_k, max_k));
        self
    }

    pub fn with_pressure_range_pa(mut self, min_pa: f64, max_pa: f64) -> Self {
        self.pressure_range_pa = Some(StoredPressureRangePa::new(min_pa, max_pa));
        self
    }

    pub fn is_undeclared(&self) -> bool {
        self.temperature_range_k.is_none() && self.pressure_range_pa.is_none()
    }

    fn validate(&self, label: &str) -> RfResult<()> {
        if let Some(range) = &self.temperature_range_k {
            range.validate(label)?;
        }
        if let Some(range) = &self.pressure_range_pa {
            range.validate(label)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredComponentIdentityMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cas_registry_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inchi_key: Option<String>,
}

impl StoredComponentIdentityMetadata {
    pub fn with_cas(mut self, cas_registry_number: impl Into<String>) -> Self {
        self.cas_registry_number = Some(cas_registry_number.into());
        self
    }

    pub fn with_inchi_key(mut self, inchi_key: impl Into<String>) -> Self {
        self.inchi_key = Some(inchi_key.into());
        self
    }

    pub fn is_empty(&self) -> bool {
        self.cas_registry_number.is_none() && self.inchi_key.is_none()
    }

    fn validate(&self, component_id: &ComponentId) -> RfResult<()> {
        if let Some(cas) = &self.cas_registry_number
            && cas.trim().is_empty()
        {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{component_id}` casRegistryNumber must not be blank"
            )));
        }
        if let Some(inchi_key) = &self.inchi_key
            && inchi_key.trim().is_empty()
        {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{component_id}` inchiKey must not be blank"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "kebab-case", deny_unknown_fields)]
pub enum StoredIdealGasCpCorrelation {
    /// Standard 5-term SI polynomial: `Cp^ig(T) = c0 + c1*T + c2*T^2 + c3*T^3 + c4*T^4` (`J/(mol*K)`).
    #[serde(rename_all = "camelCase")]
    Polynomial { coefficients_j_per_mol_k: [f64; 5] },
    /// NASA-9 form directly in SI units (`J/(mol*K)`):
    /// `[c_{-2}, c_{-1}, c0, c1, c2, c3, c4]`.
    #[serde(rename_all = "camelCase")]
    Nasa9Si { coefficients_j_per_mol_k: [f64; 7] },
    /// Dimensionless NASA Glenn CEA `Cp^ig(T) / R` coefficients `[a1..a7]`, scaled by the
    /// package's validated `gas_constant.value_j_per_mol_k` during runtime assembly.
    #[serde(rename_all = "camelCase")]
    Nasa9Dimensionless { coefficients: [f64; 7] },
}

impl StoredIdealGasCpCorrelation {
    fn validate(&self, label: &str) -> RfResult<()> {
        let all_finite = match self {
            Self::Polynomial {
                coefficients_j_per_mol_k,
            } => coefficients_j_per_mol_k.iter().all(|c| c.is_finite()),
            Self::Nasa9Si {
                coefficients_j_per_mol_k,
            } => coefficients_j_per_mol_k.iter().all(|c| c.is_finite()),
            Self::Nasa9Dimensionless { coefficients } => coefficients.iter().all(|c| c.is_finite()),
        };
        if !all_finite {
            return Err(RfError::invalid_input(format!(
                "{label} contains non-finite ideal-gas Cp coefficients"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredIdealGasCpSegment {
    pub min_temperature_k: f64,
    pub max_temperature_k: f64,
    pub correlation: StoredIdealGasCpCorrelation,
}

impl StoredIdealGasCpSegment {
    pub fn polynomial(
        min_temperature_k: f64,
        max_temperature_k: f64,
        coefficients_j_per_mol_k: [f64; 5],
    ) -> Self {
        Self {
            min_temperature_k,
            max_temperature_k,
            correlation: StoredIdealGasCpCorrelation::Polynomial {
                coefficients_j_per_mol_k,
            },
        }
    }

    pub fn nasa9_si(
        min_temperature_k: f64,
        max_temperature_k: f64,
        coefficients_j_per_mol_k: [f64; 7],
    ) -> Self {
        Self {
            min_temperature_k,
            max_temperature_k,
            correlation: StoredIdealGasCpCorrelation::Nasa9Si {
                coefficients_j_per_mol_k,
            },
        }
    }

    pub fn nasa9_dimensionless(
        min_temperature_k: f64,
        max_temperature_k: f64,
        coefficients: [f64; 7],
    ) -> Self {
        Self {
            min_temperature_k,
            max_temperature_k,
            correlation: StoredIdealGasCpCorrelation::Nasa9Dimensionless { coefficients },
        }
    }

    fn validate(&self, label: &str) -> RfResult<()> {
        if !is_positive_finite(self.min_temperature_k)
            || !is_positive_finite(self.max_temperature_k)
            || self.min_temperature_k >= self.max_temperature_k
        {
            return Err(RfError::invalid_input(format!(
                "{label} requires 0 < minTemperatureK < maxTemperatureK with finite values"
            )));
        }
        self.correlation.validate(label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredEnthalpyReferenceState {
    pub reference_temperature_k: f64,
    pub reference_enthalpy_j_per_mol: f64,
}

impl StoredEnthalpyReferenceState {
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredComponentIdealGasEnthalpy {
    pub segments: Vec<StoredIdealGasCpSegment>,
    pub reference: StoredEnthalpyReferenceState,
    pub provenance: StoredParameterProvenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_seam_discontinuity_j_per_mol_k: Option<f64>,
}

impl StoredComponentIdealGasEnthalpy {
    pub fn new(
        segments: Vec<StoredIdealGasCpSegment>,
        reference: StoredEnthalpyReferenceState,
        provenance: StoredParameterProvenance,
    ) -> Self {
        Self {
            segments,
            reference,
            provenance,
            max_seam_discontinuity_j_per_mol_k: None,
        }
    }

    pub fn with_max_seam_discontinuity(mut self, tolerance_j_per_mol_k: f64) -> Self {
        self.max_seam_discontinuity_j_per_mol_k = Some(tolerance_j_per_mol_k);
        self
    }

    fn validate(&self, component_id: &ComponentId) -> RfResult<()> {
        let label = format!("stored PR76 ideal-gas enthalpy for `{component_id}`");
        self.provenance.validate(&label)?;
        if let Some(tol) = self.max_seam_discontinuity_j_per_mol_k
            && (!tol.is_finite() || tol < 0.0)
        {
            return Err(RfError::invalid_input(format!(
                "{label} maxSeamDiscontinuityJPerMolK must be finite and non-negative"
            )));
        }
        if !is_positive_finite(self.reference.reference_temperature_k)
            || !self.reference.reference_enthalpy_j_per_mol.is_finite()
        {
            return Err(RfError::invalid_input(format!(
                "{label} reference state requires positive finite referenceTemperatureK and finite referenceEnthalpyJPerMol"
            )));
        }
        if self.segments.is_empty() {
            return Err(RfError::invalid_input(format!(
                "{label} must contain at least one Cp segment"
            )));
        }
        for (idx, segment) in self.segments.iter().enumerate() {
            segment.validate(&format!("{label} segment #{idx}"))?;
            if idx > 0 {
                let prev_max = self.segments[idx - 1].max_temperature_k;
                if prev_max != segment.min_temperature_k {
                    return Err(RfError::invalid_input(format!(
                        "{label} segments #{} and #{idx} must meet contiguously ({prev_max} K vs {} K)",
                        idx - 1,
                        segment.min_temperature_k
                    )));
                }
            }
        }
        let domain_min = self.segments[0].min_temperature_k;
        let domain_max = self.segments[self.segments.len() - 1].max_temperature_k;
        if !(domain_min..=domain_max).contains(&self.reference.reference_temperature_k) {
            return Err(RfError::invalid_input(format!(
                "{label} referenceTemperatureK ({} K) lies outside declared Cp domain [{domain_min}, {domain_max}] K",
                self.reference.reference_temperature_k
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76Component {
    pub id: ComponentId,
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "StoredComponentIdentityMetadata::is_empty"
    )]
    pub identity: StoredComponentIdentityMetadata,
    pub critical_temperature_k: f64,
    pub critical_pressure_pa: f64,
    pub acentric_factor: f64,
    pub molar_mass_kg_per_mol: f64,
    #[serde(default, skip_serializing_if = "StoredValidityDomain::is_undeclared")]
    pub validity_domain: StoredValidityDomain,
    pub provenance: StoredParameterProvenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ideal_gas_enthalpy: Option<StoredComponentIdealGasEnthalpy>,
}

impl StoredPr76Component {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<ComponentId>,
        name: impl Into<String>,
        critical_temperature_k: f64,
        critical_pressure_pa: f64,
        acentric_factor: f64,
        molar_mass_kg_per_mol: f64,
        provenance: StoredParameterProvenance,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            identity: StoredComponentIdentityMetadata::default(),
            critical_temperature_k,
            critical_pressure_pa,
            acentric_factor,
            molar_mass_kg_per_mol,
            validity_domain: StoredValidityDomain::undeclared(),
            provenance,
            ideal_gas_enthalpy: None,
        }
    }

    pub fn with_identity(mut self, identity: StoredComponentIdentityMetadata) -> Self {
        self.identity = identity;
        self
    }

    pub fn with_validity_domain(mut self, validity_domain: StoredValidityDomain) -> Self {
        self.validity_domain = validity_domain;
        self
    }

    pub fn with_ideal_gas_enthalpy(
        mut self,
        ideal_gas_enthalpy: StoredComponentIdealGasEnthalpy,
    ) -> Self {
        self.ideal_gas_enthalpy = Some(ideal_gas_enthalpy);
        self
    }

    fn validate(&self) -> RfResult<()> {
        if self.id.as_str().trim().is_empty() {
            return Err(RfError::invalid_input(
                "stored PR76 component must contain a non-empty id",
            ));
        }
        if self.name.trim().is_empty() {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{}` must contain a non-empty name",
                self.id
            )));
        }
        self.identity.validate(&self.id)?;
        if !is_positive_finite(self.critical_temperature_k) {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{}` criticalTemperatureK must be a positive finite value",
                self.id
            )));
        }
        if !is_positive_finite(self.critical_pressure_pa) {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{}` criticalPressurePa must be a positive finite value",
                self.id
            )));
        }
        if !self.acentric_factor.is_finite() {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{}` acentricFactor must be finite",
                self.id
            )));
        }
        if !is_positive_finite(self.molar_mass_kg_per_mol) {
            return Err(RfError::invalid_input(format!(
                "stored PR76 component `{}` molarMassKgPerMol must be a positive finite value",
                self.id
            )));
        }
        self.validity_domain
            .validate(&format!("stored PR76 component `{}`", self.id))?;
        self.provenance
            .validate(&format!("stored PR76 component `{}`", self.id))?;
        if let Some(enthalpy) = &self.ideal_gas_enthalpy {
            enthalpy.validate(&self.id)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum StoredPrBinaryParameterBasis {
    #[serde(rename_all = "camelCase")]
    Cited {
        provenance: StoredParameterProvenance,
    },
    #[serde(rename_all = "camelCase")]
    ExplicitZeroAssumption {
        rationale: String,
        dataset_version: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76BinaryInteraction {
    pub component_a: ComponentId,
    pub component_b: ComponentId,
    pub k_ij: f64,
    #[serde(default, skip_serializing_if = "StoredValidityDomain::is_undeclared")]
    pub validity_domain: StoredValidityDomain,
    pub basis: StoredPrBinaryParameterBasis,
}

impl StoredPr76BinaryInteraction {
    pub fn cited(
        component_a: impl Into<ComponentId>,
        component_b: impl Into<ComponentId>,
        k_ij: f64,
        provenance: StoredParameterProvenance,
    ) -> Self {
        Self {
            component_a: component_a.into(),
            component_b: component_b.into(),
            k_ij,
            validity_domain: StoredValidityDomain::undeclared(),
            basis: StoredPrBinaryParameterBasis::Cited { provenance },
        }
    }

    pub fn explicit_zero_assumption(
        component_a: impl Into<ComponentId>,
        component_b: impl Into<ComponentId>,
        rationale: impl Into<String>,
        dataset_version: impl Into<String>,
    ) -> Self {
        Self {
            component_a: component_a.into(),
            component_b: component_b.into(),
            k_ij: 0.0,
            validity_domain: StoredValidityDomain::undeclared(),
            basis: StoredPrBinaryParameterBasis::ExplicitZeroAssumption {
                rationale: rationale.into(),
                dataset_version: dataset_version.into(),
            },
        }
    }

    pub fn with_validity_domain(mut self, validity_domain: StoredValidityDomain) -> Self {
        self.validity_domain = validity_domain;
        self
    }

    fn canonical_pair(&self) -> (ComponentId, ComponentId) {
        if self.component_a < self.component_b {
            (self.component_a.clone(), self.component_b.clone())
        } else {
            (self.component_b.clone(), self.component_a.clone())
        }
    }

    fn validate(&self, known_components: &BTreeSet<ComponentId>) -> RfResult<()> {
        if self.component_a.as_str().trim().is_empty()
            || self.component_b.as_str().trim().is_empty()
        {
            return Err(RfError::invalid_input(
                "stored PR76 binary interaction requires non-empty component IDs",
            ));
        }
        if self.component_a == self.component_b {
            return Err(RfError::invalid_input(format!(
                "stored PR76 binary interaction cannot reference the same component `{}` twice",
                self.component_a
            )));
        }
        for id in [&self.component_a, &self.component_b] {
            if !known_components.contains(id) {
                return Err(RfError::invalid_input(format!(
                    "stored PR76 binary interaction references unknown component `{id}`"
                )));
            }
        }
        if !self.k_ij.is_finite() {
            return Err(RfError::invalid_input(format!(
                "stored PR76 binary interaction `k_ij` for ({}, {}) must be finite",
                self.component_a, self.component_b
            )));
        }
        let pair_label = format!(
            "stored PR76 binary interaction ({}, {})",
            self.component_a, self.component_b
        );
        self.validity_domain.validate(&pair_label)?;
        match &self.basis {
            StoredPrBinaryParameterBasis::Cited { provenance } => {
                provenance.validate(&pair_label)?;
            }
            StoredPrBinaryParameterBasis::ExplicitZeroAssumption {
                rationale,
                dataset_version,
            } => {
                if rationale.trim().is_empty() || dataset_version.trim().is_empty() {
                    return Err(RfError::invalid_input(format!(
                        "{pair_label} explicit-zero-assumption requires non-empty rationale and datasetVersion"
                    )));
                }
                if self.k_ij != 0.0 {
                    return Err(RfError::invalid_input(format!(
                        "{pair_label} explicit-zero-assumption must have kIj == 0.0, got {}",
                        self.k_ij
                    )));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76PropertyPackagePayload {
    pub kind: String,
    pub schema_version: u32,
    pub package_id: String,
    pub version: String,
    pub equation_variant: StoredPrEquationVariant,
    pub mixing_rule: StoredPrMixingRule,
    pub gas_constant: StoredGasConstantSpec,
    pub components: Vec<StoredPr76Component>,
    pub binary_interactions: Vec<StoredPr76BinaryInteraction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applicability_notices: Vec<String>,
}

impl StoredPr76PropertyPackagePayload {
    pub fn new(
        package_id: impl Into<String>,
        version: impl Into<String>,
        gas_constant: StoredGasConstantSpec,
        components: Vec<StoredPr76Component>,
        binary_interactions: Vec<StoredPr76BinaryInteraction>,
    ) -> Self {
        Self {
            kind: STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND.to_string(),
            schema_version: STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION,
            package_id: package_id.into(),
            version: version.into(),
            equation_variant: StoredPrEquationVariant::Pr1976,
            mixing_rule: StoredPrMixingRule::ClassicVanDerWaals,
            gas_constant,
            components,
            binary_interactions,
            applicability_notices: Vec::new(),
        }
    }

    pub fn with_applicability_notices(mut self, notices: Vec<String>) -> Self {
        self.applicability_notices = notices;
        self
    }

    pub fn component_ids(&self) -> Vec<ComponentId> {
        self.components
            .iter()
            .map(|component| component.id.clone())
            .collect()
    }

    pub fn validate(&self) -> RfResult<()> {
        if self.kind != STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND {
            return Err(RfError::invalid_input(format!(
                "unsupported stored PR76 property package payload kind `{}`",
                self.kind
            )));
        }
        if self.schema_version != STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION {
            return Err(RfError::invalid_input(format!(
                "unsupported stored PR76 property package payload schema version `{}`",
                self.schema_version
            )));
        }
        if self.package_id.trim().is_empty() {
            return Err(RfError::invalid_input(
                "stored PR76 property package payload must contain a non-empty packageId",
            ));
        }
        if self.version.trim().is_empty() {
            return Err(RfError::invalid_input(
                "stored PR76 property package payload must contain a non-empty version",
            ));
        }
        self.gas_constant.validate()?;
        if self.components.is_empty() {
            return Err(RfError::invalid_input(
                "stored PR76 property package payload must contain at least one component",
            ));
        }
        let mut seen_components = BTreeSet::new();
        for component in &self.components {
            component.validate()?;
            if !seen_components.insert(component.id.clone()) {
                return Err(RfError::invalid_input(format!(
                    "stored PR76 property package payload contains duplicate component `{}`",
                    component.id
                )));
            }
        }
        let mut seen_pairs = BTreeSet::new();
        for binary in &self.binary_interactions {
            binary.validate(&seen_components)?;
            let pair = binary.canonical_pair();
            if !seen_pairs.insert(pair.clone()) {
                return Err(RfError::invalid_input(format!(
                    "stored PR76 property package payload contains duplicate unordered binary pair ({}, {})",
                    pair.0, pair.1
                )));
            }
        }
        for notice in &self.applicability_notices {
            if notice.trim().is_empty() {
                return Err(RfError::invalid_input(
                    "stored PR76 property package payload applicabilityNotices entries must not be blank",
                ));
            }
        }
        Ok(())
    }

    pub fn validate_against_manifest(
        &self,
        manifest: &StoredPropertyPackageManifest,
    ) -> RfResult<()> {
        self.validate_against_manifest_detailed(manifest)
            .map_err(|failure| failure.error)
    }

    pub fn validate_against_manifest_detailed(
        &self,
        manifest: &StoredPropertyPackageManifest,
    ) -> Result<(), StoredPackageError> {
        self.verified_integrity_against_manifest(manifest)
            .map(|_| ())
    }

    /// Return the same canonical measurement used to verify the manifest declarations.
    pub fn verified_integrity_against_manifest(
        &self,
        manifest: &StoredPropertyPackageManifest,
    ) -> Result<StoredPropertyPackagePayloadIntegrity, StoredPackageError> {
        self.validate().map_err(|error| {
            StoredPackageError::new(StoredPackageFailureStage::InvalidData, error)
        })?;
        manifest.validate().map_err(|error| {
            StoredPackageError::new(StoredPackageFailureStage::InvalidData, error)
        })?;
        self.validate_manifest_metadata(manifest)
            .map_err(|error| StoredPackageError::new(StoredPackageFailureStage::Metadata, error))?;
        let integrity_error =
            |error| StoredPackageError::new(StoredPackageFailureStage::Integrity, error);
        let integrity = pr76_property_package_payload_integrity(self).map_err(integrity_error)?;
        integrity
            .validate_expected(&manifest.hash, manifest.size_bytes)
            .map_err(integrity_error)?;
        Ok(integrity)
    }

    fn validate_manifest_metadata(&self, manifest: &StoredPropertyPackageManifest) -> RfResult<()> {
        if self.package_id != manifest.package_id {
            return Err(RfError::invalid_input(format!(
                "stored PR76 property package payload package_id `{}` does not match manifest package_id `{}`",
                self.package_id, manifest.package_id
            )));
        }
        if self.version != manifest.version {
            return Err(RfError::invalid_input(format!(
                "stored PR76 property package payload version `{}` does not match manifest version `{}`",
                self.version, manifest.version
            )));
        }
        let payload_component_ids = self.component_ids();
        if payload_component_ids != manifest.component_ids {
            return Err(RfError::invalid_input(format!(
                "stored PR76 property package payload components {:?} do not match manifest components {:?}",
                payload_component_ids, manifest.component_ids
            )));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pr76PayloadEnvelope {
    kind: Option<String>,
    schema_version: Option<u32>,
}

pub fn pr76_property_package_payload_to_pretty_json(
    payload: &StoredPr76PropertyPackagePayload,
) -> RfResult<String> {
    payload.validate()?;
    serde_json::to_string_pretty(payload).map_err(|error| {
        RfError::invalid_input(format!(
            "serialize stored PR76 property package payload: {error}"
        ))
    })
}

pub fn parse_pr76_property_package_payload_json(
    contents: &str,
) -> RfResult<StoredPr76PropertyPackagePayload> {
    crate::strict_json::validate(contents.as_bytes()).map_err(|error| {
        RfError::invalid_input(format!(
            "validate strict stored PR76 property package payload JSON: {error}"
        ))
    })?;
    let envelope: Pr76PayloadEnvelope = serde_json::from_str(contents).map_err(|error| {
        RfError::invalid_input(format!(
            "deserialize stored PR76 property package payload envelope: {error}"
        ))
    })?;
    if envelope.kind.as_deref() != Some(STORED_PR76_PROPERTY_PACKAGE_PAYLOAD_KIND) {
        return Err(RfError::invalid_input(format!(
            "unsupported stored PR76 property package payload kind `{}`",
            envelope.kind.unwrap_or_default()
        )));
    }
    match envelope.schema_version {
        Some(STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION) => {}
        Some(version) if version > STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION => {
            return Err(RfError::invalid_input(format!(
                "stored PR76 property package payload schema version `{version}` is newer than supported version `{STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION}`"
            )));
        }
        Some(version) => {
            return Err(RfError::invalid_input(format!(
                "stored PR76 property package payload schema version `{version}` is older than supported version `{STORED_PR76_PROPERTY_PACKAGE_SCHEMA_VERSION}`"
            )));
        }
        None => {
            return Err(RfError::invalid_input(
                "stored PR76 property package payload envelope is missing schemaVersion",
            ));
        }
    }
    let payload: StoredPr76PropertyPackagePayload =
        serde_json::from_str(contents).map_err(|error| {
            RfError::invalid_input(format!(
                "deserialize stored PR76 property package payload body: {error}"
            ))
        })?;
    payload.validate()?;
    Ok(payload)
}

pub fn read_pr76_property_package_payload(
    path: impl AsRef<Path>,
) -> RfResult<StoredPr76PropertyPackagePayload> {
    read_pr76_property_package_payload_detailed(path).map_err(|failure| failure.error)
}

pub fn read_pr76_property_package_payload_detailed(
    path: impl AsRef<Path>,
) -> Result<StoredPr76PropertyPackagePayload, StoredPackageError> {
    let path = path.as_ref();
    let contents = fs::read_to_string(path).map_err(|error| {
        StoredPackageError::new(
            StoredPackageFailureStage::Resource,
            map_io_error("read stored PR76 property package payload", path, &error),
        )
    })?;
    parse_pr76_property_package_payload_json(&contents)
        .map_err(|error| StoredPackageError::new(StoredPackageFailureStage::InvalidData, error))
}

pub fn write_pr76_property_package_payload(
    path: impl AsRef<Path>,
    payload: &StoredPr76PropertyPackagePayload,
) -> RfResult<()> {
    let contents = pr76_property_package_payload_to_pretty_json(payload)?;
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| map_io_error("create parent directories", parent, &error))?;
    }
    write_staged_file(
        path,
        contents.as_bytes(),
        "write stored PR76 property package payload",
        FileOverwritePolicy::Allow,
    )
}

fn is_positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.0
}
