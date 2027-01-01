//! The document owns the only cursor. An entry remembers a symbol at the
//! moment it leaves the graph, including the latest drag before undo/redo.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Positions(BTreeMap<usize, (String, CanvasPoint)>);

pub(super) enum Step {
    New,
    Undo,
    Redo,
}

impl Project {
    // Called only when a fresh engineering edit really appended an entry.
    // Saving or moving a device must never prune a redo branch.
    pub(in crate::pr76_workbench) fn truncate_positions(&mut self, slot: usize) {
        self.truncate_reviews(slot);
        self.topology.positions.0.split_off(&slot);
    }

    pub(in crate::pr76_workbench) fn replay_topology(
        &mut self,
        id: &str,
        redo: bool,
    ) -> Result<(), Diagnostic> {
        let grant = self.topology.grant.as_ref().ok_or_else(stale)?;
        let w = &self.app.workspace;
        grant.expected.validate(w).map_err(|_| stale())?;
        if EditSession::workspace_pending(w) {
            return Err(busy());
        }
        let history = &w.command_history;
        let mut next = self.app.clone();
        let at = SystemTime::now();
        let step = if redo {
            if grant.redo.as_deref() != Some(id) || !history.can_redo() {
                return Err(stale());
            }
            next.redo_document_command(at)
                .map_err(Diagnostic::input)?
                .ok_or_else(stale)?;
            Step::Redo
        } else {
            if id != self.history_id || !history.can_undo() {
                return Err(stale());
            }
            next.undo_document_command(at)
                .map_err(Diagnostic::input)?
                .ok_or_else(stale)?;
            Step::Undo
        };
        self.check_model(&next)?;
        self.publish_topology(next, step)
    }

    pub(super) fn publish_topology(
        &mut self,
        next: AppState,
        step: Step,
    ) -> Result<(), Diagnostic> {
        let w = &self.app.workspace;
        let slot = match step {
            Step::Undo => next.workspace.command_history.cursor,
            Step::New | Step::Redo => w.command_history.cursor,
        };
        let before = &w.document.flowsheet.units;
        let after = &next.workspace.document.flowsheet.units;
        let layout = self
            .managed
            .as_mut()
            .and_then(|m| m.layout.as_mut())
            .ok_or_else(stale)?;
        // Only placement and deletion change the set of equipment. Detect
        // changes by identity, including a joint heat-duty/Heater deletion.
        let removed = before.keys().find(|id| !after.contains_key(*id));
        let restored = after.keys().find(|id| !before.contains_key(*id));
        let remembered = removed
            .map(|id| {
                layout
                    .positions
                    .get(id.as_str())
                    .map(|point| (id.to_string(), *point))
                    .ok_or_else(stale)
            })
            .transpose()?;
        let positions = &mut self.topology.positions.0;
        if let Some(id) = restored {
            let (_, point) = positions
                .get(&slot)
                .filter(|(unit, _)| unit == id.as_str())
                .ok_or_else(stale)?;
            layout.positions.insert(id.to_string(), *point);
        }
        if matches!(step, Step::New) {
            positions.split_off(&slot);
        }
        if let Some(item) = remembered {
            positions.insert(slot, item);
        }
        self.change_reviews(slot, &next, matches!(step, Step::New));
        self.app = next;
        self.changed();
        Ok(())
    }
}
