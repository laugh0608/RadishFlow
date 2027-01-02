//! Consent covers one particular first publication of a package-bearing
//! working copy. Editing, reloading or opening a new close dialog revokes it.
use super::*;

pub(super) struct Upgrade {
    pub(super) id: String,
    save_id: String,
    expected: ProjectDepartureCheckpoint,
    close_id: Option<String>,
}

impl Project {
    fn needs_upgrade(&self) -> bool {
        self.managed.as_ref().is_some_and(|m| m.schema_version == 5)
            && self
                .app
                .workspace
                .document
                .flowsheet
                .property_package_id()
                .is_some()
    }

    pub(in crate::pr76_workbench) fn request_upgrade(&mut self, close_id: Option<String>) -> bool {
        if !self.needs_upgrade() {
            return false;
        }
        self.topology.revoke();
        self.basis.upgrade = Some(Upgrade {
            id: token(),
            expected: self.app.workspace.project_departure_checkpoint(),
            save_id: self.save_id.clone(),
            close_id,
        });
        true
    }
}

impl Workbench {
    pub(in crate::pr76_workbench) fn resolve_upgrade(
        &mut self,
        id: &str,
        confirm: bool,
        request: &str,
    ) -> Result<Outcome, Diagnostic> {
        let p = self.project.as_mut().ok_or_else(stale)?;
        let u = p
            .basis
            .upgrade
            .as_ref()
            .filter(|u| u.id == id)
            .ok_or_else(stale)?;
        let close = self.close.as_ref().map(|c| c.id.clone());
        if close != u.close_id
            || p.save_id != u.save_id
            || !p.needs_upgrade()
            || u.expected != p.app.workspace.project_departure_checkpoint()
        {
            p.basis.revoke();
            return Err(stale());
        }
        p.basis.revoke();
        p.save_id = token();
        if !confirm {
            self.close = None;
            return Ok(Outcome::Cancelled);
        }
        p.require_save()?;
        if let Some(id) = close {
            self.accept_close(&id, CloseChoice::Save, request)
        } else {
            self.start_save(Some(request))?;
            Ok(Outcome::Accepted)
        }
    }
}
