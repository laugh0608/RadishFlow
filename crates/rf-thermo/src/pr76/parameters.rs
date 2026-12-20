use std::fmt;
use std::ops::RangeInclusive;

use rf_types::{ComponentId, RfError, RfResult};

/// Equation-of-state formulation identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrEquationVariant {
    /// Original Peng-Robinson (1976) cubic equation of state.
    Pr1976,
}

impl PrEquationVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pr1976 => "PR76",
        }
    }
}

impl fmt::Display for PrEquationVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Mixing rule applied to Peng-Robinson mixture parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrMixingRule {
    /// Classic quadratic van der Waals mixing rule with symmetric `k_ij = k_ji`.
    ClassicVanDerWaals,
}

impl PrMixingRule {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClassicVanDerWaals => "classic_van_der_waals",
        }
    }
}

impl fmt::Display for PrMixingRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Distinguishes reviewed literature / database parameters from synthetic test fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParameterBasisKind {
    /// Parameter backed by an identifiable external or reviewed dataset.
    Cited,
    /// Synthetic parameter constructed strictly for software contract or algorithm tests.
    SyntheticTest,
}

/// Source and dataset version metadata attached to a parameter or physical constant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParameterProvenance {
    pub source_id: String,
    pub dataset_version: String,
    pub basis: ParameterBasisKind,
    pub note: Option<String>,
}

impl ParameterProvenance {
    pub fn new(
        source_id: impl Into<String>,
        dataset_version: impl Into<String>,
        basis: ParameterBasisKind,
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
}

/// Universal gas constant value and provenance in SI units (`J / (mol * K)`).
#[derive(Debug, Clone, PartialEq)]
pub struct GasConstantSpec {
    pub value_j_per_mol_k: f64,
    pub provenance: ParameterProvenance,
}

impl GasConstantSpec {
    pub fn new(value_j_per_mol_k: f64, provenance: ParameterProvenance) -> Self {
        Self {
            value_j_per_mol_k,
            provenance,
        }
    }
}

/// Optional declared temperature and pressure applicability ranges in SI units.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ValidityDomain {
    pub temperature_range_k: Option<RangeInclusive<f64>>,
    pub pressure_range_pa: Option<RangeInclusive<f64>>,
}

impl ValidityDomain {
    pub fn undeclared() -> Self {
        Self::default()
    }

    pub fn with_temperature_range_k(mut self, range: RangeInclusive<f64>) -> Self {
        self.temperature_range_k = Some(range);
        self
    }

    pub fn with_pressure_range_pa(mut self, range: RangeInclusive<f64>) -> Self {
        self.pressure_range_pa = Some(range);
        self
    }

    pub fn contains_temperature_k(&self, temperature_k: f64) -> Option<bool> {
        self.temperature_range_k
            .as_ref()
            .map(|range| range.contains(&temperature_k))
    }

    pub fn contains_pressure_pa(&self, pressure_pa: f64) -> Option<bool> {
        self.pressure_range_pa
            .as_ref()
            .map(|range| range.contains(&pressure_pa))
    }
}

/// Optional chemical identity metadata used to disambiguate isomers and datasets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ComponentIdentityMetadata {
    pub cas_registry_number: Option<String>,
    pub inchi_key: Option<String>,
}

impl ComponentIdentityMetadata {
    pub fn with_cas(mut self, cas_registry_number: impl Into<String>) -> Self {
        self.cas_registry_number = Some(cas_registry_number.into());
        self
    }

    pub fn with_inchi_key(mut self, inchi_key: impl Into<String>) -> Self {
        self.inchi_key = Some(inchi_key.into());
        self
    }
}

/// Pure-component PR76 parameters in canonical SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct PrPureComponentParameters {
    pub id: ComponentId,
    pub name: String,
    pub identity: ComponentIdentityMetadata,
    pub critical_temperature_k: f64,
    pub critical_pressure_pa: f64,
    pub acentric_factor: f64,
    pub molar_mass_kg_per_mol: f64,
    pub validity_domain: ValidityDomain,
    pub provenance: ParameterProvenance,
}

impl PrPureComponentParameters {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<ComponentId>,
        name: impl Into<String>,
        critical_temperature_k: f64,
        critical_pressure_pa: f64,
        acentric_factor: f64,
        molar_mass_kg_per_mol: f64,
        provenance: ParameterProvenance,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            identity: ComponentIdentityMetadata::default(),
            critical_temperature_k,
            critical_pressure_pa,
            acentric_factor,
            molar_mass_kg_per_mol,
            validity_domain: ValidityDomain::undeclared(),
            provenance,
        }
    }

    pub fn with_identity(mut self, identity: ComponentIdentityMetadata) -> Self {
        self.identity = identity;
        self
    }

    pub fn with_validity_domain(mut self, validity_domain: ValidityDomain) -> Self {
        self.validity_domain = validity_domain;
        self
    }

    pub(crate) fn numerical_values_equal(&self, other: &Self) -> bool {
        self.critical_temperature_k == other.critical_temperature_k
            && self.critical_pressure_pa == other.critical_pressure_pa
            && self.acentric_factor == other.acentric_factor
            && self.molar_mass_kg_per_mol == other.molar_mass_kg_per_mol
    }

    pub(crate) fn basis_metadata_equal(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.validity_domain == other.validity_domain
            && self.provenance == other.provenance
    }
}

/// Canonical unordered component pair for symmetric mixing rules (`first < second`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentPair {
    first: ComponentId,
    second: ComponentId,
}

impl ComponentPair {
    pub fn new(a: ComponentId, b: ComponentId) -> RfResult<Self> {
        if a.as_str().trim().is_empty() || b.as_str().trim().is_empty() {
            return Err(RfError::invalid_input(
                "binary component pair requires non-empty component IDs",
            )
            .with_diagnostic_code("thermo.pr76.invalid_component_id"));
        }
        if a == b {
            return Err(RfError::invalid_input(format!(
                "binary interaction pair cannot reference the same component `{a}` twice"
            ))
            .with_diagnostic_code("thermo.pr76.self_binary_pair")
            .with_related_component_id(a));
        }
        let (first, second) = if a < b { (a, b) } else { (b, a) };
        Ok(Self { first, second })
    }

    pub fn first(&self) -> &ComponentId {
        &self.first
    }

    pub fn second(&self) -> &ComponentId {
        &self.second
    }
}

impl fmt::Display for ComponentPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.first, self.second)
    }
}

/// Explicit basis for a symmetric PR76 binary interaction parameter `k_ij`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrBinaryParameterBasis {
    /// Parameter backed by a declared source and dataset version.
    Cited(ParameterProvenance),
    /// Explicitly declared `k_ij = 0` modeling assumption, distinct from missing data.
    ExplicitZeroAssumption {
        rationale: String,
        dataset_version: String,
    },
}

/// Unvalidated binary interaction input preserving the caller's declaration order.
#[derive(Debug, Clone, PartialEq)]
pub struct PrBinaryInteractionRecord {
    pub component_a: ComponentId,
    pub component_b: ComponentId,
    pub k_ij: f64,
    pub validity_domain: ValidityDomain,
    pub basis: PrBinaryParameterBasis,
}

impl PrBinaryInteractionRecord {
    pub fn cited(
        component_a: impl Into<ComponentId>,
        component_b: impl Into<ComponentId>,
        k_ij: f64,
        provenance: ParameterProvenance,
    ) -> Self {
        Self {
            component_a: component_a.into(),
            component_b: component_b.into(),
            k_ij,
            validity_domain: ValidityDomain::undeclared(),
            basis: PrBinaryParameterBasis::Cited(provenance),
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
            validity_domain: ValidityDomain::undeclared(),
            basis: PrBinaryParameterBasis::ExplicitZeroAssumption {
                rationale: rationale.into(),
                dataset_version: dataset_version.into(),
            },
        }
    }

    pub fn with_validity_domain(mut self, validity_domain: ValidityDomain) -> Self {
        self.validity_domain = validity_domain;
        self
    }
}

/// Validated symmetric binary interaction entry stored inside `Pr76ParameterSet`.
#[derive(Debug, Clone, PartialEq)]
pub struct PrBinaryInteractionEntry {
    pub(crate) pair: ComponentPair,
    pub(crate) declared_order: (ComponentId, ComponentId),
    pub(crate) k_ij: f64,
    pub(crate) validity_domain: ValidityDomain,
    pub(crate) basis: PrBinaryParameterBasis,
}

impl PrBinaryInteractionEntry {
    pub fn pair(&self) -> &ComponentPair {
        &self.pair
    }

    pub fn declared_order(&self) -> (&ComponentId, &ComponentId) {
        (&self.declared_order.0, &self.declared_order.1)
    }

    pub fn k_ij(&self) -> f64 {
        self.k_ij
    }

    pub fn validity_domain(&self) -> &ValidityDomain {
        &self.validity_domain
    }

    pub fn basis(&self) -> &PrBinaryParameterBasis {
        &self.basis
    }

    pub fn is_explicit_zero_assumption(&self) -> bool {
        matches!(
            self.basis,
            PrBinaryParameterBasis::ExplicitZeroAssumption { .. }
        )
    }

    pub fn provenance(&self) -> Option<&ParameterProvenance> {
        match &self.basis {
            PrBinaryParameterBasis::Cited(provenance) => Some(provenance),
            PrBinaryParameterBasis::ExplicitZeroAssumption { .. } => None,
        }
    }
}

/// Structured difference between two PR76 parameter sets, separating numerical
/// changes from provenance / version / validity-domain changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pr76BasisDiff {
    pub gas_constant_value_changed: bool,
    pub gas_constant_basis_changed: bool,
    pub added_components: Vec<ComponentId>,
    pub removed_components: Vec<ComponentId>,
    pub pure_value_changed: Vec<ComponentId>,
    pub pure_basis_only_changed: Vec<ComponentId>,
    pub added_binary_pairs: Vec<ComponentPair>,
    pub removed_binary_pairs: Vec<ComponentPair>,
    pub binary_value_changed: Vec<ComponentPair>,
    pub binary_basis_only_changed: Vec<ComponentPair>,
}

impl Pr76BasisDiff {
    pub fn requires_evidence_review(&self) -> bool {
        self.gas_constant_value_changed
            || self.gas_constant_basis_changed
            || !self.added_components.is_empty()
            || !self.removed_components.is_empty()
            || !self.pure_value_changed.is_empty()
            || !self.pure_basis_only_changed.is_empty()
            || !self.added_binary_pairs.is_empty()
            || !self.removed_binary_pairs.is_empty()
            || !self.binary_value_changed.is_empty()
            || !self.binary_basis_only_changed.is_empty()
    }

    pub fn values_identical_only_basis_changed(&self) -> bool {
        let any_value_or_membership_change = self.gas_constant_value_changed
            || !self.added_components.is_empty()
            || !self.removed_components.is_empty()
            || !self.pure_value_changed.is_empty()
            || !self.added_binary_pairs.is_empty()
            || !self.removed_binary_pairs.is_empty()
            || !self.binary_value_changed.is_empty();
        let any_basis_change = self.gas_constant_basis_changed
            || !self.pure_basis_only_changed.is_empty()
            || !self.binary_basis_only_changed.is_empty();
        !any_value_or_membership_change && any_basis_change
    }
}
