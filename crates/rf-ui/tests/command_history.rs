//! Exercise the public rf-ui history API from a downstream crate.

use std::time::{Duration, UNIX_EPOCH};

use rf_model::Flowsheet;
use rf_types::ErrorCode;
use rf_ui::{
    AppState, CanvasPoint, CommandHistory, CommandHistoryEntry, DocumentCommand,
    DocumentHistoryApplyResult, DocumentHistoryDirection, DocumentMetadata, FlowRunDiscardReason,
    FlowRunDisposition, FlowsheetDocument, InspectorTarget,
};
use rf_unitops::BuiltinUnitKind;

fn command(id: &str) -> DocumentCommand {
    DocumentCommand::MoveUnit {
        unit_id: id.into(),
        position: CanvasPoint::new(12.0, 45.0),
    }
}

#[test]
fn public_constructors_fields_and_patterns_use_the_concrete_document_command() {
    let entry = CommandHistoryEntry {
        revision: 7,
        command: command("unit"),
        before: None,
        after: None,
    };
    assert_eq!(entry, CommandHistoryEntry::new(7, command("unit")));
    let entries: Vec<CommandHistoryEntry> = vec![entry];
    let history = CommandHistory { entries, cursor: 1 };
    let CommandHistory { entries, cursor } = history.clone();
    assert_eq!(cursor, 1);
    let CommandHistoryEntry {
        revision,
        command: payload,
        before,
        after,
    } = &entries[0];
    assert_eq!(*revision, 7);
    assert_eq!(payload, &command("unit"));
    assert!(before.is_none() && after.is_none());
    assert_eq!(history.current_entry(), Some(&entries[0]));
}

#[test]
fn empty_history_never_moves_its_cursor() {
    let mut history = CommandHistory::default();
    assert!(history.is_empty());
    assert!(!history.can_undo() && !history.can_redo());
    assert_eq!(history.current_entry(), None);
    assert_eq!(history.undo_entry(), None);
    assert_eq!(history.redo_entry(), None);
    assert_eq!(history.undo(), None);
    assert_eq!(history.redo(), None);
    assert_eq!(history.step_undo(), None);
    assert_eq!(history.step_redo(), None);
    assert_eq!(history, CommandHistory::new());
}

#[test]
fn previews_borrowed_steps_and_owned_results_agree_across_a_branch() {
    let first = CommandHistoryEntry::new(1, command("first"));
    let second = CommandHistoryEntry::with_snapshots(
        2,
        command("second"),
        Flowsheet::new("before"),
        Flowsheet::new("after"),
    );
    let mut history = CommandHistory::new();
    history.record(first.clone());
    history.record(second.clone());
    assert_eq!(history.undo_entry(), Some(&second));
    assert_eq!(history.redo_entry(), None);
    assert_eq!(history.cursor, 2);
    let mut owned = history.clone();
    let undone: Option<CommandHistoryEntry> = owned.undo();
    assert_eq!(history.step_undo(), undone.as_ref());
    assert_eq!(owned, history);
    assert_eq!(history.current_entry(), Some(&first));
    assert_eq!(history.undo_entry(), Some(&first));
    assert_eq!(history.redo_entry(), Some(&second));
    assert_eq!(history.cursor, 1);
    let redone: Option<CommandHistoryEntry> = owned.redo();
    assert_eq!(history.step_redo(), redone.as_ref());
    assert_eq!(redone, Some(second.clone()));
    assert_eq!(owned, history);
    assert_eq!(history.step_undo(), Some(&second));
    let branch = CommandHistoryEntry::new(4, command("branch"));
    history.record(branch.clone());
    assert_eq!(history.entries, [first, branch]);
    assert_eq!(history.len(), 2);
    assert_eq!(history.cursor, 2);
    assert!(!history.can_redo());
}

fn saved_app() -> AppState {
    let mut app = AppState::new(FlowsheetDocument::new(
        Flowsheet::new("history"),
        DocumentMetadata::new("doc", "History", UNIX_EPOCH),
    ));
    let mut next = app.workspace.document.flowsheet.clone();
    let package_id = Some("test-package".to_owned());
    next.set_property_package_id(package_id.clone()).unwrap();
    app.commit_document_change(
        DocumentCommand::SetPropertyPackage { package_id },
        next,
        UNIX_EPOCH + Duration::from_secs(1),
    )
    .unwrap();
    app.mark_saved("history.rfproj.json");
    app
}

#[test]
fn replay_requires_only_the_target_snapshot_and_keeps_the_entry_intact() {
    for direction in [
        DocumentHistoryDirection::Undo,
        DocumentHistoryDirection::Redo,
    ] {
        let mut app = saved_app();
        let (target, cursor, revision) = match direction {
            DocumentHistoryDirection::Undo => {
                app.workspace.command_history.entries[0].after = None;
                (Flowsheet::new("history"), 0, 2)
            }
            DocumentHistoryDirection::Redo => {
                let target = app.workspace.document.flowsheet.clone();
                app.undo_document_command(UNIX_EPOCH + Duration::from_secs(2))
                    .unwrap()
                    .unwrap();
                app.workspace.command_history.entries[0].before = None;
                (target, 1, 3)
            }
        };
        let entries = app.workspace.command_history.entries.clone();
        let mut receipt = app.prepare_flow_run().into_receipt();
        let now = UNIX_EPOCH + Duration::from_secs(4);
        let result = match direction {
            DocumentHistoryDirection::Undo => app.undo_document_command(now),
            DocumentHistoryDirection::Redo => app.redo_document_command(now),
        };
        assert_eq!(
            result.unwrap(),
            Some(DocumentHistoryApplyResult {
                direction,
                command: entries[0].command.clone(),
                revision,
            })
        );
        assert_eq!(app.workspace.document.flowsheet, target);
        assert_eq!(app.workspace.document.revision, revision);
        assert_eq!(app.workspace.document.metadata.updated_at, now);
        assert_eq!(app.workspace.last_saved_revision, Some(1));
        assert_eq!(app.workspace.command_history.entries, entries);
        assert_eq!(app.workspace.command_history.cursor, cursor);
        assert_eq!(app.workspace.pending_flow_run(), None);
        assert_eq!(
            app.accept_flow_run(&mut receipt),
            FlowRunDisposition::Discarded(FlowRunDiscardReason::InputChanged)
        );
    }
}

#[test]
fn replay_at_either_end_preserves_the_workspace_and_pending_run() {
    let mut app = saved_app();
    let now = UNIX_EPOCH + Duration::from_secs(2);
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    assert_eq!(app.redo_document_command(now).unwrap(), None);
    assert_eq!(app, before);
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Applied
    );

    app.undo_document_command(now).unwrap().unwrap();
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    assert_eq!(app.undo_document_command(now).unwrap(), None);
    assert_eq!(app, before);
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Applied
    );
}

#[test]
fn replay_prunes_only_lost_focus_and_keeps_the_saved_revision() {
    let mut app = saved_app();
    let first = app
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    let second = app
        .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
        .unwrap();
    app.mark_saved("history.rfproj.json");
    let target = InspectorTarget::Unit(first.unit_id.clone());
    app.focus_inspector_target(target.clone()).unwrap();

    let undo = app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(undo.command, second.command);
    assert_eq!(app.workspace.drafts.active_target, Some(target));
    assert!(
        app.workspace
            .selection
            .selected_units
            .contains(&first.unit_id)
    );
    assert_eq!(app.workspace.solve_session.observed_revision, 4);

    let undo = app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(undo.command, first.command);
    assert_eq!(app.workspace.drafts.active_target, None);
    assert!(app.workspace.selection.selected_units.is_empty());
    assert_eq!(app.workspace.solve_session.observed_revision, 5);

    let redo = app.redo_document_command(UNIX_EPOCH).unwrap().unwrap();
    assert_eq!(redo.command, first.command);
    assert_eq!(app.workspace.drafts.active_target, None);
    assert!(app.workspace.selection.selected_units.is_empty());
    assert_eq!(app.workspace.solve_session.observed_revision, 6);
    assert_eq!(app.workspace.last_saved_revision, Some(3));
    assert_eq!(app.workspace.command_history.cursor, 2);
    assert_eq!(app.workspace.command_history.len(), 3);
}

fn assert_missing_snapshot_is_atomic(mut app: AppState, direction: DocumentHistoryDirection) {
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    let now = UNIX_EPOCH + Duration::from_secs(3);
    let (result, missing) = match direction {
        DocumentHistoryDirection::Undo => (
            app.undo_document_command(now),
            "cannot be undone because it has no before snapshot",
        ),
        DocumentHistoryDirection::Redo => (
            app.redo_document_command(now),
            "cannot be redone because it has no after snapshot",
        ),
    };
    let error = result.unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(
        error.message(),
        format!("document command history entry at revision 1 {missing}")
    );
    assert_eq!(app, before);
    assert_eq!(app.workspace.pending_flow_run(), Some(receipt.run_id()));
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Applied
    );
}

#[test]
fn missing_before_snapshot_preserves_the_saved_document_and_pending_run() {
    let mut app = saved_app();
    app.workspace.command_history.entries[0].before = None;
    assert_missing_snapshot_is_atomic(app, DocumentHistoryDirection::Undo);
}

#[test]
fn missing_after_snapshot_preserves_the_undone_document_and_pending_run() {
    let mut app = saved_app();
    let undo = app
        .undo_document_command(UNIX_EPOCH + Duration::from_secs(2))
        .unwrap()
        .unwrap();
    assert_eq!(undo.revision, 2);
    assert_eq!(app.workspace.command_history.cursor, 0);
    app.workspace.command_history.entries[0].after = None;
    assert_missing_snapshot_is_atomic(app, DocumentHistoryDirection::Redo);
}
