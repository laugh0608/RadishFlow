//! Session-local admission of specification reports. The host owns the rules,
//! package selection, report contents and issue history.

use crate::input_version::Identity;
use crate::{DocumentId, FlowExecutionQualification, FlowPlanGeneration, FlowsheetDocument};

/// Supplied by the owner of an open document. Reopening or replacing that
/// document requires a new generation even when persisted ID/revision match.
/// The open-workspace owner advances this generation on every replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelingCheckSessionId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecificationReportIdentity {
    pub document_id: DocumentId,
    pub session: ModelingCheckSessionId,
    pub input_revision: u64,
}

pub trait SpecificationReport {
    const CONTRACT_VERSION: u32;

    fn contract_version(&self) -> u32;
    fn identity(&self) -> &SpecificationReportIdentity;
    fn plan_generation(&self) -> Option<&FlowPlanGeneration>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelingCheckFailure<E> {
    Panicked,
    RejectedReportIdentity,
    Check(E),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelingCheckPhase<E> {
    NotChecked,
    Stale,
    Checking,
    Current,
    Failed(ModelingCheckFailure<E>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelingCheckTicket {
    pub identity: SpecificationReportIdentity,
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceModelingCheckTicket {
    ticket: ModelingCheckTicket,
    attempt: Identity,
}

impl WorkspaceModelingCheckTicket {
    pub fn identity(&self) -> &SpecificationReportIdentity {
        &self.ticket.identity
    }
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum CheckCompletion<R> {
    Ignored,
    DocumentReplaced,
    Failed,
    Current(R),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelingCheckState<E> {
    identity: SpecificationReportIdentity,
    generation: u64,
    phase: ModelingCheckPhase<E>,
    workspace_input: Option<FlowExecutionQualification>,
    pending_workspace: Option<Identity>,
}

impl<E> ModelingCheckState<E> {
    pub fn new(document: &FlowsheetDocument) -> Self {
        Self {
            identity: SpecificationReportIdentity {
                document_id: document.metadata.document_id.clone(),
                session: ModelingCheckSessionId(1),
                input_revision: document.revision,
            },
            generation: 0,
            phase: ModelingCheckPhase::NotChecked,
            workspace_input: None,
            pending_workspace: None,
        }
    }

    pub fn identity(&self) -> &SpecificationReportIdentity {
        &self.identity
    }

    pub fn phase(&self) -> &ModelingCheckPhase<E> {
        &self.phase
    }

    pub fn workspace_input(&self) -> Option<&FlowExecutionQualification> {
        self.workspace_input.as_ref()
    }

    pub fn replace_document(&mut self, document: &FlowsheetDocument) {
        let next = self
            .identity
            .session
            .0
            .checked_add(1)
            .expect("check session exhausted");
        *self = Self::new(document);
        self.identity.session = ModelingCheckSessionId(next);
    }

    /// Returns true when the host must drop evidence from a different document.
    pub fn observe_document(&mut self, document: &FlowsheetDocument) -> bool {
        if self.identity.document_id != document.metadata.document_id {
            self.replace_document(document);
            return true;
        }
        if self.identity.input_revision != document.revision {
            self.identity.input_revision = document.revision;
            self.pending_workspace = None;
            self.phase = ModelingCheckPhase::Stale;
        }
        false
    }

    pub fn needs_check(&self) -> bool {
        matches!(
            self.phase,
            ModelingCheckPhase::NotChecked | ModelingCheckPhase::Stale
        )
    }

    /// Reuse the same input boundary for pending, failed and published checks.
    /// A document-only failure waits for an explicit retry or a formal edit.
    pub fn needs_workspace_check(&self, input: &FlowExecutionQualification) -> bool {
        self.needs_check()
            || match self.workspace_input() {
                Some(previous) => !previous.same_input(input),
                None => !matches!(self.phase, ModelingCheckPhase::Failed(_)),
            }
    }

    /// Begin a check for the last observed document.
    pub fn begin(&mut self) -> ModelingCheckTicket {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("check generation exhausted");
        self.workspace_input = None;
        self.pending_workspace = None;
        self.phase = ModelingCheckPhase::Checking;
        ModelingCheckTicket {
            identity: self.identity.clone(),
            generation: self.generation,
        }
    }

    pub fn begin_workspace(
        &mut self,
        input: FlowExecutionQualification,
    ) -> WorkspaceModelingCheckTicket {
        let ticket = self.begin();
        let attempt = Identity::fresh();
        self.workspace_input = Some(input);
        self.pending_workspace = Some(attempt.clone());
        WorkspaceModelingCheckTicket { ticket, attempt }
    }

    fn pending(&self, ticket: &ModelingCheckTicket) -> bool {
        matches!(self.phase, ModelingCheckPhase::Checking)
            && ticket.generation == self.generation
            && ticket.identity == self.identity
    }

    pub fn finish<R: SpecificationReport>(
        &mut self,
        ticket: &ModelingCheckTicket,
        result: Result<R, ModelingCheckFailure<E>>,
        document: &FlowsheetDocument,
    ) -> CheckCompletion<R> {
        if self.pending_workspace.is_some() || !self.pending(ticket) {
            return CheckCompletion::Ignored;
        }
        if self.observe_document(document) {
            return CheckCompletion::DocumentReplaced;
        }
        if self.identity != ticket.identity {
            return CheckCompletion::Ignored;
        }
        self.publish(result)
    }

    pub fn finish_workspace<R: SpecificationReport>(
        &mut self,
        ticket: &WorkspaceModelingCheckTicket,
        result: Result<R, ModelingCheckFailure<E>>,
        input: &FlowExecutionQualification,
    ) -> CheckCompletion<R> {
        // Only the pending ticket may invalidate this check. Revoking a solve
        // changes its receipt epoch without changing the specification inputs.
        if !self.pending(&ticket.ticket) || self.pending_workspace.as_ref() != Some(&ticket.attempt)
        {
            return CheckCompletion::Ignored;
        }
        self.pending_workspace = None;
        if !self
            .workspace_input()
            .is_some_and(|checked| checked.same_input(input))
            || input.input.document_id() != &self.identity.document_id
            || input.input.revision() != self.identity.input_revision
        {
            self.phase = ModelingCheckPhase::Stale;
            return CheckCompletion::Ignored;
        }
        self.publish(result)
    }

    fn publish<R: SpecificationReport>(
        &mut self,
        result: Result<R, ModelingCheckFailure<E>>,
    ) -> CheckCompletion<R> {
        let error = match result {
            Ok(report)
                if report.identity() == &self.identity
                    && report.contract_version() == R::CONTRACT_VERSION
                    && self
                        .workspace_input()
                        .is_none_or(|input| report.plan_generation() == Some(&input.plan)) =>
            {
                self.phase = ModelingCheckPhase::Current;
                return CheckCompletion::Current(report);
            }
            Ok(_) => ModelingCheckFailure::RejectedReportIdentity,
            Err(error) => error,
        };
        self.phase = ModelingCheckPhase::Failed(error);
        CheckCompletion::Failed
    }
}
