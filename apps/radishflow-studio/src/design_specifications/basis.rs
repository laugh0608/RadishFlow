use super::{DesignTask, Field, Host, Issue, Reason, model};
use crate::{
    FlowResultGuard, builtin_property_package_data,
    flow_plan_actions::runtime_configuration_sha256,
    solver_bridge::execution::package_evidence,
    workspace_run_owner::{RunAuthorization, RunAuthorizationRefusal},
};
use rf_property_package::{
    ComponentDataKind, LocalThermoContext, PackageProvenance, PropertyPackageDescriptor,
    ThermoCapability,
};
use rf_ui::{AppState, flow_plan::FlowPlanConfiguration, result_query::FlowResultView};
use std::{sync::Arc, time::SystemTime};

/// Capture once per verified binding. Rebinding identical bytes still creates a new identity.
/// The host remains responsible for loading the actual package again before a trial.
#[derive(Debug)]
pub struct DesignBasis {
    pub(super) generation: Arc<()>,
    descriptor: PropertyPackageDescriptor,
    provenance: PackageProvenance,
}

impl DesignBasis {
    pub fn from_context(context: &LocalThermoContext) -> Self {
        Self {
            generation: Arc::new(()),
            descriptor: context.descriptor().clone(),
            provenance: context.provenance().clone(),
        }
    }

    pub fn descriptor(&self) -> &PropertyPackageDescriptor {
        &self.descriptor
    }
    pub fn provenance(&self) -> &PackageProvenance {
        &self.provenance
    }

    pub(super) fn validate(&self, app: &AppState, now: SystemTime) -> Result<(), Issue> {
        let flow = &app.workspace.document.flowsheet;
        let d = &self.descriptor;
        let expected = builtin_property_package_data::descriptor();
        if flow.property_package_id().is_none() {
            return Err(Issue::new(Field::Package, Reason::MissingPackage));
        }
        if d.manifest.expires_at.is_some_and(|expiry| now >= expiry) {
            return Err(Issue::new(Field::Package, Reason::Expired));
        }
        if flow.property_package_id() != Some(d.manifest.package_id.as_str())
            || d.manifest.package_id != expected.manifest.package_id
            || d.method != expected.method
            || !d
                .implemented_capabilities
                .contains(&ThermoCapability::TpFlash)
            || d.components.len() != 2
            || flow.components.len() != 2
            || ["methane", "ethane"].iter().any(|id| {
                !d.components.iter().any(|c| {
                    c.id.as_str() == *id && !c.missing_data.contains(&ComponentDataKind::Antoine)
                }) || !flow.components.keys().any(|c| c.as_str() == *id)
            })
        {
            return Err(Issue::new(Field::Package, Reason::IncompatiblePackage));
        }
        crate::workspace_run_command::validate_package_manifest(app, &d.manifest.package_id)
            .map_err(|e| Issue::new(Field::Authorization, Reason::AccessDenied).caused_by(e))
    }

    pub(super) fn authorize(
        &self,
        app: &AppState,
        now: SystemTime,
    ) -> Result<RunAuthorization, Issue> {
        RunAuthorization::capture(app, &self.descriptor.manifest.package_id, now)
            .map_err(authorization_issue)
    }
}

pub(super) fn authorization_issue(refusal: RunAuthorizationRefusal) -> Issue {
    Issue::new(
        Field::Authorization,
        match refusal {
            RunAuthorizationRefusal::Expired => Reason::Expired,
            RunAuthorizationRefusal::Changed => Reason::AccessDenied,
        },
    )
}

impl DesignTask {
    /// Only offer the shortcut for a matching positive-flow product. Actual
    /// package provenance and authorization are checked again on import.
    pub fn can_import(app: &AppState) -> bool {
        let w = &app.workspace;
        let plan = w.flow_plan.current();
        let forward = match plan {
            FlowPlanConfiguration::Simultaneous(_) => true,
            FlowPlanConfiguration::EquationOriented(o) => {
                o.target.is_none() && o.released.is_none()
            }
            _ => false,
        };
        forward
            && matches!(w.flow_result(), FlowResultView::Current { snapshot, origin }
            if origin.execution().is_some() && snapshot.matches_plan(plan)
                && product_reading(app, snapshot, &super::ProductReference::product_b_methane()).is_ok())
    }

    /// Return the observed value separately. It is never assigned to the target.
    pub fn from_forward_result(host: Host<'_>) -> Result<(Self, f64), Issue> {
        let mut task = Self::new(host.app);
        let basis = host.eligible(&task)?;
        basis.authorize(host.app, host.now)?;
        let (guard, value) = task.forward_reading(host.app, basis)?;
        task.forward = Some(guard);
        Ok((task, value))
    }

    pub(super) fn forward_reading(
        &self,
        app: &AppState,
        basis: &DesignBasis,
    ) -> Result<(FlowResultGuard, f64), Issue> {
        let (guard, snapshot) = forward_snapshot(app, basis)?;
        if self.forward.as_ref().is_some_and(|old| old != &guard) {
            return Err(Issue::new(
                Field::ForwardResult,
                Reason::NoCurrentForwardResult,
            ));
        }
        let (_, value) = product_reading(app, snapshot, &self.settings().product)?;
        Ok((guard, value))
    }
}

pub(super) fn forward_snapshot<'a>(
    app: &'a AppState,
    basis: &DesignBasis,
) -> Result<(FlowResultGuard, &'a rf_ui::FlowResultRecord), Issue> {
    let missing = || Issue::new(Field::ForwardResult, Reason::NoCurrentForwardResult);
    let w = &app.workspace;
    let plan = w.flow_plan.current();
    match plan {
        FlowPlanConfiguration::Simultaneous(_) => {}
        FlowPlanConfiguration::EquationOriented(o)
            if o.released.is_none() && o.target.is_none() => {}
        _ => return Err(missing()),
    }
    let FlowResultView::Current { snapshot, origin } = w.flow_result() else {
        return Err(missing());
    };
    let guard = FlowResultGuard::from_snapshot(snapshot).ok_or_else(missing)?;
    let execution = origin.execution().ok_or_else(missing)?;
    if !snapshot.matches_plan(plan)
        || !guard.is_current(w)
        || execution
            .plan
            .as_ref()
            .is_none_or(|p| p.configuration_sha256 != runtime_configuration_sha256(plan))
    {
        return Err(missing());
    }
    if execution.package.as_ref() != Some(&package_evidence(&basis.descriptor, &basis.provenance)) {
        return Err(Issue::new(Field::Package, Reason::Changed));
    }
    Ok((guard, snapshot))
}

pub(super) fn product_reading(
    app: &AppState,
    snapshot: &rf_ui::FlowResultRecord,
    reference: &super::ProductReference,
) -> Result<(f64, f64), Issue> {
    let missing = || Issue::new(Field::ForwardResult, Reason::NoCurrentForwardResult);
    let w = &app.workspace;
    model::check_product(&w.document.flowsheet, reference)?;
    let stream = snapshot
        .unit_result(&reference.producer.unit)
        .and_then(|u| {
            u.produced_streams
                .iter()
                .find(|s| s.stream_id == reference.producer.stream)
        })
        .ok_or_else(missing)?;
    if !stream.total_molar_flow_mol_s.is_finite() || stream.total_molar_flow_mol_s <= 0.0 {
        return Err(Issue::new(Field::Product, Reason::UndefinedComposition));
    }
    let value = stream
        .overall_mole_fractions
        .iter()
        .find(|(id, _)| id == reference.component.as_str())
        .map(|(_, x)| *x)
        .filter(|x| (0.0..=1.0).contains(x))
        .ok_or_else(missing)?;
    Ok((stream.total_molar_flow_mol_s, value))
}
