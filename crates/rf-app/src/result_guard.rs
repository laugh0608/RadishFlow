//! An action can outlive the borrow that produced it. Keep only the identifying
//! metadata, and recheck against a fresh flow query before acting.
use std::{ops::Deref, sync::Arc};

use crate::SolveSnapshotMetadata;
use crate::result_query::{FlowResultMetadata, FlowResultOrigin, FlowResultView};

/// The host owns the concrete solver payloads. Their variants distinguish
/// results even when a host reuses a sequence and a snapshot ID.
pub trait FlowActionSnapshot: Deref<Target: FlowResultMetadata> {
    type Kind: PartialEq;

    fn sequence(&self) -> u64;
    fn payload_kind(&self) -> Self::Kind;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowResultGuard<I, K, D>(Arc<GuardedResult<I, K, D>>);

#[derive(Debug, PartialEq, Eq)]
enum GuardedResult<I, K, D> {
    Current {
        origin: FlowResultOrigin,
        id: I,
        sequence: u64,
        kind: K,
    },
    Failed {
        origin: FlowResultOrigin,
        diagnostic: D,
    },
}

impl<I: Clone + PartialEq, K: PartialEq, D: Clone + PartialEq> FlowResultGuard<I, K, D> {
    /// A projection may be built from an old record. Capturing its identity
    /// alone never establishes that the record is current.
    pub fn from_snapshot<R>(snapshot: &R) -> Option<Self>
    where
        R: FlowActionSnapshot<Kind = K, Target: FlowResultMetadata<Id = I, Diagnostic = D>>,
    {
        Some(Self(Arc::new(GuardedResult::Current {
            origin: snapshot.origin()?.clone(),
            id: snapshot.id().clone(),
            sequence: snapshot.sequence(),
            kind: snapshot.payload_kind(),
        })))
    }

    pub fn capture<R>(view: &FlowResultView<'_, R, D>) -> Option<Self>
    where
        R: FlowActionSnapshot<Kind = K, Target: FlowResultMetadata<Id = I, Diagnostic = D>>,
    {
        match *view {
            FlowResultView::Current { snapshot, .. } => Self::from_snapshot(snapshot),
            FlowResultView::Failed { diagnostic, origin } => {
                Some(Self(Arc::new(GuardedResult::Failed {
                    origin: origin.clone(),
                    diagnostic: diagnostic.clone(),
                })))
            }
            FlowResultView::Stale { .. } | FlowResultView::Missing { .. } => None,
        }
    }

    pub fn is_current<R>(&self, view: &FlowResultView<'_, R, D>) -> bool
    where
        R: FlowActionSnapshot<Kind = K, Target: FlowResultMetadata<Id = I, Diagnostic = D>>,
    {
        match (self.0.as_ref(), view) {
            (
                GuardedResult::Current {
                    origin: expected,
                    id,
                    sequence,
                    kind,
                },
                &FlowResultView::Current { snapshot, origin },
            ) => {
                expected == origin
                    && id == snapshot.id()
                    && *sequence == snapshot.sequence()
                    && *kind == snapshot.payload_kind()
            }
            (
                GuardedResult::Failed {
                    origin: expected,
                    diagnostic: summary,
                },
                &FlowResultView::Failed { diagnostic, origin },
            ) => expected == origin && summary == diagnostic,
            _ => false,
        }
    }

    pub fn is_current_failure<R>(&self, view: &FlowResultView<'_, R, D>) -> bool
    where
        R: FlowActionSnapshot<Kind = K, Target: FlowResultMetadata<Id = I, Diagnostic = D>>,
    {
        matches!(view, FlowResultView::Failed { .. }) && self.is_current(view)
    }
}
