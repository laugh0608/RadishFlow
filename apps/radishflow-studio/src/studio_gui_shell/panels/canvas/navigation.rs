//! Canvas viewport movement for explicit navigation and manual panning.
use super::*;
use crate::studio_gui_shell::{locale::tr, project_layout_save::CanvasViewportSave};
use radishflow_studio::{StudioGuiCanvasViewModel, StudioGuiCanvasViewportFocusViewModel};

pub(super) fn scroll_to_canvas_target(
    ui: &mut egui::Ui,
    target: egui::Rect,
    layer_legend: Option<egui::Rect>,
) {
    if let Some(legend) = layer_legend {
        let with_legend = target.union(legend);
        if with_legend.height() <= ui.clip_rect().height() {
            ui.scroll_to_rect(with_legend, Some(egui::Align::Center));
            return;
        }
    }
    ui.scroll_to_rect(target, Some(egui::Align::Center));
}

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

fn local_pointer_position(response: &egui::Response, point: egui::Pos2) -> egui::Pos2 {
    response
        .ctx
        .layer_transform_from_global(response.layer_id)
        .map_or(point, |transform| transform * point)
}

fn primary_button_position(input: &egui::InputState, down: bool) -> Option<egui::Pos2> {
    input.events.iter().rev().find_map(|event| match event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            ..
        } if *pressed == down => Some(*pos),
        _ => None,
    })
}

pub(super) fn primary_press_origin(response: &egui::Response) -> Option<egui::Pos2> {
    let ctx = &response.ctx;
    let origin = ctx.input(|input| {
        if !input.pointer.primary_pressed() || input.key_pressed(egui::Key::Escape) {
            return None;
        }
        if response.is_pointer_button_down_on() {
            return input.pointer.press_origin();
        }
        // A complete drag can arrive in one frame without egui capturing the canvas.
        if input.pointer.primary_released()
            && !input.pointer.primary_down()
            && !input.pointer.primary_clicked()
        {
            return primary_button_position(input, true);
        }
        None
    })?;
    if !response.enabled()
        || ctx.layer_id_at(origin) != Some(response.layer_id)
        || !ctx.memory(|memory| memory.allows_interaction(response.layer_id))
    {
        return None;
    }
    let origin = local_pointer_position(response, origin);
    response.interact_rect.contains(origin).then_some(origin)
}

impl ReadyAppState {
    pub(super) fn apply_canvas_viewport_fit(&mut self, offset: egui::Vec2) {
        self.canvas_viewport_fit_to_content_requested = false;
        let mut result =
            radishflow_studio::StudioGuiCanvasCommandResultViewModel::viewport_fit_to_content(
                offset.x, offset.y,
            );
        let message = match self.update_canvas_viewport_offset(offset) {
            CanvasViewportSave::Saved => tr(
                self.locale,
                "视口已保存到工程布局文件。",
                "Viewport saved to the project layout file.",
            )
            .to_owned(),
            CanvasViewportSave::SessionOnly => tr(
                self.locale,
                "工程尚未命名，视口暂存在本次会话。首次保存工程时会写入布局文件。",
                "The project is untitled. The viewport stays in this session until the first project save writes the layout file.",
            )
            .to_owned(),
            CanvasViewportSave::Failed(reason) => {
                result.level = rf_ui::RunPanelNoticeLevel::Warning;
                let retry = tr(
                    self.locale,
                    "视口已调整，布局保存失败。检查布局文件后可再次点击「适应内容」。",
                    "The viewport was adjusted. Saving the layout failed. Check the layout file and choose Fit to content again.",
                );
                format!("{retry} {reason}")
            }
        };
        result.detail = format!("{} {message}", result.detail);
        result.activity_line = format!("{} {message}", result.activity_line);
        self.platform_host
            .record_activity_line(result.activity_line.clone());
        self.canvas_command_result = Some(result);
    }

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
        let Some(drag) = self.canvas_viewport_drag else {
            return;
        };
        let pointer = response.ctx.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                self.canvas_viewport_drag = None;
                return None;
            }
            // A release can follow the first motion before egui starts a drag.
            if input.pointer.primary_released() && !input.pointer.primary_clicked() {
                return primary_button_position(input, false);
            }
            if response.dragged() && input.pointer.primary_down() {
                return input.pointer.interact_pos();
            }
            None
        });
        if let Some(pointer) = pointer {
            let offset = drag.start_offset
                + (local_pointer_position(response, pointer) - drag.pointer_origin);
            if offset != viewport_offset {
                if let CanvasViewportSave::Failed(reason) =
                    self.update_canvas_viewport_offset(offset)
                {
                    self.platform_host
                        .record_activity_line(format!("save canvas viewport failed {reason}"));
                }
                response.ctx.request_repaint();
            }
        }
        if !response.ctx.input(|input| input.pointer.primary_down()) {
            self.canvas_viewport_drag = None;
        }
    }
}
