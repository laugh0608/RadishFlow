//! Sparse companions to the engineering cursor. Only a source change,
//! stream removal or explicit Feed application touches its review flag.
//! Swapping on replay also remembers a subsequent same-value confirmation.
use super::*;
use rf_model::Flowsheet;
use rf_types::StreamId;

#[derive(Default)]
pub(super) struct Reviews(BTreeMap<usize, BTreeMap<String, bool>>);

fn sources(flow: &Flowsheet) -> BTreeMap<&StreamId, (&UnitId, &str)> {
    flow.units
        .values()
        .flat_map(|u| {
            u.material_outlets()
                .filter_map(move |p| Some((p.stream_id.as_ref()?, (&u.id, p.name.as_str()))))
        })
        .collect()
}

impl Project {
    pub(in crate::pr76_workbench) fn truncate_reviews(&mut self, slot: usize) {
        self.basis.history.0.split_off(&slot);
    }

    pub(in crate::pr76_workbench) fn record_feed(&mut self, slot: usize, stream: String) {
        if let Some(m) = &mut self.managed
            && m.review_streams.remove(&stream)
        {
            self.basis
                .history
                .0
                .entry(slot)
                .or_default()
                .insert(stream, true);
        }
    }

    pub(in crate::pr76_workbench) fn change_reviews(
        &mut self,
        slot: usize,
        next: &AppState,
        new: bool,
    ) {
        let Some(m) = &mut self.managed else { return };
        let before = &self.app.workspace.document.flowsheet;
        let after = &next.workspace.document.flowsheet;
        if before.components != after.components
            || before.property_package_id() != after.property_package_id()
        {
            // Restoring a declaration cannot restore a previous session grant.
            self.binding = None;
            self.package_error = None;
        }
        let pending = &mut m.review_streams;
        let history = &mut self.basis.history.0;
        if new {
            history.split_off(&slot);
            let old_sources = sources(before);
            let new_sources = sources(after);
            for (id, stream) in &before.streams {
                if stream.overall_mole_fractions.is_empty() {
                    continue;
                }
                let exists = after.streams.contains_key(id);
                if exists && old_sources.get(id) == new_sources.get(id) {
                    continue;
                }
                let was = pending.remove(id.as_str());
                history.entry(slot).or_default().insert(id.to_string(), was);
                if exists {
                    pending.insert(id.to_string());
                }
            }
        } else if let Some(flags) = history.get_mut(&slot) {
            for (stream, stored) in flags {
                let was = pending.remove(stream);
                if *stored {
                    pending.insert(stream.clone());
                }
                *stored = was;
            }
        }
    }
}
