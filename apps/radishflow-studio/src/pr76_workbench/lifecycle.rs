use super::*;

pub(super) struct Departure {
    pub id: String,
    pub return_to_library: bool,
    pub choice: Option<CloseChoice>,
    checkpoint: Option<ProjectDepartureCheckpoint>,
    save_request: Option<(String, String)>,
}

impl Workbench {
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The native close and quit handlers both call this after preventing the
    /// platform default. A repeated close does not create a second consent.
    pub fn request_close(&mut self) -> Option<Reply> {
        if self.closed || self.close.is_some() {
            return None;
        }
        // A switch replaces the whole workspace. Ask about the new session,
        // never let a close choice for the old session cross that boundary.
        if let Some(worker) = self.worker.as_mut().filter(|w| w.switching) {
            worker.close_after_switch = true;
            return None;
        }
        self.begin_departure(false);
        Some(self.reply(None, Ok(Outcome::Accepted), false))
    }

    pub(super) fn return_to_library(&mut self, request: &str) -> Result<Outcome, Diagnostic> {
        if self.library.is_none() || !self.can_edit() {
            return Err(busy());
        }
        let clean = self.can_open();
        self.begin_departure(true);
        if clean {
            let id = self.close.as_ref().expect("departure").id.clone();
            return self.resolve_close(&id, CloseChoice::Discard, request);
        }
        Ok(Outcome::Accepted)
    }

    pub(super) fn begin_departure(&mut self, return_to_library: bool) {
        self.revoke_heater_work();
        self.design_dialog = None;
        self.delivery = None;
        if let Some(p) = &mut self.project {
            p.clear_heater_review();
            p.topology.revoke();
            p.basis.revoke();
            if p.authoring() {
                p.candidate = None;
            }
        }
        self.editing.dismiss_paste();
        self.session.drafts.remember_departure();
        self.close = Some(Departure {
            id: token(),
            return_to_library,
            choice: None,
            checkpoint: self.checkpoint(),
            save_request: None,
        });
    }

    fn checkpoint(&self) -> Option<ProjectDepartureCheckpoint> {
        self.project
            .as_ref()
            .map(|p| p.app.workspace.project_departure_checkpoint())
    }

    fn unchanged(&self, close: &Departure) -> bool {
        close.checkpoint == self.checkpoint() && self.session.drafts.departure_matches()
    }

    pub(super) fn resolve_close(
        &mut self,
        id: &str,
        choice: CloseChoice,
        request: &str,
    ) -> Result<Outcome, Diagnostic> {
        if choice == CloseChoice::Save
            && self.session.drafts.pending_count() == 0
            && self.close.as_ref().is_some_and(|close| {
                close.id == id && close.choice.is_none() && self.unchanged(close)
            })
            && self
                .worker
                .as_ref()
                .is_none_or(|worker| worker.phase != Phase::Saving)
            && let Some(p) = &mut self.project
            && p.can_save_authoring()
            && p.request_upgrade(Some(id.to_string()))
        {
            return Ok(Outcome::Accepted);
        }
        self.accept_close(id, choice, request)
    }

    pub(super) fn accept_close(
        &mut self,
        id: &str,
        choice: CloseChoice,
        request: &str,
    ) -> Result<Outcome, Diagnostic> {
        let close = self
            .close
            .as_ref()
            .filter(|c| c.id == id)
            .ok_or_else(stale)?;
        if choice == CloseChoice::Return {
            self.close = None;
            self.schedule()?;
            return Ok(Outcome::Cancelled);
        }
        if close.choice.is_some() {
            return Err(busy());
        }
        if !self.unchanged(close) {
            self.close = None;
            return Err(stale());
        }
        if choice == CloseChoice::Save
            && (self.project.is_none() || self.session.drafts.pending_count() != 0)
        {
            return Err(Diagnostic::new(
                "studio.workbench.close_drafts",
                "Apply or discard pending drafts before saving and closing",
            ));
        }
        if choice == CloseChoice::Save {
            self.project.as_ref().ok_or_else(stale)?.require_save()?;
        }
        let close = self.close.as_mut().expect("validated");
        close.choice = Some(choice);
        if choice == CloseChoice::Save
            && !self
                .worker
                .as_ref()
                .is_some_and(|w| w.phase == Phase::Saving)
        {
            close.save_request = Some((self.view_id.clone(), request.to_owned()));
        }
        self.session.pause();
        if let Some(p) = &mut self.project {
            p.candidate = None;
        }
        self.revoke_file_consent();
        self.advance_close(Ok(Outcome::Accepted))
    }

    pub(super) fn after_save(&mut self) {
        let checkpoint = self.checkpoint();
        if let Some(close) = &mut self.close {
            // Only the guarded save can advance the workspace during shutdown.
            close.checkpoint = checkpoint;
            if close.choice.is_none() {
                close.id = token();
            }
        }
    }

    pub(super) fn advance_close(
        &mut self,
        reply: Result<Outcome, Diagnostic>,
    ) -> Result<Outcome, Diagnostic> {
        let Some(close) = &self.close else {
            return reply;
        };
        if reply.is_err() {
            self.close = None;
            return reply;
        }
        if close.choice.is_none() || self.worker.is_some() || self.picker.is_some() {
            return reply;
        }
        if !self.unchanged(close) {
            self.close = None;
            return Err(stale());
        }
        let pending = self.close.as_mut().and_then(|c| c.save_request.take());
        if let Some((view, request)) = pending {
            if let Err(e) = self.start_save((view == self.view_id).then_some(request.as_str())) {
                self.close = None;
                return Err(e);
            }
        } else {
            if self.close.as_ref().expect("departure").return_to_library {
                self.published = None;
                self.entries = None;
                self.result = None;
                self.session_id = token();
                self.session = EditSession::default();
            } else {
                self.closed = true;
                self.session.detach();
            }
            self.close = None;
            self.project = None;
            self.editing = Editing::default();
        }
        reply
    }
}

impl Drop for Workbench {
    fn drop(&mut self) {
        // A host dropped outside normal shutdown must not orphan a writer.
        self.session.pause();
        if let Some(worker) = self.worker.take() {
            worker.drain_on_drop();
        }
    }
}
