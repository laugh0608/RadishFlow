//! Shared assertions for the Studio worker and independent CLI v4 processes.
use super::*;
use rf_ui::project_query::{ProjectFieldValue, ProjectObjectId, ProjectQuery};
use rf_ui::result_query::{FlowResultUnavailable, FlowResultView};
use rf_ui::variable_browser::{
    ObjectId, ValueSource, ValueState, VariableBrowser, VariableDescriptor, VariableField,
    VariableSection, VariableValue,
};

pub(super) fn stream_queries(streams: &[&str]) -> Vec<Value> {
    let mut queries = vec![json!({"id": "result", "query": {"kind": "results", "scope": "flow"}})];
    queries.extend(
        streams.iter().map(
            |id| json!({"id": id, "query": {"kind": "fields", "target": {"stream":{"id":id}}}}),
        ),
    );
    queries.push(json!({"id": "plan", "query": {"kind": "results", "scope": "flow_plan"}}));
    queries
}

// Compare all three read paths. Only a current snapshot may supply result
// values. Stale rows keep the previous identity, missing rows keep neither.
pub(super) fn check_streams(
    app: &AppState,
    reply: &Value,
    streams: &[&str],
    check_rows: impl Fn(&str, &[VariableDescriptor]),
) -> usize {
    let before = app.clone();
    let browser = VariableBrowser::from_workspace(&app.workspace);
    let project = ProjectQuery::new(&app.workspace);
    let flow_fields = reply["queries"][0]["value"]["fields"].as_array();
    assert_eq!(
        flow_fields.is_some(),
        app.workspace.flow_result().current_snapshot().is_some()
    );
    let stale = rf_ui::stale_snapshot(&app.workspace);
    let mut checked = 0;
    for (index, id) in streams.iter().copied().enumerate() {
        let object = ObjectId::Stream(id.into());
        let rows = browser.variables(&object).unwrap();
        let reference = project.reference(ProjectObjectId::Flow(object));
        let fields = project.fields(&reference).unwrap();
        let query = &reply["queries"][index + 1];
        assert_eq!(query["id"], id);
        let cli = query["value"].as_array().unwrap();
        assert_eq!(rows.len(), fields.len());
        assert_eq!(rows.len(), cli.len());
        check_rows(id, &rows);
        for ((row, field), json) in rows.iter().zip(&fields).zip(cli) {
            let ProjectFieldValue::Flow(value) = &field.value else {
                panic!("expected a flow variable")
            };
            assert_eq!(value, row);
            let single = project.read_field(&reference, &field.field).unwrap();
            let ProjectFieldValue::Flow(single) = single.value else {
                panic!("expected a flow variable")
            };
            assert_eq!(&single, row);
            assert_cli_variable(id, row, &json["variable"]);
            if row.id.section == VariableSection::Results {
                checked += 1;
                if let Some(results) = flow_fields {
                    assert!(results.contains(json), "missing result for {:?}", row.id);
                } else if let Some(snapshot) = stale {
                    assert_eq!(row.state, ValueState::Stale);
                    assert_eq!(row.value, None);
                    assert_eq!(
                        row.source,
                        ValueSource::SolveResult {
                            snapshot: snapshot.id.clone(),
                            revision: snapshot.document_revision,
                            sequence: snapshot.sequence,
                        }
                    );
                } else {
                    assert_eq!(row.state, ValueState::Missing);
                    assert_eq!(row.source, ValueSource::NoResult);
                    assert_eq!(row.value, None);
                }
            }
        }
    }
    if let Some(fields) = flow_fields {
        assert_eq!(checked, fields.len());
    }
    assert_eq!(app, &before);
    checked
}

fn assert_cli_variable(id: &str, row: &VariableDescriptor, wire: &Value) {
    assert_eq!(wire["target"]["object"]["stream"], id);
    assert_eq!(wire["label"], row.label);
    let field = match &row.id.field {
        VariableField::Name => json!("name"),
        VariableField::Temperature => json!("temperature"),
        VariableField::Pressure => json!("pressure"),
        VariableField::MolarFlow => json!("molar_flow"),
        VariableField::MoleFraction(component) => json!({"mole_fraction":component.as_str()}),
        VariableField::PhaseFraction(phase) => json!({"phase_fraction":phase}),
        VariableField::PhaseMolarEnthalpy(phase) => json!({"phase_molar_enthalpy":phase}),
        VariableField::PhaseMoleFraction { phase, component } => json!({
            "phase_mole_fraction":{"phase":phase, "component":component.as_str()}
        }),
        other => panic!("unexpected stream field: {other:?}"),
    };
    assert_eq!(wire["target"]["field"], field);
    let section = match row.id.section {
        VariableSection::Inputs => "inputs",
        VariableSection::Results => "results",
    };
    assert_eq!(wire["target"]["section"], section);
    let state = match row.state {
        ValueState::Valid => "valid",
        ValueState::Unspecified => "unspecified",
        ValueState::Missing => "missing",
        ValueState::Stale => "stale",
        other => panic!("unexpected state in a fresh process: {other:?}"),
    };
    assert_eq!(wire["state"], state);

    assert_eq!(wire["unit"], row.unit_symbol());
    assert_eq!(wire["writable"], row.write_via.is_some());
    match row.source {
        ValueSource::DocumentInput => assert_eq!(wire["source"]["kind"], "document_input"),
        ValueSource::StreamTemplate => {
            assert_eq!(wire["source"]["kind"], "stream_template")
        }
        ValueSource::NoResult => assert_eq!(wire["source"], json!({"kind":"no_result"})),
        ValueSource::SolveResult {
            ref snapshot,
            revision,
            sequence,
        } => {
            assert_eq!(wire["source"]["kind"], "solve_result");
            assert_eq!(wire["source"]["snapshot"], snapshot.as_str());
            assert_eq!(wire["source"]["revision"], revision);
            assert_eq!(wire["source"]["sequence"], sequence);
        }
    }
    match &row.value {
        Some(VariableValue::Number(value)) => assert_si_value(wire["value"].as_f64(), Some(*value)),
        Some(VariableValue::Text(text)) => assert_eq!(wire["value"], text.as_str()),
        None => assert_eq!(wire.get("value"), Some(&Value::Null)),
    }
}

pub(super) fn run_flow_step(id: &str, revision: u64) -> Value {
    json!({"id": id, "action": {"kind": "run_flow",
           "expected_revision": revision, "expected_plan_revision": 0}})
}

pub(super) fn assert_run_receipt(
    app: &AppState,
    completion: &WorkspaceRunSummary,
    reply: &Value,
    id: &str,
    code: i32,
) {
    assert_eq!(
        completion.qualification,
        app.workspace.flow_execution_qualification()
    );
    let step = reply["steps"].as_array().unwrap().last().unwrap();
    assert_eq!(step["id"], id);
    assert_eq!(step["execution"], json!({"scope":"request", "step":id}));
    assert_eq!(step["reception"], "applied");
    assert_eq!(step["plan_revision"], app.workspace.flow_plan.revision());
    let terminal = match (code, completion.outcome) {
        (0, WorkspaceExecutionOutcome::Succeeded) => "succeeded",
        (4, WorkspaceExecutionOutcome::Failed) => "failed",
        other => panic!("unexpected CLI exit code and Studio outcome: {other:?}"),
    };
    assert_eq!(step["terminal"], terminal);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow, &step["result"]);
    assert_eq!(
        flow["origin"]["document_id"],
        app.workspace.document.metadata.document_id.as_str()
    );
    assert_eq!(flow["origin"]["revision"], app.workspace.document.revision);
    let cli = &flow["origin"]["execution"];
    assert_eq!(cli["step"], id);
    let before = app.clone();
    for _ in 0..2 {
        let origin = match app.workspace.flow_result() {
            FlowResultView::Current { origin, .. } if code == 0 => origin,
            FlowResultView::Failed { diagnostic, origin } if code == 4 => {
                assert_eq!(
                    Some(diagnostic),
                    app.workspace.solve_session.latest_diagnostic.as_ref()
                );
                origin
            }
            other => panic!("unexpected Studio result: {other:?}"),
        };
        let execution = origin.execution().unwrap();
        assert_eq!(execution.run_id, completion.run_id);
        assert!(origin.current_for(&completion.qualification));
        assert_eq!(
            cli["plan"]["configuration_sha256"],
            execution.plan.as_ref().unwrap().configuration_sha256
        );
        assert_eq!(
            cli["package"]["payload_fingerprint"],
            execution.package.as_ref().unwrap().payload_fingerprint
        );
    }
    assert_eq!(app, &before);
}

pub(super) fn assert_stale_after_write(
    app: &AppState,
    reply: &Value,
    revision: u64,
    previous: &WorkspaceRunSummary,
) {
    let steps = reply["steps"].as_array().unwrap();
    let (write, earlier) = steps.split_last().unwrap();
    assert_eq!(write["outcome"], "committed");
    assert_eq!(write["before_revision"], revision - 1);
    assert_eq!(write["after_revision"], revision);
    assert_eq!(app.workspace.document.revision, revision);
    let FlowResultView::Stale {
        origin: Some(origin),
        reason: FlowResultUnavailable::InputChanged,
    } = app.workspace.flow_result()
    else {
        panic!("a committed flow change must invalidate the last solve");
    };
    assert!(origin.current_for(&previous.qualification));
    assert_eq!(origin.execution().unwrap().run_id, previous.run_id);
    let last = earlier
        .iter()
        .rfind(|step| step.get("result").is_some())
        .unwrap();
    let source = &last["result"]["origin"];
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "stale");
    assert_eq!(flow["reason"], "input_changed");
    assert!(flow.get("fields").is_none());
    assert_eq!(
        flow["origin"]["document_id"],
        app.workspace.document.metadata.document_id.as_str()
    );
    assert_eq!(flow["origin"]["revision"], origin.revision());
    assert_eq!(flow["origin"]["revision"], source["revision"]);
    assert_eq!(flow["origin"]["execution"]["step"], last["id"]);
    assert_eq!(
        flow["origin"]["execution"]["package"],
        source["execution"]["package"]
    );
}

pub(super) fn commit_molar_flow(
    app: &mut AppState,
    stream: &str,
    flow: f64,
) -> Option<rf_ui::StreamInspectorDraftCommitResult> {
    use rf_ui::{InspectorTarget, StreamInspectorDraftField};

    let stream = rf_types::StreamId::new(stream);
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    let draft = app
        .update_stream_inspector_draft(&stream, field.clone(), format!("{flow} mol/s"))
        .unwrap();
    assert_eq!(draft.validation, rf_ui::DraftValidationState::Valid);
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
}

pub(super) fn write_molar_flow(id: &str, stream: &str, revision: u64, flow: f64) -> Value {
    json!({"id": id, "action": {
        "kind": "write", "expected_revision": revision,
        "target": {"object": {"stream": {"id": stream}},
                   "section": "inputs", "field": "molar_flow"},
        "value": flow
    }})
}
