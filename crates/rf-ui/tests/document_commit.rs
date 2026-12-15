//! Exercise the two workspace commit paths above the shared document history.

use std::time::{Duration, UNIX_EPOCH};

use rf_model::{Flowsheet, MaterialStreamState};
use rf_types::{ErrorCode, StreamId};
use rf_ui::variable_browser::{
    ObjectId, VariableField, VariableId, VariableSection, VariableValue,
};
use rf_ui::variable_commands::VariableWriteRequest;
use rf_ui::{
    AppState, DocumentMetadata, FlowRunDiscardReason, FlowRunDisposition, FlowsheetDocument,
    InspectorTarget, StreamInspectorDraftField,
};
use rf_unitops::BuiltinUnitKind;

fn saved_app() -> AppState {
    let mut flowsheet = Flowsheet::new("document");
    for id in ["a", "b"] {
        flowsheet
            .insert_stream(MaterialStreamState::new(id, id))
            .unwrap();
    }
    let mut app = AppState::new(FlowsheetDocument::from_revision(
        flowsheet,
        DocumentMetadata::new("doc", "Test", UNIX_EPOCH),
        8,
    ));
    app.mark_saved("saved.rfproj.json");
    app
}

fn draft_name(app: &mut AppState, id: &str, name: &str) -> String {
    let id = StreamId::new(id);
    app.focus_inspector_target(InspectorTarget::Stream(id.clone()))
        .unwrap();
    app.update_stream_inspector_draft(&id, StreamInspectorDraftField::Name, name)
        .unwrap()
        .key
}

#[test]
fn inspector_commit_keeps_other_drafts_and_records_one_revision() {
    let mut app = saved_app();
    let untouched = draft_name(&mut app, "b", "still editing");
    let original_draft = app.workspace.drafts.fields[&untouched].clone();
    let edited = draft_name(&mut app, "a", "renamed");
    let before = app.workspace.document.flowsheet.clone();
    let mut receipt = app.prepare_flow_run().into_receipt();
    let now = UNIX_EPOCH + Duration::from_secs(1);
    let result = app
        .commit_stream_inspector_draft(&"a".into(), StreamInspectorDraftField::Name, now)
        .unwrap()
        .unwrap();
    let workspace = &app.workspace;
    assert_eq!(result.revision, 9);
    assert_eq!(workspace.document.revision, 9);
    assert_eq!(workspace.document.metadata.updated_at, now);
    assert_eq!(workspace.last_saved_revision, Some(8));
    assert_eq!(workspace.solve_session.observed_revision, 9);
    assert_eq!(workspace.command_history.len(), 1);
    let entry = workspace.command_history.current_entry().unwrap();
    assert_eq!(entry.revision, 9);
    assert_eq!(entry.command, result.command);
    assert_eq!(entry.before.as_ref(), Some(&before));
    assert_eq!(entry.after.as_ref(), Some(&workspace.document.flowsheet));
    assert!(!workspace.drafts.fields.contains_key(&edited));
    assert_eq!(workspace.drafts.fields[&untouched], original_draft);
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
    );
}

#[test]
fn unchanged_input_after_undo_keeps_redo_and_pending_run() {
    let mut app = saved_app();
    app.set_flowsheet_property_package_id(Some("test".into()), UNIX_EPOCH)
        .unwrap();
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert!(app.workspace.command_history.can_redo());
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    let unchanged = app
        .write_variable(
            VariableWriteRequest {
                variable: VariableId {
                    document: "doc".into(),
                    object: ObjectId::Stream("a".into()),
                    section: VariableSection::Inputs,
                    field: VariableField::Name,
                },
                expected_revision: 10,
                value: VariableValue::Text("a".into()),
            },
            UNIX_EPOCH + Duration::from_secs(3),
        )
        .unwrap();
    assert_eq!(unchanged.revision, 10);
    assert!(unchanged.command.is_none());
    assert_eq!(app, before);
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Applied
    );
}

#[test]
fn identity_reuse_fails_before_recording_and_a_fresh_command_replaces_redo() {
    let mut app = saved_app();
    let identities = app.workspace.prepare_object_identities().unwrap();
    app.workspace.install_saved_object_identities(identities);
    let first = app
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    let reused = app.workspace.document.flowsheet.clone();
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    let draft = draft_name(&mut app, "b", "pending");
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    let error = app
        .commit_document_change(first.command, reused, UNIX_EPOCH)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert!(error.message().contains("cannot reuse an ID"));
    assert_eq!(app, before);
    assert!(app.workspace.command_history.can_redo());

    let now = UNIX_EPOCH + Duration::from_secs(3);
    let branch = app
        .create_builtin_unit(BuiltinUnitKind::Heater, now)
        .unwrap();
    assert_ne!(branch.unit_id, first.unit_id);
    assert_eq!(branch.revision, 11);
    assert_eq!(app.workspace.document.metadata.updated_at, now);
    assert_eq!(app.workspace.last_saved_revision, Some(8));
    assert!(!app.workspace.drafts.fields.contains_key(&draft));
    let history = &app.workspace.command_history;
    assert_eq!(history.len(), 1);
    assert!(!history.can_redo());
    let entry = history.current_entry().unwrap();
    assert_eq!(entry.command, branch.command);
    assert_eq!(entry.revision, branch.revision);
    assert_eq!(
        entry.before.as_ref(),
        Some(&before.workspace.document.flowsheet)
    );
    assert_eq!(
        entry.after.as_ref(),
        Some(&app.workspace.document.flowsheet)
    );
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
    );
}
