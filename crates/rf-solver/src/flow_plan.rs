//! Formal steady-state plan values. Persistence and workspace identity are
//! supplied by callers. Configuration checks allow an editable graph that
//! is not ready to execute.
use crate::partitioned::{RecycleSolveOptions, assemble_partitioned_plan};
use crate::single_phase_recycle::{SinglePhaseRecycleOptions, validate_recycle_plan};
use rf_model::Flowsheet;
use rf_thermo::SensibleEnthalpyModel;
use rf_types::{ComponentId, RfError, RfResult, StreamId, UnitId};
use std::collections::{BTreeMap, BTreeSet};

fn validate_heat_duties(heat_duties_w: &BTreeMap<UnitId, f64>) -> RfResult<()> {
    for (id, duty) in heat_duties_w {
        if id.as_str().trim().is_empty() || !duty.is_finite() {
            return Err(RfError::invalid_input(
                "heat duties require non-blank unit IDs and finite values",
            )
            .with_related_unit_id(id.clone()));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct SinglePhaseOptions {
    pub model: SensibleEnthalpyModel,
    pub heat_duties_w: BTreeMap<UnitId, f64>,
}

impl SinglePhaseOptions {
    pub fn new(
        capacities: BTreeMap<ComponentId, f64>,
        temperature_range_k: std::ops::RangeInclusive<f64>,
        pressure_pa: f64,
        heat_duties_w: BTreeMap<UnitId, f64>,
    ) -> RfResult<Self> {
        let result = Self {
            model: SensibleEnthalpyModel::new(capacities, temperature_range_k, pressure_pa)?,
            heat_duties_w,
        };
        result.validate_configuration()?;
        Ok(result)
    }

    fn validate_configuration(&self) -> RfResult<()> {
        validate_heat_duties(&self.heat_duties_w)
    }
    fn validate_for(&self, flowsheet: &Flowsheet) -> RfResult<()> {
        for id in self.model.heat_capacities_j_per_mol_k().keys() {
            if !flowsheet.components.contains_key(id) {
                return Err(RfError::invalid_input(
                    "heat capacity references an unknown component",
                )
                .with_related_component_id(id.clone()));
            }
        }
        for id in self.heat_duties_w.keys() {
            flowsheet.unit(id)?;
        }
        for unit in flowsheet.units.values() {
            rf_unitops::catalog::instantiate_single_phase_with_heat_duty(
                unit,
                &flowsheet.streams,
                &self.model,
                self.heat_duties_w.get(&unit.id).copied(),
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SinglePhaseRecycleConfiguration {
    pub properties: SinglePhaseOptions,
    pub recycle: SinglePhaseRecycleOptions,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FlowPlanConfiguration {
    #[default]
    Acyclic,
    /// Acyclic PR76. The external package is bound separately by the host.
    Pr76 {
        heat_duties_w: BTreeMap<UnitId, f64>,
    },
    Partitioned(RecycleSolveOptions),
    Simultaneous(crate::simultaneous::ModularOptions),
    EquationOriented(crate::equation_oriented::EquationOptions),
    Mixed(crate::mixed::MixedOptions),
    SinglePhase(SinglePhaseOptions),
    SinglePhaseRecycle(Box<SinglePhaseRecycleConfiguration>),
}
impl FlowPlanConfiguration {
    pub fn single_phase_properties(&self) -> Option<&SinglePhaseOptions> {
        match self {
            Self::SinglePhase(options) => Some(options),
            Self::SinglePhaseRecycle(options) => Some(&options.properties),
            _ => None,
        }
    }

    pub fn project_model_method(&self) -> Option<&'static str> {
        match self {
            Self::SinglePhase(_) => Some("radishflow.acyclic-single-vapor-sensible"),
            Self::SinglePhaseRecycle(_) => Some("radishflow.single-vapor-sensible-recycle"),
            _ => None,
        }
    }

    /// Validate the configuration without requiring a ready flowsheet.
    pub fn validate_configuration(&self) -> RfResult<()> {
        match self {
            Self::Acyclic => Ok(()),
            Self::Pr76 { heat_duties_w } => validate_heat_duties(heat_duties_w),
            Self::SinglePhase(o) => o.validate_configuration(),
            Self::SinglePhaseRecycle(o) => {
                o.properties.validate_configuration()?;
                o.recycle.validate_configuration()?;
                o.recycle.validate_initial_shape()
            }
            Self::Mixed(o) => o.validate_shape(),
            Self::Partitioned(o) => o.validate_configuration(),
            Self::Simultaneous(o) => o.validate_configuration(),
            Self::EquationOriented(o) => o.validate_shape().map_err(|e| e.error),
        }
    }

    /// An explicit outlet temperature cannot coexist with a PR76 heat duty.
    pub fn validate_pr76_outlet_temperature(&self, id: &UnitId) -> RfResult<()> {
        if let Self::Pr76 { heat_duties_w } = self
            && heat_duties_w.contains_key(id)
        {
            return Err(RfError::invalid_input(
                "PR76 outlet temperature and heat duty are mutually exclusive",
            )
            .with_diagnostic_code("solver.pr76.conflicting_heat_specifications")
            .with_related_unit_id(id.clone()));
        }
        Ok(())
    }

    /// Keep persisted PR76 heat specifications valid even on a partially connected graph.
    pub fn validate_pr76_heat_duties(&self, flowsheet: &Flowsheet) -> RfResult<()> {
        let Self::Pr76 { heat_duties_w } = self else {
            return Ok(());
        };
        validate_heat_duties(heat_duties_w)?;
        for id in heat_duties_w.keys() {
            let unit = flowsheet.units.get(id).ok_or_else(|| {
                RfError::invalid_input(format!("PR76 heat duty still references unit `{id}`"))
                    .with_diagnostic_code("solver.pr76.unknown_heat_duty_target")
                    .with_related_unit_id(id.clone())
            })?;
            if !matches!(unit.kind.as_str(), "heater" | "cooler") {
                return Err(
                    RfError::invalid_input("PR76 heat duty requires a Heater/Cooler")
                        .with_diagnostic_code("solver.pr76.unsupported_heat_duty_target")
                        .with_related_unit_id(id.clone()),
                );
            }
            if unit.parameters.outlet_temperature_k.is_some() {
                self.validate_pr76_outlet_temperature(id)?;
            }
        }
        Ok(())
    }

    /// Check the selected plan against the current graph without evaluating properties.
    pub fn validate_for(&self, flowsheet: &Flowsheet) -> RfResult<()> {
        match self {
            Self::Mixed(o) => crate::mixed::assemble(flowsheet, o).map(|_| ()),
            Self::EquationOriented(o) => crate::equation_oriented::assemble(flowsheet, o)
                .and_then(|p| p.require_ready())
                .map_err(|e| e.error),
            Self::Acyclic => crate::sequential_execution_order(flowsheet).map(|_| ()),
            Self::Pr76 { .. } => {
                self.validate_pr76_heat_duties(flowsheet)?;
                crate::sequential_execution_order(flowsheet).map(|_| ())
            }
            Self::SinglePhase(o) => {
                crate::sequential_execution_order(flowsheet)?;
                o.validate_for(flowsheet)
            }
            Self::SinglePhaseRecycle(o) => {
                o.recycle.validate_initial_shape()?;
                validate_recycle_plan(flowsheet, &o.recycle)?;
                o.properties.validate_for(flowsheet)
            }
            Self::Partitioned(o) => assemble_partitioned_plan(flowsheet, o).map(|_| ()),
            Self::Simultaneous(o) => crate::simultaneous::assemble(flowsheet, o).map(|_| ()),
        }
    }
    pub fn referenced_unit_ids(&self) -> BTreeSet<UnitId> {
        match self {
            Self::Acyclic => BTreeSet::new(),
            Self::Pr76 { heat_duties_w } => heat_duties_w.keys().cloned().collect(),
            Self::SinglePhase(o) => o.heat_duties_w.keys().cloned().collect(),
            Self::SinglePhaseRecycle(o) => o
                .properties
                .heat_duties_w
                .keys()
                .cloned()
                .chain([
                    o.recycle.tear.source.unit_id.clone(),
                    o.recycle.tear.sink.unit_id.clone(),
                ])
                .collect(),
            Self::EquationOriented(o) => o.referenced_unit_ids(),
            Self::Mixed(o) => o.referenced_unit_ids(),
            Self::Simultaneous(o) => o
                .scales
                .iter()
                .flat_map(|s| s.keys())
                .flat_map(|b| [b.source.unit_id.clone(), b.sink.unit_id.clone()])
                .collect(),
            Self::Partitioned(o) => o
                .tears
                .iter()
                .flat_map(|t| [t.source.unit_id.clone(), t.sink.unit_id.clone()])
                .collect(),
        }
    }
    pub fn referenced_stream_ids(&self) -> BTreeSet<StreamId> {
        match self {
            Self::Acyclic | Self::Pr76 { .. } | Self::SinglePhase(_) => BTreeSet::new(),
            Self::SinglePhaseRecycle(o) => [o.recycle.tear.stream_id.clone()].into(),
            Self::EquationOriented(o) => o.referenced_stream_ids(),
            Self::Mixed(o) => o.referenced_stream_ids(),
            Self::Simultaneous(o) => o
                .scales
                .iter()
                .flat_map(|s| s.keys())
                .map(|b| b.stream.clone())
                .collect(),
            Self::Partitioned(o) => o.tears.iter().map(|t| t.stream_id.clone()).collect(),
        }
    }
}
