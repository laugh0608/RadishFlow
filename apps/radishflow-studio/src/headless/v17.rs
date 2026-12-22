//! CLI v17 reads a v4 PR76 steady-state project and local PR76 v2 property package files
//! (read-only on disk) and runs acyclic or single-tear recycle PR76 flowsheets via `rf-solver`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rf_model::{MaterialStreamState, PhaseState};
use rf_property_package::{
    LoadedPr76PropertyPackage, LocalPr76Context, PackageFailureKind, PackageLoadError,
    ThermoCapability, load_pr76_property_package_files, prepare_local_pr76_context,
};
use rf_solver::UnitEnergyBalance;
use rf_solver::pr76_execution::{Pr76FlowExecutionOutcome, Pr76FlowPlan, execute_pr76_flow_plan};
use rf_solver::pr76_recycle::{
    Pr76RecycleAcceleration, Pr76RecycleOptions, Pr76RecycleResult, Pr76TearBinding, Pr76TearState,
};
use rf_store::project_v3;
use rf_store::project_v4::{
    self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan, StoredPr76Acceleration,
    StoredPr76RecyclePlan, StoredPr76TearInitialization, StoredProjectV4,
};
use rf_types::{DiagnosticPortTarget, PhaseLabel, StreamId};
use serde::Deserialize;
use serde_json::{Value, json};

use super::project_file::{check_expected, read_only, read_project_file};
use super::request::JsonObject;
use super::v3::actions::ExpectedProject;
use super::v3::protocol::*;
use super::v3::{self};

pub(super) const VERSION: u32 = 17;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum ResultScope {
    Flow,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum QueryKind {
    Plan {},
    PropertyPackage {},
    Results { scope: ResultScope },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    id: String,
    query: QueryKind,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryRequest {
    schema_version: u32,
    project: PathBuf,
    #[serde(default)]
    property_package_manifest: Option<PathBuf>,
    #[serde(default)]
    property_package_payload: Option<PathBuf>,
    queries: Vec<JsonObject<Query>>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    RunPr76Flow {},
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    id: String,
    action: Action,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecuteRequest {
    schema_version: u32,
    project: PathBuf,
    expected_project: JsonObject<ExpectedProject>,
    property_package_manifest: PathBuf,
    property_package_payload: PathBuf,
    steps: [JsonObject<Step>; 1],
    queries: Vec<JsonObject<Query>>,
}

pub(super) fn query_file(
    path: &Path,
    bytes: &[u8],
    response: &mut Response,
) -> Result<(), Failure> {
    let JsonObject(request): JsonObject<QueryRequest> =
        serde_json::from_slice(bytes).map_err(v3::invalid_request)?;
    debug_assert_eq!(request.schema_version, VERSION);
    v3::validate_ids(request.queries.iter().map(|q| q.0.id.as_str()))?;
    if request.property_package_manifest.is_some() != request.property_package_payload.is_some() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "property_package_manifest and property_package_payload must be provided together",
        ));
    }

    let base = path.parent().unwrap_or(Path::new("."));
    let (snapshot, project) = load_pr76_project(base, &request.project)?;
    response.project = Some(snapshot);

    let loaded_package = match (
        &request.property_package_manifest,
        &request.property_package_payload,
    ) {
        (Some(manifest), Some(payload)) => {
            Some(load_pr76_package(base, manifest, payload, Stage::Request)?)
        }
        _ => None,
    };

    answer_queries(
        project.as_deref(),
        loaded_package.as_ref(),
        None,
        &request.queries,
        response,
    );
    Ok(())
}

pub(super) fn execute_file(
    path: &Path,
    bytes: &[u8],
    response: &mut Response,
) -> Result<(), Failure> {
    let JsonObject(request): JsonObject<ExecuteRequest> =
        serde_json::from_slice(bytes).map_err(v3::invalid_request)?;
    debug_assert_eq!(request.schema_version, VERSION);
    let [JsonObject(step)] = &request.steps;
    v3::validate_ids(std::iter::once(step.id.as_str()))?;
    v3::validate_ids(request.queries.iter().map(|q| q.0.id.as_str()))?;

    let base = path.parent().unwrap_or(Path::new("."));
    let (snapshot, project) = load_pr76_project(base, &request.project)?;
    let expected = check_expected(&snapshot, &request.expected_project.0);
    response.project = Some(snapshot);
    expected?;
    let project = project.ok_or_else(|| read_only(Stage::Project))?;

    let loaded_package = load_pr76_package(
        base,
        &request.property_package_manifest,
        &request.property_package_payload,
        Stage::Step,
    );
    let (package_for_query, flow_result) = match loaded_package {
        Ok(loaded) => {
            let result = execute_pr76_step(step, &project, loaded.clone(), response);
            (Some(loaded), result)
        }
        Err(mut error) => {
            error.step_id = Some(step.id.clone());
            response
                .steps
                .push(json!({"id": step.id, "outcome": "failed", "error": error}));
            response.fail(error);
            (None, None)
        }
    };

    answer_queries(
        Some(&project),
        package_for_query.as_ref(),
        flow_result.as_ref(),
        &request.queries,
        response,
    );
    Ok(())
}

fn load_pr76_project(
    base: &Path,
    project_path: &Path,
) -> Result<(ProjectSnapshot, Option<Box<StoredProjectV4>>), Failure> {
    if project_path.as_os_str().is_empty() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "project path must not be empty",
        ));
    }
    let file = read_project_file(&base.join(project_path))?;
    let invalid = |error: rf_types::RfError| {
        Failure::new(Stage::Project, Code::InvalidProject, error.to_string())
    };
    let version = project_v3::probe_version(&file.contents).map_err(invalid)?;
    if version != project_v4::VERSION {
        return Err(Failure::new(
            Stage::Project,
            Code::UnsupportedCapability,
            "CLI v17 requires a project schema version 4 file",
        ));
    }
    match project_v4::parse_with_support(&file.contents, FlowPlanSupport::Pr76).map_err(invalid)? {
        ProjectV4Read::Editable(project) => Ok((
            ProjectSnapshot {
                document_id: project.document.metadata.document_id.to_string(),
                project_schema_version: version,
                flow_revision: project.document.revision,
                file_sha256: file.sha256,
                read_only: false,
                read_only_reason: None,
                equipment_task_count: Some(
                    project
                        .engineering
                        .as_ref()
                        .map_or(0, |inputs| inputs.tasks.len()),
                ),
                in_memory_required_project_schema_version: None,
                in_memory_required_capabilities: None,
            },
            Some(project),
        )),
        ProjectV4Read::ReadOnly(ro) => Ok((
            ProjectSnapshot {
                document_id: ro.metadata().document_id.to_string(),
                project_schema_version: version,
                flow_revision: ro.revision(),
                file_sha256: file.sha256,
                read_only: true,
                read_only_reason: Some(Code::UnsupportedCapability),
                equipment_task_count: None,
                in_memory_required_project_schema_version: None,
                in_memory_required_capabilities: None,
            },
            None,
        )),
    }
}

fn load_pr76_package(
    base: &Path,
    manifest: &Path,
    payload: &Path,
    stage: Stage,
) -> Result<LoadedPr76PropertyPackage, Failure> {
    if manifest.as_os_str().is_empty() || payload.as_os_str().is_empty() {
        return Err(Failure::new(
            Stage::Request,
            Code::InvalidRequest,
            "property_package_manifest and property_package_payload must not be empty",
        ));
    }
    load_pr76_property_package_files(base.join(manifest), base.join(payload), SystemTime::now())
        .map_err(|error| package_failure(stage, error))
}

fn package_failure(stage: Stage, error: PackageLoadError) -> Failure {
    let failure_kind = match error.kind {
        PackageFailureKind::Missing => "missing",
        PackageFailureKind::Expired => "expired",
        PackageFailureKind::UnsupportedSource => "unsupported_source",
        PackageFailureKind::MetadataMismatch => "metadata_mismatch",
        PackageFailureKind::IntegrityMismatch => "integrity_mismatch",
        PackageFailureKind::ResourceUnavailable => "resource_unavailable",
        PackageFailureKind::InvalidData => "invalid_data",
    };
    let mut failure = Failure::new(stage, Code::RunStartFailed, error.to_string());
    failure.status = if matches!(stage, Stage::Step) {
        Status::Failed
    } else {
        Status::Error
    };
    failure.details = Some(Box::new(json!({
        "package_id": error.package_id,
        "failure_kind": failure_kind,
        "diagnostic_code": error.kind.diagnostic_code(),
    })));
    failure
}

fn execute_pr76_step(
    step: &Step,
    project: &StoredProjectV4,
    loaded_package: LoadedPr76PropertyPackage,
    response: &mut Response,
) -> Option<Value> {
    let Action::RunPr76Flow {} = &step.action;

    let plan = match build_pr76_plan(&project.steady_state_plan) {
        Ok(plan) => plan,
        Err(mut error) => {
            error.step_id = Some(step.id.clone());
            response
                .steps
                .push(json!({"id": step.id, "outcome": "rejected", "error": error}));
            response.fail(error);
            return None;
        }
    };

    let context = match prepare_local_pr76_context(loaded_package) {
        Ok(context) => context,
        Err(error) => {
            let mut failure = package_failure(Stage::Step, error);
            failure.step_id = Some(step.id.clone());
            response
                .steps
                .push(json!({"id": step.id, "outcome": "failed", "error": failure}));
            response.fail(failure);
            return None;
        }
    };

    let model = match context.require_enthalpy_model() {
        Ok(model) => model,
        Err(core) => {
            let diagnostic = diagnostic_json(&core);
            let mut error = Failure::new(Stage::Step, Code::RunStartFailed, core.message());
            error.status = Status::Failed;
            error.step_id = Some(step.id.clone());
            error.details = Some(Box::new(json!({"diagnostic": diagnostic})));
            let result = json!({
                "status": "failed",
                "method": plan.method_version_label(),
                "property_package": package_summary(&context),
                "diagnostic": diagnostic,
            });
            response.steps.push(json!({
                "id": step.id,
                "outcome": "failed",
                "result": result,
                "error": error,
            }));
            response.fail(error);
            return Some(result);
        }
    };

    match execute_pr76_flow_plan(model, &project.document.flowsheet, &plan) {
        Ok(Pr76FlowExecutionOutcome::Acyclic(snapshot)) => {
            let result = json!({
                "status": "converged",
                "method": plan.method_version_label(),
                "property_package": package_summary(&context),
                "streams": streams_json(&snapshot.streams),
                "steps": steps_json(&snapshot.steps),
            });
            response.steps.push(json!({
                "id": step.id,
                "outcome": "completed",
                "result": result,
            }));
            Some(result)
        }
        Ok(Pr76FlowExecutionOutcome::Recycle(recycle)) => {
            let result = json!({
                "status": "converged",
                "method": plan.method_version_label(),
                "property_package": package_summary(&context),
                "streams": streams_json(&recycle.streams),
                "steps": steps_json(&recycle.final_units),
                "recycle": recycle_json(&recycle),
            });
            response.steps.push(json!({
                "id": step.id,
                "outcome": "completed",
                "result": result,
            }));
            Some(result)
        }
        Ok(Pr76FlowExecutionOutcome::Cancelled) => {
            let mut error = Failure::new(Stage::Step, Code::RunFailed, "PR76 solve was cancelled");
            error.status = Status::Failed;
            error.step_id = Some(step.id.clone());
            response
                .steps
                .push(json!({"id": step.id, "outcome": "failed", "error": error}));
            response.fail(error);
            None
        }
        Err(exec_error) => {
            let core = exec_error.error();
            let diagnostic = diagnostic_json(core);
            let mut error = Failure::new(Stage::Step, Code::RunFailed, core.message());
            error.status = Status::Failed;
            error.step_id = Some(step.id.clone());
            error.details = Some(Box::new(json!({"diagnostic": diagnostic})));
            let result = json!({
                "status": "failed",
                "method": plan.method_version_label(),
                "property_package": package_summary(&context),
                "diagnostic": diagnostic,
            });
            response.steps.push(json!({
                "id": step.id,
                "outcome": "failed",
                "result": result,
                "error": error,
            }));
            response.fail(error);
            Some(result)
        }
    }
}

fn build_pr76_plan(stored: &StoredFlowPlan) -> Result<Pr76FlowPlan, Failure> {
    match stored {
        StoredFlowPlan::Pr76(plan) => Ok(Pr76FlowPlan::acyclic(plan.heat_duties_w.clone())),
        StoredFlowPlan::Pr76Recycle(plan) => Ok(Pr76FlowPlan::recycle(recycle_options(plan))),
        _ => Err(Failure::new(
            Stage::Step,
            Code::ActionRejected,
            "CLI v17 requires a project with a saved PR76 steady-state plan",
        )),
    }
}

fn recycle_options(stored: &StoredPr76RecyclePlan) -> Pr76RecycleOptions {
    let tear = Pr76TearBinding {
        stream_id: stored.tear.stream_id.clone(),
        source: DiagnosticPortTarget::new(
            stored.tear.source.unit_id.clone(),
            stored.tear.source.port.clone(),
        ),
        sink: DiagnosticPortTarget::new(
            stored.tear.sink.unit_id.clone(),
            stored.tear.sink.port.clone(),
        ),
    };
    let mut options = Pr76RecycleOptions::new(tear);
    options.max_iteration_evaluations = stored.max_iteration_evaluations;
    options.heat_duties_w = stored.pr76.heat_duties_w.clone();
    options.acceleration = match stored.acceleration {
        StoredPr76Acceleration::DirectSubstitution => Pr76RecycleAcceleration::DirectSubstitution,
        StoredPr76Acceleration::BoundedWegstein { q_min, q_max } => {
            Pr76RecycleAcceleration::BoundedWegstein { q_min, q_max }
        }
    };
    options.initial_state = match &stored.tear.initialization {
        StoredPr76TearInitialization::ZeroFlowsAndEnthalpy => None,
        StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
            component_flows_mol_s,
            enthalpy_flow_w,
            pressure_pa,
        } => Some(Pr76TearState {
            component_flows_mol_s: component_flows_mol_s.clone(),
            enthalpy_flow_w: *enthalpy_flow_w,
            pressure_pa: *pressure_pa,
        }),
    };
    options
}

fn answer_queries(
    project: Option<&StoredProjectV4>,
    package: Option<&LoadedPr76PropertyPackage>,
    flow_result: Option<&Value>,
    queries: &[JsonObject<Query>],
    response: &mut Response,
) {
    for JsonObject(query) in queries {
        let reply = match &query.query {
            QueryKind::Plan {} => match project {
                Some(project) => Ok(plan_query_json(project)),
                None => Err(read_only(Stage::Query)),
            },
            QueryKind::PropertyPackage {} => match package {
                Some(loaded) => Ok(loaded_package_json(loaded)),
                None => Err(Failure::new(
                    Stage::Query,
                    Code::ObjectMissing,
                    "property_package query requires property_package_manifest and property_package_payload",
                )),
            },
            QueryKind::Results {
                scope: ResultScope::Flow,
            } => match flow_result {
                Some(result) => Ok(result.clone()),
                None => Ok(json!({"status": "not_run"})),
            },
        };
        match reply {
            Ok(value) => response.queries.push(QueryReply {
                id: query.id.clone(),
                value: Some(QueryValue::Owned(value)),
                error: None,
            }),
            Err(mut error) => {
                error.query_id = Some(query.id.clone());
                response.queries.push(QueryReply {
                    id: query.id.clone(),
                    value: None,
                    error: Some(error.clone()),
                });
                response.fail(error);
            }
        }
    }
}

fn plan_query_json(project: &StoredProjectV4) -> Value {
    let method = project.steady_state_plan.method();
    let capabilities: Vec<Value> = project_v4::required_capabilities(project)
        .into_iter()
        .map(|cap| json!({"id": cap.id, "version": cap.version}))
        .collect();
    let plan_details = match &project.steady_state_plan {
        StoredFlowPlan::Pr76(plan) => json!({
            "kind": "acyclic_pr76",
            "heat_duties_w": plan.heat_duties_w,
        }),
        StoredFlowPlan::Pr76Recycle(plan) => json!({
            "kind": "pr76_single_tear_recycle",
            "heat_duties_w": plan.pr76.heat_duties_w,
            "tear_stream_id": plan.tear.stream_id,
            "max_iteration_evaluations": plan.max_iteration_evaluations,
            "acceleration": plan.acceleration,
        }),
        other => json!({
            "kind": "other",
            "method_id": other.method().id,
        }),
    };
    json!({
        "method": {"id": method.id, "version": method.version},
        "required_capabilities": capabilities,
        "component_ids": project.document.flowsheet.components.keys().collect::<Vec<_>>(),
        "unit_ids": project.document.flowsheet.units.keys().collect::<Vec<_>>(),
        "stream_ids": project.document.flowsheet.streams.keys().collect::<Vec<_>>(),
        "plan": plan_details,
    })
}

fn loaded_package_json(loaded: &LoadedPr76PropertyPackage) -> Value {
    let desc = loaded.descriptor();
    let prov = loaded.provenance();
    let components: Vec<Value> = desc
        .components
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": c.name,
                "has_ideal_gas_enthalpy": c.has_ideal_gas_enthalpy,
                "ideal_gas_temperature_domain_k": c.ideal_gas_temperature_domain_k.map(|(lo, hi)| json!([lo, hi])),
            })
        })
        .collect();
    json!({
        "package_id": desc.manifest.package_id,
        "version": desc.manifest.version,
        "equation_variant": desc.equation_variant.as_str(),
        "mixing_rule": desc.mixing_rule.as_str(),
        "components": components,
        "implemented_capabilities": capabilities_json(&desc.implemented_capabilities),
        "applicability_notices": desc.applicability_notices,
        "provenance": {
            "manifest_schema_version": prov.manifest_schema_version,
            "payload_schema_version": prov.payload_schema_version,
            "payload_fingerprint": prov.payload_fingerprint,
            "canonical_payload_size_bytes": prov.canonical_payload_size_bytes,
            "thermo_implementation": prov.thermo_implementation,
            "flash_implementation": prov.flash_implementation,
        },
    })
}

fn package_summary(context: &LocalPr76Context) -> Value {
    let desc = context.descriptor();
    let prov = context.provenance();
    json!({
        "package_id": desc.manifest.package_id,
        "version": desc.manifest.version,
        "equation_variant": desc.equation_variant.as_str(),
        "mixing_rule": desc.mixing_rule.as_str(),
        "payload_fingerprint": prov.payload_fingerprint,
        "canonical_payload_size_bytes": prov.canonical_payload_size_bytes,
        "thermo_implementation": prov.thermo_implementation,
        "flash_implementation": prov.flash_implementation,
        "implemented_capabilities": capabilities_json(&desc.implemented_capabilities),
        "applicability_notices": desc.applicability_notices,
    })
}

fn capabilities_json(capabilities: &[ThermoCapability]) -> Vec<&'static str> {
    capabilities
        .iter()
        .map(|cap| match cap {
            ThermoCapability::KValues => "k_values",
            ThermoCapability::BubbleDewPressures => "bubble_dew_pressures",
            ThermoCapability::BubbleDewTemperatures => "bubble_dew_temperatures",
            ThermoCapability::TpFlash => "tp_flash",
            ThermoCapability::LiquidSensibleEnthalpy => "liquid_sensible_enthalpy",
            ThermoCapability::VaporSensibleEnthalpy => "vapor_sensible_enthalpy",
            ThermoCapability::Pr76Eos => "pr76_eos",
            ThermoCapability::CompositionDependentTpFlash => "composition_dependent_tp_flash",
            ThermoCapability::Pr76Saturation => "pr76_saturation",
            ThermoCapability::Pr76EnthalpyAndPh => "pr76_enthalpy_and_ph",
        })
        .collect()
}

fn streams_json(streams: &BTreeMap<StreamId, MaterialStreamState>) -> Value {
    let mut map = serde_json::Map::new();
    for (id, stream) in streams {
        let overall_molar_enthalpy_j_per_mol = stream
            .phases
            .iter()
            .find(|phase| phase.label == PhaseLabel::Overall)
            .and_then(|phase| phase.molar_enthalpy_j_per_mol);
        let phases: Vec<Value> = stream.phases.iter().map(phase_json).collect();
        map.insert(
            id.as_str().to_string(),
            json!({
                "name": stream.name,
                "temperature_k": stream.temperature_k,
                "pressure_pa": stream.pressure_pa,
                "total_molar_flow_mol_s": stream.total_molar_flow_mol_s,
                "overall_mole_fractions": stream.overall_mole_fractions,
                "overall_molar_enthalpy_j_per_mol": overall_molar_enthalpy_j_per_mol,
                "phases": phases,
            }),
        );
    }
    Value::Object(map)
}

fn phase_json(phase: &PhaseState) -> Value {
    json!({
        "label": phase.label.as_str(),
        "phase_fraction": phase.phase_fraction,
        "mole_fractions": phase.mole_fractions,
        "molar_enthalpy_j_per_mol": phase.molar_enthalpy_j_per_mol,
    })
}

fn steps_json(steps: &[rf_solver::UnitSolveStep]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| {
            json!({
                "index": step.index,
                "unit_id": step.unit_id,
                "unit_name": step.unit_name,
                "unit_kind": step.unit_kind,
                "energy_balance": step.energy_balance.as_ref().map(energy_balance_json),
                "summary": step.summary,
            })
        })
        .collect()
}

fn energy_balance_json(balance: &UnitEnergyBalance) -> Value {
    json!({
        "inlet_enthalpy_flow_w": balance.inlet_enthalpy_flow_w,
        "outlet_enthalpy_flow_w": balance.outlet_enthalpy_flow_w,
        "heat_duty_w": balance.heat_duty_w,
        "residual_w": balance.residual_w,
        "scaled_residual": balance.scaled_residual,
    })
}

fn recycle_json(recycle: &Pr76RecycleResult) -> Value {
    json!({
        "tear_stream_id": recycle.tear.stream_id,
        "iterations": recycle.trace.len(),
        "acceleration_steps_applied": recycle.acceleration_steps_applied,
        "overall_energy_balance": energy_balance_json(&recycle.overall_energy_balance),
        "verification": {
            "max_component_residual_mol_s": recycle.verification.residual.material.max_absolute_mol_s,
            "max_scaled_component_residual": recycle.verification.residual.material.max_scaled,
            "enthalpy_flow_residual_w": recycle.verification.residual.enthalpy_flow_residual_w,
            "scaled_enthalpy_flow_residual": recycle.verification.residual.scaled_enthalpy_flow_residual,
            "pressure_residual_pa": recycle.verification.residual.pressure_residual_pa,
            "scaled_pressure_residual": recycle.verification.residual.scaled_pressure_residual,
        },
    })
}

fn diagnostic_json(core: &rf_types::RfError) -> Value {
    json!({
        "code": core.context().diagnostic_code().unwrap_or(core.code().as_str()),
        "message": core.message(),
    })
}
