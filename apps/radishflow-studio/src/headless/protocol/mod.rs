//! Strict query and execute envelopes, request-local bindings and output.
pub(super) mod actions;
pub(super) mod confirmation;
pub(super) mod dispatch;
pub(super) mod enums;
pub(super) mod errors;
pub(super) mod execute;
pub(super) mod plan;
pub(super) mod query;
pub(super) mod references;
pub(super) mod runs;
pub(super) mod strict;
pub(super) mod version;
pub(super) mod wire;

use std::{collections::BTreeSet, io::Write, path::Path};
use wire::*;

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
        [path] => dispatch::execute_file(Path::new(path), &mut response),
        _ => Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "execute requires exactly one request file",
        )),
    };
    if let Err(error) = result {
        response.fail(error);
    }
    if response.schema_version == version::SEQUENTIAL {
        return output_buffered(&response, stdout, stderr);
    }
    output(&response, stdout, stderr)
}

pub(super) fn query_cli(path: &Path, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    let mut response = Response::default();
    if let Err(error) = dispatch::query_file(path, &mut response) {
        response.fail(error);
    }
    output(&response, stdout, stderr)
}

fn output_buffered(response: &Response, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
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
fn query_basic(path: &Path, bytes: &[u8], response: &mut Response) -> Result<(), Failure> {
    let request: QueryRequest = serde_json::from_slice(bytes).map_err(invalid_request)?;
    debug_assert_eq!(request.schema_version, version::BASIC);
    validate_ids(request.queries.iter().map(|q| q.id.as_str()))?;
    if request.project.as_os_str().is_empty() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "project path must not be empty",
        ));
    }
    let (opened, snapshot) = super::project::load_project(
        &path
            .parent()
            .unwrap_or(Path::new("."))
            .join(&request.project),
    )?;
    response.project = Some(snapshot);
    query::queries(&opened, &request.queries, response);
    Ok(())
}
