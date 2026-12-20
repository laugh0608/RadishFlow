//! Persisted steady-state flow plan contracts for Peng-Robinson 1976 (PR76) flowsheets
//! inside `project_v4` under capability `radishflow.pr76-steady-state` (version 1).

use std::collections::BTreeMap;

use rf_model::Flowsheet;
use rf_types::{
    ComponentId, DiagnosticPortTarget, PortDirection, PortKind, RfError, RfResult, StreamId, UnitId,
};
use serde::{Deserialize, Serialize};

use super::StoredPortBinding;

pub const PR76_CAPABILITY: &str = "radishflow.pr76-steady-state";
pub const PR76_METHOD: &str = "radishflow.acyclic-pr76";
pub const PR76_RECYCLE_METHOD: &str = "radishflow.pr76-single-tear-recycle";

/// Acyclic steady-state PR76 plan settings persisted in a v4 project.
///
/// PR76 property-package parameters live in the external v2 property-package payload;
/// the project plan stores only flowsheet-level operating overrides (such as Heater/Cooler
/// heat duties in watts).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76Plan {
    #[serde(default)]
    pub heat_duties_w: BTreeMap<UnitId, f64>,
}

impl StoredPr76Plan {
    pub fn validate(&self) -> RfResult<()> {
        for (id, &duty) in &self.heat_duties_w {
            if id.as_str().trim().is_empty() || !duty.is_finite() {
                return Err(RfError::invalid_input("pr76: invalid unit or heat duty")
                    .with_related_unit_id(id.clone()));
            }
        }
        Ok(())
    }

    pub(super) fn validate_references(&self, flowsheet: &Flowsheet) -> RfResult<()> {
        for id in self.heat_duties_w.keys() {
            let unit = flowsheet.unit(id)?;
            if !matches!(unit.kind.as_str(), "heater" | "cooler") {
                return Err(
                    RfError::invalid_input("pr76: heat duty requires a Heater/Cooler")
                        .with_related_unit_id(id.clone()),
                );
            }
            if unit.parameters.outlet_temperature_k.is_some() {
                return Err(RfError::invalid_input(
                    "pr76: outlet temperature and heat duty are mutually exclusive",
                )
                .with_diagnostic_code("solver.pr76.conflicting_heat_specifications")
                .with_related_unit_id(id.clone()));
            }
        }
        Ok(())
    }
}

/// Tear-stream update acceleration strategy for PR76 single-tear recycle plans.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StoredPr76Acceleration {
    DirectSubstitution,
    BoundedWegstein { q_min: f64, q_max: f64 },
}

impl Default for StoredPr76Acceleration {
    fn default() -> Self {
        Self::BoundedWegstein {
            q_min: -5.0,
            q_max: 0.0,
        }
    }
}

impl StoredPr76Acceleration {
    fn validate(&self) -> RfResult<()> {
        if let Self::BoundedWegstein { q_min, q_max } = self
            && (!q_min.is_finite() || !q_max.is_finite() || q_min > q_max)
        {
            return Err(RfError::invalid_input(
                "pr76Recycle: Wegstein bounds must be finite with qMin <= qMax",
            )
            .with_diagnostic_code("solver.pr76_recycle.invalid_acceleration"));
        }
        Ok(())
    }
}

/// Initial tear-stream estimate for a PR76 single-tear recycle solve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StoredPr76TearInitialization {
    ZeroFlowsAndEnthalpy,
    ComponentFlowsAndEnthalpy {
        component_flows_mol_s: BTreeMap<ComponentId, f64>,
        enthalpy_flow_w: f64,
        pressure_pa: f64,
    },
}

/// Directed tear stream binding breaking one PR76 material recycle cycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76Tear {
    pub stream_id: StreamId,
    pub source: StoredPortBinding,
    pub sink: StoredPortBinding,
    pub initialization: StoredPr76TearInitialization,
}

impl StoredPr76Tear {
    fn binding_error(&self) -> RfError {
        RfError::invalid_input(
            "pr76Recycle: tear must bind an existing material outlet port to a distinct material inlet port",
        )
        .with_diagnostic_code("solver.pr76_recycle.invalid_tear")
        .with_related_stream_id(self.stream_id.clone())
        .with_related_port_targets(
            [&self.source, &self.sink]
                .map(|port| DiagnosticPortTarget::new(port.unit_id.clone(), port.port.clone()))
                .to_vec(),
        )
    }

    fn initialization_error(&self) -> RfError {
        RfError::invalid_input(
            "pr76Recycle: initial tear state requires registered components, finite nonnegative flows, positive finite pressure, and zero enthalpy flow at zero total flow",
        )
        .with_diagnostic_code("solver.pr76_recycle.invalid_initial_state")
        .with_related_stream_id(self.stream_id.clone())
    }
}

/// Persisted configuration for a single-tear steady-state PR76 recycle solve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredPr76RecyclePlan {
    #[serde(default)]
    pub pr76: StoredPr76Plan,
    pub tear: StoredPr76Tear,
    #[serde(default)]
    pub acceleration: StoredPr76Acceleration,
    pub max_iteration_evaluations: usize,
}

impl StoredPr76RecyclePlan {
    pub fn validate(&self) -> RfResult<()> {
        self.pr76.validate()?;
        self.acceleration.validate()?;
        if !(1..=500).contains(&self.max_iteration_evaluations) {
            return Err(
                RfError::invalid_input("pr76Recycle: iteration budget must be in 1..=500")
                    .with_diagnostic_code("solver.pr76_recycle.invalid_budget"),
            );
        }
        let tear = &self.tear;
        if tear.stream_id.as_str().trim().is_empty()
            || tear.source.unit_id.as_str().trim().is_empty()
            || tear.source.port.trim().is_empty()
            || tear.sink.unit_id.as_str().trim().is_empty()
            || tear.sink.port.trim().is_empty()
            || tear.source.unit_id == tear.sink.unit_id
        {
            return Err(tear.binding_error());
        }
        if let StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
            component_flows_mol_s,
            enthalpy_flow_w,
            pressure_pa,
        } = &tear.initialization
        {
            let total = component_flows_mol_s.values().sum::<f64>();
            if component_flows_mol_s.is_empty()
                || component_flows_mol_s
                    .iter()
                    .any(|(id, f)| id.as_str().trim().is_empty() || !f.is_finite() || *f < 0.0)
                || !total.is_finite()
                || !enthalpy_flow_w.is_finite()
                || !pressure_pa.is_finite()
                || *pressure_pa <= 0.0
                || (total == 0.0 && *enthalpy_flow_w != 0.0)
            {
                return Err(tear.initialization_error());
            }
        }
        Ok(())
    }

    pub fn validate_for(&self, flowsheet: &Flowsheet) -> RfResult<()> {
        self.validate()?;
        self.pr76.validate_references(flowsheet)?;
        let tear = &self.tear;
        let matching_ports = flowsheet.units.iter().flat_map(|(id, unit)| {
            unit.ports.iter().filter_map(move |port| {
                (port.kind == PortKind::Material
                    && port.stream_id.as_ref() == Some(&tear.stream_id))
                .then_some((id, unit, port))
            })
        });
        let (mut sources, mut sinks) = (0, 0);
        for (id, unit, port) in matching_ports {
            let (binding, count) = match port.direction {
                PortDirection::Outlet => (&tear.source, &mut sources),
                PortDirection::Inlet => (&tear.sink, &mut sinks),
            };
            if id != &binding.unit_id || &unit.id != id || port.name != binding.port {
                return Err(tear.binding_error());
            }
            *count += 1;
        }
        if !flowsheet.streams.contains_key(&tear.stream_id) || sources != 1 || sinks != 1 {
            return Err(tear.binding_error());
        }
        if let StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
            component_flows_mol_s,
            ..
        } = &tear.initialization
            && !component_flows_mol_s.keys().eq(flowsheet.components.keys())
        {
            return Err(tear.initialization_error());
        }
        Ok(())
    }
}
