//! The web view previews gestures. Only a granted, committed placement edits the
//! document. Panning and moving a symbol never go through document history.
use super::*;
use crate::flow_actions::{
    FlowAction, FlowActionEffect, FlowActionError, FlowActionRequest, FlowEditContext,
    stage_flow_edit,
};
use rf_ui::BuiltinUnitKind;
use std::collections::{BTreeMap, BTreeSet};

impl CanvasPoint {
    pub(super) fn valid(&self) -> bool {
        self.x.abs() <= 1_000_000. && self.y.abs() <= 1_000_000.
    }
}

impl CanvasViewport {
    pub(super) fn valid(&self) -> bool {
        CanvasPoint {
            x: self.x,
            y: self.y,
        }
        .valid()
            && (0.0001..=3.).contains(&self.zoom)
    }
}

impl From<PlacementKind> for BuiltinUnitKind {
    fn from(kind: PlacementKind) -> Self {
        match kind {
            PlacementKind::Feed => Self::Feed,
            PlacementKind::Heater => Self::Heater,
            PlacementKind::Valve => Self::Valve,
            PlacementKind::FlashDrum => Self::FlashDrum,
        }
    }
}

/// Keep only live IDs. Missing positions use a deterministic grid that avoids
/// existing symbols and does not depend on labels, order of insertion or zoom.
pub(super) fn align_layout(positions: &mut BTreeMap<String, CanvasPoint>, app: &AppState) {
    let ids: BTreeSet<_> = app
        .workspace
        .document
        .flowsheet
        .units
        .keys()
        .map(|id| id.as_str())
        .collect();
    positions.retain(|id, point| ids.contains(id.as_str()) && point.valid());
    if ids.len() == positions.len() {
        return;
    }
    let mut occupied = BTreeSet::new();
    for p in positions.values() {
        let (x, y) = (p.x / 240., p.y / 200.);
        for col in [x.floor(), x.ceil()] {
            for row in [y.floor(), y.ceil()] {
                occupied.insert((col as i32, row as i32));
            }
        }
    }
    let width = ((ids.len() as f64).sqrt().ceil() as i32).max(4);
    let mut slots = (0..)
        .map(|i| (i % width, i / width))
        .filter(|cell| !occupied.contains(cell));
    for id in ids {
        if !positions.contains_key(id) {
            let (x, y) = slots.next().expect("finite occupied grid");
            positions.insert(
                id.to_owned(),
                CanvasPoint {
                    x: f64::from(x) * 240.,
                    y: f64::from(y) * 200.,
                },
            );
        }
    }
}

#[derive(Default)]
pub(super) struct Grants {
    edit: Option<String>,
    place: Option<(String, FlowEditContext)>,
}

fn invalid_position() -> Diagnostic {
    Diagnostic::new(
        "studio.canvas.geometry",
        "坐标或缩放倍率超出画布范围，请重新定位。",
    )
}

impl Project {
    pub(super) fn layout_dirty(&self) -> bool {
        self.managed
            .as_ref()
            .and_then(|m| m.layout.as_ref())
            .is_some_and(|l| l.dirty)
    }

    pub(super) fn update_canvas(&mut self) {
        self.canvas = Grants::default();
        if let Some(layout) = self.managed.as_mut().and_then(|m| m.layout.as_mut()) {
            align_layout(&mut layout.positions, &self.app);
            layout.refresh_dirty();
        }
    }

    pub(super) fn canvas_view(&mut self, idle: bool, pending: usize) -> Option<CanvasLayout> {
        if !self.authoring() {
            return None;
        }
        let layout = self.managed.as_ref()?.layout.as_ref()?;
        if idle {
            self.canvas.edit.get_or_insert_with(token);
        } else {
            self.canvas.edit = None;
        }
        if idle && pending == 0 {
            self.canvas
                .place
                .get_or_insert_with(|| (token(), FlowEditContext::capture(&self.app.workspace)));
        } else {
            self.canvas.place = None;
        }
        Some(CanvasLayout {
            edit_id: self.canvas.edit.clone(),
            place_id: self.canvas.place.as_ref().map(|(id, _)| id.clone()),
            positions: layout
                .positions
                .iter()
                .map(|(id, p)| UnitPosition {
                    unit_id: id.clone(),
                    x: p.x,
                    y: p.y,
                })
                .collect(),
            viewport: layout.viewport,
            dirty: layout.dirty,
            warning: layout.warning.clone(),
        })
    }

    pub(super) fn place_unit(
        &mut self,
        id: &str,
        kind: PlacementKind,
        point: CanvasPoint,
    ) -> Result<(), Diagnostic> {
        let ProjectFiles::Authoring { document_id, .. } = &self.copy else {
            return Err(stale());
        };
        if !point.valid() {
            return Err(invalid_position());
        }
        let (_, expected) = self
            .canvas
            .place
            .as_ref()
            .filter(|(key, _)| key == id)
            .ok_or_else(stale)?;
        let request = FlowActionRequest {
            expected: expected.clone(),
            action: FlowAction::CreateUnit(kind.into()),
        };
        let (next, receipt) = stage_flow_edit(
            &self.app,
            FlowEditAccess::Editable,
            &request,
            SystemTime::now(),
        )
        .map_err(|error| match error {
            FlowActionError::Rejected(error) => Diagnostic::input(error),
            FlowActionError::PendingDrafts | FlowActionError::PendingCanvasEdit => busy(),
            _ => stale(),
        })?;
        let FlowActionEffect::Created(unit) = receipt.effect else {
            return Err(stale());
        };
        let layout = self
            .managed
            .as_mut()
            .and_then(|m| m.layout.as_mut())
            .ok_or_else(stale)?;
        if layout.positions.contains_key(unit.as_str())
            || !files::library::authoring::supports(&next, document_id)
        {
            return Err(stale());
        }
        // Both halves are ready. No fallible operation may split publication.
        layout.positions.insert(unit.to_string(), point);
        self.truncate_positions(self.app.workspace.command_history.cursor);
        self.app = next;
        self.changed();
        Ok(())
    }

    fn edit_layout(
        &mut self,
        id: &str,
        update: impl FnOnce(&mut files::library::Layout) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        if !self.authoring() || self.canvas.edit.as_deref() != Some(id) {
            return Err(stale());
        }
        let layout = self
            .managed
            .as_mut()
            .and_then(|m| m.layout.as_mut())
            .ok_or_else(stale)?;
        update(layout)?;
        layout.refresh_dirty();
        self.canvas = Grants::default();
        self.topology.revoke();
        self.save_id = token();
        if let Some(m) = &mut self.managed {
            m.version_id = token();
        }
        Ok(())
    }

    pub(super) fn move_unit(
        &mut self,
        id: &str,
        unit: &str,
        point: CanvasPoint,
    ) -> Result<(), Diagnostic> {
        if !point.valid() {
            return Err(invalid_position());
        }
        self.edit_layout(id, |layout| {
            *layout.positions.get_mut(unit).ok_or_else(stale)? = point;
            Ok(())
        })
    }

    pub(super) fn set_viewport(
        &mut self,
        id: &str,
        viewport: Option<CanvasViewport>,
    ) -> Result<(), Diagnostic> {
        if viewport.is_some_and(|v| !v.valid()) {
            return Err(invalid_position());
        }
        self.edit_layout(id, |layout| {
            layout.viewport = viewport;
            Ok(())
        })
    }
}
