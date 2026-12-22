//! Version 3 local automation. This module owns wire DTOs and request-local
//! bindings, never independent domain state, solver policy or disk mutation.
pub(super) mod actions;
pub(super) mod adoption;
pub(super) mod confirmation;
pub(super) mod enums;
pub(super) mod equipment;
pub(super) mod errors;
pub(super) mod execute;
pub(super) mod flow;
pub(super) mod inputs;
pub(super) mod issues;
pub(super) mod material;
pub(super) mod protocol;
pub(super) mod query;
pub(super) mod records;
pub(super) mod references;
pub(super) mod results;
pub(super) mod runs;
pub(super) mod strict;
#[cfg(test)]
use crate::document_lifecycle_driver::parse_studio_project;
use crate::document_lifecycle_driver::{StudioProjectOpen, parse_studio_project_with_support};
use protocol::*;
use rf_store::project_v4::{FlowPlanSupport, ObjectIdentitySupport};
use std::{collections::BTreeSet, io::Write, path::Path};

pub(super) fn query_args(
    args: &[std::ffi::OsString],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    if let [path] = args {
        return query_cli(Path::new(path), stdout, stderr);
    }
    let mut response = Response::default();
    response.fail(Failure::new(
        Stage::Request,
        Code::InvalidRequest,
        "query requires exactly one request file",
    ));
    output(&response, stdout, stderr)
}

pub(super) fn execute_args(
    args: &[std::ffi::OsString],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let mut response = Response::default();
    let result = match args {
        [path] => execute::file(Path::new(path), &mut response),
        _ => Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "execute requires exactly one request file",
        )),
    };
    if let Err(error) = result {
        response.fail(error);
    }
    if response.schema_version == 4 {
        return output_v4_execute(&response, stdout, stderr);
    }
    output(&response, stdout, stderr)
}

pub(super) fn query_cli(path: &Path, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    let mut response = Response::default();
    if let Err(error) = query_file(path, &mut response) {
        response.fail(error);
    }
    output(&response, stdout, stderr)
}

fn output_v4_execute(response: &Response, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    // Shared results still appear in full for each query. Keep only a bounded
    // output buffer while encoding the single, final response.
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, stdout);
    let code = match serde_json::to_writer_pretty(&mut writer, response) {
        Ok(()) => finish_output(response.status, b"\n", &mut writer, stderr),
        Err(error) if error.is_io() => super::output_error(stderr, error.into()),
        Err(error) => serialization_error(stderr, error),
    };
    // Dropping a BufWriter with pending bytes could retry a failed write.
    let _ = writer.into_parts();
    code
}

pub(super) fn output(response: &Response, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    match serde_json::to_vec_pretty(response) {
        Ok(mut bytes) => {
            bytes.push(b'\n');
            finish_output(response.status, &bytes, stdout, stderr)
        }
        Err(error) => serialization_error(stderr, error),
    }
}

fn finish_output(
    status: Status,
    bytes: &[u8],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    match stdout.write_all(bytes).and_then(|_| stdout.flush()) {
        Ok(()) => status.exit_code(),
        Err(error) => super::output_error(stderr, error),
    }
}

fn serialization_error(stderr: &mut impl Write, error: serde_json::Error) -> i32 {
    let _ = writeln!(stderr, "headless v3 serialization failed: {error}");
    5
}

fn read_request(path: &Path) -> Result<(u32, Vec<u8>), Failure> {
    let bytes = std::fs::read(path)
        .map_err(|e| Failure::new(Stage::Request, Code::InvalidRequest, e.to_string()))?;
    strict::validate(&bytes).map_err(invalid_request)?;
    #[derive(serde::Deserialize)]
    struct Version {
        schema_version: u32,
    }
    let version: Version = serde_json::from_slice(&bytes).map_err(invalid_request)?;
    Ok((version.schema_version, bytes))
}
pub(super) fn invalid_request(error: serde_json::Error) -> Failure {
    Failure::new(Stage::Request, Code::InvalidRequest, error.to_string())
}
pub(super) fn validate_ids<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), Failure> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.trim().is_empty() || !seen.insert(id) {
            return Err(Failure::new(
                Stage::Request,
                Code::InvalidRequest,
                "ids must be nonblank and unique within steps/queries",
            ));
        }
    }
    Ok(())
}
fn load_project(path: &Path) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    load_project_version(path, 3)
}
pub(super) fn load_project_version(
    path: &Path,
    protocol_version: u32,
) -> Result<(StudioProjectOpen, ProjectSnapshot), Failure> {
    let plan_support = match protocol_version {
        3 | 4 => FlowPlanSupport::Sequential,
        5 => FlowPlanSupport::Simultaneous,
        6 => FlowPlanSupport::EquationOriented,
        super::v10::VERSION => FlowPlanSupport::ProductComposition,
        super::v11::VERSION => FlowPlanSupport::SinglePhase,
        super::v12::VERSION | super::v16::VERSION => FlowPlanSupport::SinglePhaseRecycle,
        _ => FlowPlanSupport::Mixed,
    };
    load_project_with_support(
        path,
        protocol_version.min(rf_store::project_v4::VERSION),
        plan_support,
        if protocol_version >= super::v11::VERSION {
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
    let file = super::project_file::read_project_file(path)?;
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
fn query_file(path: &Path, response: &mut Response) -> Result<(), Failure> {
    let (version, bytes) = read_request(path)?;
    if !matches!(version, 3..=super::v17::VERSION) {
        return Err(Failure::new(
            Stage::Request,
            Code::UnsupportedVersion,
            "query requires schema_version 3 through 17",
        ));
    }
    response.schema_version = version;
    match version {
        3 => query_v3(path, &bytes, response),
        4 => super::v4::query_file::<super::v4::protocol::Plan>(path, &bytes, response),
        5 => super::planned::query_file::<super::v5::Plan>(path, &bytes, response),
        6 => super::planned::query_file::<super::v6::Plan>(path, &bytes, response),
        7 => super::planned::query_file::<super::v7::Plan>(path, &bytes, response),
        super::v8::VERSION => super::v8::query_file(path, &bytes, response),
        super::v9::VERSION => super::v9::query_file(path, &bytes, response),
        super::v10::VERSION => {
            super::planned::query_file::<super::v10::Plan>(path, &bytes, response)
        }
        super::v11::VERSION => {
            super::planned::query_file::<super::v11::Plan>(path, &bytes, response)
        }
        super::v12::VERSION => {
            super::planned::query_file::<super::v12::Plan>(path, &bytes, response)
        }
        super::v13::VERSION => super::v13::query_file(path, &bytes, response),
        super::v14::VERSION => super::v14::query_file(path, &bytes, response),
        super::v15::VERSION => super::v15::query_file(path, &bytes, response),
        super::v16::VERSION => {
            super::planned::query_file::<super::v16::Plan>(path, &bytes, response)
        }
        super::v17::VERSION => super::v17::query_file(path, &bytes, response),
        _ => unreachable!("validated query version"),
    }
}

fn query_v3(path: &Path, bytes: &[u8], response: &mut Response) -> Result<(), Failure> {
    let request: QueryRequest = serde_json::from_slice(bytes).map_err(invalid_request)?;
    debug_assert_eq!(request.schema_version, 3);
    validate_ids(request.queries.iter().map(|q| q.id.as_str()))?;
    if request.project.as_os_str().is_empty() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "project path must not be empty",
        ));
    }
    let (opened, snapshot) = load_project(
        &path
            .parent()
            .unwrap_or(Path::new("."))
            .join(&request.project),
    )?;
    response.project = Some(snapshot);
    query::queries(&opened, &request.queries, response);
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
