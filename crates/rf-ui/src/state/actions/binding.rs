//! Explicit acyclic editing. A port replacement is one connection command:
//! only the detached copy ever sees the intermediate, unbound stream.
use super::*;

#[cfg(test)]
mod tests;

fn check_rebinding(
    flow: &Flowsheet,
    id: &StreamId,
    source: &StreamPortBinding,
    sink: Option<&StreamPortBinding>,
) -> RfResult<()> {
    flow.stream(id)?;
    let mut old_source = None;
    let mut old_sink = None;
    for endpoint in material_stream_port_bindings(flow, id) {
        let slot = match endpoint.direction {
            PortDirection::Outlet => &mut old_source,
            PortDirection::Inlet => &mut old_sink,
        };
        if slot.replace(endpoint.binding).is_some() {
            return Err(RfError::invalid_connection("ambiguous stream binding")
                .with_diagnostic_code("studio.topology.ambiguous"));
        }
    }
    // An unattached stream can receive its first two bindings together.
    if old_source.is_none() && old_sink.is_none() {
        return Ok(());
    }
    if old_sink.is_some() && sink.is_none() {
        return Err(
            RfError::invalid_connection("disconnect the sink explicitly")
                .with_diagnostic_code("studio.topology.disconnect_required"),
        );
    }
    match (
        old_source.as_ref() != Some(source),
        old_sink.as_ref() != sink,
    ) {
        (true, true) => Err(RfError::invalid_connection("only one endpoint may change")
            .with_diagnostic_code("studio.topology.two_ends")),
        (false, false) => Err(RfError::invalid_connection("unchanged stream endpoints")
            .with_diagnostic_code("studio.topology.unchanged")),
        _ => Ok(()),
    }
}

impl AppState {
    /// Create a material stream or bind an existing stream to its complete
    /// target endpoints. Callers guard the input identity and pending drafts.
    pub fn commit_acyclic_stream_binding(
        &mut self,
        existing: Option<&StreamId>,
        source: &StreamPortBinding,
        sink: Option<&StreamPortBinding>,
        changed_at: DateTimeUtc,
    ) -> RfResult<u64> {
        let flow = &self.workspace.document.flowsheet;
        let mut detached;
        let (base, stream) = if let Some(id) = existing {
            check_rebinding(flow, id, source, sink)
                .map_err(|e| e.with_related_stream_id(id.clone()))?;
            detached = flow.clone();
            disconnect_material_stream_from_ports(&mut detached, id);
            (
                &detached,
                CanvasSuggestedStreamBinding::Existing {
                    stream_id: id.clone(),
                },
            )
        } else {
            let id = next_available_placeholder_stream_id(
                flow,
                &source.unit_id,
                &source.port,
                self.workspace.reserved_stream_identities(),
            );
            (
                flow,
                CanvasSuggestedStreamBinding::Create {
                    stream: MaterialStreamState::new(id.clone(), id.as_str()),
                },
            )
        };
        let target = CanvasSuggestedMaterialConnection {
            stream,
            source_unit_id: source.unit_id.clone(),
            source_port: source.port.clone(),
            sink_unit_id: sink.map(|p| p.unit_id.clone()),
            sink_port: sink.map(|p| p.port.clone()),
        };
        let (command, next) = Self::prepare_acyclic_material_connection(base, &target)?;
        self.commit_document_change(command, next, changed_at)
    }
}
