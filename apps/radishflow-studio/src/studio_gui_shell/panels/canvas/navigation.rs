//! Canvas viewport movement for explicit navigation and manual panning.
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

pub(super) fn paint_diagnostic_port(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    port_name: &str,
    locale: StudioShellLocale,
) -> String {
    painter.circle_stroke(anchor, 7.0, egui::Stroke::new(3.0, egui::Color32::WHITE));
    painter.circle_stroke(
        anchor,
        7.0,
        egui::Stroke::new(2.0, egui::Color32::from_rgb(210, 128, 38)),
    );
    match locale {
        StudioShellLocale::ZhCn => format!("诊断端口 · {port_name}"),
        StudioShellLocale::En => format!("Diagnostic port · {port_name}"),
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

pub(super) fn primary_press_origin(response: &egui::Response) -> Option<egui::Pos2> {
    if !response.is_pointer_button_down_on() {
        return None;
    }
    let origin = response.ctx.input(|input| {
        if input.pointer.primary_pressed() {
            input.pointer.press_origin()
        } else {
            None
        }
    })?;
    Some(
        response
            .ctx
            .layer_transform_from_global(response.layer_id)
            .map_or(origin, |transform| transform * origin),
    )
}

impl ReadyAppState {
    pub(super) fn pan_canvas_from_blank(
        &mut self,
        response: &egui::Response,
        press_origin: Option<egui::Pos2>,
        viewport_offset: egui::Vec2,
    ) {
        if let Some(pointer_origin) = press_origin {
            self.canvas_viewport_drag = Some(CanvasViewportDragState {
                start_offset: viewport_offset,
                pointer_origin,
            });
        }
        if let Some(drag) = self.canvas_viewport_drag
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let offset = drag.start_offset + (pointer - drag.pointer_origin);
            if offset != viewport_offset {
                self.update_canvas_viewport_offset(offset);
            }
        }
        if self.canvas_viewport_drag.is_some()
            && !response.ctx.input(|input| input.pointer.primary_down())
        {
            self.canvas_viewport_drag = None;
        }
    }
}
