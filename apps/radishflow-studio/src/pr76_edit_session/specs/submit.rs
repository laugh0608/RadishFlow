//! A button or keyboard action carries the reviewed group, never a partial
//! field or a checkpoint reconstructed when the action finally arrives.
use super::*;
use crate::flow_actions::FlowEditAccess;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Apply,
    DutyEnter,
}

#[derive(Clone)]
pub struct Submission {
    unit: UnitId,
    review: Arc<Review>,
    id: DraftId,
    form: Form,
    spec: Specification,
}

impl Draft {
    pub fn prepare(&self, intent: Intent) -> RfResult<Submission> {
        if self.stale {
            return Err(stale(&self.unit));
        }
        if !self.form.dirty() || (intent == Intent::DutyEnter && !self.form.duty_enter_allowed()) {
            return Err(
                RfError::invalid_input("Apply the complete changed PR76 group")
                    .with_diagnostic_code("studio.pr76.group_required")
                    .with_related_unit_id(self.unit.clone()),
            );
        }
        Ok(Submission {
            unit: self.unit.clone(),
            review: self.review.clone(),
            id: self.id,
            form: self.form.clone(),
            spec: self.form.input()?,
        })
    }
}

impl Drafts {
    pub(crate) fn checked_submission(
        &self,
        w: &WorkspaceState,
        access: FlowEditAccess,
        binding: Option<&Binding>,
        request: Submission,
    ) -> RfResult<(UnitId, ProjectDepartureCheckpoint, Specification)> {
        if access != FlowEditAccess::Editable {
            return Err(RfError::invalid_input("Cannot change a read-only project")
                .with_diagnostic_code("studio.pr76.not_editable"));
        }
        let id = &request.unit;
        let draft = self.entries.get(id).ok_or_else(|| stale(id))?;
        if draft.stale
            || !Arc::ptr_eq(&draft.review, &request.review)
            || draft.id != request.id
            || draft.form != request.form
            || !request.review.matches(w, binding)
            || binding.is_some_and(Binding::expired)
            || Source::read(w, id).as_ref().ok() != Some(&draft.source)
        {
            return Err(stale(id));
        }
        Ok((request.unit, request.review.expected.clone(), request.spec))
    }
}

impl EditSession {
    pub(crate) fn finish_submission(&mut self, unit: &UnitId, changed: bool) -> bool {
        self.drafts.discard(unit);
        if changed {
            self.applied();
        }
        changed
    }

    /// Direct Rust host. The underlying transaction checks the original
    /// workspace checkpoint again, including plan and inspector edits.
    pub fn apply_specification(
        &mut self,
        app: &mut AppState,
        access: FlowEditAccess,
        binding: Option<&Binding>,
        request: Submission,
        at: rf_ui::DateTimeUtc,
    ) -> RfResult<bool> {
        let (unit, expected, spec) =
            self.drafts
                .checked_submission(&app.workspace, access, binding, request)?;
        let changed = app.apply_pr76_specification(&expected, &unit, spec, at)?;
        self.finish_submission(&unit, changed);
        self.sync(&app.workspace, binding);
        Ok(changed)
    }
}
