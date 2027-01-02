//! A clipboard rectangle is a proposal for one Feed. Preserve empty cells
//! and source coordinates even when a column becomes a horizontal recipe.
use super::{Diagnostic, check_numeric_length};
use crate::pr76_edit_session::specs::{Field, composition};
use rf_types::{
    ComponentId,
    units::{MeasurementUnit, QuantityKind},
};
use rf_ui::{NumericEditError, NumericParseError, pr76_feed::normalized};
use serde::Serialize;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const MAX_BYTES: usize = 256 * 1024;
const MAX_CELLS: usize = 4096;

pub(super) type Fractions = BTreeMap<ComponentId, Field>;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteTable {
    pub source_unit: String,
    pub rows: Vec<PasteRow>,
    pub valid: bool,
    #[serde(skip)]
    before: Fractions,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteRow {
    pub cells: Vec<PasteCell>,
    pub total: Option<f64>,
    pub normalized: bool,
    // Never reparse display strings to accept a row.
    #[serde(skip)]
    next: Fractions,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteCell {
    pub component_id: String,
    pub text: String,
    pub error: Option<String>,
    pub source_row: Option<usize>,
    pub source_column: Option<usize>,
}

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("studio.pr76.feed_paste", message)
}

fn explain(error: NumericEditError, unit: MeasurementUnit) -> String {
    match error {
        NumericEditError::Incomplete => "请补全数值",
        NumericEditError::Invalid(NumericParseError::UnitConflict { .. }) => {
            "数值后缀与所选单位不一致"
        }
        NumericEditError::Rejected(_) if unit == MeasurementUnit::MolePercent => {
            "请输入 0 到 100 之间的数值"
        }
        NumericEditError::Rejected(_) => "请输入 0 到 1 之间的数值",
        _ => "请检查数值格式和单位",
    }
    .into()
}

fn replace(field: &mut Field, source: MeasurementUnit, raw: &str) -> Result<(), NumericEditError> {
    let target = field.input_unit();
    if field.explicit_unit() == Some(source) && raw == field.text() {
        return field.candidate().map(|_| ());
    }
    // Start from the applied value so an invalid old draft cannot block its
    // own replacement. Pin the source before parsing a possible unit suffix.
    field.restore()?;
    field.select(source)?;
    field.replace(raw);
    field.candidate()?;
    if source != target {
        field.select(target)?;
    }
    Ok(())
}

fn recipe(
    current: &Fractions,
    start: usize,
    source: MeasurementUnit,
    raw: &[&str],
    row: usize,
    vertical: bool,
) -> Result<PasteRow, Diagnostic> {
    let mut next = current.clone();
    let mut cells = Vec::with_capacity(next.len());
    for (index, (id, field)) in next.iter_mut().enumerate() {
        let mut cell = PasteCell {
            component_id: id.to_string(),
            text: String::new(),
            error: None,
            source_row: None,
            source_column: None,
        };
        if let Some(offset) = index.checked_sub(start).filter(|&n| n < raw.len()) {
            cell.source_row = Some(if vertical { offset + 1 } else { row });
            cell.source_column = Some(if vertical { 1 } else { offset + 1 });
            if let Err(error) = replace(field, source, raw[offset]) {
                cell.error = Some(explain(error, source));
                cell.text = raw[offset].to_owned();
            } else {
                cell.text = field.text().to_owned();
            }
        } else {
            cell.text = field.text().to_owned();
            cell.error = field
                .candidate()
                .err()
                .map(|e| explain(e, field.input_unit()));
        }
        cells.push(cell);
    }
    // Conversion errors are diagnosed at the source cell. Even if the
    // underlying old value is valid, it cannot count towards this recipe.
    let values = cells
        .iter()
        .all(|cell| cell.error.is_none())
        .then(|| composition(&next))
        .transpose()
        .map_err(Diagnostic::input)?;
    Ok(PasteRow {
        total: values.as_ref().map(|v| v.values().sum()),
        normalized: values.as_ref().is_some_and(normalized),
        cells,
        next,
    })
}

pub(super) fn preview(
    current: &Fractions,
    anchor: &str,
    source_unit: &str,
    text: &str,
) -> Result<PasteTable, Diagnostic> {
    let source = QuantityKind::MoleFraction
        .definition()
        .units
        .iter()
        .copied()
        .find(|u| u.definition().symbol == source_unit)
        .ok_or_else(|| invalid("请选择有效的摩尔组成来源单位。"))?;
    let start = current
        .keys()
        .position(|id| id.as_str() == anchor)
        .ok_or_else(|| invalid("粘贴起点已变更，请重新选择组分。"))?;
    if text.len() > MAX_BYTES {
        return Err(invalid("粘贴文本不能超过 256 KiB。"));
    }
    // Ignore one spreadsheet record terminator, never a trailing tab or
    // an additional blank row. A lone CR cannot serve as cell whitespace.
    let lf = text.replace("\r\n", "\n");
    let body = lf.strip_suffix('\n').unwrap_or(&lf);
    if text.is_empty() || body.contains('\r') {
        return Err(invalid("请粘贴用制表符分列、LF 或 CRLF 换行的组成数据。"));
    }
    let height = body.split('\n').count();
    let width = body
        .split('\n')
        .next()
        .unwrap_or_default()
        .split('\t')
        .count();
    let vertical = width == 1 && height > 1 && current.len() > 1;
    let count = if vertical { 1 } else { height };
    if count.saturating_mul(current.len()) > MAX_CELLS || width.saturating_mul(height) > MAX_CELLS {
        return Err(invalid("每次最多预览 4096 格组成数据。"));
    }
    let mut fields = Vec::with_capacity(width * height);
    for (r, line) in body.split('\n').enumerate() {
        let columns = line.split('\t').count();
        if columns != width {
            return Err(invalid(format!(
                "第 {} 行有 {columns} 列，首行有 {width} 列，请粘贴规则矩形。",
                r + 1
            )));
        }
        for (c, cell) in line.split('\t').enumerate() {
            check_numeric_length(cell)
                .map_err(|_| invalid(format!("第 {} 行第 {} 列超过 1024 字节。", r + 1, c + 1)))?;
            fields.push(cell);
        }
    }
    let length = if vertical { height } else { width };
    if count > 1 && (start != 0 || width != current.len()) {
        return Err(invalid(format!(
            "多行配方须从首个组分开始，每行包含全部 {} 个组分。",
            current.len()
        )));
    }
    if length > current.len() - start {
        return Err(invalid(format!(
            "从所选起点只能填入 {} 个组分，粘贴了 {length} 个。",
            current.len() - start
        )));
    }
    let rows: Vec<_> = fields
        .chunks_exact(length)
        .enumerate()
        .map(|(i, cells)| recipe(current, start, source, cells, i + 1, vertical))
        .collect::<Result<_, _>>()?;
    Ok(PasteTable {
        source_unit: source_unit.to_owned(),
        valid: rows.iter().all(|row| row.normalized),
        rows,
        before: current.clone(),
    })
}

pub(super) fn candidate(
    current: &Fractions,
    table: &PasteTable,
    index: usize,
) -> Result<Fractions, Diagnostic> {
    if current != &table.before {
        return Err(invalid("组成草稿已变更，请重新预览。"));
    }
    if !table.valid {
        return Err(invalid("请先修正全部配方错误并重新粘贴。"));
    }
    let row = table
        .rows
        .get(index)
        .ok_or_else(|| invalid("请选择一行配方。"))?;
    Ok(row.next.clone())
}
