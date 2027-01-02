//! Local modeling cases have their own input boundary. A partially connected
//! graph can be saved before it is ready for a run or a property package.
use super::*;
use crate::document_lifecycle_driver::{
    ProjectSaveCompatibility, blank_pr76_app, prepare_studio_flow_plan_save, validate_pr76_graph,
};
use rf_flowsheet::specifications::{UnitParameter, check_parameter_value};
use rf_model::Flowsheet;
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};
use rf_types::PortDirection;
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::{collections::HashMap, time::SystemTime};

#[cfg(all(test, unix))]
mod tests;

pub(super) fn blank(document_id: &str, name: &str) -> Result<Vec<u8>, Diagnostic> {
    if !record::valid_id(document_id) || !valid_name(name) {
        return Err(invalid());
    }
    let mut app = blank_pr76_app(document_id, name, SystemTime::now());
    let output = PropertyPackageCacheRoot::temporary("pr76-blank").map_err(|_| failure())?;
    let path = output.path().join(V0);
    let save = prepare_studio_flow_plan_save(&app, &path)
        .map_err(|e| file_error(&e, "无法准备空白工程。"))?
        .ok_or_else(invalid)?;
    // Creating a blank case authorizes exactly the first v4 write. No
    // replacement, upgrade of existing content or extra capability is covered.
    if save.replaces_file()
        || save.support() != FlowPlanSupport::Pr76
        || !matches!(
            save.compatibility(),
            Some(ProjectSaveCompatibility::Format {
                version: 4,
                includes_rating: false,
            })
        )
    {
        return Err(invalid());
    }
    save.commit(&mut app, true)
        .map_err(|e| file_error(&e, "无法写入空白工程。"))?;
    let bytes = checked_read(&path)?;
    if app.workspace.last_saved_file_sha256.as_ref() != Some(&sha256_hex(&bytes)) {
        return Err(invalid());
    }
    check(&bytes, document_id, true)?;
    Ok(bytes)
}

pub(super) fn check(bytes: &[u8], document_id: &str, initial: bool) -> Result<(), Diagnostic> {
    checked_flow(bytes, document_id, initial).map(drop)
}

pub(super) fn checked_flow(
    bytes: &[u8],
    document_id: &str,
    initial: bool,
) -> Result<Flowsheet, Diagnostic> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let ProjectV4Read::Editable(project) =
        project_v4::parse_with_support(text, FlowPlanSupport::Pr76).map_err(|_| invalid())?
    else {
        return Err(invalid());
    };
    let doc = &project.document;
    let metadata = &doc.metadata;
    if !matches!(project.steady_state_plan, StoredFlowPlan::Pr76(_))
        || project.engineering.is_some()
        || project.object_identities.is_some()
        || project.variable_watch_list.is_some()
        || metadata.document_id != document_id
        || !supported_graph(document_id, &metadata.title, &doc.flowsheet)
    {
        return Err(invalid());
    }
    if initial
        && (doc.revision != 0
            || doc.flowsheet.property_package_id().is_some()
            || !doc.flowsheet.components.is_empty()
            || metadata.created_at != metadata.updated_at
            || !doc.flowsheet.units.is_empty()
            || !doc.flowsheet.streams.is_empty()
            || project.display_units != Default::default())
    {
        return Err(invalid());
    }
    Ok(project.document.flowsheet)
}

pub(in crate::pr76_workbench) fn supports(app: &AppState, document_id: &str) -> bool {
    let w = &app.workspace;
    let plan = w.flow_plan.current();
    let doc = &w.document;
    matches!(plan, FlowPlanConfiguration::Pr76 { .. })
        && !w.engineering.capture_save().block_present()
        && !w.object_identities_enabled()
        && w.variable_watch_list.entries_for_save().is_none()
        && rf_store::validate_v3_v4_projection(w.project_presentation.display_units()).is_ok()
        && doc.metadata.schema_version == rf_store::STORED_DOCUMENT_SCHEMA_VERSION
        && doc.metadata.document_id.as_str() == document_id
        && plan.validate_pr76_heat_duties(&doc.flowsheet).is_ok()
        && supported_graph(document_id, &doc.metadata.title, &doc.flowsheet)
}

// An applied recipe may cover a proper subset after adding components.
// Validate every stored value but never fill in the missing keys.
fn supports_basis(flow: &Flowsheet) -> bool {
    match flow.property_package_id() {
        None => flow.components.is_empty(),
        Some(PACKAGE_ID) => flow
            .components
            .iter()
            .all(|(id, component)| id == &component.id && COMPONENT_IDS.contains(&id.as_str())),
        _ => false,
    }
}

fn supported_graph(document_id: &str, title: &str, flow: &Flowsheet) -> bool {
    if !record::valid_id(document_id)
        || !valid_name(title)
        || title != flow.name
        || !supports_basis(flow)
        || validate_pr76_graph(flow).is_err()
    {
        return false;
    }
    for (id, stream) in &flow.streams {
        if id != &stream.id
            || id.as_str().trim().is_empty()
            || !stream.phases.is_empty()
            || stream.bubble_dew_window.is_some()
            || !stream.temperature_k.is_finite()
            || !stream.pressure_pa.is_finite()
            || !stream.total_molar_flow_mol_s.is_finite()
            || (!stream.overall_mole_fractions.is_empty()
                && (stream.temperature_k <= 0.
                    || stream.pressure_pa <= 0.
                    || stream.total_molar_flow_mol_s <= 0.
                    || !rf_ui::pr76_feed::normalized(&stream.overall_mole_fractions)))
        {
            return false;
        }
    }
    for (id, unit) in &flow.units {
        let Ok(spec) = rf_flowsheet::validate_unit_node(unit) else {
            return false;
        };
        if id != &unit.id || id.as_str().trim().is_empty() {
            return false;
        }
        use UnitParameter::*;
        for parameter in [OutletTemperature, OutletPressure, OutletASplitFraction] {
            if let Some(value) = parameter.value(&unit.parameters)
                && check_parameter_value(spec.kind, parameter, value, None).is_err()
            {
                return false;
            }
        }
    }
    acyclic(flow)
}

// The execution graph requires complete ports. Here only streams with both
// endpoints contribute edges, including in disconnected parts of the graph.
fn acyclic(flow: &Flowsheet) -> bool {
    let mut sources = HashMap::new();
    for (index, unit) in flow.units.values().enumerate() {
        for id in unit.material_outlets().filter_map(|p| p.stream_id.as_ref()) {
            sources.insert(id, index);
        }
    }
    let mut incoming = vec![0usize; flow.units.len()];
    let mut outgoing = vec![Vec::new(); flow.units.len()];
    for (sink, unit) in flow.units.values().enumerate() {
        for port in &unit.ports {
            if port.direction == PortDirection::Inlet
                && let Some(source) = port.stream_id.as_ref().and_then(|id| sources.get(id))
            {
                outgoing[*source].push(sink);
                incoming[sink] += 1;
            }
        }
    }
    let mut ready: Vec<_> = (0..incoming.len()).filter(|&i| incoming[i] == 0).collect();
    while let Some(source) = ready.pop() {
        for &sink in &outgoing[source] {
            incoming[sink] -= 1;
            if incoming[sink] == 0 {
                ready.push(sink);
            }
        }
    }
    incoming.into_iter().all(|count| count == 0)
}
