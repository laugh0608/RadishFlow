//! The v4 PR76 capability spans both methods. Studio authoring accepts only the
//! acyclic subset. The review and legacy loaders keep their original contracts.
use super::*;
use rf_model::Flowsheet;
use rf_store::project_v4::{
    self, FlowPlanSupport, PreparedProjectV4Write, ProjectV4Read, StoredFlowPlan,
};
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::collections::HashSet;

const SUPPORT: FlowPlanSupport = FlowPlanSupport::Pr76;

/// Try editing an acyclic PR76 project using the same bytes as the review
/// loader. Keep the original read-only object for every unsupported project.
pub fn read_studio_project_for_editing(path: &Path) -> RfResult<StudioProjectOpen> {
    Ok(open_for_editing(path)?.0)
}

/// Return the fingerprint of the same bytes that populated a PR76 editor.
/// Other projects never participate in local property-package restoration.
pub fn open_for_editing(path: &Path) -> RfResult<(StudioProjectOpen, Option<String>)> {
    let opened = read_studio_project_for_review(path)?;
    let StudioProjectOpen::ReadOnly(review) = &opened else {
        return Ok((opened, None));
    };
    let StudioReadOnlyProject::V4(original) = review.as_ref() else {
        return Ok((opened, None));
    };
    let parsed = project_v4::parse_with_support(original.original_json(), SUPPORT)?;
    if let Some(app) = editable_pr76(&parsed, path)? {
        let sha256 = rf_store::sha256_hex(original.original_json().as_bytes());
        return Ok((StudioProjectOpen::Editable(Box::new(app)), Some(sha256)));
    }
    Ok((opened, None))
}

fn editable_pr76(parsed: &ProjectV4Read, path: &Path) -> RfResult<Option<AppState>> {
    let ProjectV4Read::Editable(project) = parsed else {
        return Ok(None);
    };
    if !matches!(project.steady_state_plan, StoredFlowPlan::Pr76(_))
        || !project
            .document
            .flowsheet
            .units
            .values()
            .all(|u| supported_kind(&u.kind))
    {
        return Ok(None);
    }
    let app = flow_plan::assemble_v4((**project).clone(), path, |plan| {
        let StoredFlowPlan::Pr76(plan) = plan else {
            unreachable!("guarded by the PR76 authoring check")
        };
        Ok(FlowPlanConfiguration::Pr76 {
            heat_duties_w: plan.heat_duties_w,
        })
    })?;
    Ok((flow_plan::project_with_support(&app, SUPPORT)? == *parsed).then_some(app))
}

fn supported_kind(kind: &str) -> bool {
    matches!(kind, "feed" | "heater" | "valve" | "flash_drum")
}

pub(super) fn is_active(app: &AppState) -> bool {
    matches!(
        app.workspace.flow_plan.current(),
        FlowPlanConfiguration::Pr76 { .. }
    )
}

/// Saving incomplete topology must not require an execution order or package.
/// A missing binding is valid, but an existing binding needs a real endpoint.
pub(super) fn validate_graph(flow: &Flowsheet) -> RfResult<()> {
    let mut bindings = HashSet::new();
    for unit in flow.units.values() {
        if !supported_kind(&unit.kind) {
            return Err(
                RfError::invalid_input("unsupported unit in editable PR76 project")
                    .with_related_unit_id(unit.id.clone()),
            );
        }
        for port in &unit.ports {
            if let Some(id) = &port.stream_id {
                flow.stream(id)?;
                if !bindings.insert((id, port.direction)) {
                    return Err(RfError::invalid_input("duplicate PR76 stream endpoint")
                        .with_related_stream_id(id.clone())
                        .with_related_unit_id(unit.id.clone()));
                }
            }
        }
    }
    for stream in flow.streams.values() {
        for id in stream.overall_mole_fractions.keys().chain(
            stream
                .phases
                .iter()
                .flat_map(|phase| phase.mole_fractions.keys()),
        ) {
            flow.component(id)?;
        }
    }
    Ok(())
}

pub(super) fn prepare_save(app: &AppState, path: &Path) -> RfResult<PreparedFlowPlanSave> {
    prepare_studio_flow_plan_save(app, path)?
        .ok_or_else(|| RfError::invalid_input("PR76 requires a prepared v4 project save"))
}

/// Recheck the exact target approved by the store, including Save As and
/// identity initialization. The store rechecks the fingerprint again at commit.
pub(super) fn check_target(prepared: &PreparedProjectV4Write) -> RfResult<()> {
    let Some(expected) = prepared.target_fingerprint() else {
        return Ok(());
    };
    let text = std::fs::read_to_string(prepared.path())
        .map_err(|error| RfError::invalid_input(format!("inspect PR76 save target: {error}")))?;
    if rf_store::sha256_hex(text.as_bytes()) != expected {
        return Err(
            RfError::invalid_input("PR76 save target changed during preparation")
                .with_diagnostic_code("store.project.save_target_changed"),
        );
    }
    if rf_store::project_v3::probe_version(&text)? != project_v4::VERSION {
        return Ok(());
    }
    let parsed = project_v4::parse_with_support(&text, SUPPORT)?;
    if let ProjectV4Read::Editable(target) = &parsed
        && !matches!(
            target.steady_state_plan,
            StoredFlowPlan::Pr76(_) | StoredFlowPlan::Pr76Recycle(_)
        )
    {
        return Ok(());
    }
    if editable_pr76(&parsed, prepared.path())?.is_none() {
        return Err(
            RfError::invalid_input("the existing PR76 project is read-only in Studio")
                .with_diagnostic_code("studio.project.pr76_read_only_target"),
        );
    }
    Ok(())
}
