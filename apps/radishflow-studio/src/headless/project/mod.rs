//! Read a single file snapshot with the plan and identity support of the caller.
pub(super) mod file;
pub(super) mod variables;

use crate::document_lifecycle_driver::{StudioProjectOpen, parse_studio_project_with_support};
use crate::headless::protocol::{version, wire::*};
use rf_store::project_v4::{FlowPlanSupport, ObjectIdentitySupport};
use std::path::Path;

pub(super) fn load_project(path: &Path) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    load_project_version(path, version::BASIC)
}
pub(super) fn load_project_version(
    path: &Path,
    protocol_version: u32,
) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    let plan_support = match protocol_version {
        version::BASIC | version::SEQUENTIAL => FlowPlanSupport::Sequential,
        version::SIMULTANEOUS => FlowPlanSupport::Simultaneous,
        version::EQUATION => FlowPlanSupport::EquationOriented,
        version::PRODUCT_COMPOSITION => FlowPlanSupport::ProductComposition,
        version::SINGLE_PHASE => FlowPlanSupport::SinglePhase,
        version::SINGLE_PHASE_RECYCLE | version::BALANCE_DIAGNOSTICS => {
            FlowPlanSupport::SinglePhaseRecycle
        }
        _ => FlowPlanSupport::Mixed,
    };
    load_project_with_support(
        path,
        protocol_version.min(rf_store::project_v4::VERSION),
        plan_support,
        if protocol_version >= version::SINGLE_PHASE {
            ObjectIdentitySupport::Supported
        } else {
            ObjectIdentitySupport::Unavailable
        },
    )
}

pub(super) fn load_stable_query_project(
    path: &Path,
) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    load_project_with_support(
        path,
        rf_store::project_v4::VERSION,
        FlowPlanSupport::Mixed,
        ObjectIdentitySupport::Supported,
    )
}

pub(super) fn load_project_with_support(
    path: &Path,
    supported_project_version: u32,
    plan_support: FlowPlanSupport,
    identity_support: ObjectIdentitySupport,
) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    let file = file::read_project_file(path)?;
    if rf_store::project_v3::probe_version(&file.contents)
        .map_err(|e| Failure::new(Stage::Project, Code::InvalidProject, e.to_string()))?
        > supported_project_version
    {
        return Err(Failure::new(
            Stage::Project,
            Code::UnsupportedCapability,
            "project schema version is not supported by this CLI protocol",
        ));
    }
    let opened =
        parse_studio_project_with_support(&file.contents, path, plan_support, identity_support)
            .map_err(|e| Failure::new(Stage::Project, Code::InvalidProject, e.to_string()))?;
    let (document_id, flow_revision, project_schema_version, count, read_only) = match &opened {
        StudioProjectOpen::Editable(app) => (
            app.workspace.document.metadata.document_id.to_string(),
            app.workspace.document.revision,
            app.workspace
                .project_presentation
                .source_file_version()
                .expect("loaded project version"),
            Some(app.workspace.engineering.inputs().tasks.len()),
            false,
        ),
        StudioProjectOpen::ReadOnly(project) => (
            project.metadata().document_id.to_string(),
            project.revision(),
            project.schema_version(),
            project.task_count(),
            true,
        ),
    };
    Ok((
        opened,
        ProjectSnapshot {
            document_id,
            project_schema_version,
            flow_revision,
            file_sha256: file.sha256,
            read_only,
            read_only_reason: read_only.then_some(Code::UnsupportedCapability),
            equipment_task_count: count,
            in_memory_required_project_schema_version: None,
            in_memory_required_capabilities: None,
        },
    ))
}
