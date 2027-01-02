//! One reviewed operation at a time. Previews own no live document, stream
//! reservation or disk state. Confirmation replays the intent on current input.
use super::*;
use crate::flow_actions::FlowEditContext;

mod actions;
mod history;
mod impact;

struct Grant {
    edit: String,
    redo: Option<String>,
    expected: FlowEditContext,
}

struct Review {
    expected: FlowEditContext,
    view: TopologyPreview,
}

#[derive(Default)]
pub(super) struct State {
    grant: Option<Grant>,
    review: Option<Review>,
    positions: history::Positions,
}

impl State {
    pub(super) fn revoke(&mut self) {
        self.grant = None;
        self.review = None;
    }

    pub(super) fn reviewing(&self) -> bool {
        self.review.is_some()
    }
}

impl Project {
    pub(super) fn topology_view(&mut self, available: bool) -> Option<TopologyView> {
        if !self.authoring() {
            return None;
        }
        if !available {
            self.topology.revoke();
        } else if !self.topology.reviewing() {
            let w = &self.app.workspace;
            self.topology.grant.get_or_insert_with(|| Grant {
                edit: token(),
                redo: w.command_history.can_redo().then(token),
                expected: FlowEditContext::capture(w),
            });
        }
        let grant = self.topology.grant.as_ref();
        Some(TopologyView {
            edit_id: grant.map(|g| g.edit.clone()),
            redo_id: grant.and_then(|g| g.redo.clone()),
            preview: self.topology.review.as_ref().map(|r| r.view.clone()),
        })
    }

    pub(super) fn check_model(&self, next: &AppState) -> Result<(), Diagnostic> {
        let ProjectFiles::Authoring { document_id, .. } = &self.copy else {
            return Err(stale());
        };
        if !files::library::authoring::supports(next, document_id) {
            return Err(Diagnostic::new(
                "studio.topology.invalid",
                "此操作将形成回路或使工程无法保存，请检查物料端口和设备规格。",
            ));
        }
        Ok(())
    }

    fn candidate(
        &self,
        expected: &FlowEditContext,
        edit: &TopologyEdit,
    ) -> Result<AppState, Diagnostic> {
        let w = &self.app.workspace;
        expected.validate(w).map_err(|_| stale())?;
        if EditSession::workspace_pending(w) {
            return Err(busy());
        }
        let next = actions::stage(&self.app, edit, SystemTime::now())?;
        self.check_model(&next)?;
        let history = &next.workspace.command_history;
        if history.cursor != w.command_history.cursor + 1
            || history.can_redo()
            || next.workspace.document.flowsheet == w.document.flowsheet
        {
            return Err(stale());
        }
        Ok(next)
    }

    pub(super) fn preview_topology(
        &mut self,
        id: &str,
        edit: TopologyEdit,
    ) -> Result<(), Diagnostic> {
        let grant = self
            .topology
            .grant
            .as_ref()
            .filter(|g| g.edit == id)
            .ok_or_else(stale)?;
        let next = self.candidate(&grant.expected, &edit)?;
        let view = impact::describe(&self.app, &next, edit, token())?;
        self.topology.review = Some(Review {
            expected: grant.expected.clone(),
            view,
        });
        self.topology.grant = None;
        self.history_id = token();
        self.save_id = token();
        Ok(())
    }

    pub(super) fn resolve_topology(&mut self, id: &str, confirm: bool) -> Result<(), Diagnostic> {
        if self
            .topology
            .review
            .as_ref()
            .is_none_or(|r| r.view.preview_id != id)
        {
            return Err(stale());
        }
        if !confirm {
            self.topology.revoke();
            return Ok(());
        }
        // Retire the exact consent even when revalidation fails.
        let Review { expected, view } = self.topology.review.take().expect("matched review");
        let next = self.candidate(&expected, &view.edit)?;
        let checked =
            impact::describe(&self.app, &next, view.edit.clone(), view.preview_id.clone())?;
        if checked != view {
            return Err(stale());
        }
        self.publish_topology(next, history::Step::New)
    }
}
