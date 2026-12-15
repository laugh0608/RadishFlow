//! Editable flowsheet documents, command history and run acceptance shared by application hosts.

mod command_history;
mod flow_run;

pub use command_history::{CommandHistory, CommandHistoryEntry};
pub use flow_run::{
    FlowExecutionQualification, FlowPlanGeneration, FlowRunAcceptance, FlowRunDiscardReason,
    FlowRunDisposition, FlowRunId, FlowRunQualification, FlowRunTicket,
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

    pub fn replace_flowsheet(&mut self, flowsheet: Flowsheet, changed_at: DateTimeUtc) -> u64 {
        self.revision += 1;
        self.flowsheet = flowsheet;
        self.metadata.updated_at = changed_at;
        self.revision
    }
}
