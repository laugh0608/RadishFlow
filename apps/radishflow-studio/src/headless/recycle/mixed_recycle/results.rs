use super::{FlowPlanSupport, protocol};
use crate::{
    flow_plan_actions::{runtime_configuration_sha256, stored_flow_plan_with_support},
    headless::{
        flowsheet::mixed::plan::wire_blocks,
        planned::{domain, plan_diagnostic},
        protocol::plan::Initialization,
    },
    mixed_result_projection,
};
use protocol::{
    references::Executions,
    wire::{Code, Failure, Stage},
};
use rf_store::project_v4::{MIXED_RECYCLE_CAPABILITY, MIXED_RECYCLE_METHOD, StoredFlowPlan};
use rf_types::RfError;
use rf_ui::{AppState, FlowResultRecord, result_query::FlowResultView};
use serde_json::{Value, json};

pub(in crate::headless) fn plan(app: &AppState) -> Result<Value, Failure> {
    let workspace = &app.workspace;
    let configuration = workspace.flow_plan.current();
    let wire = wire(configuration)?;
    let ready = configuration.validate_for(&workspace.document.flowsheet);
    Ok(json!({
        "plan_revision": workspace.flow_plan.revision(),
        "configuration_sha256": runtime_configuration_sha256(configuration),
        "ready": ready.is_ok(),
        "not_ready": ready.as_ref().err().map(plan_diagnostic),
        "configuration": wire,
    }))
}

pub(in crate::headless) fn wire(
    configuration: &rf_ui::flow_plan::FlowPlanConfiguration,
) -> Result<Value, Failure> {
    let StoredFlowPlan::MixedRecycle(stored) =
        stored_flow_plan_with_support(configuration, FlowPlanSupport::MixedRecycle)
            .map_err(domain)?
    else {
        return Err(Failure::new(
            Stage::Query,
            Code::UnsupportedCapability,
            "v9 requires a mixed-recycle plan",
        ));
    };
    let tear = stored.tear;
    Ok(json!({
            "method": MIXED_RECYCLE_METHOD,
            "acceptance_contract_version": 1,
            "temperature_k": stored.mixed.fixed_boundary.temperature_k,
            "pressure_pa": stored.mixed.fixed_boundary.pressure_pa,
            "blocks": wire_blocks(stored.mixed.blocks)?,
            "max_iteration_evaluations": stored.max_iteration_evaluations,
            "tear": {
                "stream_id": tear.stream_id,
                "source": { "unit_id": tear.source.unit_id, "port": tear.source.port },
                "sink": { "unit_id": tear.sink.unit_id, "port": tear.sink.port },
                "initialization": Initialization::from(tear.initialization),
                "residual_scaling": { "kind": "evaluated_fresh_total" },
            },
    }))
}

pub(in crate::headless) fn flow(app: &AppState, executions: &Executions) -> Result<Value, Failure> {
    super::require_m2(app)?;
    let mut response = crate::headless::results::flow(app, executions);
    let origin = match app.workspace.flow_result() {
        FlowResultView::Current {
            snapshot: FlowResultRecord::Mixed(snapshot),
            origin,
        } => {
            let payload =
                mixed_result_projection::recycle_result(&snapshot.result).map_err(domain)?;
            let Value::Object(payload) = payload else {
                unreachable!("mixed result object")
            };
            response
                .as_object_mut()
                .expect("flow result object")
                .extend(payload);
            Some(origin)
        }
        FlowResultView::Current { .. } => {
            return Err(domain(
                RfError::invalid_input("mixed-recycle snapshot required")
                    .with_diagnostic_code("workspace.result.method_mismatch"),
            ));
        }
        FlowResultView::Failed { origin, .. } => {
            if let Some(failure) = app.workspace.mixed_failure_evidence() {
                response["diagnostic_evidence"] =
                    mixed_result_projection::recycle_failure(failure).map_err(domain)?;
            }
            Some(origin)
        }
        FlowResultView::Stale { origin, .. } => origin,
        FlowResultView::Missing { .. } => None,
    };
    if let Some(plan) = origin
        .and_then(|o| o.execution())
        .and_then(|e| e.plan.as_ref())
    {
        response["origin"]["execution"]["plan"] = json!({
            "method": plan.method,
            "acceptance_contract_version": plan.acceptance_contract_version,
            "configuration_sha256": plan.configuration_sha256,
            "capability": { "id": MIXED_RECYCLE_CAPABILITY, "version": 1 },
        });
    }
    Ok(response)
}
