//! A draft belongs to one unit of one open workspace. A review may preserve
//! text across unrelated edits, but it never renews an outstanding submission.
mod field;
mod form;
mod submit;

pub use field::Field;
pub use form::{Change, Fields, FlashMode, Form, Mode, composition};
pub use submit::{Intent, Submission};

use super::{EditSession, Inputs, binding::Binding, preflight};
use rf_types::{RfError, RfResult, UnitId, units::QuantityKind};
use rf_ui::{
    AppState, DisplayUnitViewId, InputDiscardScope, InspectorTarget, ProjectDepartureCheckpoint,
    WorkspaceState, flow_plan::FlowPlanConfiguration, pr76_edit::Specification,
    pr76_feed::FeedInput,
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(PartialEq)]
struct Source {
    kind: String,
    parameters: rf_model::UnitOperationParameters,
    ports: Vec<rf_model::UnitPort>,
    duty_w: Option<f64>,
    feed: Option<FeedInput>,
}

impl Source {
    fn read(w: &WorkspaceState, id: &UnitId) -> RfResult<Self> {
        let flow = &w.document.flowsheet;
        let unit = flow.unit(id)?;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
            return Err(RfError::invalid_input("Expected a PR76 plan"));
        };
        let feed = (unit.kind == "feed")
            .then(|| FeedInput::read(flow, id))
            .transpose()?;
        Ok(Self {
            kind: unit.kind.clone(),
            parameters: unit.parameters.clone(),
            ports: unit.ports.clone(),
            duty_w: heat_duties_w.get(id).copied(),
            feed,
        })
    }
}

fn stale(id: &UnitId) -> RfError {
    RfError::invalid_input("PR76 specification review expired")
        .with_diagnostic_code("studio.pr76.stale_specification")
        .with_related_unit_id(id.clone())
}

struct Review {
    expected: ProjectDepartureCheckpoint,
    inputs: Inputs,
}

impl Review {
    fn matches(&self, w: &WorkspaceState, binding: Option<&Binding>) -> bool {
        self.inputs.binding() == binding && self.expected == w.project_departure_checkpoint()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    PendingEdits,
    Unchanged,
    Rejected(RfError),
    Incomplete,
    Ready,
}

/// Opaque button identity. Unlike the unit ID it expires on every new review,
/// edit or discard, even if the next field has exactly the same text.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub struct DraftId(u64);

impl DraftId {
    fn fresh() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("PR76 draft ID space exhausted"),
        )
    }
}

pub struct Draft {
    id: DraftId,
    unit: UnitId,
    source: Source,
    review: Arc<Review>,
    form: Form,
    stale: bool,
    preview: Option<(Specification, Preview)>,
}

impl Draft {
    pub fn form(&self) -> &Form {
        &self.form
    }

    pub fn stale(&self) -> bool {
        self.stale
    }

    pub fn id(&self) -> DraftId {
        self.id
    }

    /// Validate an outstanding multi-cell review without refreshing its identity.
    pub(crate) fn review_is_current(&self, w: &WorkspaceState, binding: Option<&Binding>) -> bool {
        !self.stale
            && self.review.matches(w, binding)
            && !binding.is_some_and(Binding::expired)
            && Source::read(w, &self.unit).as_ref().ok() == Some(&self.source)
    }

    /// For a discrete edit, unsuccessful unit switches leave the draft intact.
    pub fn edit<T>(&mut self, edit: impl FnOnce(&mut Form) -> T) -> T {
        let before = self.form.clone();
        let reply = edit(&mut self.form);
        if self.form != before {
            self.id = DraftId::fresh();
        }
        reply
    }

    /// An immediate-mode host reports committed changes from its controls.
    /// Idle paints and preedit never copy or replace an entire Feed form.
    pub fn interact(&mut self, update: impl FnOnce(&mut Form) -> bool) {
        if update(&mut self.form) {
            self.id = DraftId::fresh();
        }
    }

    /// Cache only the predicted outcome. Never keep a second writable workspace.
    pub fn preview(&mut self, app: &AppState) -> RfResult<Preview> {
        if self.stale || self.review.expected != app.workspace.project_departure_checkpoint() {
            return Err(stale(&self.unit));
        }
        if self.review.inputs.binding().is_some_and(Binding::expired) {
            return Err(stale(&self.unit));
        }
        let spec = self.form.input()?;
        if EditSession::workspace_pending(&app.workspace) {
            return Ok(Preview::PendingEdits);
        }
        if let Some((old, verdict)) = &self.preview
            && *old == spec
        {
            return Ok(verdict.clone());
        }
        let mut copy = app.clone();
        let at = copy.workspace.document.metadata.updated_at;
        let verdict = match copy.apply_pr76_specification(
            &self.review.expected,
            &self.unit,
            spec.clone(),
            at,
        ) {
            Ok(false) => Preview::Unchanged,
            Err(error) => Preview::Rejected(error),
            Ok(true) => {
                let w = &copy.workspace;
                let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
                    unreachable!("PR76 specification requires a PR76 plan")
                };
                let bound = self
                    .review
                    .inputs
                    .binding()
                    .is_some_and(|b| !b.expired() && b.matches_flow(&w.document.flowsheet));
                if preflight::check(&w.document.flowsheet, heat_duties_w, bound).is_ok() {
                    Preview::Ready
                } else {
                    Preview::Incomplete
                }
            }
        };
        self.preview = Some((spec, verdict.clone()));
        Ok(verdict)
    }
}

#[derive(Default)]
pub struct Drafts {
    entries: BTreeMap<UnitId, Draft>,
    departure: BTreeMap<UnitId, (DraftId, Form)>,
}

impl Drafts {
    pub(super) fn belongs_to(&self, w: &WorkspaceState) -> bool {
        self.entries.values().next().is_none_or(|d| {
            d.review
                .inputs
                .flow
                .input
                .same_session(&w.flow_run_qualification())
        })
    }

    /// Refresh before showing an editor, never as part of delivering a click.
    /// A Feed and its outlet use the same ID from WorkspaceState::pr76_spec_owner.
    pub fn review(
        &mut self,
        w: &WorkspaceState,
        id: &UnitId,
        view: Option<DisplayUnitViewId>,
        binding: Option<&Binding>,
    ) -> RfResult<&mut Draft> {
        let source = Source::read(w, id);
        let display = |q| w.project_presentation.effective_unit(view, q);
        let new_review = || {
            Arc::new(Review {
                expected: w.project_departure_checkpoint(),
                inputs: Inputs::capture(w, binding.cloned()),
            })
        };
        if !self.belongs_to(w) {
            return Err(stale(id));
        }
        let rebuild = self
            .entries
            .get(id)
            .is_none_or(|old| source.as_ref().ok() != Some(&old.source) && !old.form.dirty());
        if rebuild {
            let source = source?;
            let form = Form::read(&w.document.flowsheet, id, source.duty_w, display)?;
            self.entries.insert(
                id.clone(),
                Draft {
                    unit: id.clone(),
                    id: DraftId::fresh(),
                    form,
                    source,
                    review: new_review(),
                    stale: false,
                    preview: None,
                },
            );
            return Ok(self.entries.get_mut(id).expect("draft just inserted"));
        }
        let draft = self.entries.get_mut(id).expect("existing draft");
        let compatible = source.as_ref().ok() == Some(&draft.source)
            && draft
                .form
                .reconcile_components(&w.document.flowsheet, display(QuantityKind::MoleFraction));
        let view_changed = draft
            .form
            .refresh_units(display)
            .map_err(|e| RfError::invalid_input(e.to_string()))?;
        let stale = !compatible;
        if stale != draft.stale || view_changed || !draft.review.matches(w, binding) {
            draft.id = DraftId::fresh();
            draft.review = new_review();
            draft.preview = None;
        }
        draft.stale = stale;
        Ok(draft)
    }

    /// Resolve an already reviewed control without refreshing its checkpoint.
    /// A stale source may still be explicitly discarded by its current ID.
    pub(crate) fn reviewed_mut(&mut self, unit: &UnitId, id: DraftId) -> RfResult<&mut Draft> {
        self.entries
            .get_mut(unit)
            .filter(|draft| draft.id == id)
            .ok_or_else(|| stale(unit))
    }

    pub fn discard(&mut self, unit: &UnitId) {
        self.entries.remove(unit);
    }

    pub fn pending_units(&self) -> impl Iterator<Item = &UnitId> {
        self.entries
            .iter()
            .filter(|(_, d)| d.form.dirty())
            .map(|(id, _)| id)
    }

    pub fn pending_count(&self) -> usize {
        self.pending_units().count()
    }

    pub fn affected<'a>(
        &'a self,
        w: &WorkspaceState,
        scope: &InputDiscardScope,
    ) -> Vec<&'a UnitId> {
        self.pending_units()
            .filter(|id| match scope {
                InputDiscardScope::All => true,
                InputDiscardScope::Object(InspectorTarget::Unit(target)) => target == *id,
                InputDiscardScope::Object(InspectorTarget::Stream(target)) => {
                    w.document.flowsheet.units.get(*id).is_some_and(|unit| {
                        unit.ports
                            .iter()
                            .any(|port| port.stream_id.as_ref() == Some(target))
                    })
                }
            })
            .collect()
    }

    pub fn remember_departure(&mut self) {
        self.departure = self
            .pending_units()
            .map(|id| {
                let d = &self.entries[id];
                (id.clone(), (d.id, d.form.clone()))
            })
            .collect();
    }

    pub fn departure_matches(&self) -> bool {
        self.pending_units().eq(self.departure.keys())
            && self.departure.iter().all(|(id, (version, form))| {
                let d = &self.entries[id];
                d.id == *version && d.form == *form
            })
    }
}
