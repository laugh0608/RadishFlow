//! Each review belongs to one flowsheet unit. A field selects the editor,
//! never its owner. Tokens retain the exact text and checkpoint for Apply.
use super::{
    Diagnostic, EquipmentDraftView, EquipmentEdit, FeedDraftView, FeedEdit, FeedTarget, Project,
    feed, token,
};
use crate::{
    flow_actions::FlowEditAccess,
    pr76_edit_session::{
        EditSession,
        binding::Binding,
        specs::{Draft, DraftId, Fields, Intent, Mode, Submission},
    },
};
use rf_types::{UnitId, units::MeasurementUnit};
use rf_ui::AppState;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::SystemTime};

mod composition;
#[cfg(all(test, unix))]
mod tests;
pub use composition::{PasteEdit, PastePreview};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKey {
    HeaterDuty,
    FeedTemperature,
    Equipment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyIntent {
    Apply,
    DutyEnter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum PowerUnit {
    W,
    #[serde(rename = "kW")]
    Kw,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    pub unit_id: String,
    pub field: FieldKey,
    pub draft_id: String,
    pub submission_id: Option<String>,
    pub text: String,
    pub unit: String,
    pub dirty: bool,
    pub can_edit: bool,
    pub can_duty_enter: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feed: Option<Box<FeedDraftView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Box<EquipmentDraftView>>,
    pub diagnostic: Option<Diagnostic>,
}

struct Reviewed {
    id: DraftId,
    view: DraftView,
    submission: Option<Submission>,
    revert: Option<composition::Revert>,
}

fn stale() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.stale_specification",
        "PR76 specification review expired",
    )
}

impl DraftView {
    fn unavailable(owner: &UnitId, field: FieldKey, mut error: Diagnostic) -> Self {
        if error.unit_ids.is_empty() {
            error.unit_ids.push(owner.to_string());
        }
        Self {
            unit_id: owner.to_string(),
            field,
            draft_id: String::new(),
            submission_id: None,
            text: String::new(),
            unit: String::new(),
            dirty: false,
            can_edit: false,
            can_duty_enter: false,
            feed: None,
            equipment: None,
            diagnostic: Some(error),
        }
    }
}

impl Reviewed {
    fn reusable(&self, draft: &Draft, complete_feed: bool, flow: &rf_model::Flowsheet) -> bool {
        if self.id != draft.id() {
            return false;
        }
        match &self.view.feed {
            Some(feed) => complete_feed && feed.matches_components(flow.components.keys()),
            None => !complete_feed || draft.stale(),
        }
    }

    fn capture(
        app: &AppState,
        owner: &UnitId,
        field: FieldKey,
        draft: &Draft,
        feed: Option<Box<FeedDraftView>>,
    ) -> Result<Self, Diagnostic> {
        let form = draft.form();
        let input = match (field, &form.fields) {
            (
                FieldKey::HeaterDuty,
                Fields::Heater {
                    mode: Mode::Duty,
                    duty,
                    ..
                },
            ) => Some(duty),
            (FieldKey::HeaterDuty, Fields::Heater { .. }) => {
                return Err(Diagnostic::new(
                    "studio.pr76.heater_mode",
                    "此加热器未采用热负荷规格，暂不可编辑。",
                ));
            }
            (FieldKey::FeedTemperature, Fields::Feed { .. }) => Some(&form.temperature),
            (FieldKey::Equipment, _) => None,
            _ => return Err(stale()),
        };
        let equipment = (field == FieldKey::Equipment)
            .then(|| EquipmentDraftView::capture(&app.workspace.document.flowsheet, owner, form))
            .transpose()?;
        let dirty = form.dirty();
        let enter = form.duty_enter_allowed();
        let intent = if enter {
            Intent::DutyEnter
        } else {
            Intent::Apply
        };
        let (submission, diagnostic) =
            if let Some(issue) = equipment.as_ref().and_then(|v| v.diagnostic()) {
                (None, Some(issue))
            } else if dirty {
                match draft.prepare(intent) {
                    Ok(request) => (Some(request), None),
                    Err(error) => (None, Some(Diagnostic::input(error))),
                }
            } else {
                (None, None)
            };
        Ok(Self {
            id: draft.id(),
            view: DraftView {
                unit_id: owner.to_string(),
                field,
                draft_id: token(),
                submission_id: submission.as_ref().map(|_| token()),
                text: input.map_or("", |entry| entry.text()).into(),
                unit: input
                    .map_or("", |entry| entry.input_unit().definition().symbol)
                    .into(),
                dirty,
                can_edit: true,
                can_duty_enter: enter && submission.is_some(),
                feed,
                equipment,
                diagnostic,
            },
            submission,
            revert: None,
        })
    }

    fn review(
        app: &AppState,
        owner: &UnitId,
        field: FieldKey,
        draft: &mut Draft,
        complete_feed: bool,
    ) -> Self {
        let review = if draft.stale() {
            Err(stale())
        } else {
            complete_feed
                .then(|| FeedDraftView::capture(app, owner, draft))
                .transpose()
                .and_then(|feed| Self::capture(app, owner, field, draft, feed))
        };
        review.unwrap_or_else(|error| {
            // An invalidated draft may still be discarded. Never publish its
            // former outlet or component IDs as part of the current graph.
            let mut view = DraftView::unavailable(owner, field, error);
            view.dirty = draft.form().dirty();
            if view.dirty {
                view.draft_id = token();
            }
            Self {
                id: draft.id(),
                view,
                submission: None,
                revert: None,
            }
        })
    }
}

#[derive(Default)]
pub(super) struct Editing {
    controls: BTreeMap<UnitId, Reviewed>,
}

impl Editing {
    pub(super) fn submitted_stream(&self, id: &str) -> Option<String> {
        self.controls
            .values()
            .find(|r| r.view.submission_id.as_deref() == Some(id))?
            .view
            .feed
            .as_ref()
            .map(|f| f.stream_id.clone())
    }

    pub(super) fn require_binding(&mut self, drafts: &mut [DraftView]) {
        for view in drafts.iter_mut().filter(|v| v.feed.is_some() && !v.dirty) {
            let owner = UnitId::new(view.unit_id.as_str());
            self.controls.remove(&owner);
            *view = DraftView::unavailable(
                &owner,
                view.field,
                Diagnostic::new(
                    "studio.pr76.basis_required",
                    "请先在物性与组分中重新确认内置包。",
                ),
            );
        }
    }

    pub(super) fn refresh(
        &mut self,
        project: &Project,
        session: &mut EditSession,
    ) -> Vec<DraftView> {
        let app = &project.app;
        let binding = project.binding.as_ref();
        let mut previous = std::mem::take(&mut self.controls);
        let mut drafts = Vec::new();
        let flow = &app.workspace.document.flowsheet;
        for (owner, node) in &flow.units {
            let field = match node.kind.as_str() {
                "heater" | "valve" | "flash_drum" if project.authoring() => FieldKey::Equipment,
                "heater" => FieldKey::HeaterDuty,
                "feed" => FieldKey::FeedTemperature,
                _ => continue,
            };
            let complete_feed = project.managed.is_some() && field == FieldKey::FeedTemperature;
            let old = previous.remove(owner).filter(|old| old.view.field == field);
            let undo_current = old
                .as_ref()
                .and_then(|c| c.revert.as_ref())
                .is_some_and(|r| session.drafts.reviewed_mut(owner, r.id).is_ok());
            let draft = match session.drafts.review(&app.workspace, owner, None, binding) {
                Ok(draft) => draft,
                Err(error) => {
                    drafts.push(DraftView::unavailable(
                        owner,
                        field,
                        Diagnostic::input(error),
                    ));
                    continue;
                }
            };
            let control = match old {
                Some(cached) if cached.reusable(draft, complete_feed, flow) => cached,
                old => {
                    let mut next = Reviewed::review(app, owner, field, draft, complete_feed);
                    if undo_current && let Some(old) = old {
                        next.inherit_revert(old);
                    }
                    next
                }
            };
            drafts.push(control.view.clone());
            self.controls.insert(owner.clone(), control);
        }
        drafts
    }

    fn control(&mut self, draft_id: &str) -> Result<(&UnitId, &mut Reviewed), Diagnostic> {
        self.controls
            .iter_mut()
            .find(|(_, r)| !draft_id.is_empty() && r.view.draft_id == draft_id)
            .ok_or_else(stale)
    }

    fn editable<'a>(
        &mut self,
        session: &'a mut EditSession,
        field: FieldKey,
        draft_id: &str,
    ) -> Result<(&mut Reviewed, &'a mut Draft), Diagnostic> {
        let (owner, control) = self.control(draft_id)?;
        if control.view.field != field || !control.view.can_edit {
            return Err(stale());
        }
        let draft = session
            .drafts
            .reviewed_mut(owner, control.id)
            .map_err(Diagnostic::input)?;
        Ok((control, draft))
    }

    pub(super) fn update(
        &mut self,
        session: &mut EditSession,
        field: FieldKey,
        draft_id: &str,
        text: &str,
    ) -> Result<(), Diagnostic> {
        let (control, draft) = self.editable(session, field, draft_id)?;
        draft.edit(|form| {
            let input = match (field, &mut form.fields) {
                (
                    FieldKey::HeaterDuty,
                    Fields::Heater {
                        mode: Mode::Duty,
                        duty,
                        ..
                    },
                ) => duty,
                (FieldKey::FeedTemperature, Fields::Feed { .. }) => &mut form.temperature,
                _ => return Err(stale()),
            };
            // A repeated delivery of the displayed value must preserve exact SI.
            if input.text() != text {
                input.replace(text);
            }
            Ok(())
        })?;
        control.preserve_composition(draft.id());
        Ok(())
    }

    pub(super) fn edit_equipment(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
        unit_id: &str,
        edit: EquipmentEdit,
    ) -> Result<(), Diagnostic> {
        let (control, draft) = self.editable(session, FieldKey::Equipment, draft_id)?;
        if control.view.unit_id != unit_id || control.view.equipment.is_none() {
            return Err(stale());
        }
        draft.edit(|form| edit.apply(form))
    }

    pub(super) fn edit_feed(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
        unit_id: &str,
        target: FeedTarget,
        edit: FeedEdit,
    ) -> Result<(), Diagnostic> {
        let (control, draft) = self.editable(session, FieldKey::FeedTemperature, draft_id)?;
        if control
            .view
            .feed
            .as_ref()
            .is_none_or(|feed| feed.unit_id != unit_id)
        {
            return Err(stale());
        }
        let state_edit = !matches!(target, FeedTarget::Fraction { .. });
        draft.edit(|form| feed::edit(form, target, edit))?;
        if state_edit {
            control.preserve_composition(draft.id());
        }
        Ok(())
    }

    pub(super) fn switch(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
        unit: PowerUnit,
    ) -> Result<(), Diagnostic> {
        let (_, draft) = self.editable(session, FieldKey::HeaterDuty, draft_id)?;
        draft.edit(|form| {
            let Fields::Heater {
                duty,
                mode: Mode::Duty,
                ..
            } = &mut form.fields
            else {
                return Err(stale());
            };
            duty.select(match unit {
                PowerUnit::W => MeasurementUnit::Watt,
                PowerUnit::Kw => MeasurementUnit::Kilowatt,
            })
            .map_err(|e| Diagnostic::new("studio.pr76.unit_switch", e.to_string()))
        })
    }

    pub(super) fn discard(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
    ) -> Result<(), Diagnostic> {
        let (unit, control) = self.control(draft_id)?;
        session
            .drafts
            .reviewed_mut(unit, control.id)
            .map_err(Diagnostic::input)?;
        session.drafts.discard(unit);
        Ok(())
    }

    pub(super) fn apply(
        &mut self,
        app: &mut AppState,
        session: &mut EditSession,
        binding: Option<&Binding>,
        submission_id: &str,
        intent: ApplyIntent,
    ) -> Result<bool, Diagnostic> {
        let control = self
            .controls
            .values()
            .find(|r| r.view.submission_id.as_deref() == Some(submission_id))
            .ok_or_else(stale)?;
        if intent == ApplyIntent::DutyEnter && !control.view.can_duty_enter {
            return Err(Diagnostic::new(
                "studio.pr76.group_required",
                "Apply the complete changed PR76 group",
            ));
        }
        let request = control.submission.clone().ok_or_else(stale)?;
        let at = SystemTime::now().max(app.workspace.document.metadata.updated_at);
        session
            .apply_specification(app, FlowEditAccess::Editable, binding, request, at)
            .map_err(Diagnostic::input)
    }
}
