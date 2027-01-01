//! Two controls on the fixed sample. Tokens retain the original Rust review
//! across snapshots, including the exact text and checkpoint for Apply.
use super::{Diagnostic, FeedDraftView, FeedEdit, FeedTarget, feed, token};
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
use std::time::SystemTime;

mod composition;
pub use composition::{PasteEdit, PastePreview};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKey {
    HeaterDuty,
    FeedTemperature,
}

impl FieldKey {
    fn owner(self) -> UnitId {
        match self {
            Self::HeaterDuty => "u-heater".into(),
            Self::FeedTemperature => "u-feed".into(),
        }
    }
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
    pub diagnostic: Option<Diagnostic>,
}

struct Reviewed {
    id: DraftId,
    view: DraftView,
    submission: Option<Submission>,
}

fn stale() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.stale_specification",
        "PR76 specification review expired",
    )
}

impl Reviewed {
    fn capture(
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
            ) => duty,
            (FieldKey::FeedTemperature, Fields::Feed { .. }) => &form.temperature,
            _ => return Err(stale()),
        };
        let dirty = form.dirty();
        let enter = form.duty_enter_allowed();
        let intent = if enter {
            Intent::DutyEnter
        } else {
            Intent::Apply
        };
        let (submission, diagnostic) = if dirty || draft.stale() {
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
                field,
                draft_id: token(),
                submission_id: submission.as_ref().map(|_| token()),
                text: input.text().to_owned(),
                unit: input.input_unit().definition().symbol.into(),
                dirty,
                can_edit: !draft.stale(),
                can_duty_enter: enter && submission.is_some(),
                feed,
                diagnostic,
            },
            submission,
        })
    }
}

#[derive(Default)]
pub(super) struct Editing {
    controls: [Option<Reviewed>; 2],
    revert: Option<composition::Revert>,
}

impl Editing {
    pub(super) fn refresh(
        &mut self,
        app: &AppState,
        session: &mut EditSession,
        binding: Option<&Binding>,
        managed: bool,
    ) -> Vec<DraftView> {
        let drafts = [FieldKey::HeaterDuty, FieldKey::FeedTemperature]
            .into_iter()
            .zip(&mut self.controls)
            .map(|(field, slot)| {
                let review = session
                    .drafts
                    .review(&app.workspace, &field.owner(), None, binding)
                    .map_err(Diagnostic::input)
                    .and_then(|draft| {
                        if let Some(cached) = slot.take().filter(|old| old.id == draft.id()) {
                            return Ok(cached);
                        }
                        let mut feed = (managed && field == FieldKey::FeedTemperature)
                            .then(|| FeedDraftView::capture(app, &field.owner(), draft))
                            .transpose()?;
                        if let Some(feed) = &mut feed {
                            feed.can_revert_paste =
                                self.revert.as_ref().is_some_and(|r| r.id == draft.id());
                        }
                        Reviewed::capture(field, draft, feed)
                    });
                match review {
                    Ok(control) => slot.insert(control).view.clone(),
                    Err(error) => {
                        *slot = None;
                        DraftView {
                            field,
                            draft_id: String::new(),
                            submission_id: None,
                            text: String::new(),
                            unit: String::new(),
                            dirty: false,
                            can_edit: false,
                            can_duty_enter: false,
                            feed: None,
                            diagnostic: Some(error),
                        }
                    }
                }
            })
            .collect();
        if !self
            .controls
            .iter()
            .flatten()
            .any(|c| c.view.feed.as_ref().is_some_and(|f| f.can_revert_paste))
        {
            self.revert = None;
        }
        drafts
    }

    fn control(&self, draft_id: &str) -> Result<&Reviewed, Diagnostic> {
        self.controls
            .iter()
            .flatten()
            .find(|r| r.view.draft_id == draft_id)
            .ok_or_else(stale)
    }

    fn editable<'a>(
        &self,
        session: &'a mut EditSession,
        field: FieldKey,
        draft_id: &str,
    ) -> Result<&'a mut Draft, Diagnostic> {
        let control = self.control(draft_id)?;
        if control.view.field != field || !control.view.can_edit {
            return Err(stale());
        }
        session
            .drafts
            .reviewed_mut(&field.owner(), control.id)
            .map_err(Diagnostic::input)
    }

    pub(super) fn update(
        &mut self,
        session: &mut EditSession,
        field: FieldKey,
        draft_id: &str,
        text: &str,
    ) -> Result<(), Diagnostic> {
        let draft = self.editable(session, field, draft_id)?;
        let old = draft.id();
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
        self.preserve_composition(old, draft.id());
        Ok(())
    }

    pub(super) fn edit_feed(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
        unit_id: &str,
        target: FeedTarget,
        edit: FeedEdit,
    ) -> Result<(), Diagnostic> {
        let view = &self.control(draft_id)?.view;
        if view
            .feed
            .as_ref()
            .is_none_or(|feed| feed.unit_id != unit_id)
        {
            return Err(stale());
        }
        let draft = self.editable(session, FieldKey::FeedTemperature, draft_id)?;
        let old = draft.id();
        let state_edit = !matches!(target, FeedTarget::Fraction { .. });
        draft.edit(|form| feed::edit(form, target, edit))?;
        if state_edit {
            self.preserve_composition(old, draft.id());
        }
        Ok(())
    }

    pub(super) fn switch(
        &mut self,
        session: &mut EditSession,
        draft_id: &str,
        unit: PowerUnit,
    ) -> Result<(), Diagnostic> {
        self.editable(session, FieldKey::HeaterDuty, draft_id)?
            .edit(|form| {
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
        let control = self.control(draft_id)?;
        let unit = control.view.field.owner();
        session
            .drafts
            .reviewed_mut(&unit, control.id)
            .map_err(Diagnostic::input)?;
        session.drafts.discard(&unit);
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
            .iter()
            .flatten()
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
