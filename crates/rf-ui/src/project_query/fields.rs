use super::*;
use crate::variable_browser::{VariableDescriptor, VariableField, VariableSection};
use rf_model::engineering::{BindingOrigin, EngineeringDataError, InputBinding, SourceRecord};
use rf_model::equipment::{
    SeparatorAxialSection, SeparatorGeometryInput, SeparatorInput, SeparatorRatingInput,
};
use rf_types::units::{MeasurementUnit, QuantityKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectField {
    Flow {
        section: VariableSection,
        field: VariableField,
    },
    SizingInput(SeparatorInput),
    RatingInput(SeparatorRatingInput),
    GeometryInput(SeparatorGeometryInput),
    AxialSection(SeparatorAxialSection),
    BasisValue,
}

impl ProjectField {
    fn matches_variable(&self, section: VariableSection, field: &VariableField) -> bool {
        matches!(self, Self::Flow { section: s, field: f } if *s == section && f == field)
    }
}

#[derive(Debug)]
pub enum EngineeringQuantityState<'a> {
    Value {
        value_si: f64,
        source: &'a SourceRecord,
        origin: BindingOrigin<'a>,
    },
    Unspecified,
    Invalid(EngineeringDataError),
}
#[derive(Debug)]
pub struct EngineeringQuantityRead<'a> {
    pub quantity: QuantityKind,
    pub state: EngineeringQuantityState<'a>,
}
impl EngineeringQuantityRead<'_> {
    pub fn canonical_unit(&self) -> MeasurementUnit {
        self.quantity.definition().canonical_unit
    }
}
#[derive(Debug)]
pub enum ProjectFieldValue<'a> {
    Flow(VariableDescriptor),
    Engineering(EngineeringQuantityRead<'a>),
}
#[derive(Debug)]
pub struct ProjectFieldDescriptor<'a> {
    pub object: ProjectObjectRef,
    pub field: ProjectField,
    pub value: ProjectFieldValue<'a>,
}
/// Searchable field identities and quantities, without values or edit rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFieldMetadata {
    pub field: ProjectField,
    pub quantity: Option<QuantityKind>,
    pub is_stream_template: bool,
}

fn engineering_fields(record: ProjectRecord<'_>) -> Vec<ProjectFieldMetadata> {
    let input = |field, quantity| ProjectFieldMetadata {
        field,
        quantity: Some(quantity),
        is_stream_template: false,
    };
    let axial = |key| input(ProjectField::AxialSection(key), QuantityKind::Length);
    match record {
        ProjectRecord::SizingCase(_) => SeparatorInput::ALL
            .into_iter()
            .map(|key| input(ProjectField::SizingInput(key), key.quantity()))
            .collect(),
        ProjectRecord::RatingCase(_) => SeparatorRatingInput::ALL
            .into_iter()
            .map(|key| input(ProjectField::RatingInput(key), key.quantity()))
            .collect(),
        ProjectRecord::Equipment(EquipmentTask::SeparatorSizing(_)) => {
            SeparatorAxialSection::ALL.into_iter().map(axial).collect()
        }
        ProjectRecord::Geometry(_) => SeparatorGeometryInput::ALL
            .into_iter()
            .map(|key| input(ProjectField::GeometryInput(key), key.quantity()))
            .chain(SeparatorAxialSection::ALL.into_iter().map(axial))
            .collect(),
        ProjectRecord::Basis(entry) => vec![input(ProjectField::BasisValue, entry.value.quantity)],
        ProjectRecord::Source(_)
        | ProjectRecord::Equipment(
            EquipmentTask::SeparatorRating(_) | EquipmentTask::ConcentricTubeRating(_),
        ) => Vec::new(),
        ProjectRecord::Flow(_) => unreachable!("flow fields use the variable browser"),
    }
}

impl<'a> ProjectQuery<'a> {
    /// Enumerate in the same order as objects() and fields(). The template
    /// bindings and any snapshot index live only for this traversal.
    pub fn field_catalog(
        &self,
    ) -> impl Iterator<Item = (ProjectObjectDescriptor, Vec<ProjectFieldMetadata>)> + '_ {
        let browser = self.flow_variables().for_catalog();
        let templates: std::collections::HashSet<_> =
            self.workspace.document.stream_template_ids().collect();
        self.objects().into_iter().map(move |object| {
            let fields = match &object.reference.object {
                ProjectObjectId::Flow(id) => {
                    let template =
                        matches!(id, ObjectId::Stream(stream) if templates.contains(stream));
                    let mut fields = Vec::new();
                    browser.visit_field_keys(id, |section, field| {
                        fields.push(ProjectFieldMetadata {
                            quantity: field.quantity(),
                            is_stream_template: template
                                && section == VariableSection::Inputs
                                && field != VariableField::Name,
                            field: ProjectField::Flow { section, field },
                        });
                    });
                    fields
                }
                _ => engineering_fields(
                    self.record(&object.reference)
                        .expect("enumerated object exists"),
                ),
            };
            (object, fields)
        })
    }

    pub fn fields(
        &self,
        reference: &ProjectObjectRef,
    ) -> Result<Vec<ProjectFieldDescriptor<'a>>, ProjectQueryError> {
        let fields = match self.record(reference)? {
            ProjectRecord::Flow(v) => {
                let variables = self
                    .flow_variables()
                    .variables(&v.id)
                    .expect("validated flow object");
                return Ok(variables
                    .into_iter()
                    .map(|variable| ProjectFieldDescriptor {
                        object: reference.clone(),
                        field: ProjectField::Flow {
                            section: variable.id.section,
                            field: variable.id.field.clone(),
                        },
                        value: ProjectFieldValue::Flow(variable),
                    })
                    .collect());
            }
            record => engineering_fields(record),
        };
        fields
            .into_iter()
            .map(|metadata| self.read_field(reference, &metadata.field))
            .collect()
    }
    /// Numeric fields are resolved in SI, without method execution or draft edits.
    /// Non-numeric metadata is available through the typed, borrowed record().
    pub fn read_field(
        &self,
        reference: &ProjectObjectRef,
        field: &ProjectField,
    ) -> Result<ProjectFieldDescriptor<'a>, ProjectQueryError> {
        let record = self.record(reference)?;
        let missing = || ProjectQueryError::FieldMissing(field.clone());
        let value = match (record, field) {
            (ProjectRecord::Flow(v), ProjectField::Flow { section, field }) => {
                let id = variable_browser::VariableId {
                    document: reference.document.clone(),
                    object: v.id,
                    section: *section,
                    field: field.clone(),
                };
                ProjectFieldValue::Flow(self.flow_variables().read(&id).map_err(|_| missing())?)
            }
            (ProjectRecord::SizingCase(c), ProjectField::SizingInput(key)) => {
                self.binding_value(key.quantity(), c.inputs.get(key))
            }
            (ProjectRecord::RatingCase(c), ProjectField::RatingInput(key)) => {
                self.binding_value(key.quantity(), c.inputs.get(key))
            }
            (ProjectRecord::Geometry(g), ProjectField::GeometryInput(key)) => {
                self.binding_value(key.quantity(), g.inputs.get(key))
            }
            (ProjectRecord::Geometry(g), ProjectField::AxialSection(key)) => {
                self.binding_value(QuantityKind::Length, g.axial_sections.get(key))
            }
            (
                ProjectRecord::Equipment(EquipmentTask::SeparatorSizing(t)),
                ProjectField::AxialSection(key),
            ) => self.binding_value(QuantityKind::Length, t.axial_sections.get(key)),
            (ProjectRecord::Basis(entry), ProjectField::BasisValue) => {
                let basis = &self.workspace.engineering.inputs().basis;
                let source = basis
                    .sources
                    .iter()
                    .find(|v| v.id == entry.source_id)
                    .expect("validated basis reference");
                ProjectFieldValue::Engineering(EngineeringQuantityRead {
                    quantity: entry.value.quantity,
                    state: EngineeringQuantityState::Value {
                        value_si: entry.value.value_si,
                        source,
                        origin: BindingOrigin::Basis(entry),
                    },
                })
            }
            _ => return Err(missing()),
        };
        Ok(ProjectFieldDescriptor {
            object: reference.clone(),
            field: field.clone(),
            value,
        })
    }
    /// Read a viewport-sized selection on one object in request order. Each
    /// field keeps its own error, including duplicate and unsupported requests.
    pub fn read_fields(
        &self,
        reference: &ProjectObjectRef,
        fields: &[&ProjectField],
    ) -> Vec<Result<ProjectFieldDescriptor<'a>, ProjectQueryError>> {
        let (ProjectObjectId::Flow(object), [_, _, ..]) = (&reference.object, fields) else {
            // Engineering bindings already have direct, per-key lookup.
            return fields
                .iter()
                .map(|field| self.read_field(reference, field))
                .collect();
        };
        let variables = self.record(reference).map(|_| {
            self.flow_variables()
                .selected_variables(object, |section, field| {
                    fields
                        .iter()
                        .any(|key| key.matches_variable(section, field))
                })
                .expect("validated flow object")
        });
        fields
            .iter()
            .map(|&key| {
                let variable = variables
                    .as_ref()
                    .map_err(Clone::clone)?
                    .iter()
                    .find(|v| key.matches_variable(v.id.section, &v.id.field))
                    .ok_or_else(|| ProjectQueryError::FieldMissing(key.clone()))?;
                Ok(ProjectFieldDescriptor {
                    object: reference.clone(),
                    field: key.clone(),
                    value: ProjectFieldValue::Flow(variable.clone()),
                })
            })
            .collect()
    }

    fn binding_value(
        &self,
        quantity: QuantityKind,
        binding: Option<&'a InputBinding>,
    ) -> ProjectFieldValue<'a> {
        let state = match binding {
            None => EngineeringQuantityState::Unspecified,
            Some(binding) => match self
                .workspace
                .engineering
                .inputs()
                .basis
                .resolve(quantity, binding)
            {
                Ok(value) => EngineeringQuantityState::Value {
                    value_si: value.value.value_si,
                    source: value.source,
                    origin: value.origin,
                },
                Err(error) => EngineeringQuantityState::Invalid(error),
            },
        };
        ProjectFieldValue::Engineering(EngineeringQuantityRead { quantity, state })
    }
}
