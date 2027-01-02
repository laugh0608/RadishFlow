//! Only describe checked graph differences. A preview cannot manufacture a
//! stream ID or omit a binding/plan value that would be lost on deletion.
use super::*;
use rf_types::{PortDirection, StreamId};

#[derive(Default)]
struct Ends {
    source: Option<String>,
    sink: Option<String>,
}

impl Ends {
    fn read(app: &AppState, id: &str) -> Self {
        let mut ends = Self::default();
        for unit in app.workspace.document.flowsheet.units.values() {
            for port in &unit.ports {
                if port.stream_id.as_ref().is_none_or(|s| s.as_str() != id) {
                    continue;
                }
                let label = Some(format!("{} · {}", unit.id, port.name));
                match port.direction {
                    PortDirection::Outlet => ends.source = label,
                    PortDirection::Inlet => ends.sink = label,
                }
            }
        }
        ends
    }

    fn describe(&self) -> String {
        match (&self.source, &self.sink) {
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (Some(a), None) => format!("{a} → 外送"),
            (None, Some(b)) => format!("缺少来源 → {b}"),
            (None, None) => "两端均未连接".into(),
        }
    }
}

pub(super) fn describe(
    before: &AppState,
    after: &AppState,
    edit: TopologyEdit,
    preview_id: String,
) -> Result<TopologyPreview, Diagnostic> {
    let original = &before.workspace.document.flowsheet;
    let next = &after.workspace.document.flowsheet;
    let mut impact = Vec::new();
    let (summary, stream_id) = match &edit {
        TopologyEdit::Connect { sink, .. } => {
            let id = next
                .streams
                .keys()
                .find(|id| !original.streams.contains_key(*id))
                .ok_or_else(stale)?;
            let label = if sink.is_some() {
                "新建并连接流股"
            } else {
                "新建外送流股"
            };
            impact.push(Ends::read(after, id.as_str()).describe());
            impact.push("仅建立连接，进料与组分仍需配置。".into());
            (format!("{label} {id}"), Some(id.to_string()))
        }
        TopologyEdit::Bind { stream_id, .. } | TopologyEdit::Disconnect { stream_id, .. } => {
            let old = Ends::read(before, stream_id);
            let new = Ends::read(after, stream_id);
            impact.push(format!("原连接　{}", old.describe()));
            impact.push(format!("新连接　{}", new.describe()));
            impact.push("保留原流股和已存规格。".into());
            if old.source != new.source {
                impact.push("来源将变更，请重新核对进料规格。".into());
            }
            let verb = match edit {
                TopologyEdit::Disconnect { .. } => "断开",
                _ if old.source.is_some() && old.sink.is_some() => "改接",
                _ => "连接",
            };
            (format!("{verb}流股 {stream_id}"), Some(stream_id.clone()))
        }
        TopologyEdit::DeleteStream { stream_id } => {
            impact.push(Ends::read(before, stream_id).describe());
            impact.push("删除此流股及其规格，解除关联端口，保留设备。".into());
            (format!("删除流股 {stream_id}"), Some(stream_id.clone()))
        }
        TopologyEdit::DeleteUnit { unit_id } => {
            let graph = projection::graph(&before.workspace);
            let unit = graph
                .units
                .iter()
                .find(|u| &u.id == unit_id)
                .ok_or_else(stale)?;
            impact.push("移除设备、设备规格和画布位置。".into());
            if let Some(duty) = unit.heat_duty_w {
                impact.push(format!("同时移除热负荷 {duty} W。"));
            }
            for port in &unit.ports {
                if let Some(id) = &port.stream_id {
                    if !next.streams.contains_key(&StreamId::new(id.as_str())) {
                        return Err(stale());
                    }
                    impact.push(format!(
                        "{} 断开，保留 {id}（{}）",
                        port.name,
                        Ends::read(after, id).describe()
                    ));
                }
            }
            (format!("删除设备 {unit_id}"), None)
        }
    };
    Ok(TopologyPreview {
        preview_id,
        edit,
        summary,
        impact,
        stream_id,
    })
}
