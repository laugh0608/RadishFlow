use super::*;
use crate::SolveSnapshotId;
use crate::state::unit_inputs::{
    unit_input_fields, unit_outlet_pressure_cannot_exceed_inlet, unit_variables,
};
use rf_app::stream_query::StreamValue;
use rf_app::{UnitInputField, UnitInputValue};
use rf_types::units::{ConversionError, DisplayUnitSet, MeasurementUnit, QuantityKind};

pub use rf_app::variable_reference::{VariableField, VariableId, VariableSection};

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
    /// Keys of an object from the current catalog, without building constraints,
    /// display labels, editable values or snapshot provenance for every field.
    pub(crate) fn visit_field_keys(
        &self,
        object: &ObjectId,
        mut emit: impl FnMut(VariableSection, VariableField),
    ) {
        emit(VariableSection::Inputs, VariableField::Name);
        match object {
            ObjectId::Unit(id) => {
                for field in unit_input_fields(&self.document.flowsheet.units[id]) {
                    emit(VariableSection::Inputs, field.into());
                }
            }
            ObjectId::Stream(id) => {
                self.document
                    .visit_stream_field_keys(id, &self.results, |section, field| {
                        emit(section, field.into());
                    });
            }
        }
    }

    pub fn variables(&self, object: &ObjectId) -> Result<Vec<VariableDescriptor>, BrowseError> {
        self.selected_variables(object, |_, _| true)
    }

    /// Same order and states as filtering a full search to Results. Currently
    /// only streams have result fields. Skip unit inputs and stream templates.
    pub fn visit_results(self, mut emit: impl FnMut(VariableDescriptor)) {
        let browser = self.for_catalog();
        browser
            .document
            .visit_stream_results(&browser.results, |id, field, value, source| {
                emit(browser.stream_row(
                    ObjectId::Stream(id.clone()),
                    VariableSection::Results,
                    field.into(),
                    value,
                    source,
                ));
            });
    }

    /// All projections use the same order, constraints and result qualification.
    /// Filter before constructing descriptors, labels and owned variable IDs.
    pub(crate) fn selected_variables(
        &self,
        object: &ObjectId,
        include: impl Fn(VariableSection, &VariableField) -> bool,
    ) -> Result<Vec<VariableDescriptor>, BrowseError> {
        let descriptor = self.object(object)?;
        let mut rows = Vec::new();
        if include(VariableSection::Inputs, &VariableField::Name) {
            let blank = descriptor.name.trim().is_empty();
            let mut name = self.row(
                object.clone(),
                VariableSection::Inputs,
                VariableField::Name,
                Some(VariableValue::Text(descriptor.name)),
                ValueSource::DocumentInput,
            );
            name.write_via = Some(match object {
                ObjectId::Unit(_) => ActionKind::RenameUnit,
                ObjectId::Stream(_) => ActionKind::SetStreamSpecification,
            });
            name.note = "名称不能为空白；允许重名，身份保持不变。";
            if blank {
                name.state = ValueState::Invalid;
            }
            rows.push(name);
        }
        match object {
            ObjectId::Unit(id) => {
                let unit = &self.document.flowsheet.units[id];
                for input in unit_variables(&self.document.flowsheet, unit) {
                    let field = input.field.into();
                    if !include(VariableSection::Inputs, &field) {
                        continue;
                    }
                    let value = match input.value {
                        UnitInputValue::Unspecified => None,
                        UnitInputValue::Valid(n) | UnitInputValue::Invalid { value: n, .. } => {
                            Some(VariableValue::Number(n))
                        }
                    };
                    let mut row = self.row(
                        object.clone(),
                        VariableSection::Inputs,
                        field,
                        value,
                        ValueSource::DocumentInput,
                    );
                    row.write_via = Some(ActionKind::SetUnitParameter);
                    if input.field == UnitInputField::OutletPressurePa
                        && unit_outlet_pressure_cannot_exceed_inlet(unit)
                    {
                        row.constraint.as_mut().unwrap().maximum = input.max_pressure_pa;
                        row.note = "不能高于已连接入口压力；提交同步出口模板。";
                    }
                    if matches!(input.value, UnitInputValue::Invalid { .. }) {
                        row.state = ValueState::Invalid;
                    }
                    rows.push(row);
                }
            }
            ObjectId::Stream(id) => {
                self.document
                    .visit_stream_variables(id, &self.results, |field, value, source| {
                        let section = match source {
                            ValueSource::DocumentInput | ValueSource::StreamTemplate => {
                                VariableSection::Inputs
                            }
                            ValueSource::SolveResult { .. } | ValueSource::NoResult => {
                                VariableSection::Results
                            }
                        };
                        let field = field.into();
                        if !include(section, &field) {
                            return;
                        }
                        rows.push(self.stream_row(object.clone(), section, field, value, source));
                    });
            }
        }
        Ok(rows)
    }

    fn stream_row(
        &self,
        object: ObjectId,
        section: VariableSection,
        field: VariableField,
        value: StreamValue,
        source: ValueSource,
    ) -> VariableDescriptor {
        let number = match value {
            StreamValue::Number(n) => Some(VariableValue::Number(n)),
            _ => None,
        };
        let mut row = self.row(object, section, field, number, source);
        match value {
            StreamValue::Stale => row.state = ValueState::Stale,
            StreamValue::Missing => row.state = ValueState::Missing,
            StreamValue::Number(_) | StreamValue::Unspecified => {}
        }
        if section == VariableSection::Inputs {
            row.write_via = Some(ActionKind::SetStreamSpecification);
            row.note = "组成使用摩尔分数；运行要求项目组分齐全且总和为 1。模板值不是求解结果。";
        }
        row
    }

    fn row(
        &self,
        object: ObjectId,
        section: VariableSection,
        field: VariableField,
        value: Option<VariableValue>,
        source: ValueSource,
    ) -> VariableDescriptor {
        let (label, constraint) = field_metadata(&field);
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
                object,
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

fn field_metadata(field: &VariableField) -> (String, Option<NumericConstraint>) {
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
    match field {
        VariableField::Name => ("名称 / Name".into(), None),
        VariableField::OutletASplitFraction => {
            ("出口 A 分流比 / Outlet A split fraction".into(), fraction)
        }
        VariableField::OutletTemperature => ("出口温度 / Outlet temperature".into(), positive),
        VariableField::OutletPressure => ("出口压力 / Outlet pressure".into(), positive),
        VariableField::Temperature => ("温度 / Temperature".into(), positive),
        VariableField::Pressure => ("压力 / Pressure".into(), positive),
        VariableField::MolarFlow => (
            "摩尔流量 / Molar flow".into(),
            Some(NumericConstraint {
                minimum: 0.,
                minimum_inclusive: true,
                maximum: None,
            }),
        ),
        VariableField::MoleFraction(c) => (format!("摩尔分数 / Mole fraction {c}"), fraction),
        VariableField::PhaseFraction(p) => (format!("相分率 / Phase fraction {p}"), fraction),
        VariableField::PhaseMoleFraction { phase, component } => (
            format!("相组成 / Phase composition {phase} {component}"),
            fraction,
        ),
        VariableField::PhaseMolarEnthalpy(p) => (format!("摩尔焓 / Molar enthalpy {p}"), None),
    }
}
