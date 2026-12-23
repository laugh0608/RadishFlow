//! Formal PR76 inputs only. Package files, fingerprints and confirmation belong to the host.
use super::FlowEditAccess;
use rf_model::Component;
use rf_property_package::{
    Pr76PropertyPackageDescriptor, PropertyPackageClassification, PropertyPackageSource,
    ThermoCapability,
};
use rf_types::{ComponentId, RfError, RfResult};
use rf_ui::{
    AppState, DocumentCommand, ProjectDepartureCheckpoint, flow_plan::FlowPlanConfiguration,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

#[derive(Debug, Clone)]
pub struct Pr76BasisEdit {
    expected: ProjectDepartureCheckpoint,
    package_id: String,
    expires_at: Option<SystemTime>,
    components: BTreeMap<ComponentId, Component>,
}

fn check_workspace(app: &AppState, access: FlowEditAccess) -> RfResult<()> {
    let ws = &app.workspace;
    if access != FlowEditAccess::Editable
        || !matches!(ws.flow_plan.current(), FlowPlanConfiguration::Pr76 { .. })
    {
        return Err(
            RfError::invalid_input("an editable acyclic PR76 project is required")
                .with_diagnostic_code("studio.pr76.not_editable"),
        );
    }
    if ws.drafts.pending_count() != 0
        || ws.canvas_interaction.pending_edit.is_some()
        || ws
            .flow_plan
            .draft()
            .is_some_and(|draft| draft.is_pending(ws.flow_plan.current()))
    {
        return Err(RfError::invalid_input(
            "finish or cancel pending Inspector, canvas and plan edits first",
        )
        .with_diagnostic_code("studio.pr76.pending_edits"));
    }
    Ok(())
}

fn check_expiry(expires: Option<SystemTime>, at: SystemTime) -> RfResult<()> {
    if expires.is_some_and(|limit| at >= limit) {
        return Err(
            RfError::invalid_input("the selected PR76 package has expired")
                .with_diagnostic_code("studio.pr76.expired"),
        );
    }
    Ok(())
}

/// Preview the exact scope of a selection against a descriptor from the validated loader.
/// An explicit zero fraction still references its component, including in a phase.
pub fn check(
    app: &AppState,
    access: FlowEditAccess,
    descriptor: &Pr76PropertyPackageDescriptor,
    selected: &BTreeSet<ComponentId>,
    at: SystemTime,
) -> RfResult<()> {
    check_workspace(app, access)?;
    let manifest = &descriptor.manifest;
    check_expiry(manifest.expires_at, at)?;
    let available: BTreeSet<_> = descriptor.components.iter().map(|c| &c.id).collect();
    if manifest.source != PropertyPackageSource::LocalBundled
        || manifest.classification != PropertyPackageClassification::Derived
        || !descriptor
            .implemented_capabilities
            .contains(&ThermoCapability::Pr76EnthalpyAndPh)
        || manifest.package_id.trim().is_empty()
        || manifest.package_id.trim() != manifest.package_id
        || available.len() != descriptor.components.len()
        || !descriptor
            .components
            .iter()
            .map(|c| &c.id)
            .eq(&manifest.component_ids)
    {
        return Err(
            RfError::invalid_input("a consistent local PR76 package is required")
                .with_diagnostic_code("studio.pr76.invalid_basis"),
        );
    }
    let mut missing: BTreeSet<_> = selected
        .iter()
        .filter(|id| !available.contains(*id))
        .collect();
    let mut affected = Vec::new();
    for stream in app.workspace.document.flowsheet.streams.values() {
        let mut invalid = false;
        for id in stream
            .overall_mole_fractions
            .keys()
            .chain(stream.phases.iter().flat_map(|p| p.mole_fractions.keys()))
        {
            if !selected.contains(id) || !available.contains(id) {
                missing.insert(id);
                invalid = true;
            }
        }
        if invalid {
            affected.push(stream.id.clone());
        }
    }
    if !missing.is_empty() {
        let ids = missing
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let streams = affected
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut error = RfError::invalid_input(format!(
            "Components unavailable or deselected [{ids}]. Affected streams [{streams}]."
        ))
        .with_diagnostic_code("studio.pr76.incompatible_components");
        for id in missing {
            error = error.with_related_component_id(id.clone());
        }
        for id in affected {
            error = error.with_related_composition_stream_id(id);
        }
        return Err(error);
    }
    Ok(())
}

impl Pr76BasisEdit {
    /// Preserve existing user labels/formulae. Newly added rows get their package names by ID.
    pub fn prepare(
        app: &AppState,
        access: FlowEditAccess,
        descriptor: &Pr76PropertyPackageDescriptor,
        selected: &BTreeSet<ComponentId>,
        at: SystemTime,
    ) -> RfResult<Self> {
        check(app, access, descriptor, selected, at)?;
        let ws = &app.workspace;
        let components = descriptor
            .components
            .iter()
            .filter(|c| selected.contains(&c.id))
            .map(|c| {
                let row = ws
                    .document
                    .flowsheet
                    .components
                    .get(&c.id)
                    .cloned()
                    .unwrap_or_else(|| Component::new(c.id.clone(), &c.name));
                (c.id.clone(), row)
            })
            .collect();
        Ok(Self {
            expected: ws.project_departure_checkpoint(),
            package_id: descriptor.manifest.package_id.clone(),
            expires_at: descriptor.manifest.expires_at,
            components,
        })
    }

    pub(crate) fn commit(
        self,
        app: &mut AppState,
        access: FlowEditAccess,
        at: SystemTime,
    ) -> RfResult<bool> {
        check_workspace(app, access)?;
        check_expiry(self.expires_at, at)?;
        if self.expected != app.workspace.project_departure_checkpoint() {
            return Err(RfError::invalid_input(
                "PR76 selection belongs to an earlier project state",
            )
            .with_diagnostic_code("studio.pr76.stale_selection"));
        }
        let flow = &app.workspace.document.flowsheet;
        if flow.property_package_id() == Some(&self.package_id)
            && flow.components == self.components
        {
            return Ok(false);
        }
        let mut next = flow.clone();
        next.set_property_package_id(Some(self.package_id.clone()))?;
        next.components = self.components;
        let command = DocumentCommand::SetPr76Basis {
            package_id: self.package_id,
            component_ids: next.components.keys().cloned().collect(),
        };
        app.commit_document_change(command, next, at)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
