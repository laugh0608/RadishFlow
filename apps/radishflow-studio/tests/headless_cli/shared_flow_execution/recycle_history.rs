use super::v4_streams::*;
use super::*;
use radishflow_studio::{FlowResultGuard, FlowResultReview};
use rf_ui::project_query::{ProjectInputContext, ProjectQuery, ProjectQueryError};
use rf_ui::result_query::{FlowResultUnavailable, FlowResultView};
use rf_ui::variable_browser::{ValueSource, ValueState, VariableSection};
use rf_ui::{DiagnosticSeverity, DocumentHistoryDirection};

#[path = "recycle_history/branches.rs"]
mod branches;

const PROJECT_BYTES: &[u8] = include_bytes!(
    "../../../../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
);
const STOP_FEEDS: &str =
    include_str!("../../../../../examples/automation/stop-recycle-feeds-v4.request.json");
const STREAMS: [&str; 7] = [
    "s-bleed",
    "s-circulation",
    "s-fa",
    "s-fb",
    "s-fresh",
    "s-product",
    "s-recycle",
];
const NO_FEED: &str = "solver.partitioned.nonpositive_fresh_flow";

struct RecycleSession<'a> {
    fixture: &'a Fixture,
    owner: WorkspaceRunOwner,
    app: AppState,
    steps: Vec<Value>,
}

impl<'a> RecycleSession<'a> {
    fn new(fixture: &'a Fixture) -> Self {
        let path = fixture.root.join(PROJECT);
        fs::write(&path, PROJECT_BYTES).unwrap();
        let app = load_project_app_state(&path).unwrap();
        Self {
            fixture,
            app,
            owner: WorkspaceRunOwner::new(),
            steps: vec![],
        }
    }

    // v4 only queries the terminal state. Replay the same committed inputs
    // from disk in a fresh process, never a Studio command or a failure token.
    fn replay(&self, expected_code: i32) -> Value {
        let mut request: Value = serde_json::from_str(STOP_FEEDS).unwrap();
        request["project"] = json!(PROJECT);
        if self.steps.iter().any(|s| s["action"]["kind"] == "run_flow") {
            request["flow_resources"]["cache_root"] = json!("cache");
            request["flow_resources"]["auth_cache_index"] = json!("index.json");
        } else {
            request.as_object_mut().unwrap().remove("flow_resources");
        }
        request["steps"] = json!(self.steps);
        let mut queries = stream_queries(&STREAMS);
        queries.push(json!({"id":"again", "query":{"kind":"results", "scope":"flow"}}));
        request["queries"] = Value::Array(queries);
        let (code, reply) = self.fixture.v3("execute", &request);
        assert_eq!(code, expected_code, "{}", reply["error"]);
        assert_eq!(reply["schema_version"], 4);
        for key in ["document_id", "file_sha256"] {
            assert_eq!(reply["project"][key], request["expected_project"][key]);
        }
        assert_eq!(reply["project"]["flow_revision"], 0);
        let steps = reply["steps"].as_array().unwrap();
        assert_eq!(steps.len(), self.steps.len());
        for (step, expected) in steps.iter().zip(&self.steps) {
            assert_eq!(step["id"], expected["id"]);
            let revision = &expected["action"]["expected_revision"];
            if expected["action"]["kind"] == "write" {
                assert_eq!(step["outcome"], "committed");
                assert_eq!(step["before_revision"], *revision);
                assert_eq!(step["after_revision"], revision.as_u64().unwrap() + 1);
                assert_eq!(
                    step["effect"]["target"]["object"]["stream"],
                    expected["action"]["target"]["object"]["stream"]["id"]
                );
            } else {
                let origin = &step["result"]["origin"];
                assert_eq!(origin["revision"], *revision);
                assert_eq!(origin["execution"]["step"], step["id"]);
                assert_eq!(step["plan_revision"], 0);
            }
        }
        let (again, previous) = reply["queries"].as_array().unwrap().split_last().unwrap();
        let flow = &previous[0]["value"];
        assert_eq!(again["id"], "again");
        assert_eq!(again["value"], *flow);
        let plan = previous.last().unwrap();
        assert_eq!(plan["id"], "plan");
        assert_eq!(plan["value"]["ready"], true);
        assert_eq!(plan["value"]["plan_revision"], 0);
        assert_eq!(
            plan["value"]["configuration"]["method"],
            "radishflow.partitioned-sm/1"
        );
        assert_eq!(self.app.workspace.flow_plan.revision(), 0);
        check_recycle_fields(&self.app, &reply);
        reply
    }

    fn check_write(
        &mut self,
        id: &str,
        stream: &str,
        flow: f64,
        previous: Option<&WorkspaceRunSummary>,
    ) {
        let workspace = &self.app.workspace;
        let revision = workspace.document.revision;
        assert_eq!(
            workspace.document.flowsheet.streams[&stream.into()].total_molar_flow_mol_s,
            flow
        );
        assert_eq!(workspace.solve_session.status, RunStatus::Dirty);
        assert!(workspace.solve_session.latest_diagnostic.is_none());
        assert!(workspace.partitioned_failure_evidence().is_none());
        self.steps
            .push(write_molar_flow(id, stream, revision - 1, flow));
        let reply = self.replay(0);
        let flow = &reply["queries"][0]["value"];
        if let Some(last_success) = previous {
            assert_stale_after_write(&self.app, &reply, revision, last_success);
            assert_ne!(
                last_success.qualification,
                workspace.flow_execution_qualification()
            );
        } else {
            assert!(matches!(
                workspace.flow_result(),
                FlowResultView::Missing {
                    reason: FlowResultUnavailable::NoResult
                }
            ));
            assert_eq!(*flow, json!({"status":"missing", "reason":"no_result"}));
        }
    }

    fn solve(&mut self, id: &str, expected_sequence: Option<u64>) -> WorkspaceRunSummary {
        let revision = self.app.workspace.document.revision;
        let summary = run_studio_worker(self.fixture, &mut self.owner, &mut self.app);
        self.steps.push(run_flow_step(id, revision));
        let code = if expected_sequence.is_some() { 0 } else { 4 };
        let reply = self.replay(code);
        assert_run_receipt(&self.app, &summary, &reply, id, code);
        let workspace = &self.app.workspace;
        let diagnostic = workspace.solve_session.latest_diagnostic.as_ref().unwrap();
        assert_eq!(diagnostic.document_revision, revision);
        assert_eq!(diagnostic.diagnostic_count, 1);
        assert!(diagnostic.related_unit_ids.is_empty());
        assert!(diagnostic.related_stream_ids.is_empty());
        assert!(diagnostic.related_port_targets.is_empty());
        assert_eq!(summary.diagnostic_code, diagnostic.primary_code);
        let step = reply["steps"].as_array().unwrap().last().unwrap();
        assert_eq!(step["diagnostic_code"], json!(diagnostic.primary_code));
        assert_eq!(
            step["diagnostic"],
            json!({
                "document_revision":revision, "count":1, "code":diagnostic.primary_code,
                "severity": if code == 0 {"info"} else {"error"},
                "message":diagnostic.primary_message, "ports":[], "unit_ids":[], "stream_ids":[]
            })
        );
        let flow = &step["result"];
        if let Some(sequence) = expected_sequence {
            let Some(FlowResultRecord::Partitioned(snapshot)) = latest_snapshot(workspace) else {
                panic!("expected partitioned result");
            };
            assert_eq!(
                (snapshot.document_revision, snapshot.sequence),
                (revision, sequence)
            );
            assert_eq!(&snapshot.summary, diagnostic);
            assert_eq!(diagnostic.highest_severity, DiagnosticSeverity::Info);
            assert!(workspace.partitioned_failure_evidence().is_none());
            assert_eq!(flow["status"], "current");
            assert_eq!(flow["blocks"].as_array().unwrap().len(), 5);
            assert_eq!(flow["streams"].as_array().unwrap().len(), STREAMS.len());
            for stream in flow["streams"].as_array().unwrap() {
                let id = stream["id"].as_str().unwrap();
                let calculated = &snapshot.result.streams[&id.into()];
                assert_si_value(
                    stream["total_molar_flow_mol_s"].as_f64(),
                    Some(calculated.total_molar_flow_mol_s),
                );
            }
        } else {
            assert_eq!(reply["error"]["code"], "run_failed");
            assert_eq!(reply["error"]["step_id"], id);
            assert_eq!(diagnostic.highest_severity, DiagnosticSeverity::Error);
            assert_eq!(diagnostic.primary_code.as_deref(), Some(NO_FEED));
            let evidence = workspace.partitioned_failure_evidence().unwrap();
            assert_eq!(evidence.error.context().diagnostic_code(), Some(NO_FEED));
            assert_eq!(evidence.costs.local_unit_calls, 0);
            assert_eq!(flow["status"], "failed");
            assert_eq!(flow["diagnostic"], step["diagnostic"]);
            assert_eq!(
                flow["diagnostic_evidence"]["failure_kind"],
                "initialization"
            );
            assert_eq!(flow["diagnostic_evidence"]["costs"]["local_unit_calls"], 0);
            // Failure terminates this process. Later prefixes include only
            // the previous successful runs and formal input changes.
            self.steps.pop();
        }
        summary
    }
}

fn check_recycle_fields(app: &AppState, reply: &Value) {
    let workspace = &app.workspace;
    let current = latest_snapshot(workspace);
    let snapshot = current.or_else(|| rf_ui::stale_snapshot(workspace));
    let flow = &reply["queries"][0]["value"];
    if current.is_none() {
        for key in ["fields", "blocks", "streams"] {
            assert!(flow.get(key).is_none(), "{key} must not leak");
        }
    }
    if workspace.partitioned_failure_evidence().is_none() {
        assert!(flow.get("diagnostic").is_none());
        assert!(flow.get("diagnostic_evidence").is_none());
    }
    let solved = snapshot.map(|record| {
        let FlowResultRecord::Partitioned(s) = record else {
            panic!("expected a fixed-temperature recycle snapshot")
        };
        &s.result.streams
    });
    let count = check_streams(app, reply, &STREAMS, |id, rows| {
        let results: Vec<_> = rows
            .iter()
            .filter(|r| r.id.section == VariableSection::Results)
            .collect();
        // Phase fields belong to the last successful solve, even when the
        // current inputs put a different feed back into service.
        let with_phase = solved.is_some_and(|streams| !streams[&id.into()].phases.is_empty());
        assert_eq!(results.len(), if with_phase { 9 } else { 5 }, "{id}");
        if let Some(s) = current {
            for row in results {
                assert_eq!(row.state, ValueState::Valid);
                assert!(row.value.is_some());
                assert_eq!(
                    row.source,
                    ValueSource::SolveResult {
                        snapshot: s.id.clone(),
                        revision: s.document_revision,
                        sequence: s.sequence,
                    }
                );
            }
        }
    });
    // Two different inputs can have the same revision and snapshot name.
    // Only the supplying feeds of the referenced run have phase fields.
    let expected = solved.map_or(35, |streams| {
        let both = ["s-fa", "s-fb"]
            .iter()
            .all(|id| streams[&(*id).into()].total_molar_flow_mol_s > 0.0);
        if both { 63 } else { 59 }
    });
    assert_eq!(count, expected);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunHistory {
    NoPriorSuccess,
    SingleFeed,
    RerunAfterUndo,
}

#[test]
fn both_stop_orders_match_v4_through_failure_undo_redo_and_manual_recovery() {
    check_history("s-fa", "s-fb", RunHistory::SingleFeed);
    check_history("s-fb", "s-fa", RunHistory::SingleFeed);
}

#[test]
fn failure_before_any_success_matches_v4_without_a_stale_origin() {
    check_history("s-fa", "s-fb", RunHistory::NoPriorSuccess);
}

#[test]
fn solving_after_undo_keeps_redo_and_replaces_the_previous_source() {
    check_history("s-fb", "s-fa", RunHistory::RerunAfterUndo);
}

struct UndoneStop {
    command: rf_ui::DocumentCommand,
    stopped_context: ProjectInputContext,
    previous: Option<WorkspaceRunSummary>,
    failure: WorkspaceRunSummary,
    failed: FlowResultGuard,
}

fn stop_and_undo(
    session: &mut RecycleSession<'_>,
    first: &str,
    second: &str,
    with_history: bool,
) -> UndoneStop {
    let feed =
        session.app.workspace.document.flowsheet.streams[&second.into()].total_molar_flow_mol_s;
    if with_history {
        session.solve("both", Some(1));
    }
    let stop = commit_molar_flow(&mut session.app, first, 0.0).unwrap();
    assert_eq!(stop.revision, 1);
    session
        .steps
        .push(write_molar_flow("stop_first", first, 0, 0.0));
    let previous = with_history.then(|| session.solve("single", Some(2)));
    let single_context = ProjectQuery::new(&session.app.workspace).input_context();

    let stop = commit_molar_flow(&mut session.app, second, 0.0).unwrap();
    assert_eq!(stop.revision, 2);
    session.check_write("stop_second", second, 0.0, previous.as_ref());
    let stopped_context = ProjectQuery::new(&session.app.workspace).input_context();
    let failure = session.solve("empty", None);
    let failed = FlowResultReview::capture(&session.app.workspace)
        .guard
        .unwrap();
    assert!(failed.is_current_failure(&session.app.workspace));
    let successes = if with_history { 2 } else { 0 };
    assert_eq!(session.app.workspace.snapshot_history.len(), successes);

    let undo = session
        .app
        .undo_document_command(UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(undo.direction, DocumentHistoryDirection::Undo);
    assert_eq!(undo.revision, 3);
    assert_eq!(undo.command, stop.command);
    assert!(matches!(
        ProjectQuery::with_context(&session.app.workspace, &single_context),
        Err(ProjectQueryError::InputContextChanged)
    ));
    assert!(!failed.is_current_failure(&session.app.workspace));
    session.check_write("revert", second, feed, previous.as_ref());

    assert!(session.app.workspace.command_history.can_redo());
    UndoneStop {
        command: stop.command,
        stopped_context,
        previous,
        failure,
        failed,
    }
}

fn check_history(first: &str, second: &str, history: RunHistory) {
    let fixture = Fixture::new();
    let mut session = RecycleSession::new(&fixture);
    let plan = session.app.workspace.flow_plan.clone();
    let with_history = history != RunHistory::NoPriorSuccess;
    let UndoneStop {
        command,
        stopped_context,
        mut previous,
        failure,
        failed,
    } = stop_and_undo(&mut session, first, second, with_history);
    let mut successes = if with_history { 2 } else { 0 };
    if history == RunHistory::RerunAfterUndo {
        let recomputed = session.solve("recomputed", Some(3));
        assert_ne!(recomputed.run_id, previous.unwrap().run_id);
        previous = Some(recomputed);
        successes += 1;
    }
    assert!(session.app.workspace.command_history.can_redo());
    let redo = session
        .app
        .redo_document_command(UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(redo.direction, DocumentHistoryDirection::Redo);
    assert_eq!(redo.revision, 4);
    assert_eq!(redo.command, command);
    assert!(matches!(
        ProjectQuery::with_context(&session.app.workspace, &stopped_context),
        Err(ProjectQueryError::InputContextChanged)
    ));
    assert!(!failed.is_current_failure(&session.app.workspace));
    session.check_write("reapply", second, 0.0, previous.as_ref());
    assert_eq!(session.app.workspace.command_history.len(), 2);
    assert_eq!(session.owner.history().len(), successes + 1);

    if history == RunHistory::RerunAfterUndo {
        // A second failure at the same revision has the same diagnostic.
        // Only its own guard may act on it. Neither attempt consumes a snapshot.
        let repeated = session.solve("empty_again", None);
        let guard = FlowResultReview::capture(&session.app.workspace)
            .guard
            .unwrap();
        assert!(guard.is_current_failure(&session.app.workspace));
        let retry = session.solve("retry", None);
        assert_eq!(retry.qualification, repeated.qualification);
        assert_ne!(retry.run_id, repeated.run_id);
        assert!(!guard.is_current_failure(&session.app.workspace));
        assert!(!failed.is_current_failure(&session.app.workspace));
        assert_eq!(session.app.workspace.snapshot_history.len(), successes);
    }
    let restored = commit_molar_flow(&mut session.app, first, 4.0).unwrap();
    assert_eq!(restored.revision, 5);
    session.check_write("restore", first, 4.0, previous.as_ref());
    let new = session.solve("restored", Some(successes as u64 + 1));
    assert_ne!(new.run_id, failure.run_id);
    assert!(!failed.is_current_failure(&session.app.workspace));
    assert_eq!(session.app.workspace.flow_plan, plan);
    assert_eq!(session.app.workspace.command_history.len(), 3);
    let summary = session
        .owner
        .history()
        .iter()
        .find(|s| s.run_id == failure.run_id)
        .unwrap();
    assert_eq!(summary.diagnostic_code.as_deref(), Some(NO_FEED));
    assert!(session.owner.try_close().is_ok());
    assert_eq!(
        fs::read(session.fixture.root.join(PROJECT)).unwrap(),
        PROJECT_BYTES
    );
}
