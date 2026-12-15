//! Document command history. The workspace owns replay and validation of
//! flowsheet snapshots, including any pending edits that block replay.

use rf_model::Flowsheet;

/// The command describes the edit. Its snapshots provide the two replay targets.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandHistoryEntry<C> {
    pub revision: u64,
    pub command: C,
    pub before: Option<Flowsheet>,
    pub after: Option<Flowsheet>,
}

impl<C> CommandHistoryEntry<C> {
    /// Record the command alone, without replay snapshots.
    pub fn new(revision: u64, command: C) -> Self {
        Self {
            revision,
            command,
            before: None,
            after: None,
        }
    }

    pub fn with_snapshots(revision: u64, command: C, before: Flowsheet, after: Flowsheet) -> Self {
        Self {
            revision,
            command,
            before: Some(before),
            after: Some(after),
        }
    }
}

/// Entries before the cursor are applied. The cursor indexes the next redo.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandHistory<C> {
    pub entries: Vec<CommandHistoryEntry<C>>,
    pub cursor: usize,
}

impl<C> Default for CommandHistory<C> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            cursor: 0,
        }
    }
}

impl<C> CommandHistory<C> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.entries.len()
    }

    pub fn current_entry(&self) -> Option<&CommandHistoryEntry<C>> {
        self.cursor
            .checked_sub(1)
            .and_then(|index| self.entries.get(index))
    }

    pub fn undo_entry(&self) -> Option<&CommandHistoryEntry<C>> {
        self.current_entry()
    }

    pub fn redo_entry(&self) -> Option<&CommandHistoryEntry<C>> {
        self.entries.get(self.cursor)
    }

    /// A new edit replaces the redo branch.
    pub fn record(&mut self, entry: CommandHistoryEntry<C>) {
        self.entries.truncate(self.cursor);
        self.entries.push(entry);
        self.cursor = self.entries.len();
    }

    /// Move the cursor after a successful undo and borrow the affected entry.
    pub fn step_undo(&mut self) -> Option<&CommandHistoryEntry<C>> {
        self.cursor = self.cursor.checked_sub(1)?;
        self.entries.get(self.cursor)
    }

    /// Move the cursor after a successful redo and borrow the affected entry.
    pub fn step_redo(&mut self) -> Option<&CommandHistoryEntry<C>> {
        let entry = self.entries.get(self.cursor)?;
        self.cursor += 1;
        Some(entry)
    }
}

impl<C: Clone> CommandHistory<C> {
    pub fn undo(&mut self) -> Option<CommandHistoryEntry<C>> {
        self.step_undo().cloned()
    }

    pub fn redo(&mut self) -> Option<CommandHistoryEntry<C>> {
        let entry = self.redo_entry()?.clone();
        self.cursor += 1;
        Some(entry)
    }
}
