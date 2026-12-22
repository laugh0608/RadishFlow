//! Editable flowsheets, input validation, command history, run acceptance and result queries shared by application hosts.

mod command_history;
mod document_session;
pub mod flow_objects;
mod flow_origin;
mod flow_run;
mod input_version;
mod result_guard;
pub mod result_query;
mod solve_session;
pub mod specification_check;
mod stream_input;
pub mod stream_query;
mod unit_input;
pub mod variable_reference;

pub use command_history::{
    CommandHistory, CommandHistoryEntry, DocumentHistoryDirection, MissingHistorySnapshot,
    ReplayedCommand,
};
pub use document_session::{DocumentSessionMut, InputCommandCommit};
pub use flow_run::{
    FlowExecutionQualification, FlowPlanGeneration, FlowRunAcceptance, FlowRunDiscardReason,
    FlowRunDisposition, FlowRunId, FlowRunQualification, FlowRunTicket,
};
pub use input_version::{DocumentInputVersion, NumericEditVersion};
pub use solve_session::{
    RunStatus, SimulationMode, SolvePendingReason, SolveSessionState, SolveSnapshotMetadata,
};
pub use stream_input::{
    CompositionError, StreamInput, StreamInputError, validate_stream_composition,
};

pub use unit_input::{
    NumericInputBaseline, UnitInputError, UnitInputField, UnitInputRules, UnitInputValue,
    unit_variables,
};

use std::fmt;
use std::time::SystemTime;

use rf_model::Flowsheet;

pub type DateTimeUtc = SystemTime;

/// Persistent document identity. Reopening the same document starts a new session with this ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentId(String);

impl DocumentId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for DocumentId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for DocumentId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentMetadata {
    pub document_id: DocumentId,
    pub title: String,
    /// Version of the document metadata, independent of the project file version.
    pub schema_version: u32,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

impl DocumentMetadata {
    pub fn new(
        document_id: impl Into<DocumentId>,
        title: impl Into<String>,
        created_at: DateTimeUtc,
    ) -> Self {
        Self {
            document_id: document_id.into(),
            title: title.into(),
            schema_version: 1,
            created_at,
            updated_at: created_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowsheetDocument {
    pub revision: u64,
    pub flowsheet: Flowsheet,
    pub metadata: DocumentMetadata,
}

impl FlowsheetDocument {
    pub fn new(flowsheet: Flowsheet, metadata: DocumentMetadata) -> Self {
        Self::from_revision(flowsheet, metadata, 0)
    }

    /// Restores an existing revision without recording an edit or changing either timestamp.
    pub fn from_revision(flowsheet: Flowsheet, metadata: DocumentMetadata, revision: u64) -> Self {
        Self {
            revision,
            flowsheet,
            metadata,
        }
    }

    /// Apply a replacement without recording a new command, including during history replay.
    pub fn replace_flowsheet(&mut self, flowsheet: Flowsheet, changed_at: DateTimeUtc) -> u64 {
        self.replace_and_take_previous(flowsheet, changed_at);
        self.revision
    }

    /// Commit one prepared edit to this document and its history.
    /// Callers check identities, drafts and no-op conditions before committing.
    pub fn commit_command<C>(
        &mut self,
        history: &mut CommandHistory<C>,
        command: C,
        next: Flowsheet,
        changed_at: DateTimeUtc,
    ) -> u64 {
        let after = next.clone();
        let before = self.replace_and_take_previous(next, changed_at);
        history.record(CommandHistoryEntry::with_snapshots(
            self.revision,
            command,
            before,
            after,
        ));
        self.revision
    }

    fn replace_and_take_previous(
        &mut self,
        flowsheet: Flowsheet,
        changed_at: DateTimeUtc,
    ) -> Flowsheet {
        self.revision += 1;
        self.metadata.updated_at = changed_at;
        std::mem::replace(&mut self.flowsheet, flowsheet)
    }
}
