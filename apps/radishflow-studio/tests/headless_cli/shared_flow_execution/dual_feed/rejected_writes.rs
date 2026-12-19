use super::*;
use radishflow_studio::{StudioWorkspaceRunBlockedReason, WorkspaceRunBlock};
use rf_ui::project_query::ProjectQueryError;
use rf_ui::{
    DraftValidationState, DraftValue, InspectorTarget, NumericEditError, StreamInspectorDraftField,
};

#[test]
fn rejected_feed_writes_preserve_the_stale_source_until_a_rerun() {
    check_rejected_writes(false);
}

#[test]
fn rejected_feed_writes_preserve_the_current_run_and_fields() {
    check_rejected_writes(true);
}

fn check_rejected_writes(rerun: bool) {
    let f = Fixture::new();
    let path = f.root.join(PROJECT);
    fs::write(&path, SAVED).unwrap();
    let mut app = load_project_app_state(&path).unwrap();
    let mut owner = WorkspaceRunOwner::new();
    let initial = run_studio_worker(&f, &mut owner, &mut app);
    let old_input = ProjectQuery::new(&app.workspace).input_context();
    assert_eq!(commit_feed_b(&mut app, 7.0).unwrap().revision, 3);

    // Keep the same committed inputs in both cases. Only the second solve
    // changes which result the following queries are allowed to read.
    let mut request = run_request(PROJECT, 2, &rf_store::sha256_hex(SAVED));
    let steps = request["steps"].as_array_mut().unwrap();
    steps.push(write_feed_b("raise", 2, 7.0));
    let mut solve = steps[0].clone();
    solve["action"]["expected_revision"] = json!(3);
    if rerun {
        solve["id"] = json!("higher");
        steps.push(solve.clone());
    }
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    if rerun {
        let higher = run_studio_worker(&f, &mut owner, &mut app);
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
    solve["id"] = json!("skipped");
    assert_cli_rejections(&f, request, solve, &baseline);
    assert_studio_rejections(&f, &mut owner, &app, &baseline);
    assert!(owner.try_close().is_ok());
    assert_eq!(fs::read(&path).unwrap(), SAVED);
}

fn assert_cli_rejections(f: &Fixture, mut request: Value, solve: Value, baseline: &Value) {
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
            solve.clone(),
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

fn assert_studio_rejections(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    app: &AppState,
    baseline: &Value,
) {
    let stream = rf_types::StreamId::new("stream-feed-b");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    let history = owner.history().clone();
    for (raw, validation) in [
        ("10 mol/s", DraftValidationState::Valid),
        ("-1 mol/s", DraftValidationState::Invalid),
    ] {
        let mut copy = app.clone();
        copy.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
        let first = copy
            .update_stream_inspector_draft(&stream, field.clone(), "9 mol/s")
            .unwrap();
        let DraftValue::Numeric(session) = &copy.workspace.drafts.fields[&first.key] else {
            panic!("expected numeric flow draft");
        };
        let id = session.variable().clone();
        let old = session.generation();
        let latest = copy
            .update_stream_inspector_draft(&stream, field.clone(), raw)
            .unwrap();
        assert_eq!(latest.validation, validation);
        let session = copy.workspace.numeric_edit(&id).unwrap();
        assert_eq!(session.raw_text(), raw);
        let generation = session.generation();
        assert_ne!(generation, old);
        let pending = copy.clone();
        // Studio guards delayed apply events by draft generation.
        assert_eq!(
            copy.commit_numeric_edit(&id, old, UNIX_EPOCH),
            Err(NumericEditError::StaleGeneration {
                expected: old,
                actual: generation
            })
        );
        if validation == DraftValidationState::Invalid {
            assert!(matches!(
                copy.commit_numeric_edit(&id, generation, UNIX_EPOCH),
                Err(NumericEditError::Rejected(_))
            ));
            assert!(
                copy.commit_stream_inspector_draft(&stream, field.clone(), UNIX_EPOCH)
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(copy, pending);
        let WorkspaceRunSubmission::Blocked(WorkspaceRunBlock::Preflight(block)) =
            submit_studio_worker(f, owner, &mut copy)
        else {
            panic!("expected inspector draft to block the manual run");
        };
        assert_eq!(
            block.reason,
            StudioWorkspaceRunBlockedReason::PendingInspectorDrafts
        );
        assert!(owner.is_idle());
        assert_eq!(owner.history(), &history);
        assert_eq!(copy, pending);
        assert_stream_queries(&copy, baseline);
    }
}
