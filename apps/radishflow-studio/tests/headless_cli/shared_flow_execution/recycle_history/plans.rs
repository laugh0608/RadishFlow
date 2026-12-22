//! Same physical r4 input in every branch. The applied plan can change without
//! invalidating an input query or moving the document's command cursor.
use super::*;
use rf_solver::partitioned::PartitionedFailureKind;
use rf_ui::flow_plan::{FlowPlanCommand, FlowPlanConfiguration, FlowPlanEditContext};

const LIMIT: &str = "solver.partitioned.iteration_limit";

fn single_feed<'a>(
    fixture: &'a Fixture,
    first: &str,
    second: &str,
) -> (RecycleSession<'a>, WorkspaceRunSummary) {
    let mut session = RecycleSession::new(fixture);
    let undo = stop_and_undo(&mut session, first, second, true);
    session.replace_stop(second, &undo);
    assert_eq!(session.app.workspace.flow_plan.revision(), 0);
    (session, undo.previous.unwrap())
}

fn budget(app: &AppState, limit: usize) -> FlowPlanCommand {
    let mut plan = app.workspace.flow_plan.current().clone();
    let FlowPlanConfiguration::Partitioned(options) = &mut plan else {
        panic!("expected partitioned plan")
    };
    options.max_iteration_evaluations = limit;
    FlowPlanCommand::Apply(plan)
}

fn change_plan(app: &mut AppState, command: FlowPlanCommand) {
    let w = &mut app.workspace;
    let plan = FlowPlanEditContext::capture(w);
    let input = ProjectQuery::new(w).input_context();
    let checkpoint = w.input_edit_checkpoint();
    let qualification = w.flow_execution_qualification();
    let history = w.command_history.clone();
    let document_revision = w.document.revision;
    let revision = w.flow_plan.revision();

    assert!(w.apply_flow_plan(&plan, command).unwrap());
    assert_eq!(w.flow_plan.revision(), revision + 1);
    assert!(!plan.is_current(w));
    let now = w.flow_execution_qualification();
    assert!(qualification.input.same_input(&now.input));
    assert_ne!(qualification.input, now.input);
    assert_ne!(qualification.plan, now.plan);
    assert!(!qualification.same_input(&now));
    assert_eq!(w.document.revision, document_revision);
    assert_eq!(w.command_history, history);
    assert!(checkpoint.matches(w));
    input.validate(w).unwrap();
    assert!(w.pending_flow_run().is_none());
    assert_eq!(w.solve_session.status, RunStatus::Dirty);
    assert!(w.solve_session.latest_diagnostic.is_none());
    assert!(w.partitioned_failure_evidence().is_none());
    assert!(FlowResultReview::capture(w).guard.is_none());
}

fn digest(review: &FlowResultReview) -> &str {
    let execution = review.origin.as_ref().unwrap().execution().unwrap();
    &execution.plan.as_ref().unwrap().configuration_sha256
}

fn plan_query(reply: &Value) -> &Value {
    let query = &reply["queries"][STREAMS.len() + 1];
    assert_eq!(query["id"], "plan");
    &query["value"]
}

impl RecycleSession<'_> {
    // Mirror a Studio plan change or history action with an explicit
    // configuration in v4. The next CLI prefix omits any failed run.
    fn configure(&mut self, id: &str, command: FlowPlanCommand, original: &Value) -> Value {
        let before = self.app.workspace.flow_plan.revision();
        change_plan(&mut self.app, command);
        let FlowPlanConfiguration::Partitioned(options) = self.app.workspace.flow_plan.current()
        else {
            unreachable!()
        };
        let mut plan = original.clone();
        plan["max_iteration_evaluations"] = json!(options.max_iteration_evaluations);
        self.steps
            .push(json!({"id":id,"action":{"kind":"configure_flow_plan",
            "expected_plan_revision":before,"plan":plan}}));
        let reply = self.replay(0);
        let step = reply["steps"].as_array().unwrap().last().unwrap();
        assert_eq!(step["outcome"], "committed");
        assert_eq!(&step["plan"], plan_query(&reply));
        assert_eq!(step["plan"]["simulation_dirty"], plan != *original);
        reply
    }

    fn check_stale_plan(&self, reply: &Value, previous: &WorkspaceRunSummary) {
        let w = &self.app.workspace;
        let FlowResultView::Stale {
            origin: Some(origin),
            reason: FlowResultUnavailable::PlanChanged,
        } = w.flow_result()
        else {
            panic!("expected stale result after changing the plan")
        };
        assert!(origin.current_for(&previous.qualification));
        let execution = origin.execution().unwrap();
        assert_eq!(execution.run_id, previous.run_id);
        let success = reply["steps"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|s| s["terminal"] == "succeeded")
            .unwrap();
        // v4 keeps plan evidence in the original receipt. The stale projection
        // identifies the producer but never copies its plan or numerical fields.
        let mut expected = success["result"]["origin"].clone();
        let plan = expected["execution"]
            .as_object_mut()
            .unwrap()
            .remove("plan")
            .unwrap();
        assert_eq!(
            plan["configuration_sha256"],
            execution.plan.as_ref().unwrap().configuration_sha256
        );
        assert_eq!(
            reply["queries"][0]["value"],
            json!({
                "status":"stale", "reason":"plan_changed", "origin":expected
            })
        );
    }

    fn solve_at_limit(&mut self) {
        let count = self.app.workspace.snapshot_history.len();
        let (summary, reply) = self.run_with_receipt("trial", 4);
        let w = &self.app.workspace;
        assert_eq!(w.snapshot_history.len(), count);
        assert_eq!(summary.diagnostic_code.as_deref(), Some(LIMIT));
        let diagnostic = w.solve_session.latest_diagnostic.as_ref().unwrap();
        assert_eq!(diagnostic.primary_code.as_deref(), Some(LIMIT));
        assert_eq!(diagnostic.highest_severity, DiagnosticSeverity::Error);
        assert_eq!(
            diagnostic.related_unit_ids,
            ["mixer-2".into(), "splitter-1".into()]
        );
        assert_eq!(diagnostic.related_stream_ids, ["s-recycle".into()]);
        let failed = w.partitioned_failure_evidence().unwrap();
        assert_eq!(failed.kind, PartitionedFailureKind::IterationLimit);
        assert_eq!(failed.error.context().diagnostic_code(), Some(LIMIT));
        assert_eq!(failed.completed_blocks.len(), 3);
        assert_eq!(
            (
                failed.costs.iteration_evaluations,
                failed.costs.verification_evaluations
            ),
            (47, 0)
        );
        let step = reply["steps"].as_array().unwrap().last().unwrap();
        assert_eq!(step["diagnostic_code"], LIMIT);
        assert_eq!(
            step["diagnostic"],
            json!({
                "document_revision":4,"count":1,"code":LIMIT,"severity":"error",
                "message":diagnostic.primary_message,"ports":[],
                "unit_ids":["mixer-2","splitter-1"],"stream_ids":["s-recycle"]
            })
        );
        let result = &step["result"];
        assert_eq!(result["status"], "failed");
        assert_eq!(result["diagnostic"], step["diagnostic"]);
        let wire = &result["diagnostic_evidence"];
        assert_eq!(wire["failure_kind"], "iteration_limit");
        assert_eq!(wire["completed_blocks"].as_array().unwrap().len(), 3);
        assert_eq!(wire["costs"]["iteration_evaluations"], 47);
        assert_eq!(wire["costs"]["verification_evaluations"], 0);
        assert_eq!(
            wire["stage"]["residual"],
            wire["active_recycle"]["residual_trace"][46]
        );
        check_trace(
            failed.active_recycle.as_ref().unwrap(),
            &wire["active_recycle"],
        );
    }
}

#[derive(Clone, Copy)]
enum PreviousSuccess {
    BeforeReplacement,
    SameInput,
}

fn check_branches(first: &str, second: &str, prior: PreviousSuccess) {
    let fixture = Fixture::new();
    let (mut base, single) = single_feed(&fixture, first, second);
    let (previous, next_sequence) = match prior {
        PreviousSuccess::BeforeReplacement => (single, 3),
        PreviousSuccess::SameInput => (base.solve("baseline", Some(3)), 4),
    };
    let original = plan_query(&base.replay(0))["configuration"].clone();
    assert_eq!(original["max_iteration_evaluations"], 500);
    let initial = FlowResultReview::capture(&base.app.workspace);
    let mut limited = base.fork();
    let mut accepted = base.fork();
    for (branch, limit) in [(&mut limited, 47), (&mut accepted, 48)] {
        let reply = branch.configure("budget", budget(&base.app, limit), &original);
        branch.check_stale_plan(&reply, &previous);
        assert_eq!(branch.app.workspace.flow_plan.revision(), 1);
    }
    let low = limited.app.workspace.flow_execution_qualification();
    let high = accepted.app.workspace.flow_execution_qualification();
    assert!(low.input.same_input(&high.input));
    assert_ne!(low.plan, high.plan);
    limited.solve_at_limit();
    let success = accepted.solve("trial", Some(next_sequence));
    assert_supply(&accepted.app, 4.0);
    let failed = &limited.app.workspace;
    let current = &accepted.app.workspace;
    let failure = FlowResultReview::capture(failed);
    let result = FlowResultReview::capture(current);
    assert_ne!(digest(&failure), digest(&result));
    for (review, own, other) in [(&failure, failed, current), (&result, current, failed)] {
        assert_ne!(digest(review), digest(&initial));
        let guard = review.guard.as_ref().unwrap();
        assert!(guard.is_current(own));
        assert!(!guard.is_current(other));
    }
    let prefix = &failed
        .partitioned_failure_evidence()
        .unwrap()
        .active_recycle
        .as_ref()
        .unwrap()
        .residual_trace;
    let Some(FlowResultRecord::Partitioned(snapshot)) = latest_snapshot(current) else {
        panic!("missing successful trial")
    };
    let report = snapshot.result.blocks[3].recycle.as_ref().unwrap();
    assert_eq!(
        (
            report.iteration_evaluations,
            report.verification_evaluations
        ),
        (48, 1)
    );
    assert_eq!(report.residual_trace.len(), 49);
    assert_eq!(prefix, &report.residual_trace[..47]);
    assert_eq!(report.residual_trace[47].phase, EvaluationPhase::Iteration);
    assert_eq!(
        report.residual_trace[48].phase,
        EvaluationPhase::Verification
    );

    for (branch, source, old, sequence) in [
        (&mut limited, &previous, &failure, next_sequence),
        (&mut accepted, &success, &result, next_sequence + 1),
    ] {
        let reply = branch.configure("restore", FlowPlanCommand::RestoreSaved, &original);
        branch.check_stale_plan(&reply, source);
        let w = &branch.app.workspace;
        assert_eq!(w.document, base.app.workspace.document);
        assert_eq!(w.flow_plan.revision(), 2);
        assert_eq!(
            w.flow_plan.current(),
            base.app.workspace.flow_plan.current()
        );
        assert_ne!(
            w.flow_plan.generation(),
            base.app.workspace.flow_plan.generation()
        );
        let guard = old.guard.as_ref().unwrap();
        assert!(!guard.is_current(w));
        let rerun = branch.solve("restored", Some(sequence));
        assert_ne!(rerun.run_id, source.run_id);
        let w = &branch.app.workspace;
        let restored = FlowResultReview::capture(w);
        assert_eq!(digest(&restored), digest(&initial));
        assert!(!guard.is_current(w));
        if let Some(guard) = &initial.guard {
            assert!(!guard.is_current(w));
        }
        assert_supply(&branch.app, 4.0);
    }
    for session in [base, limited, accepted] {
        assert!(session.owner.try_close().is_ok());
    }
    assert_eq!(fs::read(fixture.root.join(PROJECT)).unwrap(), PROJECT_BYTES);
}

#[test]
fn v4_plan_branches_and_restore_keep_the_last_success_until_an_explicit_rerun() {
    for (first, second) in [("s-fa", "s-fb"), ("s-fb", "s-fa")] {
        check_branches(first, second, PreviousSuccess::BeforeReplacement);
    }
}

#[test]
fn v4_restoring_the_original_digest_does_not_revive_a_same_input_snapshot() {
    for (first, second) in [("s-fa", "s-fb"), ("s-fb", "s-fa")] {
        check_branches(first, second, PreviousSuccess::SameInput);
    }
}

#[test]
fn a_budget_failure_without_a_previous_success_restores_no_snapshot() {
    let fixture = Fixture::new();
    let mut branch = RecycleSession::new(&fixture);
    let undo = stop_and_undo(&mut branch, "s-fb", "s-fa", false);
    branch.replace_stop("s-fa", &undo);
    let initial = branch.replay(0);
    let original = &plan_query(&initial)["configuration"];
    let change = budget(&branch.app, 47);
    let applied = branch.configure("budget", change, original);
    branch.solve_at_limit();
    let failed = FlowResultReview::capture(&branch.app.workspace)
        .guard
        .unwrap();
    let restored = branch.configure("restore", FlowPlanCommand::RestoreSaved, original);
    for reply in [&initial, &applied, &restored] {
        assert_eq!(
            reply["queries"][0]["value"],
            json!({"status":"missing","reason":"no_result"})
        );
    }
    let w = &branch.app.workspace;
    assert!(w.snapshot_history.is_empty());
    assert!(!failed.is_current_failure(w));
    assert!(matches!(
        w.flow_result(),
        FlowResultView::Missing {
            reason: FlowResultUnavailable::NoResult
        }
    ));
    branch.solve("restored", Some(1));
    assert_supply(&branch.app, 4.0);
    assert!(branch.owner.try_close().is_ok());
}

// A start captured for another generation is rejected even if both editors
// display the same revision, snapshot name and configuration.
fn check_old_requests(source: &AppState, target: &mut AppState) {
    let a = &source.workspace;
    let b = &target.workspace;
    assert_eq!(a.document, b.document);
    assert!(
        a.flow_run_qualification()
            .same_input(&b.flow_run_qualification())
    );
    let context = FlowPlanEditContext::capture(a);
    assert!(!context.is_current(b));
    let old = build_workspace_solve_request(source, PACKAGE).unwrap();
    let local = build_workspace_solve_request(target, PACKAGE).unwrap();
    assert_eq!(old.snapshot_id, local.snapshot_id);
    assert_eq!(old.sequence, local.sequence);
    assert_ne!(old.expected_plan, local.expected_plan);

    let before = target.clone();
    let err = target
        .workspace
        .apply_flow_plan(&context, FlowPlanCommand::RestoreSaved)
        .unwrap_err();
    assert_eq!(
        err.context().diagnostic_code(),
        Some("flow.plan.context_changed")
    );
    let Err(err) = prepare_workspace_solve(target, &old) else {
        panic!("a stale request registered a run");
    };
    assert_eq!(
        err.context().diagnostic_code(),
        Some("workspace.run.plan_changed")
    );
    assert_eq!(*target, before);
}

#[test]
fn even_identical_applied_plans_reject_foreign_starts_and_late_completions() {
    let fixture = Fixture::new();
    let (base, _) = single_feed(&fixture, "s-fa", "s-fb");
    let apply = |limit| {
        let mut app = base.app.clone();
        change_plan(&mut app, budget(&base.app, limit));
        assert_eq!(app.workspace.flow_plan.revision(), 1);
        app
    };
    for (left, right) in [(47, 48), (48, 48), (47, 47)] {
        let a = apply(left);
        let b = apply(right);
        let publish = |source: &AppState, target: &AppState, from, to| {
            let mut recipient = target.clone();
            let expected = (to == 47).then_some(LIMIT);
            let mut pending = compute_pending(&fixture, &mut recipient, expected);
            check_old_requests(source, &mut recipient);
            assert_eq!(
                complete_workspace_solve(&mut recipient, &mut pending),
                FlowRunDisposition::Applied
            );
            let actual = check_cross_publication(
                &fixture,
                (source, (from == 47).then_some(LIMIT)),
                (target, expected),
                Reason::PlanChanged,
            );
            FlowResultReview::capture(&actual.workspace)
        };
        let ra = publish(&b, &a, right, left);
        let rb = publish(&a, &b, left, right);
        assert_eq!(digest(&ra) == digest(&rb), left == right);
    }
    assert!(base.owner.try_close().is_ok());
}

#[test]
fn restore_undo_and_redo_do_not_reauthorize_an_unpublished_result() {
    let fixture = Fixture::new();
    let (base, _) = single_feed(&fixture, "s-fb", "s-fa");
    for limit in [47, 48] {
        let mut app = base.app.clone();
        let mut original = compute_pending(&fixture, &mut app, None);
        change_plan(&mut app, budget(&base.app, limit));
        let edited = app.clone();
        let mut trial = compute_pending(&fixture, &mut app, (limit == 47).then_some(LIMIT));
        change_plan(&mut app, FlowPlanCommand::Undo);
        assert_eq!(
            app.workspace.flow_plan.current(),
            base.app.workspace.flow_plan.current()
        );
        assert_eq!(app.workspace.flow_plan.revision(), 2);
        assert!(!app.workspace.flow_plan.is_dirty());
        check_old_requests(&base.app, &mut app);
        reject(&mut app, &mut original, Reason::PlanChanged);
        change_plan(&mut app, FlowPlanCommand::Redo);
        assert_eq!(
            app.workspace.flow_plan.current(),
            edited.workspace.flow_plan.current()
        );
        assert_eq!(app.workspace.flow_plan.revision(), 3);
        check_old_requests(&edited, &mut app);
        reject(&mut app, &mut trial, Reason::PlanChanged);
        let mut replay = compute_pending(&fixture, &mut app, (limit == 47).then_some(LIMIT));
        change_plan(&mut app, FlowPlanCommand::RestoreSaved);
        let mut live = compute_pending(&fixture, &mut app, None);
        reject(&mut app, &mut replay, Reason::PlanChanged);
        assert_eq!(
            complete_workspace_solve(&mut app, &mut live),
            FlowRunDisposition::Applied
        );
        assert_eq!(latest_snapshot(&app.workspace).unwrap().sequence, 3);
        assert_supply(&app, 4.0);
    }
    assert!(base.owner.try_close().is_ok());
}

#[test]
fn equal_or_rejected_plans_preserve_pending_success_failure_and_redo() {
    let fixture = Fixture::new();
    let (base, _) = single_feed(&fixture, "s-fa", "s-fb");
    for limit in [47, 48] {
        let mut app = base.app.clone();
        change_plan(&mut app, budget(&base.app, limit));
        change_plan(&mut app, FlowPlanCommand::RestoreSaved);
        change_plan(&mut app, FlowPlanCommand::Undo);
        assert!(app.workspace.flow_plan.can_redo());
        let mut done = compute_pending(&fixture, &mut app, (limit == 47).then_some(LIMIT));
        let context = FlowPlanEditContext::capture(&app.workspace);
        let check = |app: &mut AppState| {
            let before = app.clone();
            assert!(
                !app.workspace
                    .apply_flow_plan(&context, budget(&before, limit))
                    .unwrap()
            );
            assert_eq!(*app, before);
            for invalid in [0, 501] {
                let error = app
                    .workspace
                    .apply_flow_plan(&context, budget(&before, invalid))
                    .unwrap_err();
                assert_eq!(
                    error.context().diagnostic_code(),
                    Some("solver.partitioned.invalid_options")
                );
                assert_eq!(*app, before);
            }
        };
        check(&mut app);
        assert_eq!(
            complete_workspace_solve(&mut app, &mut done),
            FlowRunDisposition::Applied
        );
        check(&mut app);
        let review = FlowResultReview::capture(&app.workspace);
        let guard = review.guard.unwrap();
        assert!(guard.is_current(&app.workspace));
        assert_eq!(guard.is_current_failure(&app.workspace), limit == 47);
        change_plan(&mut app, FlowPlanCommand::Redo);
        assert!(!app.workspace.flow_plan.is_dirty());
        assert!(!guard.is_current(&app.workspace));
    }
    assert!(base.owner.try_close().is_ok());
}

#[test]
fn v4_rejects_the_old_plan_reference_when_the_same_budget_returns() {
    let fixture = Fixture::new();
    let (mut branch, _) = single_feed(&fixture, "s-fa", "s-fb");
    let original = plan_query(&branch.replay(0))["configuration"].clone();
    let change = budget(&branch.app, 48);
    branch.configure("budget", change, &original);
    let first = branch.solve("trial", Some(3));
    let old = FlowResultReview::capture(&branch.app.workspace);
    let prior =
        branch.steps.iter().find(|s| s["id"] == "budget").unwrap()["action"]["plan"].clone();
    branch.configure("restore", FlowPlanCommand::RestoreSaved, &original);
    let repeated = branch.configure("undo_restore", FlowPlanCommand::Undo, &original);
    branch.check_stale_plan(&repeated, &first);

    // The unchanged step may supply the current revision to a later run.
    let before = branch.app.clone();
    let context = FlowPlanEditContext::capture(&before.workspace);
    assert!(
        !branch
            .app
            .workspace
            .apply_flow_plan(&context, budget(&before, 48))
            .unwrap()
    );
    assert_eq!(branch.app, before);
    branch.steps.push(json!({"id":"same","action":{
        "kind":"configure_flow_plan","expected_plan_revision":3,"plan":prior
    }}));
    let unchanged = branch.replay(0);
    let same = unchanged["steps"].as_array().unwrap().last().unwrap();
    assert_eq!(same["outcome"], "unchanged");
    assert_eq!(same["outputs"]["plan"]["revision"], 3);
    assert_eq!(unchanged["queries"], repeated["queries"]);

    let mut steps = branch.steps.clone();
    let mut old_run = run_flow_step("obsolete", 4);
    old_run["action"]["expected_plan_revision"] = json!({"step":"budget","output":"plan"});
    steps.push(old_run);
    steps.push(write_molar_flow("not_executed", "s-fb", 4, 9.0));
    let conflict = branch.execute_steps(&steps, 2);
    assert_eq!(conflict["error"]["code"], "record_conflict");
    assert_eq!(conflict["error"]["step_id"], "obsolete");
    assert_eq!(
        conflict["error"]["details"],
        json!({"owner":"plan","expected":1,"actual":3})
    );
    let receipts = conflict["steps"].as_array().unwrap();
    assert_eq!(receipts.len(), steps.len() - 1);
    let rejected = receipts.last().unwrap();
    assert_eq!(rejected["id"], "obsolete");
    assert_eq!(rejected["outcome"], "rejected");
    assert!(rejected.get("result").is_none());
    assert_eq!(conflict["queries"], unchanged["queries"]);

    // A separate request replays only the valid prefix and uses "same".
    let rerun = branch.solve("rerun", Some(4));
    assert_ne!(rerun.run_id, first.run_id);
    let w = &branch.app.workspace;
    assert_eq!(digest(&FlowResultReview::capture(w)), digest(&old));
    assert!(!old.guard.unwrap().is_current(w));
    assert_supply(&branch.app, 4.0);
    assert!(branch.owner.try_close().is_ok());
    assert_eq!(fs::read(fixture.root.join(PROJECT)).unwrap(), PROJECT_BYTES);
}

#[test]
fn interleaved_input_and_plan_changes_use_the_requested_recycle_baseline() {
    let fixture = Fixture::new();
    let (session, baseline, original) = interleaved_baseline(&fixture);

    let reply = session.replay(0);
    assert_eq!(
        plan_query(&reply)["configuration"]["max_iteration_evaluations"],
        47
    );
    assert_eq!(session.app.workspace.document.revision, 5);
    assert_eq!(session.app.workspace.flow_plan.revision(), 1);
    let FlowPlanConfiguration::Partitioned(options) = session.app.workspace.flow_plan.current()
    else {
        panic!("expected partitioned plan");
    };
    assert_eq!(options.max_iteration_evaluations, 47);

    let result = session.app.workspace.flow_result();
    assert!(matches!(result, FlowResultView::Current { .. }));
    assert_supply(&session.app, 3.0);
    assert_eq!(baseline.qualification.input.revision(), 4);
    assert_eq!(original["max_iteration_evaluations"], 500);
    assert!(session.owner.try_close().is_ok());
    assert_eq!(fs::read(fixture.root.join(PROJECT)).unwrap(), PROJECT_BYTES);
}

fn interleaved_baseline<'a>(
    fixture: &'a Fixture,
) -> (RecycleSession<'a>, WorkspaceRunSummary, Value) {
    let (mut session, _) = single_feed(fixture, "s-fa", "s-fb");
    let baseline = session.solve("baseline", Some(3));
    let original = plan_query(&session.replay(0))["configuration"].clone();

    let changed = commit_molar_flow(&mut session.app, "s-fb", 3.0).unwrap();
    assert_eq!(changed.revision, 5);
    session.check_write("feed_three", "s-fb", 3.0, Some(&baseline));
    let reply = session.configure("budget_47", budget(&session.app, 47), &original);
    assert_eq!(session.app.workspace.document.revision, 5);
    assert_eq!(session.app.workspace.flow_plan.revision(), 1);
    assert_eq!(
        plan_query(&reply)["configuration"]["max_iteration_evaluations"],
        47
    );

    session.solve("mixed_baseline", Some(4));
    assert_supply(&session.app, 3.0);
    (session, baseline, original)
}

fn assert_current_replay(session: &RecycleSession<'_>, expected_revision: u64) {
    for extra in [0, 1, 4] {
        let reply = session.replay_with_extra_flow_queries(0, extra);
        let flow = reply["queries"][0]["value"].clone();
        assert_eq!(flow["status"], "current");
        assert_eq!(flow["origin"]["revision"], expected_revision);
        assert_eq!(flow["fields"].as_array().unwrap().len(), 59);
    }
}

fn undo_input(
    session: &mut RecycleSession<'_>,
    id: &str,
    previous: &WorkspaceRunSummary,
    reason: FlowResultUnavailable,
) {
    let undone = session
        .app
        .undo_document_command(UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(undone.direction, DocumentHistoryDirection::Undo);
    assert_eq!(session.app.workspace.document.revision, 6);
    assert_eq!(
        session.app.workspace.document.flowsheet.streams[&"s-fb".into()].total_molar_flow_mol_s,
        4.0
    );
    session.check_write_with_reason(id, "s-fb", 4.0, Some(previous), reason);
}

fn redo_input(
    session: &mut RecycleSession<'_>,
    id: &str,
    previous: &WorkspaceRunSummary,
    reason: FlowResultUnavailable,
) {
    let redone = session
        .app
        .redo_document_command(UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(redone.direction, DocumentHistoryDirection::Redo);
    assert_eq!(session.app.workspace.document.revision, 7);
    assert_eq!(
        session.app.workspace.document.flowsheet.streams[&"s-fb".into()].total_molar_flow_mol_s,
        3.0
    );
    session.check_write_with_reason(id, "s-fb", 3.0, Some(previous), reason);
}

#[test]
fn interleaved_input_and_plan_history_preserves_qualification_and_cli_replays() {
    let fixture = Fixture::new();
    let (base, baseline, original) = interleaved_baseline(&fixture);
    let mixed = base.owner.history().back().unwrap().clone();

    let mut input = base.fork();
    undo_input(
        &mut input,
        "undo_input",
        &mixed,
        FlowResultUnavailable::InputChanged,
    );
    redo_input(
        &mut input,
        "redo_input",
        &mixed,
        FlowResultUnavailable::InputChanged,
    );
    input.solve("rerun_input", Some(5));
    assert_supply(&input.app, 3.0);
    assert_current_replay(&input, 7);

    let mut plan = base.fork();
    plan.configure("undo_plan", FlowPlanCommand::Undo, &original);
    plan.configure("redo_plan", FlowPlanCommand::Redo, &original);
    plan.solve("rerun_plan", Some(5));
    assert_supply(&plan.app, 3.0);
    assert_current_replay(&plan, 5);

    let mut input_then_plan = base.fork();
    undo_input(
        &mut input_then_plan,
        "undo_input_first",
        &mixed,
        FlowResultUnavailable::InputChanged,
    );
    input_then_plan.configure("undo_plan_second", FlowPlanCommand::Undo, &original);
    redo_input(
        &mut input_then_plan,
        "redo_input_third",
        &mixed,
        FlowResultUnavailable::PlanChanged,
    );
    input_then_plan.configure("redo_plan_fourth", FlowPlanCommand::Redo, &original);
    input_then_plan.solve("rerun_input_then_plan", Some(5));
    assert_supply(&input_then_plan.app, 3.0);
    assert_current_replay(&input_then_plan, 7);

    let mut plan_then_input = base.fork();
    plan_then_input.configure("undo_plan_first", FlowPlanCommand::Undo, &original);
    undo_input(
        &mut plan_then_input,
        "undo_input_second",
        &mixed,
        FlowResultUnavailable::PlanChanged,
    );
    plan_then_input.configure("redo_plan_third", FlowPlanCommand::Redo, &original);
    redo_input(
        &mut plan_then_input,
        "redo_input_fourth",
        &mixed,
        FlowResultUnavailable::PlanChanged,
    );
    plan_then_input.solve("rerun_plan_then_input", Some(5));
    assert_supply(&plan_then_input.app, 3.0);
    assert_current_replay(&plan_then_input, 7);

    let mut both_changed = base.fork();
    let mut pending = compute_pending(&fixture, &mut both_changed.app, None);
    both_changed
        .app
        .undo_document_command(UNIX_EPOCH)
        .unwrap()
        .unwrap();
    both_changed
        .app
        .workspace
        .apply_flow_plan(
            &FlowPlanEditContext::capture(&both_changed.app.workspace),
            FlowPlanCommand::Undo,
        )
        .unwrap();
    reject(&mut both_changed.app, &mut pending, Reason::InputChanged);
    reject(&mut both_changed.app, &mut pending, Reason::AlreadySettled);

    let mut plan_changed = base.fork();
    let mut pending = compute_pending(&fixture, &mut plan_changed.app, None);
    plan_changed
        .app
        .workspace
        .apply_flow_plan(
            &FlowPlanEditContext::capture(&plan_changed.app.workspace),
            FlowPlanCommand::Undo,
        )
        .unwrap();
    reject(&mut plan_changed.app, &mut pending, Reason::PlanChanged);
    reject(&mut plan_changed.app, &mut pending, Reason::AlreadySettled);

    assert_eq!(baseline.qualification.input.revision(), 4);
    for session in [
        input,
        plan,
        input_then_plan,
        plan_then_input,
        both_changed,
        plan_changed,
        base,
    ] {
        assert!(session.owner.try_close().is_ok());
    }
    assert_eq!(fs::read(fixture.root.join(PROJECT)).unwrap(), PROJECT_BYTES);
}
