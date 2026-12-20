//! Versioned project configuration DTOs. They contain no solver workspace or UI identity.
use super::{
    EQUATION_ORIENTED_METHOD, PR76_METHOD, PR76_RECYCLE_METHOD, SIMULTANEOUS_METHOD,
    SINGLE_PHASE_METHOD, SINGLE_PHASE_RECYCLE_METHOD, StoredCouplingScale, StoredCouplingScaling,
    StoredEquationBinding, StoredEquationPlan, StoredEquationScale, StoredEquationScaling,
    StoredEquationSpecification, StoredEquationVariableBinding, StoredModularPlan, StoredPr76Plan,
    StoredPr76RecyclePlan, StoredSinglePhasePlan, StoredSinglePhaseRecyclePlan,
};
use rf_types::{ComponentId, RfError, RfResult, StreamId, UnitId};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;

pub const ACYCLIC_METHOD: &str = "radishflow.acyclic-sm";
pub const PARTITIONED_METHOD: &str = "radishflow.partitioned-sm";
#[derive(Debug, Clone, Default, PartialEq)]
pub enum StoredFlowPlan {
    #[default]
    Acyclic,
    Partitioned(StoredRecyclePlan),
    Simultaneous(StoredModularPlan),
    EquationOriented(StoredEquationPlan),
    Mixed(super::StoredMixedPlan),
    MixedRecycle(Box<super::StoredMixedRecyclePlan>),
    MixedSerialRecycle(Box<super::StoredMixedSerialRecyclePlan>),
    SinglePhase(StoredSinglePhasePlan),
    SinglePhaseRecycle(Box<StoredSinglePhaseRecyclePlan>),
    Pr76(StoredPr76Plan),
    Pr76Recycle(Box<StoredPr76RecyclePlan>),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredFixedBoundary {
    pub temperature_k: f64,
    pub pressure_pa: f64,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPortBinding {
    pub unit_id: UnitId,
    pub port: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredComponentValue {
    pub component_id: ComponentId,
    pub value: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredTearInitialization {
    ZeroComponentFlows,
    ComponentFlows {
        #[serde(rename = "valuesMolS")]
        values_mol_s: Vec<StoredComponentValue>,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredResidualScaling {
    EvaluatedFreshTotal,
    ComponentValues {
        #[serde(rename = "valuesMolS")]
        values_mol_s: Vec<StoredComponentValue>,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredTear {
    pub stream_id: StreamId,
    pub source: StoredPortBinding,
    pub sink: StoredPortBinding,
    pub initialization: StoredTearInitialization,
    pub residual_scaling: StoredResidualScaling,
}

impl StoredTear {
    pub(super) fn validate(&self) -> RfResult<()> {
        validate_tear_inputs(
            &self.stream_id,
            &self.source,
            &self.sink,
            &self.initialization,
        )?;
        if let StoredResidualScaling::ComponentValues { values_mol_s } = &self.residual_scaling {
            validate_values(values_mol_s, true)?;
        }
        Ok(())
    }
}

pub(super) fn validate_tear_inputs(
    stream: &StreamId,
    source: &StoredPortBinding,
    sink: &StoredPortBinding,
    initialization: &StoredTearInitialization,
) -> RfResult<()> {
    if stream.as_str().trim().is_empty() {
        return Err(RfError::invalid_input(
            "simulation.tears: blank stream identity",
        ));
    }
    for port in [source, sink] {
        if port.unit_id.as_str().trim().is_empty() || port.port.trim().is_empty() {
            return Err(RfError::invalid_input(
                "simulation.tears: blank unit or port binding",
            ));
        }
    }
    if let StoredTearInitialization::ComponentFlows { values_mol_s } = initialization {
        validate_values(values_mol_s, false)?;
    }
    Ok(())
}

impl StoredTearInitialization {
    pub(super) fn canonicalize(&mut self) {
        if let Self::ComponentFlows { values_mol_s } = self {
            values_mol_s.sort_by(|left, right| left.component_id.cmp(&right.component_id));
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct StoredRecyclePlan {
    pub fixed_boundary: StoredFixedBoundary,
    pub max_iteration_evaluations: usize,
    pub tears: Vec<StoredTear>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredMethod {
    pub id: String,
    pub version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlanWire {
    method: StoredMethod,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    acceptance_contract_version: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    fixed_boundary: Option<StoredFixedBoundary>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    max_iteration_evaluations: Option<usize>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    tears: Option<Vec<StoredTear>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    response_contract_version: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    scaling: Option<PlanScalingWire>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    equation_contract_version: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    specifications: Option<Vec<StoredEquationSpecification>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    blocks: Option<Vec<super::StoredMixedBlock>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    recycle_regions: Option<[super::StoredMixedRecycleRegion; 2]>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    single_phase: Option<StoredSinglePhasePlan>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    single_phase_recycle: Option<StoredSinglePhaseRecyclePlan>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pr76: Option<StoredPr76Plan>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pr76_recycle: Option<StoredPr76RecyclePlan>,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PlanScalingWire {
    EvaluatedFreshTotal,
    EvaluatedRegionInletAndGlobalFeedTotal,
    ExplicitCouplings {
        values: Vec<StoredCouplingScale>,
    },
    ExplicitEquations {
        variables: Vec<StoredEquationScale<StoredEquationVariableBinding>>,
        equations: Vec<StoredEquationScale<StoredEquationBinding>>,
    },
}
impl From<StoredCouplingScaling> for PlanScalingWire {
    fn from(s: StoredCouplingScaling) -> Self {
        match s {
            StoredCouplingScaling::EvaluatedFreshTotal => Self::EvaluatedFreshTotal,
            StoredCouplingScaling::ExplicitCouplings { values } => {
                Self::ExplicitCouplings { values }
            }
        }
    }
}
impl From<StoredEquationScaling> for PlanScalingWire {
    fn from(s: StoredEquationScaling) -> Self {
        match s {
            StoredEquationScaling::EvaluatedFreshTotal => Self::EvaluatedFreshTotal,
            StoredEquationScaling::ExplicitEquations {
                variables,
                equations,
            } => Self::ExplicitEquations {
                variables,
                equations,
            },
        }
    }
}
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
impl StoredFlowPlan {
    pub fn requires_product_composition(&self) -> bool {
        matches!(self, Self::EquationOriented(o) if o.contract_version() == super::PRODUCT_COMPOSITION_VERSION)
    }

    pub fn method(&self) -> StoredMethod {
        StoredMethod {
            id: match self {
                Self::Acyclic => ACYCLIC_METHOD,
                Self::Partitioned(_) => PARTITIONED_METHOD,
                Self::Simultaneous(_) => SIMULTANEOUS_METHOD,
                Self::EquationOriented(_) => EQUATION_ORIENTED_METHOD,
                Self::Mixed(_) => super::MIXED_METHOD,
                Self::MixedRecycle(_) => super::MIXED_RECYCLE_METHOD,
                Self::MixedSerialRecycle(_) => super::MIXED_SERIAL_RECYCLE_METHOD,
                Self::SinglePhase(_) => SINGLE_PHASE_METHOD,
                Self::SinglePhaseRecycle(_) => SINGLE_PHASE_RECYCLE_METHOD,
                Self::Pr76(_) => PR76_METHOD,
                Self::Pr76Recycle(_) => PR76_RECYCLE_METHOD,
            }
            .into(),
            version: 1,
        }
    }
    pub fn validate(&self) -> RfResult<()> {
        if let Self::Pr76Recycle(p) = self {
            return p.validate();
        }
        if let Self::Pr76(p) = self {
            return p.validate();
        }
        if let Self::SinglePhaseRecycle(p) = self {
            return p.validate();
        }
        if let Self::SinglePhase(p) = self {
            return p.validate();
        }
        if let Self::MixedRecycle(p) = self {
            return p.validate();
        }
        if let Self::MixedSerialRecycle(p) = self {
            return p.validate();
        }
        if let Self::Mixed(p) = self {
            return p.validate();
        }
        if let Self::Simultaneous(plan) = self {
            return plan.validate();
        }
        if let Self::EquationOriented(plan) = self {
            return plan.validate();
        }
        let Self::Partitioned(plan) = self else {
            return Ok(());
        };
        if !plan.fixed_boundary.temperature_k.is_finite()
            || plan.fixed_boundary.temperature_k <= 0.0
            || !plan.fixed_boundary.pressure_pa.is_finite()
            || plan.fixed_boundary.pressure_pa <= 0.0
            || !(1..=500).contains(&plan.max_iteration_evaluations)
        {
            return Err(RfError::invalid_input(
                "simulation: fixed T/P must be positive finite and iteration budget in 1..=500",
            ));
        }
        let mut streams = BTreeSet::new();
        for (index, tear) in plan.tears.iter().enumerate() {
            if !streams.insert(&tear.stream_id) {
                return Err(RfError::invalid_input(format!(
                    "simulation.steadyStatePlan.tears[{index}].streamId: duplicate stream identity {:?}",
                    tear.stream_id.as_str()
                )));
            }
            tear.validate()?;
        }
        Ok(())
    }
}
fn validate_values(values: &[StoredComponentValue], positive: bool) -> RfResult<()> {
    let mut seen = BTreeSet::new();
    for item in values {
        if item.component_id.as_str().trim().is_empty()
            || !seen.insert(&item.component_id)
            || !item.value.is_finite()
            || item.value < 0.0
            || (positive && item.value == 0.0)
        {
            return Err(RfError::invalid_input("simulation: component values must be unique, finite and in the declared nonnegative/positive domain").with_related_component_id(item.component_id.clone()));
        }
    }
    Ok(())
}
impl Serialize for StoredFlowPlan {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        let mut wire = PlanWire {
            method: self.method(),
            acceptance_contract_version: None,
            fixed_boundary: None,
            max_iteration_evaluations: None,
            tears: None,
            response_contract_version: None,
            scaling: None,
            equation_contract_version: None,
            specifications: None,
            blocks: None,
            recycle_regions: None,
            single_phase: None,
            single_phase_recycle: None,
            pr76: None,
            pr76_recycle: None,
        };
        if let Self::Pr76(plan) = self {
            wire.pr76 = Some(plan.clone());
        }
        if let Self::Pr76Recycle(plan) = self {
            wire.pr76_recycle = Some((**plan).clone());
        }
        if let Self::SinglePhase(plan) = self {
            wire.single_phase = Some(plan.clone());
        }
        if let Self::SinglePhaseRecycle(plan) = self {
            wire.single_phase_recycle = Some((**plan).clone());
        }
        if let Self::Partitioned(plan) = self {
            wire.acceptance_contract_version = Some(1);
            wire.fixed_boundary = Some(plan.fixed_boundary.clone());
            wire.max_iteration_evaluations = Some(plan.max_iteration_evaluations);
            wire.tears = Some(plan.tears.clone());
        }
        if let Self::Simultaneous(plan) = self {
            wire.acceptance_contract_version = Some(1);
            wire.response_contract_version = Some(1);
            wire.fixed_boundary = Some(plan.fixed_boundary.clone());
            wire.scaling = Some(plan.canonical_scaling().into());
        }
        if let Self::EquationOriented(plan) = self {
            let plan = plan.canonicalized();
            wire.acceptance_contract_version = Some(plan.contract_version());
            wire.equation_contract_version = wire.acceptance_contract_version;
            wire.fixed_boundary = Some(plan.fixed_boundary);
            wire.specifications = Some(plan.specifications);
            wire.scaling = Some(plan.scaling.into());
        }
        if let Self::Mixed(plan) = self {
            wire.acceptance_contract_version = Some(1);
            wire.fixed_boundary = Some(plan.fixed_boundary.clone());
            wire.blocks = Some(plan.canonicalized().blocks);
        }
        if let Self::MixedRecycle(plan) = self {
            wire.acceptance_contract_version = Some(1);
            wire.fixed_boundary = Some(plan.mixed.fixed_boundary.clone());
            wire.blocks = Some(plan.mixed.canonicalized().blocks);
            wire.max_iteration_evaluations = Some(plan.max_iteration_evaluations);
            let mut tear = plan.tear.clone();
            tear.initialization.canonicalize();
            wire.tears = Some(vec![tear]);
        }
        if let Self::MixedSerialRecycle(plan) = self {
            let plan = plan.canonicalized();
            wire.acceptance_contract_version = Some(1);
            wire.fixed_boundary = Some(plan.mixed.fixed_boundary);
            wire.blocks = Some(plan.mixed.blocks);
            wire.scaling = Some(PlanScalingWire::EvaluatedRegionInletAndGlobalFeedTotal);
            wire.recycle_regions = Some(plan.recycle_regions);
        }
        wire.serialize(s)
    }
}
impl<'de> Deserialize<'de> for StoredFlowPlan {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = PlanWire::deserialize(d)?;
        let missing = || {
            serde::de::Error::custom(
                "simulation: missing partitioned plan field or unsupported contract",
            )
        };
        if w.method.id != EQUATION_ORIENTED_METHOD
            && (w.equation_contract_version.is_some() || w.specifications.is_some())
        {
            return Err(serde::de::Error::custom(
                "simulation: EO fields require EO method",
            ));
        }
        if !matches!(
            w.method.id.as_str(),
            super::MIXED_METHOD | super::MIXED_RECYCLE_METHOD | super::MIXED_SERIAL_RECYCLE_METHOD
        ) && w.blocks.is_some()
        {
            return Err(serde::de::Error::custom("blocks require Mixed method"));
        }
        if w.method.id != super::MIXED_SERIAL_RECYCLE_METHOD && w.recycle_regions.is_some() {
            return Err(serde::de::Error::custom(
                "recycleRegions requires Mixed serial recycle",
            ));
        }
        if w.method.id != SINGLE_PHASE_METHOD && w.single_phase.is_some() {
            return Err(serde::de::Error::custom(
                "singlePhase requires the single-vapor method",
            ));
        }
        if w.method.id != SINGLE_PHASE_RECYCLE_METHOD && w.single_phase_recycle.is_some() {
            return Err(serde::de::Error::custom(
                "singlePhaseRecycle requires the single-vapor recycle method",
            ));
        }
        if w.method.id != PR76_METHOD && w.pr76.is_some() {
            return Err(serde::de::Error::custom(
                "pr76 requires the acyclic PR76 method",
            ));
        }
        if w.method.id != PR76_RECYCLE_METHOD && w.pr76_recycle.is_some() {
            return Err(serde::de::Error::custom(
                "pr76Recycle requires the PR76 single-tear recycle method",
            ));
        }
        let result = match (w.method.id.as_str(), w.method.version) {
            (super::MIXED_SERIAL_RECYCLE_METHOD, 1)
                if w.acceptance_contract_version == Some(1)
                    && w.response_contract_version.is_none()
                    && w.tears.is_none()
                    && w.max_iteration_evaluations.is_none()
                    && matches!(
                        w.scaling,
                        Some(PlanScalingWire::EvaluatedRegionInletAndGlobalFeedTotal)
                    ) =>
            {
                Self::MixedSerialRecycle(Box::new(
                    super::StoredMixedSerialRecyclePlan {
                        mixed: super::StoredMixedPlan {
                            fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                            blocks: w.blocks.ok_or_else(missing)?,
                        },
                        recycle_regions: w.recycle_regions.ok_or_else(missing)?,
                    }
                    .canonicalized(),
                ))
            }
            (super::MIXED_RECYCLE_METHOD, 1)
                if w.acceptance_contract_version == Some(1)
                    && w.response_contract_version.is_none()
                    && w.scaling.is_none() =>
            {
                let [mut tear]: [StoredTear; 1] =
                    w.tears.ok_or_else(missing)?.try_into().map_err(|_| {
                        serde::de::Error::custom(
                            "simulation.tears: mixed recycle requires exactly one tear",
                        )
                    })?;
                tear.initialization.canonicalize();
                Self::MixedRecycle(Box::new(super::StoredMixedRecyclePlan {
                    mixed: super::StoredMixedPlan {
                        fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                        blocks: w.blocks.ok_or_else(missing)?,
                    }
                    .canonicalized(),
                    max_iteration_evaluations: w.max_iteration_evaluations.ok_or_else(missing)?,
                    tear,
                }))
            }
            (super::MIXED_METHOD, 1)
                if w.acceptance_contract_version == Some(1)
                    && w.equation_contract_version.is_none()
                    && w.response_contract_version.is_none()
                    && w.tears.is_none()
                    && w.max_iteration_evaluations.is_none()
                    && w.scaling.is_none()
                    && w.specifications.is_none() =>
            {
                Self::Mixed(
                    super::StoredMixedPlan {
                        fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                        blocks: w.blocks.ok_or_else(missing)?,
                    }
                    .canonicalized(),
                )
            }
            (
                ACYCLIC_METHOD
                | SINGLE_PHASE_METHOD
                | SINGLE_PHASE_RECYCLE_METHOD
                | PR76_METHOD
                | PR76_RECYCLE_METHOD,
                1,
            ) if w.acceptance_contract_version.is_none()
                && w.fixed_boundary.is_none()
                && w.max_iteration_evaluations.is_none()
                && w.tears.is_none()
                && w.response_contract_version.is_none()
                && w.scaling.is_none() =>
            {
                match w.method.id.as_str() {
                    SINGLE_PHASE_METHOD => Self::SinglePhase(w.single_phase.ok_or_else(|| {
                        serde::de::Error::custom("singlePhase settings required")
                    })?),
                    SINGLE_PHASE_RECYCLE_METHOD => {
                        Self::SinglePhaseRecycle(Box::new(w.single_phase_recycle.ok_or_else(
                            || serde::de::Error::custom("singlePhaseRecycle settings required"),
                        )?))
                    }
                    PR76_METHOD => Self::Pr76(
                        w.pr76
                            .ok_or_else(|| serde::de::Error::custom("pr76 settings required"))?,
                    ),
                    PR76_RECYCLE_METHOD => {
                        Self::Pr76Recycle(Box::new(w.pr76_recycle.ok_or_else(|| {
                            serde::de::Error::custom("pr76Recycle settings required")
                        })?))
                    }
                    _ => Self::Acyclic,
                }
            }
            (PARTITIONED_METHOD, 1)
                if w.acceptance_contract_version == Some(1)
                    && w.response_contract_version.is_none()
                    && w.scaling.is_none() =>
            {
                Self::Partitioned(StoredRecyclePlan {
                    fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                    max_iteration_evaluations: w.max_iteration_evaluations.ok_or_else(missing)?,
                    tears: w.tears.ok_or_else(missing)?,
                })
            }
            (SIMULTANEOUS_METHOD, 1)
                if w.acceptance_contract_version == Some(1)
                    && w.response_contract_version == Some(1)
                    && w.tears.is_none()
                    && w.max_iteration_evaluations.is_none() =>
            {
                Self::Simultaneous(StoredModularPlan {
                    fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                    scaling: match w.scaling.ok_or_else(missing)? {
                        PlanScalingWire::EvaluatedFreshTotal => {
                            StoredCouplingScaling::EvaluatedFreshTotal
                        }
                        PlanScalingWire::ExplicitCouplings { values } => {
                            StoredCouplingScaling::ExplicitCouplings { values }
                        }
                        _ => {
                            return Err(serde::de::Error::custom(
                                "simulation: EO scaling cannot be used by modular method",
                            ));
                        }
                    },
                })
            }
            (EQUATION_ORIENTED_METHOD, 1)
                if w.acceptance_contract_version == w.equation_contract_version
                    && w.response_contract_version.is_none()
                    && w.tears.is_none()
                    && w.max_iteration_evaluations.is_none() =>
            {
                let plan = StoredEquationPlan {
                    fixed_boundary: w.fixed_boundary.ok_or_else(missing)?,
                    specifications: w.specifications.ok_or_else(missing)?,
                    scaling: match w.scaling.ok_or_else(missing)? {
                        PlanScalingWire::EvaluatedFreshTotal => {
                            StoredEquationScaling::EvaluatedFreshTotal
                        }
                        PlanScalingWire::ExplicitEquations {
                            variables,
                            equations,
                        } => StoredEquationScaling::ExplicitEquations {
                            variables,
                            equations,
                        },
                        _ => {
                            return Err(serde::de::Error::custom(
                                "simulation: coupling scaling cannot be used by EO method",
                            ));
                        }
                    },
                }
                .canonicalized();
                if w.equation_contract_version != Some(plan.contract_version()) {
                    return Err(serde::de::Error::custom(
                        "simulation: EO specification and contract version differ",
                    ));
                }
                Self::EquationOriented(plan)
            }
            _ => {
                return Err(serde::de::Error::custom(
                    "simulation: unsupported method, version or fields",
                ));
            }
        };
        result.validate().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}
