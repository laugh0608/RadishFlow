//! Bounds of the highlight drawn for an explicit navigation command.
use super::*;
use radishflow_studio::{StudioGuiCanvasViewModel, StudioGuiCanvasViewportFocusViewModel};

pub(super) fn focus_bounds(
    canvas: egui::Rect,
    transform: CanvasViewportTransform,
    view: &StudioGuiCanvasViewModel,
    focus: &StudioGuiCanvasViewportFocusViewModel,
    drag: Option<&CanvasUnitDragState>,
    shortened_path: Option<(&str, OpenPathEnd)>,
) -> Option<egui::Rect> {
    match focus.kind_label {
        "Unit" => {
            let unit = view
                .unit_blocks
                .iter()
                .find(|u| u.unit_id == focus.target_id)?;
            Some(
                canvas_displayed_unit_rect(canvas, &transform, unit, drag)
                    .expand(UNIT_FOCUS_MARGIN),
            )
        }
        "Stream" => {
            let stream = view
                .stream_lines
                .iter()
                .find(|s| s.stream_id == focus.target_id)?;
            let open_end = shortened_path
                .filter(|(id, _)| *id == stream.stream_id)
                .map(|(_, end)| end);
            let line = canvas_stream_line_geometry(canvas, &transform, stream, open_end);
            Some(egui::Rect::from_center_size(
                line.start.lerp(line.end, 0.5),
                egui::Vec2::splat(2.0 * (STREAM_FOCUS_RADIUS + 1.0)),
            ))
        }
        _ => None,
    }
}

pub(super) fn reveal_offset(
    canvas: egui::Rect,
    clip: egui::Rect,
    target: egui::Rect,
) -> egui::Vec2 {
    // The enclosing ScrollArea handles vertical clipping. Horizontal clipping
    // can trim the canvas itself in a narrow dock.
    let mut visible = canvas;
    visible.min.x = visible.left().max(clip.left());
    visible.max.x = visible.right().min(clip.right());
    if !visible.is_positive() || visible.contains_rect(target) {
        return egui::Vec2::ZERO;
    }
    visible.center() - target.center()
}
