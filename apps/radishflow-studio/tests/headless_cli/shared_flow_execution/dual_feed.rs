use super::*;
use rf_ui::project_query::{ProjectFieldValue, ProjectObjectId, ProjectQuery};
use rf_ui::result_query::{FlowResultUnavailable, FlowResultView};
use rf_ui::variable_browser::{
    ObjectId, ValueSource, ValueState, VariableBrowser, VariableDescriptor, VariableField,
    VariableSection, VariableValue,
};

const SAVED: &[u8] = include_bytes!("../../fixtures/dual-feed-r2.rfproj.json");
const DOCUMENT: &str = "example-feed-mixer-flash-binary-hydrocarbon";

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
                } else {
                    assert_eq!(row.state, ValueState::Missing);
                    assert_eq!(row.source, ValueSource::NoResult);
                    assert_eq!(row.value, None);
                }
            }
        }
    }
    assert_eq!(checked, flow_fields.map_or(0, Vec::len));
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
            revision, sequence, ..
        } => {
            assert_eq!(wire["source"]["kind"], "solve_result");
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
    assert_eq!(
        completion.qualification,
        app.workspace.flow_execution_qualification()
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, exit_code, "{}", reply["error"]);
    assert_project(&reply);
    let step = &reply["steps"][0];
    assert_eq!(step["id"], "solve");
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
    assert_stream_queries(&app, &reply);
    assert_eq!(flow["origin"]["document_id"], DOCUMENT);
    assert_eq!(flow["origin"]["revision"], revision);
    let cli = &flow["origin"]["execution"];
    assert_eq!(cli["step"], "solve");
    let before = app.clone();
    for _ in 0..2 {
        let origin = match app.workspace.flow_result() {
            FlowResultView::Current { origin, .. } if exit_code == 0 => origin,
            FlowResultView::Failed { diagnostic, origin } if exit_code == 4 => {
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
    assert_eq!(app, before);
    assert_eq!(cold_query().1, initial);
    assert_eq!(fs::read(path).unwrap(), bytes);
    (app, flow.clone())
}

fn assert_dual_feed_balance(app: &AppState, result: &Value, feed_b: f64) {
    let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
        panic!("expected current dual-feed snapshot");
    };
    assert_eq!((studio.document_revision, studio.sequence), (2, 1));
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
    assert_eq!(result["fields"].as_array().unwrap().len(), 45);
    assert_acyclic_fields(studio, result, 1, Some("stream-liquid"));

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
    assert_dual_feed_balance(&first, &original, 3.0);
    let first_receipt = first.prepare_flow_run().into_receipt();

    assert_file_conflict(&f, OTHER, SAVED, &other_bytes);
    let (mut second, higher) = compare_saved_project(&f, &mut owner, OTHER, 2, 0);
    assert_dual_feed_balance(&second, &higher, 7.0);
    let second_receipt = second.prepare_flow_run().into_receipt();

    assert_file_conflict(&f, PROJECT, &other_bytes, SAVED);
    let (mut reopened, restored) = compare_saved_project(&f, &mut owner, PROJECT, 2, 0);
    assert_dual_feed_balance(&reopened, &restored, 3.0);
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
    assert_dual_feed_balance(&restored, &result, 3.0);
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
