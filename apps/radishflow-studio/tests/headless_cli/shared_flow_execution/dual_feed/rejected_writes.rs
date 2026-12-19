use super::*;
use radishflow_studio::{StudioWorkspaceRunBlockedReason, WorkspaceRunBlock};
use rf_ui::project_query::ProjectQueryError;
use rf_ui::{
    DraftValidationState, DraftValue, InspectorTarget, NumericEditError, StreamInspectorDraftField,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum BeforeRejection {
    Stale,
    Current,
}

#[test]
fn rejected_feed_writes_preserve_the_stale_source_until_a_rerun() {
    check_rejected_writes(BeforeRejection::Stale);
}

#[test]
fn rejected_feed_writes_preserve_the_current_run_and_fields() {
    check_rejected_writes(BeforeRejection::Current);
}

fn check_rejected_writes(state: BeforeRejection) {
    let f = Fixture::new();
    let mut owner = WorkspaceRunOwner::new();
    let (app, request, baseline) = raised_feed_b(&f, &mut owner, state);
    assert_cli_rejections(&f, request, &baseline);
    for (raw, validation) in [
        ("10 mol/s", DraftValidationState::Valid),
        ("-1 mol/s", DraftValidationState::Invalid),
    ] {
        let mut copy = app.clone();
        assert_studio_rejection(&f, &mut owner, &mut copy, &baseline, raw, validation);
    }
    assert!(owner.try_close().is_ok());
    assert_eq!(fs::read(f.root.join(PROJECT)).unwrap(), SAVED);
}

fn raised_feed_b(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    state: BeforeRejection,
) -> (AppState, Value, Value) {
    let path = f.root.join(PROJECT);
    fs::write(&path, SAVED).unwrap();
    let mut app = load_project_app_state(&path).unwrap();
    let initial = run_studio_worker(f, owner, &mut app);
    let old_input = ProjectQuery::new(&app.workspace).input_context();
    assert_eq!(commit_feed_b(&mut app, 7.0).unwrap().revision, 3);

    // Keep the same committed inputs in both cases. Only the second solve
    // changes which result the following queries are allowed to read.
    let mut request = run_request(PROJECT, 2, &rf_store::sha256_hex(SAVED));
    let steps = request["steps"].as_array_mut().unwrap();
    steps.push(write_feed_b("raise", 2, 7.0));
    if state == BeforeRejection::Current {
        steps.push(run_flow_step("higher", 3));
    }
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    if state == BeforeRejection::Current {
        let higher = run_studio_worker(f, owner, &mut app);
        assert_run_receipt(&app, &higher, &baseline, "higher", code);
        assert_dual_feed_balance(&app, &baseline["queries"][0]["value"], 7.0, 3, 2);
    } else {
        assert_stale_after_write(&app, &baseline, 3, &initial);
    }
    let plan = baseline["queries"].as_array().unwrap().last().unwrap();
    assert_eq!(plan["value"]["plan_revision"], 0);
    assert_eq!(plan["value"]["ready"], true);
    assert_eq!(
        old_input.validate(&app.workspace),
        Err(ProjectQueryError::InputContextChanged)
    );
    (app, request, baseline)
}

fn assert_cli_rejections(f: &Fixture, mut request: Value, baseline: &Value) {
    // Both trailing actions would be valid at r3. A secondary query error
    // must neither replace the write error nor suppress later queries.
    let queries = request["queries"].as_array_mut().unwrap();
    queries.insert(
        0,
        json!({"id": "missing", "query": {
            "kind": "record", "target": {"stream": {"id": "absent"}}
        }}),
    );
    queries.push(json!({"id": "again", "query": {"kind": "results", "scope": "flow"}}));
    for (revision, flow) in [(2, 9.0), (3, -1.0), (2, -1.0)] {
        let mut attempt = request.clone();
        attempt["steps"].as_array_mut().unwrap().extend([
            write_feed_b("bad", revision, flow),
            run_flow_step("skipped", 3),
            write_feed_b("later", 3, 10.0),
        ]);
        let (code, reply) = f.v3("execute", &attempt);
        assert_eq!(reply["schema_version"], 4);
        assert_eq!(reply["project"], baseline["project"]);
        let (rejected, earlier) = reply["steps"].as_array().unwrap().split_last().unwrap();
        assert_eq!(earlier, baseline["steps"].as_array().unwrap());
        assert_eq!(rejected["id"], "bad");
        assert_eq!(rejected["outcome"], "rejected");
        assert!(rejected.get("result").is_none());
        let error = &reply["error"];
        assert_eq!(rejected["error"], *error);
        assert_eq!(error["stage"], "step");
        assert_eq!(error["step_id"], "bad");
        assert!(error["message"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(error["target"], json!({"stream": {"id": "stream-feed-b"}}));
        if revision == 2 {
            assert_eq!(code, 2);
            assert_eq!(reply["status"], "error");
            assert_eq!(error["code"], "record_conflict");
            assert_eq!(
                error["details"],
                json!({
                    "owner": "document", "id": DOCUMENT, "expected": 2, "actual": 3
                })
            );
        } else {
            assert_eq!(code, 3);
            assert_eq!(reply["status"], "blocked");
            assert_eq!(error["code"], "action_rejected");
            assert_eq!(error["details"]["reason"], "invalid_input");
        }
        let (missing, rest) = reply["queries"].as_array().unwrap().split_first().unwrap();
        assert_eq!(missing["id"], "missing");
        assert_eq!(missing["error"]["stage"], "query");
        assert_eq!(missing["error"]["code"], "object_missing");
        let (again, observed) = rest.split_last().unwrap();
        assert_eq!(observed, baseline["queries"].as_array().unwrap());
        assert_eq!(again["id"], "again");
        assert_eq!(again["value"], observed[0]["value"]);
    }
}

fn assert_studio_rejection(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    app: &mut AppState,
    baseline: &Value,
    raw: &str,
    validation: DraftValidationState,
) {
    let stream = rf_types::StreamId::new("stream-feed-b");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    let history = owner.history().clone();
    app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
    let first = app
        .update_stream_inspector_draft(&stream, field.clone(), "9 mol/s")
        .unwrap();
    let DraftValue::Numeric(session) = &app.workspace.drafts.fields[&first.key] else {
        panic!("expected numeric flow draft");
    };
    let id = session.variable().clone();
    let old = session.generation();
    let latest = app
        .update_stream_inspector_draft(&stream, field.clone(), raw)
        .unwrap();
    assert_eq!(latest.validation, validation);
    let session = app.workspace.numeric_edit(&id).unwrap();
    assert_eq!(session.raw_text(), raw);
    let generation = session.generation();
    assert_ne!(generation, old);
    let pending = app.clone();
    // Studio guards delayed apply events by draft generation.
    assert_eq!(
        app.commit_numeric_edit(&id, old, UNIX_EPOCH),
        Err(NumericEditError::StaleGeneration {
            expected: old,
            actual: generation
        })
    );
    if validation == DraftValidationState::Invalid {
        assert!(matches!(
            app.commit_numeric_edit(&id, generation, UNIX_EPOCH),
            Err(NumericEditError::Rejected(_))
        ));
        assert!(
            app.commit_stream_inspector_draft(&stream, field.clone(), UNIX_EPOCH)
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(*app, pending);
    let WorkspaceRunSubmission::Blocked(WorkspaceRunBlock::Preflight(block)) =
        submit_studio_worker(f, owner, app)
    else {
        panic!("expected inspector draft to block the manual run");
    };
    assert_eq!(
        block.reason,
        StudioWorkspaceRunBlockedReason::PendingInspectorDrafts
    );
    assert!(owner.is_idle());
    assert_eq!(owner.history(), &history);
    assert_eq!(*app, pending);
    assert_stream_queries(app, baseline);
}

enum DraftRecovery {
    Discard,
    Correct,
}

#[test]
fn discarded_negative_feed_keeps_the_revision_but_rerun_has_a_new_source() {
    for state in [BeforeRejection::Stale, BeforeRejection::Current] {
        check_recovery(state, DraftRecovery::Discard);
    }
}

#[test]
fn corrected_negative_feed_commits_once_before_rerun() {
    for state in [BeforeRejection::Stale, BeforeRejection::Current] {
        check_recovery(state, DraftRecovery::Correct);
    }
}

fn check_recovery(state: BeforeRejection, recovery: DraftRecovery) {
    let f = Fixture::new();
    let mut owner = WorkspaceRunOwner::new();
    let (mut app, mut request, baseline) = raised_feed_b(&f, &mut owner, state);
    let previous = owner.history().back().unwrap().clone();
    let commands = app.workspace.command_history.clone();
    let input = ProjectQuery::new(&app.workspace).input_context();
    assert_studio_rejection(
        &f,
        &mut owner,
        &mut app,
        &baseline,
        "-1 mol/s",
        DraftValidationState::Invalid,
    );
    assert_retry_starts_from_disk(&f, &request, &baseline);

    // Studio continues editing the rejected draft. Each CLI comparison
    // replays the accepted prefix starting with the saved r2 document.
    let (feed_b, revision, before_run) = match recovery {
        DraftRecovery::Discard => {
            app.discard_stream_inspector_draft(
                &rf_types::StreamId::new("stream-feed-b"),
                StreamInspectorDraftField::TotalMolarFlowMolS,
            )
            .unwrap();
            assert_eq!(app.workspace.command_history, commands);
            assert!(input.validate(&app.workspace).is_ok());
            let (code, reply) = f.v3("execute", &request);
            assert_eq!(code, 0);
            assert_eq!(reply, baseline);
            if state == BeforeRejection::Current {
                assert_run_receipt(&app, &previous, &reply, "higher", code);
            } else {
                assert_stale_after_write(&app, &reply, 3, &previous);
            }
            (7.0, 3, reply)
        }
        DraftRecovery::Correct => {
            assert_eq!(commit_feed_b(&mut app, 10.0).unwrap().revision, 4);
            assert_eq!(app.workspace.command_history.len(), commands.len() + 1);
            assert_eq!(
                input.validate(&app.workspace),
                Err(ProjectQueryError::InputContextChanged)
            );
            request["steps"]
                .as_array_mut()
                .unwrap()
                .push(write_feed_b("correct", 3, 10.0));
            let (code, reply) = f.v3("execute", &request);
            assert_eq!(code, 0, "{}", reply["error"]);
            let (write, earlier) = reply["steps"].as_array().unwrap().split_last().unwrap();
            assert_eq!(write["id"], "correct");
            assert_eq!(earlier, baseline["steps"].as_array().unwrap());
            assert_stale_after_write(&app, &reply, 4, &previous);
            (10.0, 4, reply)
        }
    };
    assert!(app.workspace.drafts.fields.is_empty());
    assert_eq!(app.workspace.document.revision, revision);
    assert_eq!(
        app.workspace.document.flowsheet.streams[&"stream-feed-b".into()].total_molar_flow_mol_s,
        feed_b
    );
    assert_eq!(before_run.get("error"), Some(&Value::Null));
    assert_eq!(before_run["project"], baseline["project"]);
    assert_eq!(owner.history().back(), Some(&previous));

    let completion = run_studio_worker(&f, &mut owner, &mut app);
    assert_ne!(completion.run_id, previous.run_id);
    assert_eq!(completion.diagnostic_code, None);
    let sequence = match state {
        BeforeRejection::Stale => 2,
        BeforeRejection::Current => 3,
    };
    assert_eq!(owner.history().len(), sequence as usize);
    assert_eq!(owner.history().back(), Some(&completion));
    request["steps"]
        .as_array_mut()
        .unwrap()
        .push(run_flow_step("retry", revision));
    request["queries"].as_array_mut().unwrap().push(json!({
        "id": "again", "query": {"kind": "results", "scope": "flow"}
    }));
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", reply["error"]);
    assert_eq!(reply["status"], "ok");
    assert_eq!(reply.get("error"), Some(&Value::Null));
    assert_eq!(reply["project"], baseline["project"]);
    let (retry, earlier) = reply["steps"].as_array().unwrap().split_last().unwrap();
    assert_eq!(earlier, before_run["steps"].as_array().unwrap());
    assert_run_receipt(&app, &completion, &reply, "retry", code);
    assert_eq!(retry["result"]["status"], "current");
    assert_dual_feed_balance(&app, &retry["result"], feed_b, revision, sequence);
    let (again, queries) = reply["queries"].as_array().unwrap().split_last().unwrap();
    assert_eq!(again["id"], "again");
    assert_eq!(again["value"], retry["result"]);
    assert_eq!(
        queries.last().unwrap(),
        baseline["queries"].as_array().unwrap().last().unwrap()
    );
    assert_recovery_diagnostic(&app, retry, revision);
    assert!(owner.try_close().is_ok());
    assert_eq!(fs::read(f.root.join(PROJECT)).unwrap(), SAVED);
}

fn assert_recovery_diagnostic(app: &AppState, retry: &Value, revision: u64) {
    let diagnostic = app
        .workspace
        .solve_session
        .latest_diagnostic
        .as_ref()
        .unwrap();
    assert_eq!(diagnostic.document_revision, revision);
    assert_eq!(diagnostic.highest_severity, rf_ui::DiagnosticSeverity::Info);
    assert_eq!(
        diagnostic.primary_code.as_deref(),
        Some("solver.execution_order")
    );
    assert_eq!(
        retry["diagnostic_code"],
        diagnostic.primary_code.as_deref().unwrap()
    );
    assert_eq!(retry["diagnostic"]["document_revision"], revision);
    assert_eq!(retry["diagnostic"]["severity"], "info");
    assert_eq!(retry["diagnostic"]["code"], retry["diagnostic_code"]);
    assert_eq!(retry["diagnostic"]["count"], diagnostic.diagnostic_count);
}

fn assert_retry_starts_from_disk(f: &Fixture, request: &Value, baseline: &Value) {
    let mut rejected = request.clone();
    rejected["steps"]
        .as_array_mut()
        .unwrap()
        .push(write_feed_b("bad", 3, -1.0));
    let (code, reply) = f.v3("execute", &rejected);
    assert_eq!(code, 3);
    assert_eq!(reply["error"]["code"], "action_rejected");
    assert_eq!(reply["error"]["details"]["reason"], "invalid_input");
    assert_eq!(reply["queries"], baseline["queries"]);

    let mut retry = request.clone();
    retry["steps"] = json!([write_feed_b("correct", 3, 10.0), run_flow_step("retry", 4)]);
    let (code, reply) = f.v3("execute", &retry);
    assert_eq!(code, 2);
    assert_eq!(reply["status"], "error");
    assert_eq!(reply["project"], baseline["project"]);
    assert_eq!(reply["project"]["flow_revision"], 2);
    assert_eq!(reply["error"]["code"], "record_conflict");
    assert_eq!(reply["error"]["step_id"], "correct");
    assert_eq!(
        reply["error"]["details"],
        json!({
            "owner": "document", "id": DOCUMENT, "expected": 3, "actual": 2
        })
    );
    assert_eq!(reply["steps"].as_array().unwrap().len(), 1);
    assert_eq!(reply["steps"][0]["error"], reply["error"]);
    assert_eq!(reply["steps"][0]["outcome"], "rejected");
    assert_eq!(
        reply["queries"][0]["value"],
        json!({"status":"missing", "reason":"no_result"})
    );
    let disk = load_project_app_state(&f.root.join(PROJECT)).unwrap();
    assert_eq!(
        disk.workspace.document.flowsheet.streams[&"stream-feed-b".into()].total_molar_flow_mol_s,
        3.0
    );
    assert_stream_queries(&disk, &reply);
}
