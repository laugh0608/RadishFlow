//! Preview and confirmation run the same edit on an isolated application.
//! No IDs, bindings, plan changes or history entries escape a failed edit.
use super::*;
use rf_types::{PortDirection, PortKind, RfError, StreamId, UnitId};
use rf_ui::StreamPortBinding;

fn missing_target() -> Diagnostic {
    Diagnostic {
        message: "所选设备或流股不存在，请根据当前流程图重新选择。".into(),
        ..stale()
    }
}

fn rejected(error: RfError) -> Diagnostic {
    let mut diagnostic = Diagnostic::input(error);
    let message = match diagnostic.code.as_str() {
        "studio.topology.cycle" => "连接将形成回路，请选择其他端口。",
        "studio.topology.ambiguous" => "流股端点重复，请先检查原连接。",
        "studio.topology.disconnect_required" => "请先明确断开目标端，再改接来源。",
        "studio.topology.two_ends" => "一次只能改接一个端点，请保留另一端。",
        "studio.topology.unchanged" => "端点没有变化，请选择新的连接。",
        _ => {
            diagnostic.message = format!("无法修改流程连接。{}", diagnostic.message);
            return diagnostic;
        }
    };
    diagnostic.message = message.into();
    diagnostic
}

fn endpoint(
    app: &AppState,
    target: &TopologyPort,
    direction: PortDirection,
    existing: Option<&StreamId>,
) -> Result<StreamPortBinding, Diagnostic> {
    let flow = &app.workspace.document.flowsheet;
    let unit = flow
        .units
        .get(&UnitId::new(target.unit_id.as_str()))
        .ok_or_else(missing_target)?;
    let Some(port) = unit.ports.iter().find(|p| p.name == target.port) else {
        return Err(Diagnostic::new(
            "studio.topology.port",
            "找不到所选端口，请重新选择。",
        ));
    };
    if port.kind != PortKind::Material || port.direction != direction {
        let mut error = Diagnostic::new(
            "studio.topology.direction",
            "物流只能从物料出口连接到物料入口。",
        );
        error.unit_ids.push(target.unit_id.clone());
        return Err(error);
    }
    if let Some(occupied) = &port.stream_id
        && Some(occupied) != existing
    {
        let mut error = Diagnostic::new(
            "studio.topology.occupied",
            "所选端口已连接其他流股，请先断开或选择空端口。",
        );
        error.unit_ids.push(target.unit_id.clone());
        error.stream_ids.push(occupied.to_string());
        return Err(error);
    }
    Ok(StreamPortBinding {
        unit_id: unit.id.clone(),
        port: port.name.clone(),
    })
}

fn stream(app: &AppState, id: &str) -> Result<StreamId, Diagnostic> {
    let id = StreamId::new(id);
    if !app.workspace.document.flowsheet.streams.contains_key(&id) {
        return Err(missing_target());
    }
    Ok(id)
}

pub(super) fn stage(
    app: &AppState,
    edit: &TopologyEdit,
    at: SystemTime,
) -> Result<AppState, Diagnostic> {
    let mut next = app.clone();
    match edit {
        TopologyEdit::Connect { source, sink } | TopologyEdit::Bind { source, sink, .. } => {
            let existing = match edit {
                TopologyEdit::Bind { stream_id, .. } => Some(stream(app, stream_id)?),
                _ => None,
            };
            let id = existing.as_ref();
            let outlet = endpoint(app, source, PortDirection::Outlet, id)?;
            let inlet = sink
                .as_ref()
                .map(|target| endpoint(app, target, PortDirection::Inlet, id))
                .transpose()?;
            next.commit_acyclic_stream_binding(id, &outlet, inlet.as_ref(), at)
                .map_err(rejected)?;
        }
        TopologyEdit::Disconnect { stream_id, end } => {
            let id = stream(app, stream_id)?;
            let change = match end {
                TopologyEnd::Source => {
                    next.disconnect_stream_endpoint(&id, PortDirection::Outlet, at)
                }
                TopologyEnd::Sink => next.disconnect_stream_endpoint(&id, PortDirection::Inlet, at),
                TopologyEnd::Both => next.disconnect_stream_connections(&id, at),
            }
            .map_err(rejected)?;
            if change.is_none() {
                return Err(Diagnostic::new(
                    "studio.topology.unchanged",
                    "所选端点已经断开。",
                ));
            }
        }
        TopologyEdit::DeleteStream { stream_id } => {
            let id = stream(app, stream_id)?;
            next.delete_stream_and_connections(&id, at)
                .map_err(rejected)?
                .ok_or_else(stale)?;
        }
        TopologyEdit::DeleteUnit { unit_id } => {
            let id = UnitId::new(unit_id.as_str());
            if !app.workspace.document.flowsheet.units.contains_key(&id) {
                return Err(missing_target());
            }
            next.delete_unit_with_plan(&id, at).map_err(rejected)?;
        }
    }
    Ok(next)
}
