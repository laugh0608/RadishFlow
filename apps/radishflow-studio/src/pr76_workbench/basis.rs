//! Case declarations are durable. The right to use a package, confirm a
//! changed feed source, or publish a new manifest belongs to one review.
use super::*;
use crate::flow_actions::FlowEditContext;
use rf_types::UnitId;
use rf_ui::pr76_feed::FeedInput;
use std::collections::{BTreeMap, BTreeSet};

mod history;
mod upgrade;

#[derive(Default)]
pub(super) struct State {
    pub(super) bundle: Option<files::Bundle>,
    upgrade: Option<upgrade::Upgrade>,
    grants: Option<ReviewGrants>,
    history: history::Reviews,
}

struct ReviewGrants {
    expected: FlowEditContext,
    binding: Binding,
    by_unit: BTreeMap<UnitId, String>,
}

impl State {
    pub(super) fn revoke(&mut self) {
        self.upgrade = None;
        self.grants = None;
    }

    pub(super) fn upgrading(&self) -> bool {
        self.upgrade.is_some()
    }
}

impl Project {
    pub(super) fn review_dirty(&self) -> bool {
        self.managed
            .as_ref()
            .is_some_and(|m| m.review_streams != m.saved_review_streams)
    }

    fn basis_components(&self) -> Vec<BasisComponent> {
        let Some(package) = self
            .candidate
            .as_ref()
            .map(|c| &c.package)
            .or_else(|| self.binding.as_ref().map(Binding::package))
        else {
            return vec![];
        };
        let flow = &self.app.workspace.document.flowsheet;
        let mut rows: Vec<_> = package
            .descriptor()
            .components
            .iter()
            .map(|c| {
                let stream_ids = flow
                    .streams
                    .values()
                    .filter(|s| {
                        s.overall_mole_fractions.contains_key(&c.id)
                            || s.phases
                                .iter()
                                .any(|p| p.mole_fractions.contains_key(&c.id))
                    })
                    .map(|s| s.id.to_string())
                    .collect();
                BasisComponent {
                    id: c.id.to_string(),
                    name: flow
                        .components
                        .get(&c.id)
                        .map_or_else(|| c.name.clone(), |old| old.name.clone()),
                    stream_ids,
                }
            })
            .collect();
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        rows
    }

    pub(super) fn basis_view(&mut self, ready: bool) -> Option<Box<BasisView>> {
        if !self.authoring() {
            return None;
        }
        let m = self.managed.as_ref()?;
        let w = &self.app.workspace;
        let flow = &w.document.flowsheet;
        if !ready || self.binding.is_none() {
            self.basis.grants = None;
        }
        let mut reviews = vec![];
        for unit in flow.units.values().filter(|u| u.kind == "feed") {
            let Some(stream) = unit.material_outlets().find_map(|p| p.stream_id.as_ref()) else {
                continue;
            };
            if !m.review_streams.contains(stream.as_str()) {
                continue;
            }
            let review_id = self
                .binding
                .as_ref()
                .filter(|_| ready)
                .filter(|_| {
                    FeedInput::read(flow, &unit.id)
                        .and_then(|i| i.validate(flow))
                        .is_ok()
                })
                .map(|binding| {
                    let grants = self.basis.grants.get_or_insert_with(|| ReviewGrants {
                        expected: FlowEditContext::capture(w),
                        binding: binding.clone(),
                        by_unit: BTreeMap::new(),
                    });
                    grants
                        .by_unit
                        .entry(unit.id.clone())
                        .or_insert_with(token)
                        .clone()
                });
            reviews.push(FeedReview {
                unit_id: unit.id.to_string(),
                stream_id: stream.to_string(),
                review_id,
            });
        }
        Some(Box::new(BasisView {
            schema_version: m.schema_version,
            components: self.basis_components(),
            reviews,
            upgrade_id: self.basis.upgrade.as_ref().map(|u| u.id.clone()),
        }))
    }

    pub(super) fn confirm_feed_review(&mut self, id: &str) -> Result<(), Diagnostic> {
        let grant = self.basis.grants.as_ref().ok_or_else(stale)?;
        let (unit, _) = grant
            .by_unit
            .iter()
            .find(|(_, key)| key.as_str() == id)
            .ok_or_else(stale)?;
        let w = &self.app.workspace;
        grant.expected.validate(w).map_err(|_| stale())?;
        let flow = &w.document.flowsheet;
        if self.binding.as_ref() != Some(&grant.binding)
            || grant.binding.expired()
            || !grant.binding.matches_flow(flow)
            || EditSession::workspace_pending(w)
        {
            return Err(stale());
        }
        FeedInput::read(flow, unit)
            .and_then(|i| i.validate(flow))
            .map_err(Diagnostic::input)?;
        let stream = flow
            .units
            .get(unit)
            .and_then(|u| u.material_outlets().find_map(|p| p.stream_id.as_ref()))
            .ok_or_else(stale)?;
        let m = self.managed.as_mut().ok_or_else(stale)?;
        if !m.review_streams.remove(stream.as_str()) {
            return Err(stale());
        }
        // No numerical change. Keep both the command cursor and redo branch.
        self.changed();
        Ok(())
    }

    pub(super) fn prepare_selection(&mut self, selected: &[String]) -> Result<(), Diagnostic> {
        let ids: BTreeSet<rf_types::ComponentId> =
            selected.iter().cloned().map(Into::into).collect();
        if ids.len() != selected.len() {
            return Err(Diagnostic::new(
                "studio.pr76.incompatible_components",
                "工程组分不能重复。",
            ));
        }
        let candidate = self.candidate.as_mut().ok_or_else(stale)?;
        candidate.edit = Pr76BasisEdit::prepare(
            &self.app,
            FlowEditAccess::Editable,
            candidate.package.descriptor(),
            &ids,
            SystemTime::now(),
        )
        .map_err(Diagnostic::input)?;
        Ok(())
    }
}
