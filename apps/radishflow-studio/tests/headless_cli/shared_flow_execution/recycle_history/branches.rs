use super::*;
use radishflow_studio::{
    CompletedWorkspaceSolve, StudioWorkspaceRunBlockedReason, WorkspaceRunBlock,
    build_workspace_solve_request, complete_workspace_solve, prepare_workspace_solve,
};
use rf_ui::{
    DraftValidationState, FlowRunDiscardReason as Reason, InputDiscardScope, InspectorTarget,
    StreamInspectorDraftField,
};

// These are alternate transactions in one open session. Each worker is idle
// at the split. The CLI replays each branch separately from the same disk copy.
impl RecycleSession<'_> {
    fn fork(&self) -> Self {
        assert!(self.owner.is_idle());
        assert!(self.app.workspace.pending_flow_run().is_none());
        Self {
            fixture: self.fixture,
            app: self.app.clone(),
            owner: WorkspaceRunOwner::new(),
            steps: self.steps.clone(),
        }
    }

    fn redo_stop(&mut self, second: &str, undo: &UndoneStop) {
        let redo = self.app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(redo.command, undo.command);
        assert_eq!(redo.revision, 4);
        let entry = self.app.workspace.command_history.current_entry().unwrap();
        assert_eq!(entry.revision, 2);
        self.check_write("branch", second, 0.0, undo.previous.as_ref());
    }

    fn replace_stop(&mut self, stream: &str, undo: &UndoneStop) {
        let changed = commit_molar_flow(&mut self.app, stream, 4.0).unwrap();
        assert_eq!(changed.revision, 4);
        assert_ne!(changed.command, undo.command);
        let entry = self.app.workspace.command_history.current_entry().unwrap();
        assert_eq!(entry.revision, 4);
        assert_eq!(entry.command, changed.command);
        self.check_write("branch", stream, 4.0, undo.previous.as_ref());
    }

    fn undo_branch(&mut self, base: &AppState, stream: &str, previous: &WorkspaceRunSummary) {
        let guard = FlowResultReview::capture(&self.app.workspace)
            .guard
            .unwrap();
        let undone = self.app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
        assert_eq!(undone.revision, 5);
        let w = &self.app.workspace;
        assert_eq!(w.document.flowsheet, base.workspace.document.flowsheet);
        assert_eq!(
            w.command_history.redo_entry().unwrap().command,
            undone.command
        );
        assert!(!guard.is_current(w));
        let prior = w.document.flowsheet.streams[&stream.into()].total_molar_flow_mol_s;
        self.check_write("undo_branch", stream, prior, Some(previous));
    }
}

fn assert_separate_inputs(a: &AppState, b: &AppState) {
    let left = a.workspace.flow_execution_qualification();
    let right = b.workspace.flow_execution_qualification();
    assert!(left.input.same_session(&right.input));
    assert_eq!(left.input.revision(), right.input.revision());
    assert_eq!(left.plan, right.plan);
    assert!(!left.same_input(&right));
    assert_ne!(left, right);
    for (source, other) in [(a, b), (b, a)] {
        let context = ProjectQuery::new(&source.workspace).input_context();
        assert_eq!(
            context.validate(&other.workspace),
            Err(ProjectQueryError::InputContextChanged)
        );
        assert!(
            !source
                .workspace
                .input_edit_checkpoint()
                .matches(&other.workspace)
        );
    }
}

fn assert_separate_results(left: &RecycleSession<'_>, right: &RecycleSession<'_>) {
    for (a, b) in [(left, right), (right, left)] {
        let review = FlowResultReview::capture(&a.app.workspace);
        let guard = review.guard.unwrap();
        assert!(guard.is_current(&a.app.workspace));
        assert!(!guard.is_current(&b.app.workspace));
        let origin = review.origin.unwrap();
        assert!(!origin.current_for(&b.app.workspace.flow_execution_qualification()));
        assert_ne!(
            origin.execution().unwrap().run_id,
            b.owner.history().back().unwrap().run_id
        );
    }
}

fn assert_supply(app: &AppState, total: f64) {
    let Some(FlowResultRecord::Partitioned(snapshot)) = latest_snapshot(&app.workspace) else {
        panic!("missing current recycle snapshot");
    };
    let feed =
        |id: &str| app.workspace.document.flowsheet.streams[&id.into()].total_molar_flow_mol_s;
    let methane = 0.8 * feed("s-fa") + 0.2 * feed("s-fb");
    for (id, multiplier) in [("s-product", 1.0), ("s-recycle", 1.5)] {
        let stream = &snapshot.result.streams[&id.into()];
        let flow = stream.total_molar_flow_mol_s;
        assert!((flow - total * multiplier).abs() < 1e-9, "{id}");
        for (component, expected) in [("methane", methane), ("ethane", total - methane)] {
            let fraction = stream.overall_mole_fractions[&component.into()];
            assert!(
                (flow * fraction - expected * multiplier).abs() < 1e-9,
                "{id} {component}"
            );
        }
    }
}

#[test]
fn v4_replays_distinguish_redo_and_replacement_even_when_snapshot_names_match() {
    for (first, second, combined) in [("s-fa", "s-fb", 7.0), ("s-fb", "s-fa", 6.0)] {
        let fixture = Fixture::new();
        let mut base = RecycleSession::new(&fixture);
        let undo = stop_and_undo(&mut base, first, second, true);
        let mut stopped = base.fork();
        let mut single = base.fork();
        let mut both = base.fork();
        stopped.redo_stop(second, &undo);
        single.replace_stop(second, &undo);
        both.replace_stop(first, &undo);
        for branch in [&mut stopped, &mut single, &mut both] {
            let w = &branch.app.workspace;
            assert_eq!(w.document.revision, 4);
            assert_eq!(w.command_history.len(), 2);
            assert!(!w.command_history.can_redo());
            assert!(!undo.failed.is_current_failure(w));
            let before = branch.app.clone();
            assert!(
                branch
                    .app
                    .redo_document_command(UNIX_EPOCH)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(branch.app, before);
        }
        assert!(base.app.workspace.command_history.can_redo());
        assert_eq!(base.app.workspace.document.revision, 3);
        stopped.solve("solve", None);
        let single_run = single.solve("solve", Some(3));
        let both_run = both.solve("solve", Some(3));
        assert_supply(&single.app, 4.0);
        assert_supply(&both.app, combined);
        assert_eq!(
            latest_snapshot(&single.app.workspace).unwrap().id,
            latest_snapshot(&both.app.workspace).unwrap().id
        );

        for (left, right) in [(&stopped, &single), (&stopped, &both), (&single, &both)] {
            assert_separate_inputs(&left.app, &right.app);
            assert_separate_results(left, right);
        }
        // At r5 all three flowsheets are identical. Stale rows must still
        // describe the last success on that exact branch (r1, r4 or r4).
        let mut branches = [
            (&mut stopped, second, 0.0, undo.previous.as_ref().unwrap()),
            (&mut single, second, 4.0, &single_run),
            (&mut both, first, 4.0, &both_run),
        ];
        for (branch, stream, _, previous) in &mut branches {
            branch.undo_branch(&base.app, stream, previous);
        }
        let [a, b, c] = branches.each_ref().map(|(branch, ..)| &branch.app);
        for (left, right) in [(a, b), (a, c), (b, c)] {
            assert_separate_inputs(left, right);
        }
        for (branch, stream, value, previous) in branches {
            let redo = branch
                .app
                .redo_document_command(UNIX_EPOCH)
                .unwrap()
                .unwrap();
            assert_eq!(redo.revision, 6);
            assert_eq!(redo.command == undo.command, value == 0.0);
            branch.check_write("redo_branch", stream, value, Some(previous));
            branch.solve("rerun", (value > 0.0).then_some(4));
        }
        for session in [stopped, single, both, base] {
            assert!(session.owner.try_close().is_ok());
        }
        assert_eq!(fs::read(fixture.root.join(PROJECT)).unwrap(), PROJECT_BYTES);
    }
}

#[test]
fn pending_rejected_discarded_and_unchanged_feeds_preserve_the_redo_entry() {
    let fixture = Fixture::new();
    let mut base = RecycleSession::new(&fixture);
    let undo = stop_and_undo(&mut base, "s-fa", "s-fb", true);
    let w = &base.app.workspace;
    let context = ProjectQuery::new(w).input_context();
    let history = w.command_history.clone();
    let stream = rf_types::StreamId::new("s-fb");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    for (text, state) in [
        ("4 mol/s", DraftValidationState::Valid),
        ("-1 mol/s", DraftValidationState::Invalid),
    ] {
        let mut branch = base.fork();
        let app = &mut branch.app;
        app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
        let draft = app
            .update_stream_inspector_draft(&stream, field.clone(), text)
            .unwrap();
        assert_eq!(draft.validation, state);
        let pending = app.clone();
        if state == DraftValidationState::Invalid {
            assert!(
                app.commit_stream_inspector_draft(&stream, field.clone(), UNIX_EPOCH)
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(
            app.redo_document_command(UNIX_EPOCH).unwrap_err().code(),
            rf_types::ErrorCode::InvalidInput
        );
        let WorkspaceRunSubmission::Blocked(WorkspaceRunBlock::Preflight(block)) =
            submit_studio_worker(&fixture, &mut branch.owner, app)
        else {
            panic!("draft should block manual solve")
        };
        assert_eq!(
            block.reason,
            StudioWorkspaceRunBlockedReason::PendingInspectorDrafts
        );
        assert!(branch.owner.is_idle());
        assert_eq!(*app, pending);
        context.validate(&app.workspace).unwrap();
        branch.replay(0);

        let app = &mut branch.app;
        app.discard_stream_inspector_draft(&stream, field.clone())
            .unwrap();
        assert!(commit_molar_flow(app, "s-fb", 3.0).is_none());
        assert_eq!(app.workspace.command_history, history);
        assert!(app.workspace.command_history.can_redo());
        context.validate(&app.workspace).unwrap();
        branch.redo_stop("s-fb", &undo);
        assert!(branch.owner.try_close().is_ok());
    }
    assert!(base.owner.try_close().is_ok());
}

fn finish_without_publishing(fixture: &Fixture, app: &mut AppState) -> CompletedWorkspaceSolve {
    let request = build_workspace_solve_request(app, PACKAGE).unwrap();
    assert_eq!(request.sequence, 3);
    let prepared = prepare_workspace_solve(app, &request).unwrap();
    let index = rf_store::read_auth_cache_index(fixture.root.join("index.json")).unwrap();
    let done = prepared.execute_from_auth_cache(fixture.root.join("cache"), &index);
    assert_eq!(app.workspace.pending_flow_run(), Some(done.run_id()));
    let empty = ["s-fa", "s-fb"].into_iter().all(|id| {
        app.workspace.document.flowsheet.streams[&id.into()].total_molar_flow_mol_s == 0.0
    });
    if empty {
        assert_eq!(done.execution_outcome(), WorkspaceExecutionOutcome::Failed);
        assert_eq!(
            done.partitioned_failure_evidence()
                .unwrap()
                .error
                .context()
                .diagnostic_code(),
            Some(NO_FEED)
        );
    } else {
        assert_eq!(
            done.execution_outcome(),
            WorkspaceExecutionOutcome::Succeeded
        );
        assert!(done.partitioned_failure_evidence().is_none());
    }
    done
}

fn reject(app: &mut AppState, done: &mut CompletedWorkspaceSolve, reason: Reason) {
    let before = app.clone();
    assert_eq!(
        complete_workspace_solve(app, done),
        FlowRunDisposition::Discarded(reason)
    );
    assert_eq!(
        *app, before,
        "a rejected completion changed the receiving branch"
    );
}

fn check_late_delivery(fixture: &Fixture, source: &AppState, target: &AppState) {
    assert_separate_inputs(source, target);
    assert_eq!(
        build_workspace_solve_request(source, PACKAGE).unwrap(),
        build_workspace_solve_request(target, PACKAGE).unwrap()
    );
    // Both foreign solves finish before the recipient starts. Delay only
    // publication, without depending on which worker thread runs first.
    let delayed = || {
        let mut sender = source.clone();
        let done = finish_without_publishing(fixture, &mut sender);
        (sender, done)
    };
    let (mut first, mut before) = delayed();
    let (mut second, mut after) = delayed();
    let mut recipient = target.clone();
    let mut superseded = finish_without_publishing(fixture, &mut recipient);
    let mut local = finish_without_publishing(fixture, &mut recipient);
    assert_ne!(local.run_id(), before.run_id());
    assert_ne!(before.run_id(), after.run_id());
    reject(&mut recipient, &mut superseded, Reason::Superseded);
    reject(&mut recipient, &mut before, Reason::InputChanged);
    // A rejected receipt is spent even back in its original transaction.
    reject(&mut first, &mut before, Reason::AlreadySettled);
    assert_eq!(recipient.workspace.pending_flow_run(), Some(local.run_id()));
    assert_eq!(
        complete_workspace_solve(&mut recipient, &mut local),
        FlowRunDisposition::Applied
    );
    let w = &recipient.workspace;
    assert!(w.pending_flow_run().is_none());
    let result = FlowResultReview::capture(w);
    assert_eq!(
        result.origin.unwrap().execution().unwrap().run_id,
        *local.run_id()
    );
    if local.execution_outcome() == WorkspaceExecutionOutcome::Succeeded {
        assert_eq!(latest_snapshot(w).unwrap().sequence, 3);
        assert!(w.partitioned_failure_evidence().is_none());
    } else {
        assert!(latest_snapshot(w).is_none());
        assert_eq!(w.snapshot_history.len(), 2);
        assert_eq!(
            w.partitioned_failure_evidence()
                .unwrap()
                .error
                .context()
                .diagnostic_code(),
            Some(NO_FEED)
        );
    }
    reject(&mut recipient, &mut after, Reason::InputChanged);
    reject(&mut second, &mut after, Reason::AlreadySettled);
    reject(&mut recipient, &mut local, Reason::AlreadySettled);
}

#[test]
fn equal_revision_late_success_and_failure_cannot_change_a_pending_or_published_sibling() {
    let fixture = Fixture::new();
    let mut base = RecycleSession::new(&fixture);
    stop_and_undo(&mut base, "s-fa", "s-fb", true);
    let mut stopped = base.app.clone();
    stopped.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    let mut single = base.app.clone();
    commit_molar_flow(&mut single, "s-fb", 4.0).unwrap();
    let mut both = base.app.clone();
    commit_molar_flow(&mut both, "s-fa", 4.0).unwrap();

    for (a, b) in [(&stopped, &single), (&single, &both)] {
        check_late_delivery(&fixture, a, b);
        check_late_delivery(&fixture, b, a);
    }
    assert!(base.owner.try_close().is_ok());
}

#[test]
fn equal_drafts_and_identical_redo_values_still_need_their_own_confirmations_and_receipts() {
    let fixture = Fixture::new();
    let mut base = RecycleSession::new(&fixture);
    stop_and_undo(&mut base, "s-fb", "s-fa", true);
    let stream = rf_types::StreamId::new("s-fa");
    let draft = || {
        let mut app = base.app.clone();
        app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
        app.update_stream_inspector_draft(
            &stream,
            StreamInspectorDraftField::TotalMolarFlowMolS,
            "4 mol/s",
        )
        .unwrap();
        app
    };
    let mut a = draft();
    let mut b = draft();
    assert_eq!(a.flow_run_qualification(), b.flow_run_qualification());
    let first = a.workspace.input_edit_checkpoint();
    let second = b.workspace.input_edit_checkpoint();
    assert_ne!(first, second);
    let redo = |app: &mut AppState| app.redo_document_command(UNIX_EPOCH);
    let before = b.clone();
    assert!(
        b.apply_with_confirmed_input_discard(&first, &InputDiscardScope::All, redo)
            .is_err()
    );
    assert_eq!(b, before);
    for (app, checkpoint) in [(&mut a, first), (&mut b, second)] {
        let applied = app
            .apply_with_confirmed_input_discard(&checkpoint, &InputDiscardScope::All, redo)
            .unwrap()
            .unwrap();
        assert_eq!(applied.revision, 4);
        assert_eq!(applied.direction, DocumentHistoryDirection::Redo);
    }
    assert_eq!(a.workspace.document, b.workspace.document);
    check_late_delivery(&fixture, &a, &b);
    assert!(base.owner.try_close().is_ok());
}

#[test]
fn an_unpublished_solve_survives_discard_and_unchanged_input_but_not_redo_or_commit() {
    let fixture = Fixture::new();
    let mut base = RecycleSession::new(&fixture);
    stop_and_undo(&mut base, "s-fa", "s-fb", true);
    let stream = rf_types::StreamId::new("s-fb");
    let field = StreamInspectorDraftField::TotalMolarFlowMolS;
    let pending_edit = || {
        let mut app = base.app.clone();
        let done = finish_without_publishing(&fixture, &mut app);
        app.focus_inspector_target(InspectorTarget::Stream(stream.clone()));
        app.update_stream_inspector_draft(&stream, field.clone(), "4 mol/s")
            .unwrap();
        assert_eq!(app.workspace.pending_flow_run(), Some(done.run_id()));
        (app, done)
    };

    let (mut discarded, mut done) = pending_edit();
    discarded
        .discard_stream_inspector_draft(&stream, field.clone())
        .unwrap();
    assert!(commit_molar_flow(&mut discarded, "s-fb", 3.0).is_none());
    assert_eq!(
        discarded.flow_run_qualification(),
        base.app.flow_run_qualification()
    );
    assert_eq!(
        complete_workspace_solve(&mut discarded, &mut done),
        FlowRunDisposition::Applied
    );
    assert_eq!(
        discarded.workspace.command_history,
        base.app.workspace.command_history
    );
    assert_supply(&discarded, 3.0);

    let (mut redone, mut done) = pending_edit();
    let checkpoint = redone.workspace.input_edit_checkpoint();
    redone
        .apply_with_confirmed_input_discard(&checkpoint, &InputDiscardScope::All, |app| {
            app.redo_document_command(UNIX_EPOCH)
        })
        .unwrap()
        .unwrap();
    assert!(redone.workspace.pending_flow_run().is_none());
    reject(&mut redone, &mut done, Reason::InputChanged);

    let (mut changed, mut done) = pending_edit();
    let committed = changed
        .commit_stream_inspector_draft(&stream, field, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(committed.revision, 4);
    assert!(changed.workspace.pending_flow_run().is_none());
    reject(&mut changed, &mut done, Reason::InputChanged);
    assert_separate_inputs(&redone, &changed);
    assert!(base.owner.try_close().is_ok());
}
