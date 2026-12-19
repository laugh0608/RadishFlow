//! Versions shared by transactions within an open document. Cloning an unchanged
//! transaction preserves identity. Independent edits never share a version.

use crate::DocumentId;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) struct Identity(Arc<()>);

impl Identity {
    pub(crate) fn fresh() -> Self {
        Self(Arc::new(()))
    }
}

impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Identity {}

/// Physical input only. Starting or revoking an attempt leaves this version intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentInputVersion {
    pub(crate) session: Identity,
    pub(crate) input: Identity,
    pub(crate) document_id: DocumentId,
    pub(crate) revision: u64,
}

/// Controls address edits by local generation. Cross-transaction checks must
/// also distinguish branches that advanced the same counter independently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericEditVersion {
    generation: u64,
    identity: Identity,
}

impl NumericEditVersion {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            identity: Identity::fresh(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}
