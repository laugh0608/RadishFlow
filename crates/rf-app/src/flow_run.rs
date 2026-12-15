//! Session-local identity and single-use acceptance of flowsheet completions.
//! Nothing in this module is persisted or sent to a numerical solver.

use std::sync::Arc;

use crate::{DocumentId, FlowsheetDocument};

#[derive(Debug, Clone)]
struct Identity(Arc<()>);

impl Identity {
    fn fresh() -> Self {
        Self(Arc::new(()))
    }
}

impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Identity {}

/// Opaque, non-reusable attempt identity, independent of snapshot numbering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRunId(Identity);

/// A distinct version of an applied plan or draft, even after undo restores its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowPlanGeneration(Identity);

impl FlowPlanGeneration {
    pub fn fresh() -> Self {
        Self(Identity::fresh())
    }
}

/// Read-only identity used for duplicate submissions and the start handshake.
/// Cloning this key does not grant completion or cancellation ownership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRunQualification {
    session: Identity,
    input: Identity,
    epoch: Identity,
    document_id: DocumentId,
    revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowExecutionQualification {
    pub input: FlowRunQualification,
    pub plan: FlowPlanGeneration,
}

impl FlowExecutionQualification {
    pub fn same_input(&self, other: &Self) -> bool {
        self.input.same_input(&other.input) && self.plan == other.plan
    }
}

impl FlowRunQualification {
    pub fn document_id(&self) -> &DocumentId {
        &self.document_id
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Revoking an attempt leaves the identity of its physical inputs intact.
    pub fn same_input(&self, other: &Self) -> bool {
        self.same_session(other) && self.input == other.input && self.revision == other.revision
    }

    pub fn same_session(&self, other: &Self) -> bool {
        self.session == other.session && self.document_id == other.document_id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowRunDiscardReason {
    DifferentSession,
    InputChanged,
    AcceptanceRevoked,
    PlanChanged,
    Superseded,
    AlreadySettled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowRunDisposition {
    Applied,
    Discarded(FlowRunDiscardReason),
}

/// The single-use right to present a completion. Only its read-only identity
/// can be cloned. The first decision is final, including a rejection.
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<rf_app::FlowRunTicket>();
/// ```
#[must_use = "retain this ticket until completion or revoke the attempt"]
#[derive(Debug)]
pub struct FlowRunTicket {
    execution: FlowExecutionQualification,
    run_id: FlowRunId,
    settled: bool,
}

impl FlowRunTicket {
    pub fn execution_qualification(&self) -> &FlowExecutionQualification {
        &self.execution
    }

    pub fn run_id(&self) -> &FlowRunId {
        &self.run_id
    }
}

/// Acceptance state for one open workspace. A transaction clone retains
/// identity. Reopening the document requires a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRunAcceptance {
    session: Identity,
    input: Identity,
    epoch: Identity,
    pending: Option<FlowRunId>,
}

impl FlowRunAcceptance {
    pub fn new_session() -> Self {
        Self {
            session: Identity::fresh(),
            input: Identity::fresh(),
            epoch: Identity::fresh(),
            pending: None,
        }
    }

    pub fn qualification(&self, document: &FlowsheetDocument) -> FlowRunQualification {
        FlowRunQualification {
            session: self.session.clone(),
            input: self.input.clone(),
            epoch: self.epoch.clone(),
            document_id: document.metadata.document_id.clone(),
            revision: document.revision,
        }
    }

    pub fn execution_qualification(
        &self,
        document: &FlowsheetDocument,
        plan: &FlowPlanGeneration,
    ) -> FlowExecutionQualification {
        FlowExecutionQualification {
            input: self.qualification(document),
            plan: plan.clone(),
        }
    }

    /// Called on every committed physical edit, including undo and redo.
    pub fn input_changed(&mut self) {
        self.input = Identity::fresh();
        self.pending = None;
    }

    /// Invalidate unpublished work without changing the identity of accepted results.
    pub fn revoke(&mut self) {
        self.epoch = Identity::fresh();
        self.pending = None;
    }

    pub fn revoke_run(&mut self, id: &FlowRunId) -> bool {
        if self.pending.as_ref() != Some(id) {
            return false;
        }
        self.revoke();
        true
    }

    pub fn pending(&self) -> Option<&FlowRunId> {
        self.pending.as_ref()
    }

    /// Register the attempt after preflight. Scheduling belongs to the caller.
    pub fn prepare(
        &mut self,
        document: &FlowsheetDocument,
        plan: &FlowPlanGeneration,
    ) -> FlowRunTicket {
        let run_id = FlowRunId(Identity::fresh());
        self.pending = Some(run_id.clone());
        FlowRunTicket {
            execution: self.execution_qualification(document, plan),
            run_id,
            settled: false,
        }
    }

    /// Compare against the current document and applied plan before publication.
    /// Check the plan before the epoch because a plan change also revokes acceptance.
    pub fn accept(
        &mut self,
        ticket: &mut FlowRunTicket,
        document: &FlowsheetDocument,
        plan: &FlowPlanGeneration,
    ) -> FlowRunDisposition {
        use FlowRunDiscardReason as Reason;
        if ticket.settled {
            return FlowRunDisposition::Discarded(Reason::AlreadySettled);
        }
        ticket.settled = true;
        let captured = &ticket.execution.input;
        let reason = if self.session != captured.session
            || document.metadata.document_id != captured.document_id
        {
            Reason::DifferentSession
        } else if self.input != captured.input || document.revision != captured.revision {
            Reason::InputChanged
        } else if &ticket.execution.plan != plan {
            Reason::PlanChanged
        } else if self.epoch != captured.epoch {
            Reason::AcceptanceRevoked
        } else if self.pending.as_ref() != Some(&ticket.run_id) {
            Reason::Superseded
        } else {
            self.pending = None;
            return FlowRunDisposition::Applied;
        };
        FlowRunDisposition::Discarded(reason)
    }
}
