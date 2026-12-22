use std::collections::BTreeMap;

use rf_types::{ComponentId, RfError, RfResult};

use super::parameters::{
    ComponentPair, GasConstantSpec, ParameterProvenance, Pr76BasisDiff, PrBinaryInteractionEntry,
    PrBinaryInteractionRecord, PrBinaryParameterBasis, PrEquationVariant, PrMixingRule,
    PrPureComponentParameters, ValidityDomain,
};

/// Validated, immutable PR76 parameter set with strict duplicate and missing-parameter checks.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76ParameterSet {
    variant: PrEquationVariant,
    mixing_rule: PrMixingRule,
    gas_constant: GasConstantSpec,
    components: Vec<PrPureComponentParameters>,
    component_index: BTreeMap<ComponentId, usize>,
    binary_interactions: BTreeMap<ComponentPair, PrBinaryInteractionEntry>,
}

struct StoredRecordIndex {
    record_index: usize,
    entry: PrBinaryInteractionEntry,
}

impl Pr76ParameterSet {
    pub fn new(
        variant: PrEquationVariant,
        mixing_rule: PrMixingRule,
        gas_constant: GasConstantSpec,
        components: Vec<PrPureComponentParameters>,
        binary_records: Vec<PrBinaryInteractionRecord>,
    ) -> RfResult<Self> {
        validate_gas_constant(&gas_constant)?;
        if components.is_empty() {
            return Err(RfError::invalid_input(
                "PR76 parameter set must contain at least one component",
            )
            .with_diagnostic_code("thermo.pr76.empty_components"));
        }

        let mut component_index = BTreeMap::new();
        for (index, component) in components.iter().enumerate() {
            validate_pure_component(component)?;
            if component_index
                .insert(component.id.clone(), index)
                .is_some()
            {
                return Err(RfError::duplicate_id("PR76 component", &component.id)
                    .with_diagnostic_code("thermo.pr76.duplicate_component")
                    .with_related_component_id(component.id.clone()));
            }
        }

        let mut indexed_binaries: BTreeMap<ComponentPair, StoredRecordIndex> = BTreeMap::new();
        for (record_index, record) in binary_records.into_iter().enumerate() {
            let entry = validate_binary_record(record, &component_index)?;
            let pair = entry.pair.clone();
            if let Some(existing) = indexed_binaries.get(&pair) {
                return Err(duplicate_binary_error(existing, record_index, &entry));
            }
            indexed_binaries.insert(
                pair,
                StoredRecordIndex {
                    record_index,
                    entry,
                },
            );
        }

        let binary_interactions = indexed_binaries
            .into_iter()
            .map(|(pair, stored)| (pair, stored.entry))
            .collect();

        Ok(Self {
            variant,
            mixing_rule,
            gas_constant,
            components,
            component_index,
            binary_interactions,
        })
    }

    pub fn variant(&self) -> PrEquationVariant {
        self.variant
    }

    pub fn mixing_rule(&self) -> PrMixingRule {
        self.mixing_rule
    }

    pub fn gas_constant(&self) -> &GasConstantSpec {
        &self.gas_constant
    }

    pub fn components(&self) -> &[PrPureComponentParameters] {
        &self.components
    }

    pub fn component(&self, id: &ComponentId) -> Option<&PrPureComponentParameters> {
        self.component_index
            .get(id)
            .map(|&index| &self.components[index])
    }

    pub fn binary_interactions(&self) -> &BTreeMap<ComponentPair, PrBinaryInteractionEntry> {
        &self.binary_interactions
    }

    /// Look up the symmetric binary interaction for two distinct components in this set.
    /// Returns `Ok(None)` when absent; never synthesizes a default zero `k_ij`.
    pub fn binary_interaction(
        &self,
        component_a: &ComponentId,
        component_b: &ComponentId,
    ) -> RfResult<Option<&PrBinaryInteractionEntry>> {
        self.ensure_known_component(component_a)?;
        self.ensure_known_component(component_b)?;
        let pair = ComponentPair::new(component_a.clone(), component_b.clone())?;
        Ok(self.binary_interactions.get(&pair))
    }

    /// Look up the symmetric binary interaction and fail explicitly if the pair is missing.
    pub fn require_binary_interaction(
        &self,
        component_a: &ComponentId,
        component_b: &ComponentId,
    ) -> RfResult<&PrBinaryInteractionEntry> {
        self.ensure_known_component(component_a)?;
        self.ensure_known_component(component_b)?;
        let pair = ComponentPair::new(component_a.clone(), component_b.clone())?;
        self.binary_interactions.get(&pair).ok_or_else(|| {
            RfError::thermo(format!(
                "missing PR76 binary interaction parameter for unordered pair {pair}; missing pairs do not default to zero"
            ))
            .with_diagnostic_code("thermo.pr76.missing_binary_parameter")
            .with_related_component_id(pair.first().clone())
            .with_related_component_id(pair.second().clone())
        })
    }

    /// Verify that every distinct unordered component pair has either a cited value
    /// or an explicit zero assumption.
    pub fn validate_complete_binary_pairs(&self) -> RfResult<()> {
        for i in 0..self.components.len() {
            for j in (i + 1)..self.components.len() {
                let first = &self.components[i].id;
                let second = &self.components[j].id;
                let _ = self.require_binary_interaction(first, second)?;
            }
        }
        Ok(())
    }

    /// Compare numerical values and provenance/version basis against another parameter set
    /// using the same equation variant and mixing rule.
    pub fn compare_basis(&self, other: &Self) -> RfResult<Pr76BasisDiff> {
        if self.variant != other.variant || self.mixing_rule != other.mixing_rule {
            return Err(RfError::invalid_input(format!(
                "cannot compare PR76 basis across incompatible models: ({}, {}) vs ({}, {})",
                self.variant, self.mixing_rule, other.variant, other.mixing_rule
            ))
            .with_diagnostic_code("thermo.pr76.incompatible_model_comparison"));
        }

        let mut diff = Pr76BasisDiff {
            gas_constant_value_changed: self.gas_constant.value_j_per_mol_k
                != other.gas_constant.value_j_per_mol_k,
            gas_constant_basis_changed: self.gas_constant.provenance
                != other.gas_constant.provenance,
            ..Pr76BasisDiff::default()
        };

        for (id, &index) in &self.component_index {
            let current = &self.components[index];
            match other.component(id) {
                None => diff.removed_components.push(id.clone()),
                Some(next) => {
                    if !current.numerical_values_equal(next) {
                        diff.pure_value_changed.push(id.clone());
                    } else if !current.basis_metadata_equal(next) {
                        diff.pure_basis_only_changed.push(id.clone());
                    }
                }
            }
        }

        for id in other.component_index.keys() {
            if !self.component_index.contains_key(id) {
                diff.added_components.push(id.clone());
            }
        }

        for (pair, current) in &self.binary_interactions {
            match other.binary_interactions.get(pair) {
                None => diff.removed_binary_pairs.push(pair.clone()),
                Some(next) => {
                    if current.k_ij != next.k_ij {
                        diff.binary_value_changed.push(pair.clone());
                    } else if current.basis != next.basis
                        || current.validity_domain != next.validity_domain
                    {
                        diff.binary_basis_only_changed.push(pair.clone());
                    }
                }
            }
        }

        for pair in other.binary_interactions.keys() {
            if !self.binary_interactions.contains_key(pair) {
                diff.added_binary_pairs.push(pair.clone());
            }
        }

        Ok(diff)
    }

    fn ensure_known_component(&self, id: &ComponentId) -> RfResult<()> {
        if self.component_index.contains_key(id) {
            Ok(())
        } else {
            Err(RfError::missing_entity("PR76 component", id)
                .with_diagnostic_code("thermo.pr76.unknown_binary_component")
                .with_related_component_id(id.clone()))
        }
    }
}

fn validate_gas_constant(spec: &GasConstantSpec) -> RfResult<()> {
    if !is_positive_finite(spec.value_j_per_mol_k) {
        return Err(RfError::invalid_input(
            "PR76 gas constant must be a positive finite value in J/(mol*K)",
        )
        .with_diagnostic_code("thermo.pr76.invalid_gas_constant"));
    }
    validate_provenance(&spec.provenance, "gas constant", None)
}

fn validate_pure_component(component: &PrPureComponentParameters) -> RfResult<()> {
    if component.id.as_str().trim().is_empty() {
        return Err(
            RfError::invalid_input("PR76 component ID must not be empty")
                .with_diagnostic_code("thermo.pr76.invalid_component_id"),
        );
    }
    if component.name.trim().is_empty() {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` name must not be empty",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if let Some(cas) = &component.identity.cas_registry_number
        && cas.trim().is_empty()
    {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` CAS registry number must not be blank when provided",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if let Some(inchi_key) = &component.identity.inchi_key
        && inchi_key.trim().is_empty()
    {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` InChIKey must not be blank when provided",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if !is_positive_finite(component.critical_temperature_k) {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` critical temperature must be a positive finite value in K",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if !is_positive_finite(component.critical_pressure_pa) {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` critical pressure must be a positive finite value in Pa",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if !component.acentric_factor.is_finite() {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` acentric factor must be finite",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    if !is_positive_finite(component.molar_mass_kg_per_mol) {
        return Err(RfError::invalid_input(format!(
            "PR76 component `{}` molar mass must be a positive finite value in kg/mol",
            component.id
        ))
        .with_diagnostic_code("thermo.pr76.invalid_pure_parameter")
        .with_related_component_id(component.id.clone()));
    }
    validate_validity_domain(
        &component.validity_domain,
        &format!("component `{}`", component.id),
        std::slice::from_ref(&component.id),
    )?;
    validate_provenance(
        &component.provenance,
        &format!("component `{}`", component.id),
        Some(std::slice::from_ref(&component.id)),
    )
}

fn validate_binary_record(
    record: PrBinaryInteractionRecord,
    component_index: &BTreeMap<ComponentId, usize>,
) -> RfResult<PrBinaryInteractionEntry> {
    let pair = ComponentPair::new(record.component_a.clone(), record.component_b.clone())?;
    for id in [&record.component_a, &record.component_b] {
        if !component_index.contains_key(id) {
            return Err(RfError::missing_entity("PR76 component", id)
                .with_diagnostic_code("thermo.pr76.unknown_binary_component")
                .with_related_component_id(id.clone()));
        }
    }

    let related = [pair.first().clone(), pair.second().clone()];
    if !record.k_ij.is_finite() {
        return Err(RfError::invalid_input(format!(
            "PR76 binary interaction `k_ij` for pair {pair} must be finite"
        ))
        .with_diagnostic_code("thermo.pr76.invalid_binary_parameter")
        .with_related_component_id(pair.first().clone())
        .with_related_component_id(pair.second().clone()));
    }

    let k_ij = match &record.basis {
        PrBinaryParameterBasis::Cited(provenance) => {
            validate_provenance(provenance, &format!("binary pair {pair}"), Some(&related))?;
            if record.k_ij == 0.0 { 0.0 } else { record.k_ij }
        }
        PrBinaryParameterBasis::ExplicitZeroAssumption {
            rationale,
            dataset_version,
        } => {
            if rationale.trim().is_empty() || dataset_version.trim().is_empty() {
                return Err(RfError::invalid_input(format!(
                    "explicit zero assumption for PR76 binary pair {pair} requires non-empty rationale and dataset_version"
                ))
                .with_diagnostic_code("thermo.pr76.invalid_provenance")
                .with_related_component_id(pair.first().clone())
                .with_related_component_id(pair.second().clone()));
            }
            if record.k_ij != 0.0 {
                return Err(RfError::invalid_input(format!(
                    "PR76 binary pair {pair} marked as explicit zero assumption must have k_ij == 0.0, received {}",
                    record.k_ij
                ))
                .with_diagnostic_code("thermo.pr76.invalid_zero_assumption")
                .with_related_component_id(pair.first().clone())
                .with_related_component_id(pair.second().clone()));
            }
            0.0
        }
    };

    validate_validity_domain(
        &record.validity_domain,
        &format!("binary pair {pair}"),
        &related,
    )?;

    Ok(PrBinaryInteractionEntry {
        pair,
        declared_order: (record.component_a, record.component_b),
        k_ij,
        validity_domain: record.validity_domain,
        basis: record.basis,
    })
}

fn duplicate_binary_error(
    existing: &StoredRecordIndex,
    duplicate_index: usize,
    duplicate: &PrBinaryInteractionEntry,
) -> RfError {
    let pair = &duplicate.pair;
    let is_reversed = existing.entry.declared_order != duplicate.declared_order;
    let mut conflicting_fields = Vec::new();
    if existing.entry.k_ij != duplicate.k_ij {
        conflicting_fields.push("k_ij");
    }
    if existing.entry.basis != duplicate.basis {
        conflicting_fields.push("basis");
    }
    if existing.entry.validity_domain != duplicate.validity_domain {
        conflicting_fields.push("validity_domain");
    }
    let field_summary = if conflicting_fields.is_empty() {
        "identical values and metadata (duplicate declarations are rejected without overwriting)"
            .to_string()
    } else {
        format!("conflicting fields: {}", conflicting_fields.join(", "))
    };
    let (diagnostic_code, relation) = if is_reversed {
        (
            "thermo.pr76.reversed_duplicate_binary_pair",
            "reversed duplicate",
        )
    } else {
        ("thermo.pr76.duplicate_binary_pair", "duplicate")
    };

    RfError::new(
        rf_types::ErrorCode::DuplicateId,
        format!(
            "{relation} PR76 binary interaction for unordered pair {pair}: record #{} ({}, {}) conflicts with record #{} ({}, {}); {field_summary}",
            existing.record_index,
            existing.entry.declared_order.0,
            existing.entry.declared_order.1,
            duplicate_index,
            duplicate.declared_order.0,
            duplicate.declared_order.1,
        ),
    )
    .with_diagnostic_code(diagnostic_code)
    .with_related_component_id(pair.first().clone())
    .with_related_component_id(pair.second().clone())
}

fn validate_validity_domain(
    domain: &ValidityDomain,
    subject: &str,
    related_components: &[ComponentId],
) -> RfResult<()> {
    if let Some(range) = &domain.temperature_range_k
        && (!is_positive_finite(*range.start())
            || !is_positive_finite(*range.end())
            || range.start() >= range.end())
    {
        return Err(attach_components(
            RfError::invalid_input(format!(
                "PR76 {subject} temperature validity domain must be an increasing positive finite interval in K"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_validity_domain"),
            related_components,
        ));
    }
    if let Some(range) = &domain.pressure_range_pa
        && (!is_positive_finite(*range.start())
            || !is_positive_finite(*range.end())
            || range.start() >= range.end())
    {
        return Err(attach_components(
            RfError::invalid_input(format!(
                "PR76 {subject} pressure validity domain must be an increasing positive finite interval in Pa"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_validity_domain"),
            related_components,
        ));
    }
    Ok(())
}

fn validate_provenance(
    provenance: &ParameterProvenance,
    subject: &str,
    related_components: Option<&[ComponentId]>,
) -> RfResult<()> {
    if provenance.source_id.trim().is_empty() || provenance.dataset_version.trim().is_empty() {
        return Err(attach_components(
            RfError::invalid_input(format!(
                "PR76 {subject} provenance requires non-empty source_id and dataset_version"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_provenance"),
            related_components.unwrap_or(&[]),
        ));
    }
    if let Some(note) = &provenance.note
        && note.trim().is_empty()
    {
        return Err(attach_components(
            RfError::invalid_input(format!(
                "PR76 {subject} provenance note must not be blank when provided"
            ))
            .with_diagnostic_code("thermo.pr76.invalid_provenance"),
            related_components.unwrap_or(&[]),
        ));
    }
    Ok(())
}

fn attach_components(mut error: RfError, component_ids: &[ComponentId]) -> RfError {
    for id in component_ids {
        error = error.with_related_component_id(id.clone());
    }
    error
}

fn is_positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.0
}
