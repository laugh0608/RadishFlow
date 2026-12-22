//! Local loading and runtime assembly for Peng-Robinson 1976 (PR76) v2 property packages.
//!
//! Keeps the legacy v1 [`crate::LoadedPropertyPackage`] and [`crate::LocalThermoContext`]
//! completely untouched while providing strict validation, integrity verification, and
//! explicit capability disclosure for real PR76 packages.

use std::path::Path;
use std::time::SystemTime;

use rf_store::{
    StoredComponentIdealGasEnthalpy, StoredComponentIdentityMetadata, StoredGasConstantSpec,
    StoredIdealGasCpCorrelation, StoredIdealGasCpSegment, StoredParameterBasisKind,
    StoredParameterProvenance, StoredPr76BinaryInteraction, StoredPr76Component,
    StoredPr76PropertyPackagePayload, StoredPrBinaryParameterBasis, StoredPrEquationVariant,
    StoredPrMixingRule, StoredPropertyPackageManifest, StoredPropertyPackageRecord,
    StoredValidityDomain, read_pr76_property_package_payload_detailed,
    read_property_package_manifest_detailed,
};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, ComponentIdentityMetadata, EnthalpyReferenceState,
    GasConstantSpec, IdealGasCpSegment, ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel,
    Pr76Eos, Pr76ParameterSet, PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule,
    PrPureComponentParameters, ValidityDomain,
};
use rf_types::{ComponentId, RfError, RfResult};

use crate::conversion::property_package_manifest_from_stored;
use crate::runtime::check_local_availability;
use crate::{
    PackageDataOrigin, PackageFailureKind, PackageLoadError, PackageProvenance, PackageResult,
    PropertyPackageManifest, ThermoCapability,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Pr76ComponentDescriptor {
    pub id: ComponentId,
    pub name: String,
    pub has_ideal_gas_enthalpy: bool,
    pub ideal_gas_temperature_domain_k: Option<(f64, f64)>,
}

/// Runtime capability and provenance descriptor for a validated PR76 v2 property package.
///
/// Implementation support is separated from parameter coverage and physical applicability:
/// `Pr76EnthalpyAndPh` is advertised only when every component provides a validated
/// piecewise ideal-gas Cp model with a non-empty common temperature domain.
#[derive(Debug, Clone, PartialEq)]
pub struct Pr76PropertyPackageDescriptor {
    pub manifest: PropertyPackageManifest,
    pub equation_variant: PrEquationVariant,
    pub mixing_rule: PrMixingRule,
    pub components: Vec<Pr76ComponentDescriptor>,
    pub implemented_capabilities: Vec<ThermoCapability>,
    pub applicability_notices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedPr76PropertyPackage {
    descriptor: Pr76PropertyPackageDescriptor,
    eos: Pr76Eos,
    enthalpy_model: Option<Pr76EnthalpyModel>,
    provenance: PackageProvenance,
}

impl LoadedPr76PropertyPackage {
    pub fn from_stored(
        manifest: StoredPropertyPackageManifest,
        payload: StoredPr76PropertyPackagePayload,
        origin: PackageDataOrigin,
        at: SystemTime,
    ) -> PackageResult<Self> {
        Self::from_stored_with_record(manifest, payload, origin, at, None)
    }

    pub(crate) fn from_stored_with_record(
        manifest: StoredPropertyPackageManifest,
        payload: StoredPr76PropertyPackagePayload,
        origin: PackageDataOrigin,
        at: SystemTime,
        record: Option<&StoredPropertyPackageRecord>,
    ) -> PackageResult<Self> {
        let id = manifest.package_id.as_str();
        let integrity = payload
            .verified_integrity_against_manifest(&manifest)
            .map_err(|error| PackageLoadError::stored(id, error))?;
        if let Some(record) = record {
            integrity
                .validate_expected(&record.hash, record.size_bytes)
                .map_err(|error| {
                    PackageLoadError::new(PackageFailureKind::IntegrityMismatch, Some(id), error)
                })?;
        }
        let runtime_manifest =
            property_package_manifest_from_stored(manifest.clone()).map_err(|error| {
                PackageLoadError::new(PackageFailureKind::InvalidData, Some(id), error)
            })?;
        check_local_availability(&runtime_manifest, at)?;

        let provenance = PackageProvenance {
            origin,
            manifest_schema_version: manifest.schema_version,
            payload_schema_version: payload.schema_version,
            payload_fingerprint: integrity.hash,
            canonical_payload_size_bytes: integrity.size_bytes,
            thermo_implementation: concat!("rf-thermo::pr76::Pr76Eos@", env!("CARGO_PKG_VERSION")),
            flash_implementation: concat!("rf-flash::pr76@", env!("CARGO_PKG_VERSION")),
        };

        let (eos, enthalpy_model, component_descriptors, applicability_notices) =
            assemble_pr76_models(payload).map_err(|error| {
                PackageLoadError::new(PackageFailureKind::InvalidData, Some(id), error)
            })?;

        let mut implemented_capabilities = vec![
            ThermoCapability::Pr76Eos,
            ThermoCapability::CompositionDependentTpFlash,
            ThermoCapability::Pr76Saturation,
        ];
        if enthalpy_model.is_some() {
            implemented_capabilities.push(ThermoCapability::Pr76EnthalpyAndPh);
        }

        let descriptor = Pr76PropertyPackageDescriptor {
            manifest: runtime_manifest,
            equation_variant: eos.parameters().variant(),
            mixing_rule: eos.parameters().mixing_rule(),
            components: component_descriptors,
            implemented_capabilities,
            applicability_notices,
        };

        Ok(Self {
            descriptor,
            eos,
            enthalpy_model,
            provenance,
        })
    }

    pub fn descriptor(&self) -> &Pr76PropertyPackageDescriptor {
        &self.descriptor
    }

    pub fn manifest(&self) -> &PropertyPackageManifest {
        &self.descriptor.manifest
    }

    pub fn eos(&self) -> &Pr76Eos {
        &self.eos
    }

    pub fn enthalpy_model(&self) -> Option<&Pr76EnthalpyModel> {
        self.enthalpy_model.as_ref()
    }

    pub fn provenance(&self) -> &PackageProvenance {
        &self.provenance
    }

    pub fn check_available(&self, at: SystemTime) -> PackageResult<()> {
        check_local_availability(self.manifest(), at)
    }
}

/// Owned local PR76 thermodynamic runtime context; contains no file handles, network callbacks,
/// or mutable registry state.
#[derive(Debug, Clone)]
pub struct LocalPr76Context {
    eos: Pr76Eos,
    enthalpy_model: Option<Pr76EnthalpyModel>,
    descriptor: Pr76PropertyPackageDescriptor,
    provenance: PackageProvenance,
}

impl LocalPr76Context {
    pub fn eos(&self) -> &Pr76Eos {
        &self.eos
    }

    pub fn enthalpy_model(&self) -> Option<&Pr76EnthalpyModel> {
        self.enthalpy_model.as_ref()
    }

    pub fn require_enthalpy_model(&self) -> RfResult<&Pr76EnthalpyModel> {
        self.enthalpy_model.as_ref().ok_or_else(|| {
            RfError::thermo(format!(
                "PR76 property package `{}` does not provide complete ideal-gas Cp data for enthalpy/PH calculations",
                self.descriptor.manifest.package_id
            ))
            .with_diagnostic_code("property_package.pr76.missing_enthalpy_model")
        })
    }

    pub fn descriptor(&self) -> &Pr76PropertyPackageDescriptor {
        &self.descriptor
    }

    pub fn provenance(&self) -> &PackageProvenance {
        &self.provenance
    }
}

pub fn prepare_local_pr76_context(
    package: LoadedPr76PropertyPackage,
) -> PackageResult<LocalPr76Context> {
    Ok(LocalPr76Context {
        eos: package.eos,
        enthalpy_model: package.enthalpy_model,
        descriptor: package.descriptor,
        provenance: package.provenance,
    })
}

pub fn load_pr76_property_package_files(
    manifest_path: impl AsRef<Path>,
    payload_path: impl AsRef<Path>,
    at: SystemTime,
) -> PackageResult<LoadedPr76PropertyPackage> {
    let manifest = read_property_package_manifest_detailed(manifest_path).map_err(|error| {
        let mut failure = PackageLoadError::stored("", error);
        failure.package_id = None;
        failure
    })?;
    let id = manifest.package_id.as_str();
    let runtime_manifest = property_package_manifest_from_stored(manifest.clone())
        .map_err(|error| PackageLoadError::new(PackageFailureKind::InvalidData, Some(id), error))?;
    check_local_availability(&runtime_manifest, at)?;
    let payload = read_pr76_property_package_payload_detailed(payload_path)
        .map_err(|error| PackageLoadError::stored(id, error))?;
    LoadedPr76PropertyPackage::from_stored(manifest, payload, PackageDataOrigin::LocalFiles, at)
}

#[allow(clippy::type_complexity)]
fn assemble_pr76_models(
    payload: StoredPr76PropertyPackagePayload,
) -> RfResult<(
    Pr76Eos,
    Option<Pr76EnthalpyModel>,
    Vec<Pr76ComponentDescriptor>,
    Vec<String>,
)> {
    let variant = match payload.equation_variant {
        StoredPrEquationVariant::Pr1976 => PrEquationVariant::Pr1976,
    };
    let mixing_rule = match payload.mixing_rule {
        StoredPrMixingRule::ClassicVanDerWaals => PrMixingRule::ClassicVanDerWaals,
    };
    let gas_constant = convert_gas_constant(payload.gas_constant);
    let r_value = gas_constant.value_j_per_mol_k;

    let mut pure_components = Vec::with_capacity(payload.components.len());
    let mut ideal_gas_models = Vec::new();
    let mut component_descriptors = Vec::with_capacity(payload.components.len());
    let mut all_have_ideal_gas = true;

    for component in payload.components {
        let id = component.id.clone();
        let name = component.name.clone();
        let (pure, maybe_stored_enthalpy) = convert_component(component);
        pure_components.push(pure);

        if let Some(stored_enthalpy) = maybe_stored_enthalpy {
            let model = convert_ideal_gas_enthalpy(&id, stored_enthalpy, r_value)?;
            let domain = model.temperature_domain_k();
            component_descriptors.push(Pr76ComponentDescriptor {
                id,
                name,
                has_ideal_gas_enthalpy: true,
                ideal_gas_temperature_domain_k: Some((*domain.start(), *domain.end())),
            });
            ideal_gas_models.push(model);
        } else {
            all_have_ideal_gas = false;
            component_descriptors.push(Pr76ComponentDescriptor {
                id,
                name,
                has_ideal_gas_enthalpy: false,
                ideal_gas_temperature_domain_k: None,
            });
        }
    }

    let binary_records = payload
        .binary_interactions
        .into_iter()
        .map(convert_binary_interaction)
        .collect();

    let parameter_set = Pr76ParameterSet::new(
        variant,
        mixing_rule,
        gas_constant,
        pure_components,
        binary_records,
    )?;
    let eos = Pr76Eos::new(parameter_set)?;

    let enthalpy_model = if all_have_ideal_gas {
        Some(Pr76EnthalpyModel::new(eos.clone(), ideal_gas_models)?)
    } else {
        None
    };

    Ok((
        eos,
        enthalpy_model,
        component_descriptors,
        payload.applicability_notices,
    ))
}

fn convert_provenance(provenance: StoredParameterProvenance) -> ParameterProvenance {
    let basis = match provenance.basis {
        StoredParameterBasisKind::Cited => ParameterBasisKind::Cited,
        StoredParameterBasisKind::SyntheticTest => ParameterBasisKind::SyntheticTest,
    };
    let mut out = ParameterProvenance::new(provenance.source_id, provenance.dataset_version, basis);
    if let Some(note) = provenance.note {
        out = out.with_note(note);
    }
    out
}

fn convert_gas_constant(spec: StoredGasConstantSpec) -> GasConstantSpec {
    GasConstantSpec::new(spec.value_j_per_mol_k, convert_provenance(spec.provenance))
}

fn convert_validity_domain(domain: StoredValidityDomain) -> ValidityDomain {
    let mut out = ValidityDomain::undeclared();
    if let Some(t) = domain.temperature_range_k {
        out = out.with_temperature_range_k(t.min_k..=t.max_k);
    }
    if let Some(p) = domain.pressure_range_pa {
        out = out.with_pressure_range_pa(p.min_pa..=p.max_pa);
    }
    out
}

fn convert_identity(identity: StoredComponentIdentityMetadata) -> ComponentIdentityMetadata {
    let mut out = ComponentIdentityMetadata::default();
    if let Some(cas) = identity.cas_registry_number {
        out = out.with_cas(cas);
    }
    if let Some(inchi_key) = identity.inchi_key {
        out = out.with_inchi_key(inchi_key);
    }
    out
}

fn convert_component(
    component: StoredPr76Component,
) -> (
    PrPureComponentParameters,
    Option<StoredComponentIdealGasEnthalpy>,
) {
    let pure = PrPureComponentParameters::new(
        component.id,
        component.name,
        component.critical_temperature_k,
        component.critical_pressure_pa,
        component.acentric_factor,
        component.molar_mass_kg_per_mol,
        convert_provenance(component.provenance),
    )
    .with_identity(convert_identity(component.identity))
    .with_validity_domain(convert_validity_domain(component.validity_domain));
    (pure, component.ideal_gas_enthalpy)
}

fn convert_binary_interaction(binary: StoredPr76BinaryInteraction) -> PrBinaryInteractionRecord {
    let record = match binary.basis {
        StoredPrBinaryParameterBasis::Cited { provenance } => PrBinaryInteractionRecord::cited(
            binary.component_a,
            binary.component_b,
            binary.k_ij,
            convert_provenance(provenance),
        ),
        StoredPrBinaryParameterBasis::ExplicitZeroAssumption {
            rationale,
            dataset_version,
        } => PrBinaryInteractionRecord::explicit_zero_assumption(
            binary.component_a,
            binary.component_b,
            rationale,
            dataset_version,
        ),
    };
    record.with_validity_domain(convert_validity_domain(binary.validity_domain))
}

fn convert_ideal_gas_enthalpy(
    component_id: &ComponentId,
    stored: StoredComponentIdealGasEnthalpy,
    gas_constant_j_per_mol_k: f64,
) -> RfResult<ComponentIdealGasEnthalpyModel> {
    let mut segments = Vec::with_capacity(stored.segments.len());
    for segment in stored.segments {
        segments.push(convert_cp_segment(segment, gas_constant_j_per_mol_k)?);
    }
    let reference = EnthalpyReferenceState::new(
        stored.reference.reference_temperature_k,
        stored.reference.reference_enthalpy_j_per_mol,
    );
    let provenance = convert_provenance(stored.provenance);
    if let Some(tol) = stored.max_seam_discontinuity_j_per_mol_k {
        ComponentIdealGasEnthalpyModel::with_seam_tolerance(
            component_id.clone(),
            segments,
            reference,
            provenance,
            tol,
        )
    } else {
        ComponentIdealGasEnthalpyModel::new(component_id.clone(), segments, reference, provenance)
    }
}

fn convert_cp_segment(
    segment: StoredIdealGasCpSegment,
    gas_constant_j_per_mol_k: f64,
) -> RfResult<IdealGasCpSegment> {
    let range = segment.min_temperature_k..=segment.max_temperature_k;
    match segment.correlation {
        StoredIdealGasCpCorrelation::Polynomial {
            coefficients_j_per_mol_k,
        } => Ok(IdealGasCpSegment::polynomial(
            range,
            coefficients_j_per_mol_k,
        )),
        StoredIdealGasCpCorrelation::Nasa9Si {
            coefficients_j_per_mol_k,
        } => Ok(IdealGasCpSegment::nasa9_si(range, coefficients_j_per_mol_k)),
        StoredIdealGasCpCorrelation::Nasa9Dimensionless { coefficients } => {
            IdealGasCpSegment::nasa9_dimensionless(range, coefficients, gas_constant_j_per_mol_k)
        }
    }
}
