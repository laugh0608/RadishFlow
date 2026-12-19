//! Formal variable keys and read-only checks for stable references.
//! Identity allocation, text encoding and the presentation of values belong to the host.

use crate::{
    DocumentId, FlowsheetDocument, UnitInputField, flow_objects::ObjectId,
    stream_query::StreamField,
};
use rf_model::{ComponentId, FlowObjectIdentities, ObjectCreationId, QuantityKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariableField {
    Name,
    OutletTemperature,
    OutletPressure,
    OutletASplitFraction,
    Temperature,
    Pressure,
    MolarFlow,
    MoleFraction(ComponentId),
    PhaseFraction(String),
    PhaseMoleFraction {
        phase: String,
        component: ComponentId,
    },
    PhaseMolarEnthalpy(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableSection {
    Inputs,
    Results,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableId {
    pub document: DocumentId,
    pub object: ObjectId,
    pub section: VariableSection,
    pub field: VariableField,
}

impl From<UnitInputField> for VariableField {
    fn from(field: UnitInputField) -> Self {
        match field {
            UnitInputField::OutletTemperatureK => Self::OutletTemperature,
            UnitInputField::OutletPressurePa => Self::OutletPressure,
            UnitInputField::OutletASplitFraction => Self::OutletASplitFraction,
        }
    }
}

impl From<StreamField<'_>> for VariableField {
    fn from(field: StreamField<'_>) -> Self {
        match field {
            StreamField::Temperature => Self::Temperature,
            StreamField::Pressure => Self::Pressure,
            StreamField::MolarFlow => Self::MolarFlow,
            StreamField::MoleFraction(id) => Self::MoleFraction(id.into()),
            StreamField::PhaseFraction(label) => Self::PhaseFraction(label.into()),
            StreamField::PhaseMolarEnthalpy(label) => Self::PhaseMolarEnthalpy(label.into()),
            StreamField::PhaseMoleFraction { phase, component } => Self::PhaseMoleFraction {
                phase: phase.into(),
                component: component.into(),
            },
        }
    }
}

impl VariableField {
    pub const fn quantity(&self) -> Option<QuantityKind> {
        match self {
            Self::Name => None,
            Self::OutletASplitFraction => Some(QuantityKind::DimensionlessRatio),
            Self::OutletTemperature | Self::Temperature => Some(QuantityKind::AbsoluteTemperature),
            Self::OutletPressure | Self::Pressure => Some(QuantityKind::AbsolutePressure),
            Self::MolarFlow => Some(QuantityKind::MolarFlow),
            Self::MoleFraction(_) | Self::PhaseMoleFraction { .. } => {
                Some(QuantityKind::MoleFraction)
            }
            Self::PhaseFraction(_) => Some(QuantityKind::MolarPhaseFraction),
            Self::PhaseMolarEnthalpy(_) => Some(QuantityKind::MolarEnthalpy),
        }
    }

    /// Tests the scalar vocabulary without allocating a document or object key.
    /// A particular unit may still lack the field.
    pub fn supports_stable_reference(&self, object: &ObjectId, section: VariableSection) -> bool {
        use VariableField::*;
        use VariableSection::*;
        matches!(
            (object, section, self),
            (
                ObjectId::Unit(_),
                Inputs,
                Name | OutletTemperature | OutletPressure | OutletASplitFraction
            ) | (ObjectId::Stream(_), Inputs, Name)
                | (ObjectId::Stream(_), _, Temperature | Pressure | MolarFlow)
        )
    }
}

impl VariableId {
    pub fn supports_stable_reference(&self) -> bool {
        self.field
            .supports_stable_reference(&self.object, self.section)
    }
}

/// The allocated set also contains objects recoverable through undo. The saved
/// set describes the last successful save, not necessarily the current inputs.
pub struct ObjectIdentities<'a> {
    pub allocated: &'a FlowObjectIdentities,
    pub saved: &'a FlowObjectIdentities,
}

pub struct VariableReferenceQuery<'a> {
    pub document: &'a FlowsheetDocument,
    pub identities: Option<ObjectIdentities<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreationRequirement<'a> {
    Current,
    Saved,
    Matches(&'a ObjectCreationId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceTargetError {
    UnsupportedField,
    DifferentDocument,
    IdentitiesUnavailable,
    ObjectMissing,
    ObjectNotSaved,
    ObjectRecreated,
}

impl<'a> VariableReferenceQuery<'a> {
    /// Check the identity before looking up the field on this particular object.
    pub fn check_target(
        &self,
        variable: &VariableId,
        requirement: CreationRequirement<'_>,
    ) -> Result<&'a ObjectCreationId, ReferenceTargetError> {
        if !variable.supports_stable_reference() {
            return Err(ReferenceTargetError::UnsupportedField);
        }
        if variable.document != self.document.metadata.document_id {
            return Err(ReferenceTargetError::DifferentDocument);
        }
        self.creation_id(&variable.object, requirement)
    }

    pub fn creation_id(
        &self,
        object: &ObjectId,
        requirement: CreationRequirement<'_>,
    ) -> Result<&'a ObjectCreationId, ReferenceTargetError> {
        use ReferenceTargetError::*;
        let ids = self.identities.as_ref().ok_or(IdentitiesUnavailable)?;
        let flow = &self.document.flowsheet;
        let (current, saved) = match object {
            ObjectId::Unit(id) if flow.units.contains_key(id) => {
                (ids.allocated.units.get(id), ids.saved.units.get(id))
            }
            ObjectId::Stream(id) if flow.streams.contains_key(id) => {
                (ids.allocated.streams.get(id), ids.saved.streams.get(id))
            }
            _ => return Err(ObjectMissing),
        };
        match requirement {
            CreationRequirement::Current => current.ok_or(ObjectMissing),
            CreationRequirement::Saved => current
                .filter(|id| Some(*id) == saved)
                .ok_or(ObjectNotSaved),
            CreationRequirement::Matches(expected) => {
                current.filter(|id| *id == expected).ok_or(ObjectRecreated)
            }
        }
    }
}
