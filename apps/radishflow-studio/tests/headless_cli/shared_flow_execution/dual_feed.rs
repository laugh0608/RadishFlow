use super::*;
use rf_ui::project_query::{ProjectFieldValue, ProjectObjectId, ProjectQuery};
use rf_ui::result_query::{FlowResultUnavailable, FlowResultView};
use rf_ui::variable_browser::{
    ObjectId, ValueSource, ValueState, VariableBrowser, VariableDescriptor, VariableField,
    VariableSection, VariableValue,
};

#[path = "dual_feed/rejected_writes.rs"]
mod rejected_writes;

const SAVED: &[u8] = include_bytes!("../../fixtures/dual-feed-r2.rfproj.json");
const DOCUMENT: &str = "example-feed-mixer-flash-binary-hydrocarbon";
const RESULT_FIELD_COUNT: usize = 45;

const STREAMS: [&str; 5] = [
    "stream-feed-a",
    "stream-feed-b",
    "stream-mix-out",
    "stream-vapor",
    "stream-liquid",
];

fn assert_stream_queries(app: &AppState, reply: &Value) {
    let before = app.clone();
    let browser = VariableBrowser::from_workspace(&app.workspace);
    let project = ProjectQuery::new(&app.workspace);
    let feed_b =
        app.workspace.document.flowsheet.streams[&"stream-feed-b".into()].total_molar_flow_mol_s;
    let flow_fields = reply["queries"][0]["value"]["fields"].as_array();
    assert_eq!(
        flow_fields.is_some(),
        app.workspace.flow_result().current_snapshot().is_some()
    );
    let stale = rf_ui::stale_snapshot(&app.workspace);
    let mut checked = 0;
    for (index, id) in STREAMS.iter().copied().enumerate() {
        let object = ObjectId::Stream(id.into());
        let stream = &app.workspace.document.flowsheet.streams[&id.into()];
        let rows = browser.variables(&object).unwrap();
        let reference = project.reference(ProjectObjectId::Flow(object));
        let fields = project.fields(&reference).unwrap();
        let query = &reply["queries"][index + 1];
        assert_eq!(query["id"], id);
        let cli = query["value"].as_array().unwrap();
        assert_eq!(rows.len(), fields.len());
        assert_eq!(rows.len(), cli.len());
        let (template, solved_flow) = match id {
            "stream-feed-a" => (false, 2.0),
            "stream-feed-b" => (false, feed_b),
            "stream-mix-out" | "stream-vapor" => (true, 2.0 + feed_b),
            "stream-liquid" => (true, 0.0),
            _ => unreachable!(),
        };
        // All three outlet templates stay at zero regardless of the solved flows.
        for (offset, expected) in [
            Some(300.),
            Some(650_000.),
            Some(if template { 0.0 } else { solved_flow }),
            stream.overall_mole_fractions.get(&"ethane".into()).copied(),
            stream
                .overall_mole_fractions
                .get(&"methane".into())
                .copied(),
        ]
        .into_iter()
        .enumerate()
        {
            let row = &rows[offset + 1];
            assert_eq!(row.id.section, VariableSection::Inputs);
            assert_eq!(
                row.source,
                if template {
                    ValueSource::StreamTemplate
                } else {
                    ValueSource::DocumentInput
                }
            );
            assert_eq!(row.value, expected.map(VariableValue::Number));
            assert_eq!(
                row.state,
                if expected.is_some() {
                    ValueState::Valid
                } else {
                    ValueState::Unspecified
                }
            );
        }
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
                if let Some(results) = flow_fields {
                    assert!(results.contains(json), "missing result for {:?}", row.id);
                    checked += 1;
                    if row.id.field == VariableField::MolarFlow {
                        assert_eq!(row.value, Some(VariableValue::Number(solved_flow)));
                    }
                } else if let Some(snapshot) = stale {
                    assert_eq!(row.state, ValueState::Stale);
                    assert_eq!(row.value, None);
                    assert_eq!(json["variable"].get("value"), Some(&Value::Null));
                    assert_eq!(
                        row.source,
                        ValueSource::SolveResult {
                            snapshot: snapshot.id.clone(),
                            revision: snapshot.document_revision,
                            sequence: snapshot.sequence,
                        }
                    );
                    checked += 1;
                } else {
                    assert_eq!(row.state, ValueState::Missing);
                    assert_eq!(row.source, ValueSource::NoResult);
                    assert_eq!(row.value, None);
                }
            }
        }
    }
    if stale.is_some() {
        assert_eq!(checked, RESULT_FIELD_COUNT);
    } else {
        assert_eq!(checked, flow_fields.map_or(0, Vec::len));
    }
    assert_eq!(app, &before);
}

fn assert_cli_variable(id: &str, row: &VariableDescriptor, wire: &Value) {
    assert_eq!(wire["target"]["object"]["stream"], id);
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
        ValueSource::NoResult => assert_eq!(wire["source"]["kind"], "no_result"),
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
        None => assert!(wire["value"].is_null()),
    }
}

fn run_request(project: &str, revision: u64, digest: &str) -> Value {
    let mut queries = vec![json!({"id": "result", "query": {"kind": "results", "scope": "flow"}})];
    queries.extend(
        STREAMS.map(
            |id| json!({"id": id, "query": {"kind": "fields", "target": {"stream":{"id":id}}}}),
        ),
    );
    queries.push(json!({"id": "plan", "query": {"kind": "results", "scope": "flow_plan"}}));
    json!({
        "schema_version": 4, "project": project, "queries": queries,
        "expected_project": {"document_id": DOCUMENT, "file_sha256": digest},
        "flow_resources": {"cache_root": "cache", "auth_cache_index": "index.json",
                           "package": {"kind": "preferred"}},
        "steps": [{"id": "solve", "action": {"kind": "run_flow",
                   "expected_revision": revision, "expected_plan_revision": 0}}]
    })
}

// Each v3() invocation starts an independent CLI process and checks the directory inventory.
fn compare_saved_project(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    project: &str,
    revision: u64,
    exit_code: i32,
) -> (AppState, Value) {
    let path = f.root.join(project);
    let bytes = fs::read(&path).unwrap();
    let digest = rf_store::sha256_hex(&bytes);
    let request = run_request(project, revision, &digest);
    let query = json!({"schema_version": 4, "project": project, "queries": request["queries"]});
    let assert_project = |reply: &Value| {
        assert_eq!(reply["schema_version"], 4);
        assert_eq!(reply["project"]["document_id"], DOCUMENT);
        assert_eq!(reply["project"]["project_schema_version"], 2);
        assert_eq!(reply["project"]["file_sha256"], digest);
        assert_eq!(reply["project"]["flow_revision"], revision);
        let plan = reply["queries"].as_array().unwrap().last().unwrap();
        assert_eq!(plan["id"], "plan");
        assert_eq!(plan["value"]["plan_revision"], 0);
    };
    let cold_query = || {
        let (code, reply) = f.v3("query", &query);
        assert_eq!(code, 0, "{reply}");
        assert_project(&reply);
        let flow = &reply["queries"][0]["value"];
        assert_eq!(flow["status"], "missing");
        assert!(flow.get("fields").is_none());
        let app = load_project_app_state(&path).unwrap();
        assert!(app.workspace.solve_session.latest_diagnostic.is_none());
        assert!(app.workspace.snapshot_history.is_empty());
        assert!(matches!(
            app.workspace.flow_result(),
            FlowResultView::Missing {
                reason: FlowResultUnavailable::NoResult
            }
        ));
        assert_stream_queries(&app, &reply);
        (app, reply)
    };
    let (mut app, initial) = cold_query();
    let completion = run_studio_worker(f, owner, &mut app);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, exit_code, "{}", reply["error"]);
    assert_project(&reply);
    assert_run_receipt(&app, &completion, &reply, "solve", code);
    assert_eq!(cold_query().1, initial);
    assert_eq!(fs::read(path).unwrap(), bytes);
    (app, reply["queries"][0]["value"].clone())
}

fn assert_run_receipt(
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
    assert_eq!(step["plan_revision"], 0);
    let terminal = match (code, completion.outcome) {
        (0, WorkspaceExecutionOutcome::Succeeded) => "succeeded",
        (4, WorkspaceExecutionOutcome::Failed) => "failed",
        other => panic!("unexpected CLI exit code and Studio outcome: {other:?}"),
    };
    assert_eq!(step["terminal"], terminal);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow, &step["result"]);
    assert_stream_queries(app, reply);
    assert_eq!(flow["origin"]["document_id"], DOCUMENT);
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

fn assert_dual_feed_balance(
    app: &AppState,
    result: &Value,
    feed_b: f64,
    revision: u64,
    sequence: u64,
) {
    let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
        panic!("expected current dual-feed snapshot");
    };
    assert_eq!(
        (studio.document_revision, studio.sequence),
        (revision, sequence)
    );
    assert_eq!(
        app.workspace.solve_session.latest_diagnostic.as_ref(),
        Some(&studio.summary)
    );
    assert_eq!(
        studio
            .steps
            .iter()
            .map(|step| step.unit_id.as_str())
            .collect::<Vec<_>>(),
        ["feed-a", "feed-b", "mixer-1", "flash-1"]
    );
    let cli = &result["origin"]["execution"];
    assert_eq!(cli["plan"]["method"], "radishflow.acyclic-sm/1");
    assert_eq!(cli["package"]["id"], PACKAGE);
    assert_eq!(studio.streams.len(), 5);
    assert_eq!(
        result["fields"].as_array().unwrap().len(),
        RESULT_FIELD_COUNT
    );
    assert_acyclic_fields(studio, result, sequence, Some("stream-liquid"));

    // Keep an independent expected balance even when both entry points use the same solver.
    let total = 2.0 + feed_b;
    for (id, mol_s, methane, ethane) in [
        ("stream-feed-a", 2.0, 0.0, 1.0),
        ("stream-feed-b", feed_b, 1.0, 0.0),
        ("stream-mix-out", total, feed_b / total, 2.0 / total),
        ("stream-vapor", total, feed_b / total, 2.0 / total),
    ] {
        let stream = studio
            .streams
            .iter()
            .find(|s| s.stream_id.as_str() == id)
            .unwrap();
        assert_eq!(stream.total_molar_flow_mol_s, mol_s);
        for (name, value) in [("methane", methane), ("ethane", ethane)] {
            let fraction = stream
                .overall_mole_fractions
                .iter()
                .find(|(c, _)| c == name);
            assert_si_value(fraction.map(|(_, x)| *x), Some(value));
        }
    }
}

fn assert_file_conflict(f: &Fixture, project: &str, previous: &[u8], current: &[u8]) {
    let request = run_request(project, 2, &rf_store::sha256_hex(previous));
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 2, "{}", reply["error"]);
    assert_eq!(reply["error"]["code"], "project_conflict");
    assert_eq!(reply["project"]["document_id"], DOCUMENT);
    assert_eq!(reply["project"]["flow_revision"], 2);
    assert_eq!(
        reply["project"]["file_sha256"],
        rf_store::sha256_hex(current)
    );
    assert_eq!(reply["steps"], json!([]));
    assert_eq!(reply["queries"], json!([]));
}

#[test]
fn dual_feed_reopen_matches_studio_and_cli_v4_without_persisting_results() {
    const OTHER: &str = "other.rfproj.json";
    let f = Fixture::new();
    fs::write(f.root.join(PROJECT), SAVED).unwrap();
    let mut copy = rf_store::read_project_file(f.root.join(PROJECT)).unwrap();
    copy.document
        .flowsheet
        .streams
        .get_mut(&"stream-feed-b".into())
        .unwrap()
        .total_molar_flow_mol_s = 7.0;
    rf_store::write_project_file(f.root.join(OTHER), &copy).unwrap();
    let other_bytes = fs::read(f.root.join(OTHER)).unwrap();

    // All three opens share the worker owner, but start with snapshot sequence 1.
    let mut owner = WorkspaceRunOwner::new();
    let (mut first, original) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);
    assert_dual_feed_balance(&first, &original, 3.0, 2, 1);
    let first_receipt = first.prepare_flow_run().into_receipt();

    assert_file_conflict(&f, OTHER, SAVED, &other_bytes);
    let (mut second, higher) = compare_saved_project(&f, &mut owner, OTHER, 2, 0);
    assert_dual_feed_balance(&second, &higher, 7.0, 2, 1);
    let second_receipt = second.prepare_flow_run().into_receipt();

    assert_file_conflict(&f, PROJECT, &other_bytes, SAVED);
    let (mut reopened, restored) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);
    assert_dual_feed_balance(&reopened, &restored, 3.0, 2, 1);
    assert_eq!(restored, original);
    assert_eq!(owner.history().len(), 3);
    for (index, run) in owner.history().iter().enumerate() {
        for previous in owner.history().iter().take(index) {
            assert_ne!(run.run_id, previous.run_id);
            assert!(
                !run.qualification
                    .input
                    .same_session(&previous.qualification.input)
            );
        }
    }
    assert!(owner.try_close().is_ok());

    // Even the first file's original bytes and identical output cannot restore its session.
    let before = reopened.clone();
    for mut late in [first_receipt, second_receipt] {
        assert_eq!(
            reopened.accept_flow_run(&mut late),
            FlowRunDisposition::Discarded(rf_ui::FlowRunDiscardReason::DifferentSession)
        );
        assert_eq!(reopened, before);
    }
    assert_eq!(fs::read(f.root.join(PROJECT)).unwrap(), SAVED);
    assert_eq!(fs::read(f.root.join(OTHER)).unwrap(), other_bytes);
}

fn incomplete_feeds(revision: u64) -> Vec<u8> {
    let mut project: Value = serde_json::from_slice(SAVED).unwrap();
    project["document"]["revision"] = json!(revision);
    let streams = &mut project["document"]["flowsheet"]["streams"];
    if revision == 0 {
        streams["stream-feed-a"]["overall_mole_fractions"] = json!({"ethane": 1.0});
    }
    streams["stream-feed-b"]["overall_mole_fractions"] = json!({"methane": 1.0});
    serde_json::to_vec(&project).unwrap()
}

fn assert_failed_feed(app: &AppState, result: &Value, unit: &str, stream: &str) {
    assert!(latest_snapshot(&app.workspace).is_none());
    let diagnostic = app
        .workspace
        .solve_session
        .latest_diagnostic
        .as_ref()
        .unwrap();
    assert_eq!(
        diagnostic.primary_code.as_deref(),
        Some("solver.step.execution")
    );
    assert_eq!(diagnostic.related_unit_ids, [rf_types::UnitId::new(unit)]);
    assert_eq!(
        diagnostic.related_stream_ids,
        [rf_types::StreamId::new(stream)]
    );
    assert_eq!(result["status"], "failed");
    assert!(result.get("fields").is_none());
    assert_eq!(result["diagnostic"]["code"], "solver.step.execution");
    assert_eq!(result["diagnostic"]["unit_ids"], json!([unit]));
    assert_eq!(result["diagnostic"]["stream_ids"], json!([stream]));
}

#[test]
fn dual_feed_reopen_preserves_the_failed_feed_in_studio_and_cli_v4() {
    let f = Fixture::new();
    let mut owner = WorkspaceRunOwner::new();
    for (revision, unit, stream) in [
        (0, "feed-a", "stream-feed-a"),
        (1, "feed-b", "stream-feed-b"),
    ] {
        fs::write(f.root.join(PROJECT), incomplete_feeds(revision)).unwrap();
        let (app, result) = compare_saved_project(&f, &mut owner, PROJECT, revision, 4);
        assert_failed_feed(&app, &result, unit, stream);
    }
    assert!(owner.try_close().is_ok());
}

#[test]
fn dual_feed_same_path_replacement_clears_results_and_failure_at_the_same_revision() {
    let f = Fixture::new();
    let path = f.root.join(PROJECT);
    let mut owner = WorkspaceRunOwner::new();
    fs::write(&path, SAVED).unwrap();
    let (first, original) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);

    // Simulate an external replacement, keeping the path, document ID and revision.
    let incomplete = incomplete_feeds(2);
    fs::write(&path, &incomplete).unwrap();
    assert_file_conflict(&f, PROJECT, SAVED, &incomplete);
    let (failed, result) = compare_saved_project(&f, &mut owner, PROJECT, 2, 4);
    assert_failed_feed(&failed, &result, "feed-b", "stream-feed-b");

    fs::write(&path, SAVED).unwrap();
    assert_file_conflict(&f, PROJECT, &incomplete, SAVED);
    let (restored, result) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);
    assert_eq!(
        restored.workspace.solve_session.latest_diagnostic,
        first.workspace.solve_session.latest_diagnostic
    );
    assert_dual_feed_balance(&restored, &result, 3.0, 2, 1);
    assert_eq!(result, original);
    assert!(owner.try_close().is_ok());
}

#[test]
fn dual_feed_input_transaction_and_history_are_local_to_the_open_session() {
    use rf_ui::{FlowRunDiscardReason, InspectorTarget, StreamInspectorDraftField};
    let f = Fixture::new();
    let path = f.root.join(PROJECT);
    fs::write(&path, SAVED).unwrap();
    let mut app = load_project_app_state(&path).unwrap();
    let original = app.workspace.input_edit_checkpoint();
    let mut receipt = app.prepare_flow_run().into_receipt();
    let stream = rf_types::StreamId::new("stream-feed-a");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
        .unwrap();
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
    );
    let flow = |app: &AppState| {
        (
            app.workspace.document.revision,
            app.workspace.document.flowsheet.streams[&stream].total_molar_flow_mol_s,
        )
    };
    assert_eq!(flow(&app), (3, 4.0));
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(flow(&app), (4, 2.0));
    app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(flow(&app), (5, 4.0));

    let mut late = app.prepare_flow_run().into_receipt();
    assert_eq!(fs::read(&path).unwrap(), SAVED);
    let mut owner = WorkspaceRunOwner::new();
    let (mut reopened, _) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);
    assert!(owner.try_close().is_ok());
    assert_eq!(flow(&reopened), (2, 2.0));
    assert!(reopened.workspace.command_history.is_empty());
    assert!(!original.matches(&reopened.workspace));
    assert_eq!(
        reopened.accept_flow_run(&mut late),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::DifferentSession)
    );
    assert!(latest_snapshot(&reopened.workspace).is_some());
    assert_eq!(fs::read(path).unwrap(), SAVED);
}

#[test]
fn dual_feed_edit_keeps_only_the_original_provenance_until_rerun() {
    use rf_ui::{InspectorTarget, StreamInspectorDraftField};
    let f = Fixture::new();
    let path = f.root.join(PROJECT);
    fs::write(&path, SAVED).unwrap();
    let mut app = run_studio(&f);
    let FlowResultView::Current { origin, .. } = app.workspace.flow_result() else {
        panic!("expected the original accepted result");
    };
    let original = origin.clone();
    let read_flow = |app: &AppState, section| {
        VariableBrowser::from_workspace(&app.workspace)
            .variables(&ObjectId::Stream("stream-feed-a".into()))
            .unwrap()
            .into_iter()
            .find(|v| v.id.field == VariableField::MolarFlow && v.id.section == section)
            .unwrap()
    };
    let accepted = read_flow(&app, VariableSection::Results);
    let stream = rf_types::StreamId::new("stream-feed-a");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
        .unwrap();
    assert!(matches!(
        app.workspace.flow_result(),
        FlowResultView::Current { .. }
    ));
    assert_eq!(
        read_flow(&app, VariableSection::Inputs).value,
        Some(VariableValue::Number(2.))
    );
    assert_eq!(read_flow(&app, VariableSection::Results), accepted);
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    app.request_manual_run();
    let before = app.clone();
    for _ in 0..2 {
        let FlowResultView::Stale {
            origin: Some(origin),
            reason: FlowResultUnavailable::InputChanged,
        } = app.workspace.flow_result()
        else {
            panic!("the original result must stay stale while a rerun is pending");
        };
        assert_eq!(origin, &original);
        assert_eq!(origin.revision(), 2);
        assert_eq!(
            read_flow(&app, VariableSection::Inputs).value,
            Some(VariableValue::Number(4.))
        );
        let stale = read_flow(&app, VariableSection::Results);
        assert_eq!(stale.source, accepted.source);
        assert_eq!(stale.state, ValueState::Stale);
        assert_eq!(stale.value, None);
    }
    assert_eq!(app, before);
    assert_eq!(fs::read(&path).unwrap(), SAVED);
}

fn commit_feed_b(app: &mut AppState, flow: f64) -> Option<rf_ui::StreamInspectorDraftCommitResult> {
    use rf_ui::{InspectorTarget, StreamInspectorDraftField};

    let stream = rf_types::StreamId::new("stream-feed-b");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    let draft = app
        .update_stream_inspector_draft(&stream, field.clone(), format!("{flow} mol/s"))
        .unwrap();
    assert_eq!(draft.validation, rf_ui::DraftValidationState::Valid);
    app.commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
}

fn write_feed_b(id: &str, revision: u64, flow: f64) -> Value {
    json!({"id": id, "action": {
        "kind": "write", "expected_revision": revision,
        "target": {"object": {"stream": {"id": "stream-feed-b"}},
                   "section": "inputs", "field": "molar_flow"},
        "value": flow
    }})
}

fn assert_unchanged_write(f: &Fixture, app: &AppState, request: &Value, reply: &Value) {
    let revision = app.workspace.document.revision;
    let flow =
        app.workspace.document.flowsheet.streams[&"stream-feed-b".into()].total_molar_flow_mol_s;
    let mut copy = app.clone();
    assert!(commit_feed_b(&mut copy, flow).is_none());
    assert_eq!(
        copy.workspace.flow_execution_qualification(),
        app.workspace.flow_execution_qualification()
    );

    let mut retry = request.clone();
    retry["steps"]
        .as_array_mut()
        .unwrap()
        .push(write_feed_b("same", revision, flow));
    let (code, repeated) = f.v3("execute", &retry);
    assert_eq!(code, 0, "{}", repeated["error"]);
    let (write, earlier) = repeated["steps"].as_array().unwrap().split_last().unwrap();
    assert_eq!(earlier, reply["steps"].as_array().unwrap());
    assert_eq!(write["outcome"], "unchanged");
    assert_eq!(write["before_revision"], revision);
    assert_eq!(write["after_revision"], revision);
    assert_eq!(repeated["queries"], reply["queries"]);
    assert_stream_queries(&copy, &repeated);
}

fn assert_stale_after_write(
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
    assert_eq!(flow["origin"]["document_id"], DOCUMENT);
    assert_eq!(flow["origin"]["revision"], origin.revision());
    assert_eq!(flow["origin"]["revision"], source["revision"]);
    assert_eq!(flow["origin"]["execution"]["step"], last["id"]);
    assert_eq!(
        flow["origin"]["execution"]["package"],
        source["execution"]["package"]
    );
    assert_stream_queries(app, reply);
}

#[test]
fn dual_feed_v4_restoring_the_input_does_not_restore_the_first_run() {
    check_feed_b_round_trip(Some("higher"));
}

#[test]
fn dual_feed_v4_restoring_without_an_intermediate_solve_still_requires_a_rerun() {
    check_feed_b_round_trip(None);
}

fn check_feed_b_round_trip(intermediate_solve: Option<&str>) {
    let f = Fixture::new();
    let path = f.root.join(PROJECT);
    fs::write(&path, SAVED).unwrap();
    let mut app = load_project_app_state(&path).unwrap();
    let mut owner = WorkspaceRunOwner::new();
    let digest = rf_store::sha256_hex(SAVED);
    let mut request = run_request(PROJECT, 2, &digest);
    let mut solve = request["steps"][0].clone();
    request["steps"] = json!([]);
    request["queries"].as_array_mut().unwrap().push(json!({
        "id": "again", "query": {"kind": "results", "scope": "flow"}
    }));

    // Queries observe only the end of a request. Replay each longer prefix in
    // a new process and require all earlier receipts to remain intact.
    let mut receipts = Vec::new();
    let mut execute_through = |step: Value, app: &AppState| {
        request["steps"].as_array_mut().unwrap().push(step);
        let (code, reply) = f.v3("execute", &request);
        assert_eq!(code, 0, "{}", reply["error"]);
        assert_eq!(reply["schema_version"], 4);
        assert_eq!(reply["project"]["document_id"], DOCUMENT);
        assert_eq!(reply["project"]["file_sha256"], digest);
        assert_eq!(reply["project"]["flow_revision"], 2);
        let (last, earlier) = reply["steps"].as_array().unwrap().split_last().unwrap();
        assert_eq!(earlier, receipts);
        receipts.push(last.clone());
        let queries = reply["queries"].as_array().unwrap();
        let (again, preceding) = queries.split_last().unwrap();
        assert_eq!(again["id"], "again");
        assert_eq!(again["value"], queries[0]["value"]);
        let plan = preceding.last().unwrap();
        assert_eq!(plan["id"], "plan");
        assert_eq!(plan["value"]["plan_revision"], 0);
        assert_eq!(plan["value"]["ready"], true);
        assert_unchanged_write(&f, app, &request, &reply);
        reply
    };

    let mut sequence = 0;
    for (revision, feed_b, solve_id) in [
        (2, 3.0, Some("initial")),
        (3, 7.0, intermediate_solve),
        (4, 3.0, Some("restored")),
    ] {
        if let Some(previous) = owner.history().back() {
            assert_eq!(commit_feed_b(&mut app, feed_b).unwrap().revision, revision);
            let write = write_feed_b(&format!("set_r{revision}"), revision - 1, feed_b);
            let reply = execute_through(write, &app);
            assert_stale_after_write(&app, &reply, revision, previous);
        }
        let Some(id) = solve_id else { continue };
        sequence += 1;
        let completion = run_studio_worker(&f, &mut owner, &mut app);
        solve["id"] = json!(id);
        solve["action"]["expected_revision"] = json!(revision);
        let reply = execute_through(solve.clone(), &app);
        assert_run_receipt(&app, &completion, &reply, id, 0);
        assert_dual_feed_balance(
            &app,
            &reply["queries"][0]["value"],
            feed_b,
            revision,
            sequence,
        );
    }
    // Restoring the input reproduces the initial values, with new sources.
    let initial = receipts[0]["result"]["fields"].as_array().unwrap();
    let restored = receipts.last().unwrap()["result"]["fields"]
        .as_array()
        .unwrap();
    for (first, last) in initial.iter().zip(restored) {
        let mut expected = first.clone();
        assert_ne!(first["variable"]["source"], last["variable"]["source"]);
        expected["variable"]["source"] = last["variable"]["source"].clone();
        assert_eq!(&expected, last);
    }
    assert!(owner.try_close().is_ok());
    assert_eq!(fs::read(&path).unwrap(), SAVED);
}
