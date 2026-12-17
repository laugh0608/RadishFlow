//! Read-only qualification of the last published result. The host retains the full
//! execution payload and checks its method-specific compatibility with the plan.
use std::{collections::VecDeque, ops::Deref};

pub use crate::flow_origin::{
    EquationExecutionEvidence, ExecutedFlowPlan, ExecutedPropertyPackage, FlowExecutionEvidence,
    FlowResultOrigin, MixedExecutionEvidence, ModularExecutionEvidence, ResultDataOrigin,
    ResultStatus,
};
pub use crate::result_guard::{FlowActionSnapshot, FlowResultGuard};
use crate::{
    FlowExecutionQualification, FlowPlanGeneration, SolveSessionState, SolveSnapshotMetadata,
};

pub trait FlowResultMetadata: SolveSnapshotMetadata {
    fn origin(&self) -> Option<&FlowResultOrigin>;
}

/// The failure payload stays with its owner. Only a matching published summary
/// can be exposed, even if the previous successful result is still in history.
pub struct FlowFailureRef<'a, D> {
    pub origin: &'a FlowResultOrigin,
    pub diagnostic: &'a D,
    pub document_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowResultUnavailable {
    NoResult,
    InputChanged,
    PlanChanged,
    DifferentSession,
    UnqualifiedSnapshot,
}

/// Borrowed values exist only in Current. Stale metadata cannot be used to read numbers.
#[derive(Debug)]
pub enum FlowResultView<'a, R, D> {
    Current {
        snapshot: &'a R,
        origin: &'a FlowResultOrigin,
    },
    Stale {
        origin: Option<&'a FlowResultOrigin>,
        reason: FlowResultUnavailable,
    },
    Missing {
        reason: FlowResultUnavailable,
    },
    Failed {
        diagnostic: &'a D,
        origin: &'a FlowResultOrigin,
    },
}

impl<'a, R, D> FlowResultView<'a, R, D> {
    pub fn current_snapshot(&self) -> Option<&'a R> {
        match self {
            Self::Current { snapshot, .. } => Some(*snapshot),
            _ => None,
        }
    }

    pub fn diagnostic(&self) -> Option<&'a D>
    where
        R: Deref,
        R::Target: SolveSnapshotMetadata<Diagnostic = D>,
    {
        match *self {
            Self::Current { snapshot, .. } => Some(snapshot.summary()),
            Self::Failed { diagnostic, .. } => Some(diagnostic),
            _ => None,
        }
    }

    pub fn status(&self) -> ResultStatus {
        match self {
            Self::Current { .. } => ResultStatus::Current,
            Self::Stale { .. } => ResultStatus::Stale,
            Self::Missing { .. } => ResultStatus::Missing,
            Self::Failed { .. } => ResultStatus::Failed,
        }
    }
}

impl<S: FlowResultMetadata> SolveSessionState<S> {
    /// History lookup only. A matching ID and revision do not establish currentness.
    pub fn latest_snapshot<'a, R: Deref<Target = S>>(
        &self,
        history: &'a VecDeque<R>,
    ) -> Option<&'a R> {
        let id = self.latest_snapshot.as_ref()?;
        let snapshot = history.iter().rev().find(|entry| entry.id() == id)?;
        (snapshot.document_revision() == self.observed_revision).then_some(snapshot)
    }

    pub fn stale_snapshot<'a, R: Deref<Target = S>>(
        &self,
        history: &'a VecDeque<R>,
        plan: &FlowPlanGeneration,
    ) -> Option<&'a R> {
        // A rerun changes the pending reason without making old numbers current.
        if self.latest_snapshot.is_some() || self.latest_diagnostic.is_some() {
            return None;
        }
        history.iter().rev().find(|entry| {
            entry.document_revision() != self.observed_revision
                || entry.origin().is_some_and(|origin| !origin.same_plan(plan))
        })
    }

    pub fn flow_result<'a, R: Deref<Target = S>>(
        &self,
        current: &FlowExecutionQualification,
        history: &'a VecDeque<R>,
        failure: Option<FlowFailureRef<'a, S::Diagnostic>>,
        matches_plan: impl FnOnce(&R) -> bool,
    ) -> FlowResultView<'a, R, S::Diagnostic>
    where
        S: 'a,
    {
        if let Some(snapshot) = self.latest_snapshot(history) {
            let Some(origin) = snapshot.origin() else {
                return FlowResultView::Missing {
                    reason: FlowResultUnavailable::UnqualifiedSnapshot,
                };
            };
            if origin.current_for(current)
                && snapshot.document_revision() == current.input.revision()
                && matches_plan(snapshot)
            {
                return FlowResultView::Current { snapshot, origin };
            }
            return origin.unavailable_for(current);
        }
        if let Some(failure) = failure
            && failure.origin.current_for(current)
            && failure.document_revision == current.input.revision()
            && self.latest_diagnostic.as_ref() == Some(failure.diagnostic)
        {
            return FlowResultView::Failed {
                diagnostic: failure.diagnostic,
                origin: failure.origin,
            };
        }
        if let Some(snapshot) = self.stale_snapshot(history, &current.plan) {
            return match snapshot.origin() {
                Some(origin) => origin.unavailable_for(current),
                None => FlowResultView::Stale {
                    origin: None,
                    reason: FlowResultUnavailable::UnqualifiedSnapshot,
                },
            };
        }
        FlowResultView::Missing {
            reason: FlowResultUnavailable::NoResult,
        }
    }
}

impl FlowResultOrigin {
    fn unavailable_for<R, D>(
        &self,
        current: &FlowExecutionQualification,
    ) -> FlowResultView<'_, R, D> {
        if !self.same_session(current) {
            return FlowResultView::Missing {
                reason: FlowResultUnavailable::DifferentSession,
            };
        }
        FlowResultView::Stale {
            origin: Some(self),
            reason: if self.same_plan(&current.plan) {
                FlowResultUnavailable::InputChanged
            } else {
                FlowResultUnavailable::PlanChanged
            },
        }
    }
}
