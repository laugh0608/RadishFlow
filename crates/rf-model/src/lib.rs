pub mod engineering;
pub mod equipment;

use std::collections::BTreeMap;

pub use rf_types::{
    ComponentId, FlowObjectIdentities, ObjectCreationId, StreamId, UnitId, units::QuantityKind,
};
use rf_types::{PhaseEquilibriumRegion, PhaseLabel, PortDirection, PortKind, RfError, RfResult};
use serde::{Deserialize, Serialize};

pub type Composition = BTreeMap<ComponentId, f64>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub id: ComponentId,
    pub name: String,
    pub formula: Option<String>,
}

impl Component {
    pub fn new(id: impl Into<ComponentId>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            formula: None,
        }
    }

    pub fn with_formula(mut self, formula: impl Into<String>) -> Self {
        self.formula = Some(formula.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseState {
    pub label: PhaseLabel,
    pub phase_fraction: f64,
    pub mole_fractions: Composition,
    pub molar_enthalpy_j_per_mol: Option<f64>,
}

impl PhaseState {
    pub fn new(label: PhaseLabel, phase_fraction: f64, mole_fractions: Composition) -> Self {
        Self {
            label,
            phase_fraction,
            mole_fractions,
            molar_enthalpy_j_per_mol: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BubbleDewWindow {
    pub phase_region: PhaseEquilibriumRegion,
    pub bubble_pressure_pa: f64,
    pub dew_pressure_pa: f64,
    pub bubble_temperature_k: f64,
    pub dew_temperature_k: f64,
}

impl BubbleDewWindow {
    pub fn new(
        phase_region: PhaseEquilibriumRegion,
        bubble_pressure_pa: f64,
        dew_pressure_pa: f64,
        bubble_temperature_k: f64,
        dew_temperature_k: f64,
    ) -> Self {
        Self {
            phase_region,
            bubble_pressure_pa,
            dew_pressure_pa,
            bubble_temperature_k,
            dew_temperature_k,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialStreamState {
    pub id: StreamId,
    pub name: String,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub total_molar_flow_mol_s: f64,
    pub overall_mole_fractions: Composition,
    pub phases: Vec<PhaseState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bubble_dew_window: Option<BubbleDewWindow>,
}

impl MaterialStreamState {
    pub fn new(id: impl Into<StreamId>, name: impl Into<String>) -> Self {
        Self::from_tpzf(id, name, 298.15, 101_325.0, 0.0, Composition::new())
    }

    pub fn from_tpzf(
        id: impl Into<StreamId>,
        name: impl Into<String>,
        temperature_k: f64,
        pressure_pa: f64,
        total_molar_flow_mol_s: f64,
        overall_mole_fractions: Composition,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            temperature_k,
            pressure_pa,
            total_molar_flow_mol_s,
            overall_mole_fractions,
            phases: Vec::new(),
            bubble_dew_window: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPort {
    pub name: String,
    pub direction: PortDirection,
    pub kind: PortKind,
    pub stream_id: Option<StreamId>,
}

impl UnitPort {
    pub fn new(
        name: impl Into<String>,
        direction: PortDirection,
        kind: PortKind,
        stream_id: Option<StreamId>,
    ) -> Self {
        Self {
            name: name.into(),
            direction,
            kind,
            stream_id,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitOperationParameters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outlet_temperature_k: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outlet_pressure_pa: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outlet_a_split_fraction: Option<f64>,
}

impl UnitOperationParameters {
    pub fn is_empty(&self) -> bool {
        self.outlet_temperature_k.is_none()
            && self.outlet_pressure_pa.is_none()
            && self.outlet_a_split_fraction.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitNode {
    pub id: UnitId,
    pub name: String,
    pub kind: String,
    pub ports: Vec<UnitPort>,
    #[serde(default, skip_serializing_if = "UnitOperationParameters::is_empty")]
    pub parameters: UnitOperationParameters,
}

impl UnitNode {
    pub fn new(
        id: impl Into<UnitId>,
        name: impl Into<String>,
        kind: impl Into<String>,
        ports: Vec<UnitPort>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            ports,
            parameters: UnitOperationParameters::default(),
        }
    }

    pub fn with_parameters(mut self, parameters: UnitOperationParameters) -> Self {
        self.parameters = parameters;
        self
    }

    /// All declared outlets, including unbound ports, in declaration order.
    pub fn outlets(&self) -> impl Iterator<Item = &UnitPort> {
        self.ports
            .iter()
            .filter(|port| port.direction == PortDirection::Outlet)
    }

    /// In declared port order, including unbound material outlets.
    pub fn material_outlets(&self) -> impl Iterator<Item = &UnitPort> {
        self.outlets()
            .filter(|port| port.kind == PortKind::Material)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowsheetThermoConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property_package_id: Option<String>,
}

impl FlowsheetThermoConfig {
    pub fn with_property_package_id(package_id: impl Into<String>) -> RfResult<Self> {
        let mut config = Self::default();
        config.set_property_package_id(Some(package_id.into()))?;
        Ok(config)
    }

    pub fn set_property_package_id(&mut self, package_id: Option<String>) -> RfResult<()> {
        self.property_package_id = match package_id {
            Some(package_id) => {
                let package_id = package_id.trim();
                if package_id.is_empty() {
                    return Err(RfError::invalid_input(
                        "flowsheet thermo config property_package_id must be non-empty",
                    ));
                }
                Some(package_id.to_string())
            }
            None => None,
        };
        Ok(())
    }

    pub fn property_package_id(&self) -> Option<&str> {
        self.property_package_id.as_deref()
    }

    pub fn is_empty(&self) -> bool {
        self.property_package_id.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flowsheet {
    pub name: String,
    #[serde(default, skip_serializing_if = "FlowsheetThermoConfig::is_empty")]
    pub thermo: FlowsheetThermoConfig,
    pub components: BTreeMap<ComponentId, Component>,
    pub streams: BTreeMap<StreamId, MaterialStreamState>,
    pub units: BTreeMap<UnitId, UnitNode>,
}

impl Flowsheet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            thermo: FlowsheetThermoConfig::default(),
            components: BTreeMap::new(),
            streams: BTreeMap::new(),
            units: BTreeMap::new(),
        }
    }

    pub fn set_property_package_id(&mut self, package_id: Option<String>) -> RfResult<()> {
        self.thermo.set_property_package_id(package_id)
    }

    pub fn property_package_id(&self) -> Option<&str> {
        self.thermo.property_package_id()
    }

    pub fn insert_component(&mut self, component: Component) -> RfResult<()> {
        let component_id = component.id.clone();
        if self.components.contains_key(&component_id) {
            return Err(RfError::duplicate_id("component", component_id));
        }

        self.components.insert(component_id, component);
        Ok(())
    }

    pub fn insert_stream(&mut self, stream: MaterialStreamState) -> RfResult<()> {
        let stream_id = stream.id.clone();
        if self.streams.contains_key(&stream_id) {
            return Err(RfError::duplicate_id("stream", stream_id));
        }

        self.streams.insert(stream_id, stream);
        Ok(())
    }

    pub fn remove_stream(&mut self, id: &StreamId) -> RfResult<MaterialStreamState> {
        self.streams
            .remove(id)
            .ok_or_else(|| RfError::missing_entity("stream", id))
    }

    pub fn insert_unit(&mut self, unit: UnitNode) -> RfResult<()> {
        let unit_id = unit.id.clone();
        if self.units.contains_key(&unit_id) {
            return Err(RfError::duplicate_id("unit", unit_id));
        }

        self.units.insert(unit_id, unit);
        Ok(())
    }

    /// Remove the unit and its own ports, preserving streams and other units' bindings.
    pub fn remove_unit(&mut self, id: &UnitId) -> RfResult<UnitNode> {
        self.units
            .remove(id)
            .ok_or_else(|| RfError::missing_entity("unit", id))
    }

    pub fn component(&self, id: &ComponentId) -> RfResult<&Component> {
        self.components
            .get(id)
            .ok_or_else(|| RfError::missing_entity("component", id))
    }

    /// Streams whose overall composition explicitly includes this component, even at zero.
    pub fn streams_with_overall_component(
        &self,
        id: &ComponentId,
    ) -> impl Iterator<Item = &MaterialStreamState> {
        self.streams
            .values()
            .filter(move |stream| stream.overall_mole_fractions.contains_key(id))
    }

    pub fn stream(&self, id: &StreamId) -> RfResult<&MaterialStreamState> {
        self.streams
            .get(id)
            .ok_or_else(|| RfError::missing_entity("stream", id))
    }

    pub fn unit(&self, id: &UnitId) -> RfResult<&UnitNode> {
        self.units
            .get(id)
            .ok_or_else(|| RfError::missing_entity("unit", id))
    }
}
