//! A managed case exposes a complete review per Feed and its own outlet.
//! The presentation only addresses cells. Parsing, validation and submission
//! are shared with the other Studio views.
use super::Diagnostic;
use crate::pr76_edit_session::specs::{Draft, Field, Fields, Form, composition};
use rf_types::{
    ComponentId, UnitId,
    units::{MeasurementUnit, QuantityKind, from_canonical},
};
use rf_ui::{AppState, NumericEditError, pr76_feed::normalized};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FeedTarget {
    Temperature,
    Pressure,
    Flow,
    Fraction { component_id: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FeedEdit {
    Replace { text: String },
    Switch { unit: String },
    Restore,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedDraftView {
    pub unit_id: String,
    pub stream_id: String,
    pub temperature: FeedCell,
    pub pressure: FeedCell,
    pub flow: FeedCell,
    pub fractions: Vec<FeedFraction>,
    /// Sum of valid mole fractions in mol/mol, independent of display units.
    pub total: Option<f64>,
    pub normalized: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paste: Option<Box<super::PastePreview>>,
    pub can_revert_paste: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedFraction {
    pub component_id: String,
    #[serde(flatten)]
    pub cell: FeedCell,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedCell {
    pub text: String,
    pub unit: String,
    pub units: Vec<String>,
    pub applied: String,
    pub dirty: bool,
    pub error: Option<String>,
}

fn invalid() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.feed_target",
        "进料或组分已变更，请重新查看进料规格。",
    )
}

fn switch_error(error: NumericEditError) -> Diagnostic {
    Diagnostic::new("studio.pr76.unit_switch", error.to_string())
}

fn select(field: &mut Field, symbol: &str, optional: bool) -> Result<(), Diagnostic> {
    let unit = field
        .quantity()
        .definition()
        .units
        .iter()
        .find(|u| u.definition().symbol == symbol)
        .ok_or_else(|| Diagnostic::new("studio.pr76.unit_switch", "单位与当前物理量不匹配。"))?;
    if optional {
        field.select_optional(*unit)
    } else {
        field.select(*unit)
    }
    .map_err(switch_error)
}

impl FeedCell {
    pub(super) fn read(field: &Field) -> Result<Self, Diagnostic> {
        let unit = field.input_unit();
        let quantity = field.quantity();
        let error = field.candidate().err().map(|e| {
            match e {
                NumericEditError::Incomplete => "请补全数值",
                NumericEditError::Rejected(_) => match quantity {
                    QuantityKind::MoleFraction if unit == MeasurementUnit::MolePercent => {
                        "请输入 0 到 100 之间的数值"
                    }
                    QuantityKind::MoleFraction => "请输入 0 到 1 之间的数值",
                    QuantityKind::AbsoluteTemperature => "绝对温度须大于 0 K",
                    _ => "数值须大于 0",
                },
                _ => "请检查数值格式和单位",
            }
            .to_owned()
        });
        let applied = field
            .original()
            .map(|si| from_canonical(si, quantity, unit).map(|n| n.to_string()))
            .transpose()
            .map_err(|e| switch_error(NumericEditError::Conversion(e)))?
            .unwrap_or_default();
        Ok(Self {
            text: field.text().into(),
            unit: unit.definition().symbol.into(),
            units: quantity
                .definition()
                .units
                .iter()
                .map(|u| u.definition().symbol.to_owned())
                .collect(),
            applied,
            dirty: field.dirty(),
            error,
        })
    }
}

impl FeedDraftView {
    pub(super) fn matches_components<'a>(
        &self,
        ids: impl Iterator<Item = &'a ComponentId>,
    ) -> bool {
        ids.map(ComponentId::as_str)
            .eq(self.fractions.iter().map(|f| f.component_id.as_str()))
    }

    pub(super) fn capture(
        app: &AppState,
        unit: &UnitId,
        draft: &mut Draft,
    ) -> Result<Box<Self>, Diagnostic> {
        let node = app
            .workspace
            .document
            .flowsheet
            .unit(unit)
            .map_err(Diagnostic::input)?;
        let stream = node
            .material_outlets()
            .next()
            .and_then(|p| p.stream_id.as_ref())
            .ok_or_else(invalid)?;
        let Fields::Feed { fractions, .. } = &draft.form().fields else {
            return Err(invalid());
        };
        if fractions.is_empty() {
            return Err(Diagnostic::new(
                "studio.pr76.feed_components",
                "请先为工程选择组分，再编辑进料规格。",
            ));
        }
        // New components start blank and adopt the existing column's scale.
        // Leave all pinned rows alone, including any incomplete input.
        if fractions.values().any(|f| f.explicit_unit().is_none()) {
            let pinned = fractions.values().find_map(Field::explicit_unit);
            draft.edit(|form| {
                if pinned.is_none()
                    && !form.dirty()
                    && form.pressure.explicit_unit().is_none()
                    && form.pressure.display_unit() == MeasurementUnit::Pascal
                {
                    form.pressure
                        .select(MeasurementUnit::Megapascal)
                        .map_err(switch_error)?;
                }
                let Fields::Feed { fractions, .. } = &mut form.fields else {
                    return Err(invalid());
                };
                for row in fractions
                    .values_mut()
                    .filter(|f| f.explicit_unit().is_none())
                {
                    row.select(pinned.unwrap_or(MeasurementUnit::MolePercent))
                        .map_err(switch_error)?;
                }
                Ok(())
            })?;
        }
        let form = draft.form();
        let Fields::Feed { flow, fractions } = &form.fields else {
            return Err(invalid());
        };
        let values = composition(fractions).ok();
        Ok(Box::new(Self {
            unit_id: unit.to_string(),
            stream_id: stream.to_string(),
            temperature: FeedCell::read(&form.temperature)?,
            pressure: FeedCell::read(&form.pressure)?,
            flow: FeedCell::read(flow)?,
            fractions: fractions
                .iter()
                .map(|(id, field)| {
                    Ok(FeedFraction {
                        component_id: id.to_string(),
                        cell: FeedCell::read(field)?,
                    })
                })
                .collect::<Result<_, Diagnostic>>()?,
            total: values.as_ref().map(|v| v.values().sum()),
            normalized: values.as_ref().is_some_and(normalized),
            paste: None,
            can_revert_paste: false,
        }))
    }
}

pub(super) fn edit(form: &mut Form, target: FeedTarget, edit: FeedEdit) -> Result<(), Diagnostic> {
    let Fields::Feed { flow, fractions } = &mut form.fields else {
        return Err(invalid());
    };
    let field = match target {
        FeedTarget::Temperature => &mut form.temperature,
        FeedTarget::Pressure => &mut form.pressure,
        FeedTarget::Flow => flow,
        FeedTarget::Fraction { component_id } => {
            let id = ComponentId::from(component_id);
            let row = fractions.get_mut(&id).ok_or_else(invalid)?;
            if let FeedEdit::Switch { unit } = edit {
                // An incomplete cell blocks conversion of the entire column.
                let mut next = fractions.clone();
                for input in next.values_mut() {
                    select(input, &unit, false)?;
                }
                *fractions = next;
                return Ok(());
            }
            row
        }
    };
    edit_cell(field, edit, false)
}

pub(super) fn edit_cell(
    field: &mut Field,
    edit: FeedEdit,
    optional: bool,
) -> Result<(), Diagnostic> {
    match edit {
        FeedEdit::Replace { text } => {
            if field.text() != text {
                field.replace(&text);
            }
            Ok(())
        }
        FeedEdit::Switch { unit } => select(field, &unit, optional),
        FeedEdit::Restore => {
            let unit = field.input_unit();
            let explicit = field.explicit_unit().is_some();
            field.restore().map_err(switch_error)?;
            if explicit || field.input_unit() != unit {
                field.select(unit).map_err(switch_error)?;
            }
            Ok(())
        }
    }
}
