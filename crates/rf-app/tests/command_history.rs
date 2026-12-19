use rf_app::{CommandHistory, CommandHistoryEntry};
use rf_model::Flowsheet;

#[test]
fn borrowed_history_does_not_require_a_default_or_cloneable_command() {
    struct Edit(u64);
    let mut history = CommandHistory::<Edit>::default();
    history.record(CommandHistoryEntry::with_snapshots(
        7,
        Edit(42),
        Flowsheet::new("before"),
        Flowsheet::new("after"),
    ));
    let pending = history.undo_entry().unwrap();
    assert_eq!(pending.command.0, 42);
    assert_eq!(pending.before.as_ref().unwrap().name, "before");
    assert_eq!(history.cursor, 1);
    assert_eq!(history.step_undo().unwrap().revision, 7);
    assert!(history.step_undo().is_none());
    assert!(!history.can_undo());
    assert!(history.current_entry().is_none());
    assert_eq!(
        history.redo_entry().unwrap().after.as_ref().unwrap().name,
        "after"
    );
    assert_eq!(history.cursor, 0);
    assert_eq!(history.step_redo().unwrap().command.0, 42);
    assert!(history.step_redo().is_none());
    assert!(!history.can_redo());
    assert_eq!(history.cursor, 1);
}

#[test]
fn owned_results_are_independent_of_the_recorded_snapshots() {
    let mut history = CommandHistory::new();
    let edit = CommandHistoryEntry::with_snapshots(
        3,
        String::from("rename"),
        Flowsheet::new("original"),
        Flowsheet::new("renamed"),
    );
    history.record(edit.clone());
    let mut undone = history.undo().unwrap();
    undone.command.clear();
    undone.before.as_mut().unwrap().name.clear();
    assert_eq!(history.redo_entry(), Some(&edit));
    let mut redone = history.redo().unwrap();
    assert_eq!(redone, edit);
    redone.after.as_mut().unwrap().name.clear();
    assert_eq!(history.current_entry(), Some(&edit));
}

#[test]
fn recording_after_multiple_undos_replaces_only_the_redo_tail() {
    let mut history = CommandHistory::new();
    for revision in 1..=3 {
        history.record(CommandHistoryEntry::new(revision, revision));
    }
    assert_eq!(history.undo().unwrap().command, 3);
    assert_eq!(history.step_undo().unwrap().command, 2);
    assert_eq!(history.len(), 3);
    assert_eq!(history.cursor, 1);
    history.record(CommandHistoryEntry::new(6, 4));
    assert_eq!(history.len(), 2);
    assert_eq!(history.cursor, 2);
    assert_eq!(history.entries[0].revision, 1);
    assert_eq!(history.entries[1].revision, 6);
    assert!(history.redo().is_none());
    assert_eq!(history.undo().unwrap().command, 4);
    assert_eq!(history.undo().unwrap().command, 1);
    assert!(history.undo().is_none());
}
