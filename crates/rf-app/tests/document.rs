use std::time::{Duration, UNIX_EPOCH};

use rf_app::DocumentHistoryDirection::{Redo, Undo};
use rf_app::{
    CommandHistory, CommandHistoryEntry, DocumentId, DocumentMetadata, FlowsheetDocument,
    MissingHistorySnapshot,
};
use rf_model::Flowsheet;

#[test]
fn new_document_starts_at_revision_zero_with_matching_timestamps() {
    let created_at = UNIX_EPOCH + Duration::from_secs(60);
    let document = FlowsheetDocument::new(
        Flowsheet::new("Flowsheet"),
        DocumentMetadata::new("doc-1", "Project", created_at),
    );

    assert_eq!(document.revision, 0);
    assert_eq!(document.flowsheet.name, "Flowsheet");
    assert_eq!(
        document.metadata.document_id,
        DocumentId::from(String::from("doc-1"))
    );
    assert_eq!(document.metadata.document_id.to_string(), "doc-1");
    assert_eq!(document.metadata.title, "Project");
    assert_eq!(document.metadata.schema_version, 1);
    assert_eq!(document.metadata.created_at, created_at);
    assert_eq!(document.metadata.updated_at, created_at);
}

#[test]
fn restoring_a_revision_keeps_the_supplied_flowsheet_and_all_metadata() {
    let flowsheet = Flowsheet::new("Existing flowsheet");
    let metadata = DocumentMetadata {
        document_id: "doc-2".into(),
        title: "Existing project".into(),
        schema_version: 7,
        created_at: UNIX_EPOCH + Duration::from_secs(100),
        updated_at: UNIX_EPOCH + Duration::from_secs(150),
    };
    let document = FlowsheetDocument::from_revision(flowsheet.clone(), metadata.clone(), 42);

    assert_eq!(document.revision, 42);
    assert_eq!(document.flowsheet, flowsheet);
    assert_eq!(document.metadata, metadata);
}

#[test]
fn replacing_a_restored_flowsheet_advances_once_and_only_updates_the_edit_time() {
    let metadata = DocumentMetadata::new("doc-3", "Project", UNIX_EPOCH);
    let mut document =
        FlowsheetDocument::from_revision(Flowsheet::new("Original"), metadata.clone(), 8);
    let updated_at = UNIX_EPOCH + Duration::from_secs(200);
    let replacement = Flowsheet::new("Replacement");

    let revision = document.replace_flowsheet(replacement.clone(), updated_at);

    assert_eq!(revision, 9);
    assert_eq!(document.revision, revision);
    assert_eq!(document.flowsheet, replacement);
    assert_eq!(
        document.metadata,
        DocumentMetadata {
            updated_at,
            ..metadata
        }
    );
}

#[test]
fn committing_a_command_moves_the_previous_flowsheet_and_preserves_both_snapshots() {
    struct Rename(String);
    let metadata = DocumentMetadata::new("doc", "Project", UNIX_EPOCH);
    let mut document =
        FlowsheetDocument::from_revision(Flowsheet::new("Original"), metadata.clone(), 8);
    let original_name = document.flowsheet.name.as_ptr();
    let mut history = CommandHistory::new();
    let changed_at = UNIX_EPOCH + Duration::from_secs(30);

    let revision = document.commit_command(
        &mut history,
        Rename("Edited".into()),
        Flowsheet::new("Edited"),
        changed_at,
    );

    assert_eq!(revision, 9);
    assert_eq!(document.revision, revision);
    assert_eq!(
        document.metadata,
        DocumentMetadata {
            updated_at: changed_at,
            ..metadata
        }
    );
    assert_eq!(document.flowsheet.name, "Edited");
    assert_eq!((history.len(), history.cursor), (1, 1));
    let entry = history.current_entry().unwrap();
    assert_eq!(entry.command.0, "Edited");
    assert_eq!(entry.revision, revision);
    let before = entry.before.as_ref().unwrap();
    assert_eq!(before.name, "Original");
    assert_eq!(before.name.as_ptr(), original_name);
    document.flowsheet.name.clear();
    assert_eq!(entry.after.as_ref().unwrap().name, "Edited");
}

#[test]
fn committing_after_replay_branches_at_the_current_document_revision() {
    let mut document = FlowsheetDocument::new(
        Flowsheet::new("Start"),
        DocumentMetadata::new("doc", "Project", UNIX_EPOCH),
    );
    let mut history = CommandHistory::new();
    for name in ["First", "Second"] {
        document.commit_command(&mut history, name, Flowsheet::new(name), UNIX_EPOCH);
    }
    let replay = document
        .replay_command(&mut history, Undo, UNIX_EPOCH)
        .unwrap()
        .unwrap();
    assert_eq!(replay.revision, 3);
    assert_eq!(*replay.command, "Second");
    assert_eq!(history.redo_entry().unwrap().command, "Second");

    let revision =
        document.commit_command(&mut history, "Branch", Flowsheet::new("Branch"), UNIX_EPOCH);
    assert_eq!(revision, 4);
    assert_eq!((history.len(), history.cursor), (2, 2));
    assert_eq!(history.entries[0].command, "First");
    assert!(!history.can_redo());
    let branch = history.current_entry().unwrap();
    assert_eq!(branch.revision, 4);
    assert_eq!(branch.command, "Branch");
    assert_eq!(branch.before.as_ref().unwrap().name, "First");
    assert_eq!(branch.after.as_ref(), Some(&document.flowsheet));
}

#[test]
fn replay_borrows_the_command_and_advances_from_the_live_revision() {
    struct Rename(String);
    let metadata = DocumentMetadata::new("doc", "Project", UNIX_EPOCH);
    let mut document =
        FlowsheetDocument::from_revision(Flowsheet::new("Before"), metadata.clone(), 40);
    let mut history = CommandHistory::new();
    document.commit_command(
        &mut history,
        Rename("After".into()),
        Flowsheet::new("After"),
        UNIX_EPOCH,
    );
    let payload = history.entries[0].command.0.as_ptr();
    for (direction, name, revision, cursor) in [(Undo, "Before", 42, 0), (Redo, "After", 43, 1)] {
        let now = UNIX_EPOCH + Duration::from_secs(revision);
        let replay = document
            .replay_command(&mut history, direction, now)
            .unwrap()
            .unwrap();
        assert_eq!(replay.command.0.as_ptr(), payload);
        assert_eq!(replay.revision, revision);
        assert_eq!(document.revision, revision);
        assert_eq!(
            document.metadata,
            DocumentMetadata {
                updated_at: now,
                ..metadata.clone()
            }
        );
        assert_eq!(document.flowsheet.name, name);
        assert_eq!((history.len(), history.cursor), (1, cursor));
        assert_eq!(history.entries[0].revision, 41);
        document.flowsheet.name.clear();
        assert_eq!(history.entries[0].before.as_ref().unwrap().name, "Before");
        assert_eq!(history.entries[0].after.as_ref().unwrap().name, "After");
    }
}

#[test]
fn replay_checks_only_the_requested_side_and_reports_the_original_entry_revision() {
    for (direction, reverse, missing) in [
        (Undo, Redo, MissingHistorySnapshot::After { revision: 7 }),
        (Redo, Undo, MissingHistorySnapshot::Before { revision: 7 }),
    ] {
        let mut document = FlowsheetDocument::from_revision(
            Flowsheet::new("Current"),
            DocumentMetadata::new("doc", "Project", UNIX_EPOCH),
            12,
        );
        let mut entry = CommandHistoryEntry::new(7, "rename");
        let mut history = CommandHistory::new();
        match direction {
            Undo => entry.before = Some(Flowsheet::new("Target")),
            Redo => entry.after = Some(Flowsheet::new("Target")),
        }
        history.record(entry);
        if direction == Redo {
            history.step_undo().unwrap();
        }
        let applied = document
            .replay_command(&mut history, direction, UNIX_EPOCH)
            .unwrap()
            .unwrap();
        assert_eq!(applied.revision, 13);
        assert_eq!(document.flowsheet.name, "Target");

        let original = (document.clone(), history.clone());
        let later = UNIX_EPOCH + Duration::from_secs(1);
        assert_eq!(
            document.replay_command(&mut history, direction, later),
            Ok(None)
        );
        assert_eq!(
            document.replay_command(&mut history, reverse, later),
            Err(missing)
        );
        assert_eq!((document, history), original);
    }
}
