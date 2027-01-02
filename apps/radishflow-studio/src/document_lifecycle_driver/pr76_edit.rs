//! The v4 PR76 capability spans both methods. Studio authoring accepts only the
//! acyclic subset. The review and legacy loaders keep their original contracts.
use super::*;
use rf_model::Flowsheet;
use rf_store::project_v4::{
    self, FlowPlanSupport, PreparedProjectV4Write, ProjectV4Read, StoredFlowPlan,
};
use rf_ui::flow_plan::{FlowPlanConfiguration, FlowPlanState};
use std::collections::HashSet;
use std::time::SystemTime;

const SUPPORT: FlowPlanSupport = FlowPlanSupport::Pr76;

/// Create the same unconfigured, unsaved PR76 workspace for both Studio shells.
pub fn blank_pr76_app(document_id: &str, title: &str, created_at: SystemTime) -> AppState {
    let mut app = AppState::new(FlowsheetDocument::new(
        Flowsheet::new(title),
        DocumentMetadata::new(document_id, title, created_at),
    ));
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: Default::default(),
    });
    app
}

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
    if let Some(mut app) = editable_pr76(&parsed, path)? {
        let sha256 = rf_store::sha256_hex(original.original_json().as_bytes());
        app.workspace.last_saved_file_sha256 = Some(sha256.clone());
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
pub(crate) fn validate_graph(flow: &Flowsheet) -> RfResult<()> {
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

fn same_project_path(current: &Path, target: &Path) -> bool {
    if current == target {
        return true;
    }
    match (current.canonicalize(), target.canonicalize()) {
        (Ok(source), Ok(destination)) => source == destination,
        // The original may have disappeared. Compare the parent directories
        // so an alternate spelling cannot silently recreate the missing file.
        _ if current.file_name() == target.file_name() => {
            let parent = |path: &Path| {
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."))
                    .canonicalize()
                    .ok()
            };
            parent(current)
                .zip(parent(target))
                .is_some_and(|(a, b)| a == b)
        }
        _ => false,
    }
}

/// Compare the store's snapshot to the bytes we opened or last wrote. A later
/// change between preparation and commit is checked separately by the store.
pub(super) fn check_target(app: &AppState, prepared: &PreparedProjectV4Write) -> RfResult<()> {
    let workspace = &app.workspace;
    if let Some(current) = workspace.document_path.as_deref()
        && same_project_path(current, prepared.path())
        && (prepared.target_fingerprint().is_none()
            || prepared.target_fingerprint() != workspace.last_saved_file_sha256.as_deref())
    {
        return Err(RfError::invalid_input(
            "PR76 project changed or was removed since opening or saving",
        )
        .with_diagnostic_code("store.project.save_target_changed"));
    }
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
