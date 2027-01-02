//! Keep trial tickets, plan edits and formal result authority on the host.
mod adoption;
mod forward;
mod trial;
mod vapor;
pub use forward::HeaterForwardReview;
pub use forward::VaporForwardReview;
pub use vapor::{VaporDifference, VaporPreview};
mod scheduling;
use super::*;
use crate::pr76_edit_session::binding::LoadFailure;
use crate::{
    design_specifications::heater::{HeaterContext, HeaterIssue},
    pr76_edit_session::Failure,
};
pub use adoption::{HeaterActionError, HeaterDifference, HeaterPreview};
use rf_property_package::LoadedPr76PropertyPackage;
use rf_ui::WorkspaceState;
pub(super) use scheduling::{RunningTrial, TrialReply};

#[derive(Default)]
pub(super) struct HeaterReview {
    pub(super) candidate: Option<Box<crate::design_specifications::heater::trial::HeaterCandidate>>,
    vapor: Option<Box<crate::design_specifications::heater::vapor::VaporCandidate>>,
    preview: Option<String>,
    failure: Option<scheduling::TrialFailure>,
    forward: Option<forward::Forward>,
}

impl Project {
    pub(super) fn clear_heater_review(&mut self) {
        self.heater = HeaterReview::default();
    }
}

struct Source {
    bundle: files::Bundle,
    binding: Binding,
}

impl Source {
    fn capture(owner: &Workbench) -> Result<Self, HeaterIssue> {
        let host = owner.heater_context()?;
        let bundle = owner
            .project
            .as_ref()
            .and_then(|p| p.basis.bundle.clone())
            .ok_or(HeaterIssue::Changed)?;
        Ok(Self {
            bundle,
            binding: host.binding.clone(),
        })
    }

    fn check_files(&self) -> Result<(), Diagnostic> {
        if self.bundle.check_package_files()? != *self.binding.package().files() {
            return Err(files::load_error(LoadFailure::Changed));
        }
        Ok(())
    }

    fn load(&self) -> Result<LoadedPr76PropertyPackage, Diagnostic> {
        self.check_files()?;
        self.binding.load().map_err(files::load_error)
    }
}

impl Workbench {
    pub(super) fn revoke_heater_work(&mut self) {
        if let Some(p) = &self.project
            && self
                .session
                .pending()
                .is_some_and(|id| p.heater.owns_forward(id))
        {
            self.session.pause();
        }
        if let Some(trial) = self.worker.as_mut().and_then(|w| w.trial.as_mut()) {
            trial.revoke();
        }
    }

    fn design_project(&self) -> Result<&Project, HeaterIssue> {
        let p = self
            .project
            .as_ref()
            .ok_or(HeaterIssue::AuthoringRequired)?;
        if self.closed
            || self.view_id.is_empty()
            || !p.authoring()
            || !p.managed.as_ref().is_some_and(|m| m.entry.authoring)
        {
            return Err(HeaterIssue::AuthoringRequired);
        }
        Ok(p)
    }

    pub(crate) fn design_workspace(&self) -> Result<&WorkspaceState, HeaterIssue> {
        Ok(&self.design_project()?.app.workspace)
    }

    pub(crate) fn heater_context(&self) -> Result<HeaterContext<'_>, HeaterIssue> {
        // The modal owner takes its own dialog out for the duration of an
        // action or a worker receipt. Other clients cannot displace it.
        if self.design_dialog.is_some() {
            return Err(HeaterIssue::PendingReview);
        }
        let p = self.design_project()?;
        let w = &p.app.workspace;
        if !self.can_edit()
            || self.worker.is_some()
            || self.session.busy()
            || w.pending_flow_run().is_some()
        {
            return Err(HeaterIssue::Busy);
        }
        if p.model_review_open() || self.editing.reviewing_paste() {
            return Err(HeaterIssue::PendingReview);
        }

        // Recompute on demand: expiry and source review can change without a
        // document edit. Preserve all M07 locations, including pending drafts.
        let check = Preflight::committed(p).with_drafts(&self.session, p);
        if check.status != PreflightStatus::Ready {
            return Err(HeaterIssue::Model(check));
        }
        let binding = p.binding.as_ref().ok_or(HeaterIssue::Changed)?;
        if !self.session.matches_inputs(w, binding) {
            return Err(HeaterIssue::Changed);
        }
        let state = self.session.state();
        if (state.issue.is_some() || matches!(state.failure, Some(Failure::Run(_))))
            && let Some(issue) = projection::issue(state)
        {
            return Err(HeaterIssue::Editor(Box::new(issue)));
        }
        Ok(HeaterContext {
            workspace: w,
            binding,
            state,
            history: &p.history_id,
            result_key: self
                .result
                .as_ref()
                .and_then(|(id, key)| (Some(*id) == state.result_id).then_some(key.as_str())),
        })
    }
}
