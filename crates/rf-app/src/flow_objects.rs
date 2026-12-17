//! Read-only object discovery within one flowsheet document.

use crate::FlowsheetDocument;
use rf_model::{MaterialStreamState, StreamId, UnitId, UnitNode};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ObjectId {
    Unit(UnitId),
    Stream(StreamId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectDescriptor {
    pub id: ObjectId,
    pub name: String,
    pub kind: String,
}

impl ObjectDescriptor {
    fn unit(id: &UnitId, unit: &UnitNode) -> Self {
        Self {
            id: ObjectId::Unit(id.clone()),
            name: unit.name.clone(),
            kind: unit.kind.clone(),
        }
    }

    fn stream(id: &StreamId, stream: &MaterialStreamState) -> Self {
        Self {
            id: ObjectId::Stream(id.clone()),
            name: stream.name.clone(),
            kind: "material_stream".into(),
        }
    }
}

impl FlowsheetDocument {
    /// Units first, then streams, each in ID order. No variable values are read.
    pub fn flow_objects(&self) -> impl Iterator<Item = ObjectDescriptor> + '_ {
        let units = self
            .flowsheet
            .units
            .values()
            .map(|unit| ObjectDescriptor::unit(&unit.id, unit));
        let streams = self
            .flowsheet
            .streams
            .values()
            .map(|stream| ObjectDescriptor::stream(&stream.id, stream));
        units.chain(streams)
    }

    pub fn flow_object(&self, id: &ObjectId) -> Option<ObjectDescriptor> {
        match id {
            ObjectId::Unit(id) => self
                .flowsheet
                .units
                .get(id)
                .map(|unit| ObjectDescriptor::unit(id, unit)),
            ObjectId::Stream(id) => self
                .flowsheet
                .streams
                .get(id)
                .map(|stream| ObjectDescriptor::stream(id, stream)),
        }
    }

    /// Keep bound ports in declaration order, including dangling stream IDs.
    /// Existing streams have no ports. Only a missing source object returns None.
    pub fn stream_references(&self, id: &ObjectId) -> Option<Vec<(String, ObjectId)>> {
        match id {
            ObjectId::Unit(id) => Some(
                self.flowsheet
                    .units
                    .get(id)?
                    .ports
                    .iter()
                    .filter_map(|port| {
                        let stream = port.stream_id.as_ref()?;
                        Some((port.name.clone(), ObjectId::Stream(stream.clone())))
                    })
                    .collect(),
            ),
            ObjectId::Stream(id) => self.flowsheet.streams.contains_key(id).then(Vec::new),
        }
    }
}
