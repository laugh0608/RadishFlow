//! Supply authoritative facts to the PR76 design task without granting access
//! to worker dispatch, writable state, package paths or the IPC protocol.
mod trial;
use super::*;
use crate::{
    design_specifications::heater::{HeaterContext, HeaterIssue},
    pr76_edit_session::Failure,
};
use rf_ui::WorkspaceState;

impl Workbench {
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
