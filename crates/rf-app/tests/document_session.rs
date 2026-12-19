use rf_app::DocumentHistoryDirection::{Redo, Undo};
use rf_app::{
    CommandHistory, CommandHistoryEntry, DocumentMetadata, DocumentSessionMut, FlowPlanGeneration,
    FlowRunAcceptance, FlowRunDiscardReason, FlowRunDisposition, FlowsheetDocument,
    InputCommandCommit, MissingHistorySnapshot,
};
use rf_model::Flowsheet;
use std::time::{Duration, UNIX_EPOCH};

struct Edit;

fn document() -> FlowsheetDocument {
    FlowsheetDocument::from_revision(
        Flowsheet::new("saved"),
        DocumentMetadata::new("doc", "Document", UNIX_EPOCH),
        2,
    )
}

#[test]
fn input_commit_and_replays_retire_pending_runs_but_equal_input_keeps_redo_and_ticket() {
    let mut doc = document();
    let mut history = CommandHistory::new();
    let mut runs = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let changed_at = UNIX_EPOCH + Duration::from_secs(20);
    let mut ticket = runs.prepare(&doc, &plan);
    let commit = DocumentSessionMut::new(&mut doc, &mut history, &mut runs).commit_input(
        Edit,
        Flowsheet::new("changed"),
        changed_at,
    );
    assert_eq!(
        commit,
        InputCommandCommit {
            revision: 3,
            changed: true
        }
    );
    assert!(runs.pending().is_none());
    assert_eq!(
        runs.accept(&mut ticket, &doc, &plan),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
    );

    for (direction, revision, name) in [(Undo, 4, "saved"), (Redo, 5, "changed")] {
        let mut ticket = runs.prepare(&doc, &plan);
        let replay = DocumentSessionMut::new(&mut doc, &mut history, &mut runs)
            .replay(direction, changed_at)
            .unwrap()
            .unwrap();
        assert_eq!(replay.revision, revision);
        assert_eq!(doc.flowsheet.name, name);
        assert!(runs.pending().is_none());
        assert_eq!(
            runs.accept(&mut ticket, &doc, &plan),
            FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
        );
        let mut ticket = runs.prepare(&doc, &plan);
        let next = doc.flowsheet.clone();
        let commit = DocumentSessionMut::new(&mut doc, &mut history, &mut runs)
            .commit_input(Edit, next, UNIX_EPOCH);
        assert_eq!(
            commit,
            InputCommandCommit {
                revision,
                changed: false
            }
        );
        assert_eq!(history.can_redo(), direction == Undo);
        assert_eq!(doc.metadata.updated_at, changed_at);
        assert_eq!(
            runs.accept(&mut ticket, &doc, &plan),
            FlowRunDisposition::Applied
        );
    }
}

#[test]
fn empty_and_missing_targets_preserve_acceptance_until_a_real_command_commits() {
    let mut doc = document();
    let mut history = CommandHistory::new();
    let mut runs = FlowRunAcceptance::new_session();
    let plan = FlowPlanGeneration::fresh();
    let mut ticket = runs.prepare(&doc, &plan);
    assert!(
        DocumentSessionMut::new(&mut doc, &mut history, &mut runs)
            .replay(Undo, UNIX_EPOCH)
            .unwrap()
            .is_none()
    );
    history.record(CommandHistoryEntry::new(2, Edit));
    assert!(matches!(
        DocumentSessionMut::new(&mut doc, &mut history, &mut runs).replay(Undo, UNIX_EPOCH),
        Err(MissingHistorySnapshot::Before { revision: 2 })
    ));
    assert_eq!(doc, document());
    assert_eq!(history.cursor, 1);
    assert_eq!(
        runs.accept(&mut ticket, &doc, &plan),
        FlowRunDisposition::Applied
    );

    let mut ticket = runs.prepare(&doc, &plan);
    let original = runs.input_version(&doc);
    let revision = DocumentSessionMut::new(&mut doc, &mut history, &mut runs).commit(
        Edit,
        Flowsheet::new("new"),
        UNIX_EPOCH,
    );
    assert_eq!(revision, 3);
    assert_ne!(runs.input_version(&doc), original);
    assert!(runs.pending().is_none());
    assert_eq!(
        runs.accept(&mut ticket, &doc, &plan),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
    );
}
