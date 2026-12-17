use super::*;
use rf_ui::result_query::{FlowResultUnavailable, FlowResultView};

const SAVED: &[u8] = include_bytes!("../../fixtures/dual-feed-r2.rfproj.json");
const DOCUMENT: &str = "example-feed-mixer-flash-binary-hydrocarbon";

// Each v3() invocation starts an independent CLI process and checks the directory inventory.
fn compare_saved_project(f: &Fixture, revision: u64, exit_code: i32) -> (AppState, Value) {
    let path = f.root.join(PROJECT);
    let bytes = fs::read(&path).unwrap();
    let digest = rf_store::sha256_hex(&bytes);
    let query = json!({
        "schema_version": 4, "project": PROJECT,
        "queries": [{"id": "result", "query": {"kind": "results", "scope": "flow"}}]
    });
    let cold_query = || {
        let (code, reply) = f.v3("query", &query);
        assert_eq!(code, 0, "{reply}");
        assert_eq!(reply["schema_version"], 4);
        assert_eq!(reply["project"]["document_id"], DOCUMENT);
        assert_eq!(reply["project"]["project_schema_version"], 2);
        assert_eq!(reply["project"]["file_sha256"], digest);
        assert_eq!(reply["project"]["flow_revision"], revision);
        let flow = &reply["queries"][0]["value"];
        assert_eq!(flow["status"], "missing");
        assert!(flow.get("fields").is_none());
    };
    cold_query();
    let app = run_studio(f);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let request = json!({
        "schema_version": 4, "project": PROJECT, "queries": query["queries"],
        "expected_project": {"document_id": DOCUMENT, "file_sha256": digest},
        "flow_resources": {"cache_root": "cache", "auth_cache_index": "index.json",
                           "package": {"kind": "preferred"}},
        "steps": [{"id": "solve", "action": {"kind": "run_flow",
                   "expected_revision": revision, "expected_plan_revision": 0}}]
    });
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, exit_code, "{}", reply["error"]);
    assert_eq!(reply["schema_version"], 4);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow, &reply["steps"][0]["result"]);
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
    cold_query();
    assert_eq!(fs::read(path).unwrap(), bytes);
    (app, flow.clone())
}

#[test]
fn dual_feed_reopen_matches_studio_and_cli_v4_without_persisting_results() {
    let f = Fixture::new();
    fs::write(f.root.join(PROJECT), SAVED).unwrap();
    let (app, result) = compare_saved_project(&f, 2, 0);
    let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
        panic!("expected current dual-feed snapshot");
    };
    assert_eq!((studio.document_revision, studio.sequence), (2, 1));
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
    assert_acyclic_fields(studio, &result, 1, Some("stream-liquid"));

    // Keep an independent expected balance even when both entry points use the same solver.
    for (id, mol_s, methane, ethane) in [
        ("stream-feed-a", 2.0, 0.0, 1.0),
        ("stream-feed-b", 3.0, 1.0, 0.0),
        ("stream-mix-out", 5.0, 0.6, 0.4),
        ("stream-vapor", 5.0, 0.6, 0.4),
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

#[test]
fn dual_feed_reopen_preserves_the_failed_feed_in_studio_and_cli_v4() {
    let f = Fixture::new();
    for (revision, unit, stream) in [
        (0, "feed-a", "stream-feed-a"),
        (1, "feed-b", "stream-feed-b"),
    ] {
        let mut project: Value = serde_json::from_slice(SAVED).unwrap();
        project["document"]["revision"] = json!(revision);
        let streams = &mut project["document"]["flowsheet"]["streams"];
        if revision == 0 {
            streams["stream-feed-a"]["overall_mole_fractions"] = json!({"ethane": 1.0});
        }
        streams["stream-feed-b"]["overall_mole_fractions"] = json!({"methane": 1.0});
        fs::write(f.root.join(PROJECT), serde_json::to_vec(&project).unwrap()).unwrap();
        let (app, result) = compare_saved_project(&f, revision, 4);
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
    let (mut reopened, _) = compare_saved_project(&f, 2, 0);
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
    let stream = rf_types::StreamId::new("stream-feed-a");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
        .unwrap();
    assert!(matches!(
        app.workspace.flow_result(),
        FlowResultView::Current { .. }
    ));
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
    }
    assert_eq!(app, before);
    assert_eq!(fs::read(&path).unwrap(), SAVED);
}
