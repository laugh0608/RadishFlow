//! DS1-C. Preview and explicit confirmation each require a fresh package read.
//! Only the owning session can authorize a write from its live trial report.
mod check;

use super::{
    AuthorizationStage, DesignTask, Field, Host, Issue, Reason, TrialReport, TrialSession,
    TrialStep,
};
use crate::{
    design_specifications::{DesignBasis, StartPlan, forward::ForwardCheck},
    equation_actions::split_write,
    flow_actions::{
        FlowAction, FlowActionError, FlowActionReceipt, FlowActionRequest, FlowEditContext,
        execute_flow_action, preflight_flow_action,
    },
};
use rf_app::FlowRunId;
use rf_property_package::{PackageLoadError, PropertyPackageProvider};
use rf_solver::equation_oriented::VerifiedCompositionTarget;
use rf_ui::{
    AppState, SimulationMode, result_query::ExecutedPropertyPackage, variable_browser::VariableId,
};

pub(super) use check::Pending;
pub use check::{AdoptionCompletion, AdoptionWorker};

#[derive(Debug)]
pub enum AdoptionError {
    Busy,
    NoCandidate,
    WrongRun,
    StalePreview,
    Ineligible(Issue),
    Package(Box<PackageLoadError>),
    PackageChanged,
    Worker(String),
    Edit(Box<FlowActionError>),
}

impl From<FlowActionError> for AdoptionError {
    fn from(error: FlowActionError) -> Self {
        Self::Edit(Box::new(error))
    }
}

/// Display data, never accepted as an edit request. All quantities retain the
/// original solver precision. The only writable field is named by variable.
#[derive(Debug, Clone, PartialEq)]
pub struct AdoptionDiff {
    pub trial_id: FlowRunId,
    pub input_revision: u64,
    pub start_plan: StartPlan,
    pub variable: VariableId,
    pub original: f64,
    pub proposed: f64,
    pub interval: (f64, f64),
    pub target: VerifiedCompositionTarget,
    pub package: ExecutedPropertyPackage,
}

impl AdoptionDiff {
    pub fn change(&self) -> f64 {
        self.proposed - self.original
    }
    pub fn lower_margin(&self) -> f64 {
        self.proposed - self.interval.0
    }
    pub fn upper_margin(&self) -> f64 {
        self.interval.1 - self.proposed
    }
    pub fn changes_input(&self) -> bool {
        self.proposed != self.original
    }
}

/// An open preview grants no write on its own. Opening another one supersedes
/// this identity even for the same trial and an identical numerical diff.
#[derive(Debug)]
pub struct AdoptionPreview {
    id: FlowRunId,
    diff: Box<AdoptionDiff>,
}

impl AdoptionPreview {
    pub(in crate::design_specifications) fn id(&self) -> &FlowRunId {
        &self.id
    }

    pub fn diff(&self) -> &AdoptionDiff {
        &self.diff
    }
}

#[derive(Debug)]
pub struct AdoptionReceipt {
    pub diff: AdoptionDiff,
    pub write: FlowActionReceipt,
    forward: ForwardCheck,
}

impl AdoptionReceipt {
    /// The comparison keeps the accepted target, independent of any display edits.
    pub fn into_forward(self) -> ForwardCheck {
        self.forward
    }
}

#[derive(Debug)]
pub enum AdoptionOutcome {
    Preview(AdoptionPreview),
    Adopted(Box<AdoptionReceipt>),
    Discarded,
}

impl TrialReport {
    fn proposed_write(
        &self,
        app: &AppState,
    ) -> Result<(AdoptionDiff, FlowActionRequest), AdoptionError> {
        let candidate = self.outcome().map_err(|_| AdoptionError::NoCandidate)?;
        let split = candidate.split();
        let input = FlowEditContext::capture(&app.workspace);
        let request = split_write(&input, split);
        let FlowAction::Write { variable, .. } = &request.action else {
            unreachable!("single split write")
        };
        let diff = AdoptionDiff {
            trial_id: self.step.run_id().clone(),
            input_revision: input.revision(),
            start_plan: self.checked.start_plan(),
            variable: variable.clone(),
            original: self.checked.original_alpha(),
            proposed: split.value,
            interval: split.interval,
            target: candidate.target().clone(),
            package: candidate.package().clone(),
        };
        Ok((diff, request))
    }
}

impl TrialSession {
    fn qualified_report<'a>(
        &mut self,
        task: &DesignTask,
        host: Host<'a>,
        trial: &FlowRunId,
    ) -> Result<(&mut TrialReport, &'a DesignBasis), AdoptionError> {
        if self.pending().is_some() {
            return Err(AdoptionError::Busy);
        }
        let report = self.report.as_ref().ok_or(AdoptionError::NoCandidate)?;
        if report.step.run_id() != trial {
            return Err(AdoptionError::WrongRun);
        }
        if report.outcome.is_err() {
            return Err(AdoptionError::NoCandidate);
        }
        let basis = report
            .checked
            .checked_basis(task, host, AuthorizationStage::BeforeStart)
            .map_err(|issue| {
                // Time alone can block a new action without revoking an
                // authorized numerical report. Package expiry is terminal.
                if issue.field != Field::Authorization || issue.reason != Reason::Expired {
                    self.invalidate();
                }
                AdoptionError::Ineligible(issue)
            })?;
        Ok((self.report.as_mut().expect("checked report"), basis))
    }

    /// Use a provider for the current local source, with the latest cache index.
    pub fn request_preview(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
        trial: &FlowRunId,
        provider: impl PropertyPackageProvider + Send + 'static,
    ) -> Result<AdoptionWorker, AdoptionError> {
        let (report, basis) = self.qualified_report(task, host, trial)?;
        report.open_preview = None;
        self.dispatch_check(host, basis, trial, None, provider)
    }

    /// Closing the dialog keeps an otherwise valid candidate for a new preview.
    pub fn dismiss_preview(&mut self, preview: &AdoptionPreview) -> bool {
        if let Some(pending) = &self.adoption {
            if pending.confirmed.as_ref().map(|p| &p.id) != Some(&preview.id) {
                return false;
            }
            return self.cancel(&pending.step.run_id().clone());
        }
        let Some(report) = &mut self.report else {
            return false;
        };
        if report.open_preview.as_ref() != Some(&preview.id) {
            return false;
        }
        report.open_preview = None;
        true
    }

    /// Only an explicit user confirmation may call this. Consume the dialog
    /// identity first; any retry requires a new preview.
    pub fn request_confirmation(
        &mut self,
        task: &DesignTask,
        host: Host<'_>,
        preview: &AdoptionPreview,
        provider: impl PropertyPackageProvider + Send + 'static,
    ) -> Result<AdoptionWorker, AdoptionError> {
        if self.pending().is_some() {
            return Err(AdoptionError::Busy);
        }
        if !self.dismiss_preview(preview) {
            return Err(AdoptionError::StalePreview);
        }
        let trial = &preview.diff.trial_id;
        let (report, basis) = self.qualified_report(task, host, trial)?;
        let (current, _) = report.proposed_write(host.app)?;
        if &current != preview.diff() {
            return Err(AdoptionError::StalePreview);
        }
        let confirmed = AdoptionPreview {
            id: preview.id.clone(),
            diff: Box::new(current),
        };
        self.dispatch_check(host, basis, trial, Some(confirmed), provider)
    }

    /// Join first, then supply live host state. The preview branch preflights
    /// on a transaction clone. Only a matching confirmation reaches the writer.
    pub fn collect_adoption(
        &mut self,
        task: &DesignTask,
        host: Host<'_, &mut AppState>,
        completion: AdoptionCompletion,
    ) -> Result<AdoptionOutcome, AdoptionError> {
        let live = host.read();
        let Some((pending, loaded)) = self.receive_check(task, live, completion)? else {
            return Ok(AdoptionOutcome::Discarded);
        };
        let (report, basis) = self.qualified_report(task, live, &pending.trial)?;
        if loaded.descriptor() != basis.descriptor() || loaded.provenance() != basis.provenance() {
            self.invalidate();
            return Err(AdoptionError::PackageChanged);
        }
        let (diff, request) = report.proposed_write(live.app)?;
        let Some(expected) = pending.confirmed else {
            preflight_flow_action(live.app, live.access, &request)?;
            let id = pending.step.run_id().clone();
            report.open_preview = Some(id.clone());
            return Ok(AdoptionOutcome::Preview(AdoptionPreview {
                id,
                diff: Box::new(diff),
            }));
        };
        if expected.diff() != &diff {
            return Err(AdoptionError::StalePreview);
        }

        let write = execute_flow_action(host.app, host.access, &request, host.now)?;
        if write.invalidates_flow_results() {
            host.app.workspace.solve_session.mark_candidate_adopted();
        }
        host.app.set_simulation_mode(SimulationMode::Hold);
        let checked = self.report.take().expect("qualified trial").checked;
        let forward = ForwardCheck::after_adoption(host.app, checked, &diff);
        Ok(AdoptionOutcome::Adopted(Box::new(AdoptionReceipt {
            diff,
            write,
            forward,
        })))
    }
}
