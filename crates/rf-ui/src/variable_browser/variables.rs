use super::*;
use crate::state::unit_inspector::{
    BuiltinInputRules, inlet_pressure_limit, unit_inspector_draft_fields,
    unit_outlet_pressure_cannot_exceed_inlet,
};
use crate::{SolveSnapshotId, UnitInspectorDraftField};
use rf_app::stream_query::{StreamField, StreamValue};
use rf_types::ComponentId;
use rf_types::units::{ConversionError, DisplayUnitSet, MeasurementUnit, QuantityKind};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableType {
    Number,
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariableValue {
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueState {
    Valid,
    Invalid,
    Unspecified,
    Missing,
    Stale,
}

pub type ValueSource = rf_app::stream_query::ValueSource<SolveSnapshotId>;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericConstraint {
    pub minimum: f64,
    pub minimum_inclusive: bool,
    pub maximum: Option<f64>,
}
impl NumericConstraint {
    pub fn accepts(self, value: f64) -> bool {
        value.is_finite()
            && (if self.minimum_inclusive {
                value >= self.minimum
            } else {
                value > self.minimum
            })
            && self.maximum.is_none_or(|max| value <= max)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariableDescriptor {
    pub id: VariableId,
    pub label: String,
    pub value_type: VariableType,
    /// Quantity semantics own canonical units; text fields have no physical quantity.
    pub quantity: Option<QuantityKind>,
    pub value: Option<VariableValue>,
    pub state: ValueState,
    pub source: ValueSource,
    pub constraint: Option<NumericConstraint>,
    /// Writes use AppState::write_variable or the Inspector, sharing document transactions.
    pub write_via: Option<ActionKind>,
    pub note: &'static str,
}

impl VariableDescriptor {
    pub fn canonical_unit(&self) -> Option<MeasurementUnit> {
        self.quantity
            .map(|quantity| quantity.definition().canonical_unit)
    }

    /// Explicit read-only display projection. The descriptor's value, provenance,
    /// constraints and canonical wire units are unchanged.
    pub fn display_value(&self, units: &DisplayUnitSet) -> Result<String, ConversionError> {
        match (&self.value, self.quantity) {
            (Some(VariableValue::Number(value)), Some(quantity)) => {
                crate::format_quantity(*value, quantity, units.unit_for(quantity))
            }
            (Some(VariableValue::Number(value)), None) => crate::format_display_number(*value),
            (Some(VariableValue::Text(value)), _) => Ok(value.clone()),
            (None, Some(quantity)) => Ok(format!(
                "— {}",
                units.unit_for(quantity).definition().symbol
            )),
            (None, None) => Ok("—".into()),
        }
    }

    /// Canonical labels for metadata and existing wire protocols. GUI display
    /// projections explicitly select their units through `display_value`.
    pub fn unit_symbol(&self) -> &'static str {
        self.canonical_unit()
            .map_or("", |unit| unit.definition().symbol)
    }
}

impl VariableBrowser<'_> {
    pub fn variables(&self, object: &ObjectId) -> Result<Vec<VariableDescriptor>, BrowseError> {
        let descriptor = self.object(object)?;
        let mut rows = vec![self.row(
            object,
            VariableSection::Inputs,
            VariableField::Name,
            Some(VariableValue::Text(descriptor.name)),
            ValueSource::DocumentInput,
        )];
        rows[0].write_via = Some(match object {
            ObjectId::Unit(_) => ActionKind::RenameUnit,
            ObjectId::Stream(_) => ActionKind::SetStreamSpecification,
        });
        rows[0].note = "名称不能为空白；允许重名，身份保持不变。";
        if let Some(VariableValue::Text(name)) = &rows[0].value
            && name.trim().is_empty()
        {
            rows[0].state = ValueState::Invalid;
        }
        match object {
            ObjectId::Unit(id) => {
                let unit = &self.document.flowsheet.units[id];
                for field in unit_inspector_draft_fields(unit) {
                    let Some(input) = field.numeric() else {
                        continue;
                    };
                    let metric = match input {
                        rf_app::UnitInputField::OutletASplitFraction => {
                            VariableField::OutletASplitFraction
                        }
                        rf_app::UnitInputField::OutletTemperatureK => {
                            VariableField::OutletTemperature
                        }
                        rf_app::UnitInputField::OutletPressurePa => VariableField::OutletPressure,
                    };
                    let value = input.specified(&unit.parameters);
                    let mut row = self.row(
                        object,
                        VariableSection::Inputs,
                        metric,
                        value.map(VariableValue::Number),
                        ValueSource::DocumentInput,
                    );
                    row.write_via = Some(ActionKind::SetUnitParameter);
                    if field == UnitInspectorDraftField::OutletPressurePa
                        && unit_outlet_pressure_cannot_exceed_inlet(unit)
                    {
                        row.constraint.as_mut().unwrap().maximum =
                            inlet_pressure_limit(&self.document.flowsheet, unit);
                        row.note = "不能高于已连接入口压力；提交同步出口模板。";
                    }
                    if value.is_some_and(|v| {
                        input
                            .validate(&self.document.flowsheet, id, v, &BuiltinInputRules)
                            .is_err()
                    }) {
                        row.state = ValueState::Invalid;
                    }
                    rows.push(row);
                }
            }
            ObjectId::Stream(id) => {
                self.document.visit_stream_variables(id, &self.results, |field, value, source| {
                    let section = match source {
                        ValueSource::DocumentInput | ValueSource::StreamTemplate => VariableSection::Inputs,
                        ValueSource::SolveResult { .. } | ValueSource::NoResult => VariableSection::Results,
                    };
                    let number = match value {
                        StreamValue::Number(n) => Some(VariableValue::Number(n)),
                        _ => None,
                    };
                    let mut row = self.row(object, section, field.into(), number, source);
                    match value {
                        StreamValue::Stale => row.state = ValueState::Stale,
                        StreamValue::Missing => row.state = ValueState::Missing,
                        StreamValue::Number(_) | StreamValue::Unspecified => {}
                    }
                    if section == VariableSection::Inputs {
                        row.write_via = Some(ActionKind::SetStreamSpecification);
                        row.note = "组成使用摩尔分数；运行要求项目组分齐全且总和为 1。模板值不是求解结果。";
                    }
                    rows.push(row);
                });
            }
        }
        Ok(rows)
    }

    fn row(
        &self,
        object: &ObjectId,
        section: VariableSection,
        field: VariableField,
        value: Option<VariableValue>,
        source: ValueSource,
    ) -> VariableDescriptor {
        let (label, constraint) = field.metadata();
        let quantity = field.quantity();
        let value_type = if field == VariableField::Name {
            VariableType::Text
        } else {
            VariableType::Number
        };
        let state = match value.as_ref() {
            None => ValueState::Unspecified,
            Some(VariableValue::Number(v))
                if !v.is_finite() || constraint.is_some_and(|c| !c.accepts(*v)) =>
            {
                ValueState::Invalid
            }
            _ => ValueState::Valid,
        };
        VariableDescriptor {
            id: VariableId {
                document: self.document_id().clone(),
                object: object.clone(),
                section,
                field,
            },
            label,
            value_type,
            quantity,
            value,
            state,
            source,
            constraint,
            write_via: None,
            note: "只读查询；未提交草稿不作为正式值。",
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

    fn metadata(&self) -> (String, Option<NumericConstraint>) {
        let positive = Some(NumericConstraint {
            minimum: 0.,
            minimum_inclusive: false,
            maximum: None,
        });
        let fraction = Some(NumericConstraint {
            minimum: 0.,
            minimum_inclusive: true,
            maximum: Some(1.),
        });
        match self {
            Self::Name => ("名称 / Name".into(), None),
            Self::OutletASplitFraction => {
                ("出口 A 分流比 / Outlet A split fraction".into(), fraction)
            }
            Self::OutletTemperature => ("出口温度 / Outlet temperature".into(), positive),
            Self::OutletPressure => ("出口压力 / Outlet pressure".into(), positive),
            Self::Temperature => ("温度 / Temperature".into(), positive),
            Self::Pressure => ("压力 / Pressure".into(), positive),
            Self::MolarFlow => (
                "摩尔流量 / Molar flow".into(),
                Some(NumericConstraint {
                    minimum: 0.,
                    minimum_inclusive: true,
                    maximum: None,
                }),
            ),
            Self::MoleFraction(c) => (format!("摩尔分数 / Mole fraction {c}"), fraction),
            Self::PhaseFraction(p) => (format!("相分率 / Phase fraction {p}"), fraction),
            Self::PhaseMoleFraction { phase, component } => (
                format!("相组成 / Phase composition {phase} {component}"),
                fraction,
            ),
            Self::PhaseMolarEnthalpy(p) => (format!("摩尔焓 / Molar enthalpy {p}"), None),
        }
    }
}
