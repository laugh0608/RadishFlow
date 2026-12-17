//! Read-only engineering discovery. Identities are document-scoped, never display paths.
//! Views borrow authoritative inputs and results; drafts are deliberately excluded.

mod actions;
mod stable_reference;
mod variables;
mod watch_list;
pub use actions::*;
pub use stable_reference::{StableVariableReference, VariableReferenceError};
pub use variables::*;
pub use watch_list::{
    VariableWatchCommand, VariableWatchDirection, VariableWatchList, VariableWatchOutcome,
};

use crate::{DocumentId, FlowsheetDocument, SolveSnapshot};
pub use rf_app::flow_objects::{ObjectDescriptor, ObjectId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowseError {
    DifferentDocument,
    ObjectMissing(ObjectId),
    VariableMissing(VariableId),
}

pub struct VariableBrowser<'a> {
    pub document: &'a FlowsheetDocument,
    current: Option<&'a crate::FlowSnapshotHeader>,
    stale: Option<&'a crate::FlowSnapshotHeader>,
}

impl<'a> VariableBrowser<'a> {
    /// Application reads bind inputs and results to their owning workspace.
    pub fn from_workspace(workspace: &'a crate::WorkspaceState) -> Self {
        use crate::result_query::FlowResultView;
        let (current, stale) = match workspace.flow_result() {
            FlowResultView::Current { snapshot, .. } => (Some(snapshot), None),
            FlowResultView::Stale { .. } => (
                None,
                crate::latest_snapshot(workspace).or_else(|| crate::stale_snapshot(workspace)),
            ),
            _ => (None, None),
        };
        Self {
            document: &workspace.document,
            current: current.map(|s| &**s),
            stale: stale.map(|s| &**s),
        }
    }

    /// Snapshots must come from the same workspace as the document.
    /// Revision filtering prevents stale values being presented as current; it is not a
    /// cross-workspace identity check for legacy snapshots that have no recorded origin.
    pub fn new(
        document: &'a FlowsheetDocument,
        current: Option<&'a SolveSnapshot>,
        stale: Option<&'a SolveSnapshot>,
    ) -> Self {
        Self {
            document,
            current: current
                .filter(|s| s.document_revision == document.revision)
                .map(|s| &s.common),
            stale: stale
                .filter(|s| s.document_revision != document.revision)
                .or(current.filter(|s| s.document_revision != document.revision))
                .map(|s| &s.common),
        }
    }

    pub fn document_id(&self) -> &DocumentId {
        &self.document.metadata.document_id
    }

    /// Object enumeration does not materialize variable values or the whole tree.
    pub fn objects(&self) -> Vec<ObjectDescriptor> {
        self.document.flow_objects().collect()
    }

    pub fn object(&self, id: &ObjectId) -> Result<ObjectDescriptor, BrowseError> {
        self.document
            .flow_object(id)
            .ok_or_else(|| BrowseError::ObjectMissing(id.clone()))
    }

    /// Unit ports reference stream objects, including missing references for diagnostics.
    pub fn stream_references(&self, id: &ObjectId) -> Result<Vec<(String, ObjectId)>, BrowseError> {
        self.document
            .stream_references(id)
            .ok_or_else(|| BrowseError::ObjectMissing(id.clone()))
    }

    pub fn read(&self, id: &VariableId) -> Result<VariableDescriptor, BrowseError> {
        if &id.document != self.document_id() {
            return Err(BrowseError::DifferentDocument);
        }
        self.variables(&id.object)?
            .into_iter()
            .find(|v| v.id == *id)
            .ok_or_else(|| BrowseError::VariableMissing(id.clone()))
    }

    /// Search matches names, identities, labels and SI units; returned values retain provenance.
    pub fn search(&self, query: &str) -> Vec<VariableDescriptor> {
        let query = query.trim().to_lowercase();
        let mut matches = Vec::new();
        for object in self.objects() {
            let object_matches = format!("{} {:?} {}", object.name, object.id, object.kind)
                .to_lowercase()
                .contains(&query);
            for variable in self
                .variables(&object.id)
                .expect("enumerated object exists in the borrowed document")
            {
                if object_matches
                    || format!(
                        "{} {:?} {}",
                        variable.label,
                        variable.id.field,
                        variable.unit_symbol()
                    )
                    .to_lowercase()
                    .contains(&query)
                {
                    matches.push(variable);
                }
            }
        }
        matches
    }
}

#[cfg(test)]
mod tests;
