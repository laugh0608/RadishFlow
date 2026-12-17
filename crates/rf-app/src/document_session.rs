//! Mutations of one open document, its history and its pending runs.

use crate::{
    CommandHistory, DateTimeUtc, DocumentHistoryDirection, FlowRunAcceptance, FlowsheetDocument,
    MissingHistorySnapshot, ReplayedCommand,
};
use rf_model::Flowsheet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputCommandCommit {
    pub revision: u64,
    pub changed: bool,
}

/// Exclusive access to the three parts of one open session for a single operation.
/// The host retains ownership of its document and UI state. An operation that
/// advances the revision must retire the old physical input before returning.
pub struct DocumentSessionMut<'a, C> {
    document: &'a mut FlowsheetDocument,
    history: &'a mut CommandHistory<C>,
    acceptance: &'a mut FlowRunAcceptance,
}

impl<'a, C> DocumentSessionMut<'a, C> {
    pub fn new(
        document: &'a mut FlowsheetDocument,
        history: &'a mut CommandHistory<C>,
        acceptance: &'a mut FlowRunAcceptance,
    ) -> Self {
        Self {
            document,
            history,
            acceptance,
        }
    }

    /// Record a command after the caller has checked its preconditions.
    pub fn commit(self, command: C, next: Flowsheet, changed_at: DateTimeUtc) -> u64 {
        let revision = self
            .document
            .commit_command(self.history, command, next, changed_at);
        self.acceptance.input_changed();
        revision
    }

    /// Equal prepared inputs preserve pending runs and any redo branch.
    pub fn commit_input(
        self,
        command: C,
        next: Flowsheet,
        changed_at: DateTimeUtc,
    ) -> InputCommandCommit {
        if self.document.flowsheet == next {
            return InputCommandCommit {
                revision: self.document.revision,
                changed: false,
            };
        }
        InputCommandCommit {
            revision: self.commit(command, next, changed_at),
            changed: true,
        }
    }

    pub fn replay(
        self,
        direction: DocumentHistoryDirection,
        changed_at: DateTimeUtc,
    ) -> Result<Option<ReplayedCommand<'a, C>>, MissingHistorySnapshot> {
        let replay = self
            .document
            .replay_command(self.history, direction, changed_at)?;
        if replay.is_some() {
            self.acceptance.input_changed();
        }
        Ok(replay)
    }
}
