use std::time::{Duration, UNIX_EPOCH};

use rf_app::{DocumentId, DocumentMetadata, FlowsheetDocument};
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
