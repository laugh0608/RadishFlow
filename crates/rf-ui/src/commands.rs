use rf_types::{ComponentId, StreamId, UnitId};

#[derive(Debug, Clone, PartialEq)]
pub enum CommandValue {
    Number(f64),
    Text(String),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasPoint {
    pub x: f64,
    pub y: f64,
}

impl CanvasPoint {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DocumentCommand {
    SetPr76Specification {
        unit_id: UnitId,
    },
    Pr76HeatChange(crate::pr76_edit::HeatChange),
    SetPropertyPackage {
        package_id: Option<String>,
    },
    /// Package identity and the entire component selection share one undo step.
    SetPr76Basis {
        package_id: String,
        component_ids: Vec<ComponentId>,
    },
    AddComponent {
        component_id: ComponentId,
        name: String,
        formula: Option<String>,
    },
    RemoveComponent {
        component_id: ComponentId,
    },
    CreateUnit {
        unit_id: UnitId,
        kind: String,
    },
    DeleteUnit {
        unit_id: UnitId,
    },
    MoveUnit {
        unit_id: UnitId,
        position: CanvasPoint,
    },
    ConnectPorts {
        stream_id: StreamId,
        from_unit_id: UnitId,
        from_port: String,
        to_unit_id: Option<UnitId>,
        to_port: Option<String>,
    },
    DeleteStream {
        stream_id: StreamId,
    },
    DisconnectPorts {
        unit_id: UnitId,
        port: String,
    },
    DisconnectStream {
        stream_id: StreamId,
        ports: Vec<StreamPortBinding>,
    },
    DisconnectPortAndDeleteStream {
        unit_id: UnitId,
        port: String,
        stream_id: StreamId,
    },
    DeleteStreamAndDisconnectPorts {
        stream_id: StreamId,
        ports: Vec<StreamPortBinding>,
    },
    RestoreCanonicalUnitPorts {
        unit_id: UnitId,
    },
    RenameUnit {
        unit_id: UnitId,
        new_name: String,
    },
    SetUnitParameter {
        unit_id: UnitId,
        parameter: String,
        value: CommandValue,
    },
    ClearHeaterCoolerOutletTemperature {
        unit_id: UnitId,
    },
    SetStreamSpecification {
        stream_id: StreamId,
        field: String,
        value: CommandValue,
    },
    SetStreamSpecifications {
        stream_id: StreamId,
        values: Vec<StreamSpecificationValue>,
    },
    SetFeedMolarFlows {
        values: Vec<(StreamId, f64)>,
    },
    RemoveStreamCompositionComponent {
        stream_id: StreamId,
        component_id: ComponentId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamPortBinding {
    pub unit_id: UnitId,
    pub port: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamSpecificationValue {
    pub field: String,
    pub value: CommandValue,
}

pub type CommandHistoryEntry = rf_app::CommandHistoryEntry<DocumentCommand>;
pub type CommandHistory = rf_app::CommandHistory<DocumentCommand>;
