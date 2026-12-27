//! Read saved project variables by the same stable reference Studio copies.

use crate::StudioProjectOpen;
use crate::headless::protocol::{
    self,
    wire::{Code, Failure, Response, Stage},
};
use rf_ui::variable_browser::{
    StableVariableReads, StableVariableReference, VariableReferenceError,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryRequest {
    schema_version: u32,
    project: PathBuf,
    queries: Vec<Query>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    id: String,
    query: QueryKind,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum QueryKind {
    StableVariable { reference: String },
}

pub(in crate::headless) fn query_file(
    path: &Path,
    bytes: &[u8],
    response: &mut Response,
) -> Result<(), Failure> {
    let request: QueryRequest = serde_json::from_slice(bytes).map_err(protocol::invalid_request)?;
    debug_assert_eq!(request.schema_version, protocol::version::VARIABLES);
    protocol::validate_ids(request.queries.iter().map(|query| query.id.as_str()))?;
    if request.project.as_os_str().is_empty() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "project path must not be empty",
        ));
    }

    let project_path = path
        .parent()
        .unwrap_or(Path::new("."))
        .join(request.project);
    let (opened, snapshot) = super::load_stable_query_project(&project_path)?;
    response.project = Some(snapshot);
    let mut reads = match &opened {
        StudioProjectOpen::Editable(app) => Some(StableVariableReads::new(&app.workspace)),
        StudioProjectOpen::ReadOnly(_) => None,
    };
    for query in request.queries {
        let QueryKind::StableVariable { reference } = query.query;
        protocol::query::push_reply(
            &query.id,
            read_variable(reads.as_mut(), &reference),
            response,
        );
    }
    Ok(())
}

fn read_variable(
    reads: Option<&mut StableVariableReads<'_>>,
    reference: &str,
) -> Result<Value, Failure> {
    let Some(reads) = reads else {
        return Err(Failure::new(
            Stage::Query,
            Code::UnsupportedCapability,
            "unsupported capability protects the whole project",
        ));
    };
    let reference: StableVariableReference = reference.parse().map_err(reference_error)?;
    let mut field = reads.read(&reference).map_err(reference_error)?.clone();
    field.write_via = None;
    let mut value = protocol::query::flow_field(field);
    value["reference"] = json!(reference.to_string());
    Ok(value)
}

fn reference_error(error: VariableReferenceError) -> Failure {
    use VariableReferenceError::*;
    let (code, message) = match error {
        Malformed => (
            Code::InvalidVariableReference,
            "invalid stable variable reference",
        ),
        UnsupportedVersion => (
            Code::UnsupportedReferenceVersion,
            "unsupported stable variable reference version",
        ),
        UnsupportedField => (
            Code::UnsupportedField,
            "field or section is outside the stable reference vocabulary",
        ),
        DifferentDocument => (
            Code::DifferentDocument,
            "stable reference belongs to a different document",
        ),
        IdentitiesUnavailable | ObjectNotSaved => (
            Code::ObjectIdentitiesUnavailable,
            "saved object identities are unavailable",
        ),
        ObjectMissing => (Code::ObjectMissing, "referenced object does not exist"),
        ObjectRecreated => (Code::ObjectRecreated, "object creation identity differs"),
        FieldMissing => (
            Code::FieldMissing,
            "referenced field does not exist on this object",
        ),
    };
    Failure::new(Stage::Query, code, message)
}
