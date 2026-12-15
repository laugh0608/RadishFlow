use std::time::{Duration, UNIX_EPOCH};

use rf_app::{CommandHistory, DocumentId, DocumentMetadata, FlowsheetDocument};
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
    let first = history.undo_entry().unwrap().before.clone().unwrap();
    assert_eq!(document.replace_flowsheet(first, UNIX_EPOCH), 3);
    history.step_undo().unwrap();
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
