//! Shared plan execution. Ordering, base actions, domain impact review and
//! resource authorization remain shared with existing automation consumers.

use super::{
    flowsheet::{edit, equation},
    project,
    protocol::{self, plan::*, version},
    results,
};
use crate::{
    StudioProjectOpen,
    flow_actions::{FlowAction, FlowEditAccess},
    modeling_actions::{MaterialConnectionTarget, MaterialPortTarget},
};
use protocol::{
    confirmation::Aliases,
    references::{Bindings, Executions},
    wire::{
        Code, Failure, FlowReceipt, Output, QueryReply, QueryValue, Response, Scope, Stage, Status,
    },
};
use rf_ui::{
    AppState,
    flow_plan::{FlowPlanCommand, FlowPlanEditContext},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
pub(super) fn invalid(message: impl Into<String>) -> Failure {
    Failure::new(Stage::Request, Code::InvalidRequest, message)
}
pub(super) fn domain(error: rf_types::RfError) -> Failure {
    protocol::errors::blocked(
        json!({"code":error.context().diagnostic_code()}),
        error.to_string(),
    )
}
fn project_path(base: &Path, path: &Path) -> Result<std::path::PathBuf, Failure> {
    if path.as_os_str().is_empty() {
        Err(invalid("project path must not be empty"))
    } else {
        Ok(base.parent().unwrap_or(Path::new(".")).join(path))
    }
}
pub(super) fn query_file<P: PlanProtocol>(
    path: &Path,
    bytes: &[u8],
    response: &mut Response,
) -> Result<(), Failure> {
    let request: QueryRequest = serde_json::from_slice(bytes).map_err(protocol::invalid_request)?;
    debug_assert_eq!(request.schema_version, P::VERSION);
    protocol::validate_ids(request.queries.iter().map(|q| q.id.as_str()))?;
    let (opened, snapshot) =
        project::load_project_version(&project_path(path, &request.project)?, P::VERSION)?;
    response.project = Some(snapshot);
    let refs = Bindings::default();
    let executions = Executions::default();
    queries::<P>(&opened, &request.queries, &[], &refs, &executions, response);
    if let StudioProjectOpen::Editable(app) = &opened {
        required_version::<P>(app, response)?;
    }
    Ok(())
}
pub(super) fn execute_file<P: PlanProtocol>(
    path: &Path,
    bytes: &[u8],
    response: &mut Response,
) -> Result<(), Failure> {
    let request: ExecuteRequest<P> =
        serde_json::from_slice(bytes).map_err(protocol::invalid_request)?;
    debug_assert_eq!(request.schema_version, P::VERSION);
    protocol::validate_ids(request.steps.iter().map(|s| s.id.as_str()))?;
    protocol::validate_ids(request.queries.iter().map(|q| q.id.as_str()))?;
    // Validate the exact same resource vocabulary before reading any project or cache.
    let validation = protocol::actions::ExecuteRequest {
        schema_version: version::BASIC,
        project: request.project.clone(),
        expected_project: request.expected_project.clone(),
        flow_resources: request.flow_resources.clone(),
        queries: Vec::new(),
        steps: request
            .steps
            .iter()
            .filter_map(|s| match &s.action {
                Action::New(NewAction::RunFlow {
                    expected_revision, ..
                }) => Some(protocol::actions::Step {
                    id: s.id.clone(),
                    action: protocol::actions::Action::RunFlow {
                        expected_revision: expected_revision.clone(),
                    },
                    confirmation: s.confirmation.clone(),
                }),
                _ => None,
            })
            .collect(),
    };
    if P::VERSION < version::SINGLE_PHASE || validation.flow_resources.is_some() {
        protocol::runs::validate_resources(&validation)?;
    }
    let (opened, snapshot) =
        project::load_project_version(&project_path(path, &request.project)?, P::VERSION)?;
    let file_hash = snapshot.file_sha256.clone();
    let matches_id = request.expected_project.document_id == snapshot.document_id;
    let matches_hash = request.expected_project.file_sha256 == snapshot.file_sha256;
    response.project = Some(snapshot);
    if !matches_id {
        return Err(Failure::new(
            Stage::Project,
            Code::DifferentDocument,
            "document id differs",
        ));
    }
    if !matches_hash {
        return Err(Failure::new(
            Stage::Project,
            Code::ProjectConflict,
            "project file snapshot differs",
        ));
    }
    let StudioProjectOpen::Editable(mut app) = opened else {
        let mut e = Failure::new(
            Stage::Project,
            Code::ReadOnlyProject,
            "unsupported capability protects the whole project",
        );
        e.status = Status::Blocked;
        return Err(e);
    };
    let mut refs = Bindings::default();
    let mut executions = Executions::default();
    let mut aliases = Aliases::default();
    let mut plans = BTreeMap::new();
    super::engine::steps(
        &mut app,
        &request.steps,
        response,
        &mut refs,
        |app, refs, index, step| match &step.action {
            Action::New(action) => new_action(
                app,
                step,
                action,
                refs,
                &mut executions,
                &mut plans,
                request.flow_resources.as_ref(),
                path,
            ),
            Action::Legacy(action) => {
                let legacy = protocol::actions::Step {
                    id: step.id.clone(),
                    action: action.clone(),
                    confirmation: step.confirmation.clone(),
                };
                if protocol::runs::is_run(action) {
                    no_confirmation(step)?;
                    if P::VERSION >= version::SINGLE_PHASE
                        && matches!(action, protocol::actions::Action::RunFlow { .. })
                    {
                        return Err(invalid("run_flow requires expected_plan_revision"));
                    }
                    protocol::runs::execute(
                        app,
                        &legacy,
                        refs,
                        &mut executions,
                        request.flow_resources.as_ref(),
                        path.parent().unwrap_or(Path::new(".")),
                    )
                    .map(|r| (r.receipt, r.error))
                } else {
                    let prefix: Vec<_> = request.steps[..=index]
                        .iter()
                        .map(|s| json!({"id":s.id,"action":s.action}))
                        .collect();
                    let mut review = json!({"steps":prefix,"flow_plan":P::wire(app.workspace.flow_plan.current())?,"in_memory_required_project_schema_version":crate::project_save_version(app)});
                    if P::VERSION >= version::SIMULTANEOUS {
                        review["in_memory_required_capabilities"] = required_capabilities(app)?;
                    }
                    protocol::execute::step_action_review(
                        app,
                        &legacy,
                        refs,
                        &mut aliases,
                        &file_hash,
                        &[],
                        request.flow_resources.as_ref(),
                        Some((P::VERSION, &review)),
                    )
                    .map(|r| (r, None))
                }
            }
        },
    );
    required_version::<P>(&app, response)?;
    queries::<P>(
        &StudioProjectOpen::Editable(app),
        &request.queries,
        &request.steps,
        &refs,
        &executions,
        response,
    );
    Ok(())
}
fn required_version<P: PlanProtocol>(
    app: &AppState,
    response: &mut Response,
) -> Result<(), Failure> {
    if let Some(project) = &mut response.project {
        project.in_memory_required_project_schema_version = Some(crate::project_save_version(app));
        if P::VERSION >= version::SIMULTANEOUS {
            project.in_memory_required_capabilities = Some(required_capabilities(app)?);
        }
    }
    Ok(())
}
fn no_confirmation<P>(step: &Step<P>) -> Result<(), Failure> {
    if step.confirmation.is_some() {
        Err(invalid("confirmation is not applicable to this action"))
    } else {
        Ok(())
    }
}
fn plan_revision(
    reference: &PlanRevision,
    actual: u64,
    plans: &BTreeMap<String, u64>,
) -> Result<(), Failure> {
    let expected = match reference {
        PlanRevision::Number(n) => *n,
        PlanRevision::Step { step, .. } => *plans.get(step).ok_or_else(|| {
            Failure::new(
                Stage::Step,
                Code::UnknownReference,
                "step has no successful plan output",
            )
        })?,
    };
    if expected != actual {
        let mut e = Failure::new(Stage::Step, Code::RecordConflict, "plan revision differs");
        e.details = Some(Box::new(
            json!({"owner":"plan","expected":expected,"actual":actual}),
        ));
        Err(e)
    } else {
        Ok(())
    }
}
#[allow(clippy::too_many_arguments)]
fn new_action<P: PlanProtocol>(
    app: &mut AppState,
    step: &Step<P>,
    action: &NewAction<P>,
    refs: &mut Bindings,
    executions: &mut Executions,
    plans: &mut BTreeMap<String, u64>,
    resources: Option<&protocol::actions::FlowResources>,
    path: &Path,
) -> Result<(Value, Option<Failure>), Failure> {
    no_confirmation(step)?;
    let (expected, action) = match action {
        NewAction::AdoptEoSplitFraction {
            expected_revision,
            expected_plan_revision,
            execution,
            target,
        } => {
            plan_revision(
                expected_plan_revision,
                app.workspace.flow_plan.revision(),
                plans,
            )?;
            return equation::adoption::execute(
                app,
                refs,
                executions,
                &step.id,
                expected_revision,
                execution,
                target,
            )
            .map(|v| (v, None));
        }
        NewAction::ConfigureFlowPlan {
            expected_plan_revision,
            plan: config,
        } => {
            plan_revision(
                expected_plan_revision,
                app.workspace.flow_plan.revision(),
                plans,
            )?;
            let configuration = P::configuration(config, refs)?;
            let context = FlowPlanEditContext::capture(&app.workspace);
            let receipt = crate::flow_plan_actions::execute_flow_plan_action(
                app,
                FlowEditAccess::Editable,
                &context,
                FlowPlanCommand::Apply(configuration),
            )
            .map_err(domain)?;
            plans.insert(step.id.clone(), receipt.revision);
            return Ok((
                json!({"outcome":if receipt.changed {"committed"} else {"unchanged"},"before_plan_revision":receipt.before_revision,"plan_revision":receipt.revision,"outputs":{"plan":{"revision":receipt.revision}},"plan":P::query(app)?}),
                None,
            ));
        }
        NewAction::RunFlow {
            expected_revision,
            expected_plan_revision,
        } => {
            plan_revision(
                expected_plan_revision,
                app.workspace.flow_plan.revision(),
                plans,
            )?;
            let model = app.workspace.flow_plan.current().project_model_method();
            match (model, resources) {
                (Some(_), Some(_)) => {
                    return Err(invalid(
                        "single-vapor runs use saved project properties; omit flow_resources",
                    ));
                }
                (None, None) => {
                    return Err(invalid("flow_resources is required for this run plan"));
                }
                _ => {}
            }
            let doc = &app.workspace.document;
            refs.revision(
                expected_revision,
                Output::Document,
                doc.metadata.document_id.as_str(),
                doc.revision,
            )?;
            // The selected protocol builds the result below. Avoid projecting a v3 result first.
            let mut run = if let Some(resources) = resources {
                protocol::runs::execute_flow(
                    app,
                    &step.id,
                    executions,
                    resources,
                    path.parent().unwrap_or(Path::new(".")),
                )
            } else {
                let reply = crate::StudioAppFacade::new().run_workspace_project_model(app);
                let (mut receipt, error) = protocol::runs::reply_value(reply, &step.id, executions);
                receipt["diagnostic"] = app
                    .workspace
                    .flow_result()
                    .diagnostic()
                    .map(results::flow_diagnostic)
                    .unwrap_or(Value::Null);
                protocol::runs::RunStep { receipt, error }
            };
            run.receipt["plan_revision"] = json!(app.workspace.flow_plan.revision());
            run.receipt["result"] = P::flow(app, executions)?;
            return Ok((run.receipt, run.error));
        }
        NewAction::CreateUnit {
            expected_revision,
            unit_kind,
        } => (
            expected_revision,
            FlowAction::CreateUnit((*unit_kind).into()),
        ),
        NewAction::Write {
            expected_revision,
            target,
            value,
        } => {
            let object = match refs.object(&target.object)? {
                rf_ui::project_query::ProjectObjectId::Flow(
                    rf_ui::variable_browser::ObjectId::Unit(id),
                ) => rf_ui::variable_browser::ObjectId::Unit(id),
                _ => return Err(invalid("split fraction requires a unit input")),
            };
            (
                expected_revision,
                FlowAction::Write {
                    variable: rf_ui::variable_browser::VariableId {
                        document: app.workspace.document.metadata.document_id.clone(),
                        object,
                        section: rf_ui::variable_browser::VariableSection::Inputs,
                        field: rf_ui::variable_browser::VariableField::OutletASplitFraction,
                    },
                    value: rf_ui::variable_browser::VariableValue::Number(*value),
                },
            )
        }
        NewAction::ConnectExact {
            expected_revision,
            source,
            sink,
            stream,
        } => {
            let port = |p: &protocol::actions::Port| -> Result<MaterialPortTarget, Failure> {
                Ok(MaterialPortTarget {
                    unit_id: refs.resolve(&p.unit, Output::Unit)?.into(),
                    port: p.port.clone(),
                })
            };
            (
                expected_revision,
                FlowAction::ConnectExact(MaterialConnectionTarget {
                    stream_id: refs.resolve(stream, Output::Stream)?.into(),
                    source: port(source)?,
                    sink: sink.as_ref().map(port).transpose()?,
                }),
            )
        }
    };
    let reply = edit::apply(app, refs, expected, action)?;
    refs.0.insert(step.id.clone(), reply.outputs.clone());
    let mut receipt = reply.receipt;
    receipt["outputs"] = json!(reply.outputs);
    Ok((receipt, None))
}
fn qualified_v4_flow_receipt<P: PlanProtocol>(
    app: &AppState,
    executions: &Executions,
    steps: &[Step<P>],
    response: &Response,
) -> Option<FlowReceipt> {
    use rf_ui::{FlowResultRecord, flow_plan::FlowPlanConfiguration, result_query::FlowResultView};

    if P::VERSION != Plan::VERSION || steps.is_empty() {
        return None;
    }
    // Only the two v4 plans publish the projections verified for reuse. Acyclic
    // snapshots are also used by later protocols with different result fields.
    let plan = app.workspace.flow_plan.current();
    let (origin, failed_step) = match app.workspace.flow_result() {
        FlowResultView::Current { snapshot, origin }
            if matches!(
                (plan, snapshot),
                (FlowPlanConfiguration::Acyclic, FlowResultRecord::Acyclic(_))
                    | (
                        FlowPlanConfiguration::Partitioned(_),
                        FlowResultRecord::Partitioned(_)
                    )
            ) =>
        {
            (origin, None)
        }
        FlowResultView::Failed { origin, .. }
            if matches!(plan, FlowPlanConfiguration::Partitioned(_))
                && app.workspace.partitioned_failure_evidence().is_some() =>
        {
            // Only the run that stopped this request can supply its failure evidence.
            let Failure {
                stage: Stage::Step,
                code: Code::RunFailed,
                step_id: Some(step_id),
                ..
            } = response.error.as_ref()?
            else {
                return None;
            };
            (origin, Some(step_id.as_str()))
        }
        _ => return None,
    };
    let run = origin.execution()?;
    let id = executions.step(&crate::StudioRunId::Flow(run.run_id.clone()))?;
    if failed_step.is_some_and(|failed| failed != id) {
        return None;
    }
    let index = steps.iter().position(|step| {
        step.id == id && matches!(step.action, Action::New(NewAction::RunFlow { .. }))
    })?;
    response.steps.flow_result(index)
}

fn queries<P: PlanProtocol>(
    opened: &StudioProjectOpen,
    queries: &[Query],
    steps: &[Step<P>],
    refs: &Bindings,
    executions: &Executions,
    response: &mut Response,
) {
    // The workspace and published steps are immutable throughout this query batch.
    let flow_receipt = std::cell::OnceCell::new();
    for query in queries {
        let result = match opened {
            StudioProjectOpen::Editable(app) => match &query.query {
                QueryKind::Plan(PlanQuery::Results { .. }) => P::query(app),
                QueryKind::Plan(PlanQuery::Actions { .. }) => {
                    let project_model = app.workspace.flow_plan.current().project_model_method().is_some();
                    let mut actions=json!([{"kind":"configure_flow_plan","expected_plan_revision":true,"requires_resources":false},{"kind":"run_flow","expected_revision":true,"expected_plan_revision":true,"requires_resources":!project_model}]);
                    if P::VERSION >= version::EQUATION {actions.as_array_mut().expect("array").push(json!({"kind":"adopt_eo_split_fraction","expected_revision":true,"expected_plan_revision":true,"requires_current_request_execution":true,"caller_value":false}));}
                    Ok(actions)
                },
                QueryKind::Legacy(protocol::wire::QueryKind::Results { scope: Scope::Flow }) => {
                    if let Some(receipt) = flow_receipt.get_or_init(|| {
                        qualified_v4_flow_receipt(app, executions, steps, response)
                    }) {
                        response.queries.push(QueryReply {
                            id: query.id.clone(),
                            value: Some(QueryValue::StepResult(receipt.clone())),
                            error: None,
                        });
                        continue;
                    }
                    P::flow(app, executions)
                }
                QueryKind::Legacy(protocol::wire::QueryKind::Actions { scope }) => {
                    protocol::query::editable(app, &protocol::wire::QueryKind::Actions { scope: scope.clone() }, refs, executions).map(|mut value| {
                    if matches!(scope, Scope::Project | Scope::Flow) && let Some(actions) = value.as_array_mut() {
                        actions.push(json!({"kind":"connect_exact","execution":"inline","modifies_inputs":true,"undoable":true,"callable":true}));
                        for action in actions.iter_mut() {
                            if action["kind"] == "create_unit" {
                                action["unit_kinds"] = json!(["feed","mixer","heater","cooler","valve","flash_drum","splitter"]);
                            } else if action["kind"] == "run_flow" {
                                action["expected_plan_revision"] = json!(true);
                            }
                        }
                    }
                    if P::VERSION >= version::EQUATION && matches!(scope,Scope::Project|Scope::Flow) {
                        value.as_array_mut().expect("actions array").push(json!({"kind":"adopt_eo_split_fraction","execution":"inline","modifies_inputs":true,"undoable":true,"callable":true,"expected_revision":true,"expected_plan_revision":true,"requires_current_request_execution":true,"caller_value":false}));
                    }
                    value
                    })
                }
                QueryKind::Legacy(kind) => protocol::query::editable(app, kind, refs, executions),
            },
            StudioProjectOpen::ReadOnly(project) => Ok(
                json!({"read_only":true,"document_id":project.metadata().document_id.as_str(),"project_schema_version":project.schema_version(),"reasons":project.reason_summary()}),
            ),
        };
        protocol::query::push_reply(&query.id, result, response);
    }
}

pub(super) trait PlanProtocol:
    serde::Serialize + serde::de::DeserializeOwned + Clone
{
    const VERSION: u32;
    fn configuration(
        plan: &Self,
        refs: &Bindings,
    ) -> Result<rf_ui::flow_plan::FlowPlanConfiguration, Failure>;
    fn wire(plan: &rf_ui::flow_plan::FlowPlanConfiguration) -> Result<Value, Failure>;
    fn query(app: &AppState) -> Result<Value, Failure>;
    fn flow(app: &AppState, executions: &Executions) -> Result<Value, Failure>;
}
pub(super) fn required_capabilities(app: &AppState) -> Result<Value, Failure> {
    if crate::project_save_version(app) < 4 {
        return Ok(json!([]));
    }
    crate::document_lifecycle_driver::flow_plan::required_capabilities_with_support(
        app,
        rf_store::project_v4::FlowPlanSupport::SinglePhaseRecycle,
    )
    .map(|caps| json!(caps))
    .map_err(domain)
}

pub(super) fn validate_saved_flow_run(
    app: &AppState,
    refs: &Bindings,
    expected_revision: u64,
    expected_plan_revision: u64,
) -> Result<(), Failure> {
    let workspace = &app.workspace;
    refs.revision(
        &protocol::actions::RevisionRef::Number(expected_revision),
        Output::Document,
        workspace.document.metadata.document_id.as_str(),
        workspace.document.revision,
    )?;
    let actual = workspace.flow_plan.revision();
    if expected_plan_revision != actual {
        let mut error = Failure::new(Stage::Step, Code::RecordConflict, "plan revision differs");
        error.details = Some(Box::new(json!({
            "owner": "plan", "expected": expected_plan_revision, "actual": actual,
        })));
        return Err(error);
    }
    workspace
        .flow_plan
        .current()
        .validate_for(&workspace.document.flowsheet)
        .map_err(|error| protocol::errors::blocked(plan_diagnostic(&error), error.to_string()))
}

pub(super) fn plan_diagnostic(error: &rf_types::RfError) -> Value {
    let context = error.context();
    json!({
        "code": context.diagnostic_code(),
        "message": error.to_string(),
        "unit_ids": context.related_unit_ids(),
        "stream_ids": context.related_stream_ids(),
        "component_ids": context.related_component_ids(),
        "ports": context.related_port_targets().iter().map(|port| json!({
            "unit_id": port.unit_id,
            "port": port.port_name,
        })).collect::<Vec<_>>(),
    })
}

#[test]
fn v4_partitioned_failure_cannot_borrow_an_unrelated_run_receipt() {
    let mut app = crate::qs1_test_support::recycle_case(0.99);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/automation/stop-recycle-feeds-v4.request.json");
    let request: ExecuteRequest = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let steps = [Step::<Plan> {
        id: "limit".into(),
        action: Action::New(NewAction::RunFlow {
            expected_revision: protocol::actions::RevisionRef::Number(
                app.workspace.document.revision,
            ),
            expected_plan_revision: PlanRevision::Number(app.workspace.flow_plan.revision()),
        }),
        confirmation: None,
    }];
    let mut executions = Executions::default();
    let mut response = Response::default();
    super::engine::steps(
        &mut app,
        &steps,
        &mut response,
        &mut Bindings::default(),
        |app, refs, _, step| {
            let Action::New(action) = &step.action else {
                unreachable!()
            };
            new_action(
                app,
                step,
                action,
                refs,
                &mut executions,
                &mut BTreeMap::new(),
                request.flow_resources.as_ref(),
                &path,
            )
        },
    );
    assert_eq!(response.status, Status::Failed);
    let receipt =
        |runs: &Executions, reply: &Response| qualified_v4_flow_receipt(&app, runs, &steps, reply);
    assert!(receipt(&executions, &response).is_some());

    // Keep the same qualified failure and vary just one binding at a time.
    assert!(receipt(&Executions::default(), &response).is_none());
    let error = response.error.take().unwrap();
    assert!(receipt(&executions, &response).is_none());
    for mismatch in [
        Failure {
            step_id: Some("unrelated".into()),
            ..error.clone()
        },
        Failure {
            code: Code::RunStartFailed,
            ..error.clone()
        },
        Failure {
            stage: Stage::Query,
            ..error
        },
    ] {
        response.error = Some(mismatch);
        assert!(receipt(&executions, &response).is_none());
    }
}
