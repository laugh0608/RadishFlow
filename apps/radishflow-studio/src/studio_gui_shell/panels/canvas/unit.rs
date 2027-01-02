use super::*;

pub(super) fn paint_canvas_unit_block(
    painter: &egui::Painter,
    rect: egui::Rect,
    unit: &radishflow_studio::StudioGuiCanvasUnitBlockViewModel,
    caption: Option<String>,
) -> Option<egui::Rect> {
    use egui::{Color32, Stroke};
    let (fill, stroke) = if unit.is_active_inspector_target {
        paint_canvas_rect_border(
            painter,
            rect.expand(4.0),
            Stroke::new(3.0, Color32::from_rgba_unmultiplied(48, 112, 188, 50)),
        );
        (
            Color32::from_rgb(230, 243, 255),
            Stroke::new(2.0, Color32::from_rgb(48, 112, 188)),
        )
    } else {
        (
            Color32::WHITE,
            Stroke::new(1.2, Color32::from_rgb(98, 113, 126)),
        )
    };
    painter.rect_filled(rect, 6.0, fill);
    paint_canvas_rect_border(painter, rect, stroke);

    let accent = match unit.kind.as_str() {
        "feed" | "Feed" => egui::Color32::from_rgb(48, 132, 98),
        "heater" | "Heater" => egui::Color32::from_rgb(190, 112, 42),
        "valve" | "Valve" => egui::Color32::from_rgb(96, 96, 150),
        "flash_drum" | "Flash Drum" => egui::Color32::from_rgb(48, 112, 188),
        "mixer" | "Mixer" => egui::Color32::from_rgb(132, 86, 150),
        _ => egui::Color32::from_rgb(86, 96, 108),
    };
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, egui::vec2(6.0, rect.height())),
        0.0,
        accent,
    );
    for port in &unit.ports {
        paint_canvas_unit_port_marker(painter, rect, port);
    }

    let text_left = rect.left() + 22.0;
    let text_top = rect.top() + 10.0;
    painter.text(
        egui::pos2(text_left, text_top),
        egui::Align2::LEFT_TOP,
        truncate_canvas_label(&unit.name, 18),
        egui::FontId::proportional(14.0),
        egui::Color32::from_rgb(35, 49, 63),
    );
    let duty = caption.is_some();
    let marker = painter.text(
        egui::pos2(text_left, text_top + 21.0),
        egui::Align2::LEFT_TOP,
        caption.unwrap_or_else(|| truncate_canvas_label(&unit.kind, 20)),
        egui::FontId::proportional(12.0),
        if duty {
            Color32::from_rgb(161, 73, 12)
        } else {
            Color32::from_rgb(86, 96, 108)
        },
    );
    painter.text(
        egui::pos2(text_left, text_top + 43.0),
        egui::Align2::LEFT_TOP,
        format!(
            "{} · {}/{}",
            unit.unit_id, unit.connected_port_count, unit.port_count
        ),
        egui::FontId::proportional(11.0),
        egui::Color32::from_rgb(86, 96, 108),
    );
    duty.then_some(marker.expand(2.0).intersect(rect))
}

impl ReadyAppState {
    pub(super) fn canvas_unit_controls(
        &mut self,
        ui: &mut egui::Ui,
        unit: &radishflow_studio::StudioGuiCanvasUnitBlockViewModel,
        rect: egui::Rect,
        marker: Option<egui::Rect>,
    ) -> (egui::Response, bool) {
        let response = ui
            .interact(
                rect,
                ui.make_persistent_id(format!("canvas-unit:{}", unit.unit_id)),
                egui::Sense::click_and_drag(),
            )
            .on_hover_text(&unit.hover_text)
            .on_hover_cursor(egui::CursorIcon::Grab);
        if !self.is_pr76_authoring() {
            return (response, false);
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                true,
                unit.is_active_inspector_target,
                format!("{} · {}", unit.name, unit.unit_id),
            )
        });
        self.pr76_specs
            .focus_canvas_object(&response, &unit.command_id);
        if response.has_focus() {
            paint_canvas_viewport_unit_focus(ui.painter(), rect);
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
        }
        let Some(marker) = marker.filter(|r| {
            r.is_positive() && self.pr76_controls_enabled() && self.reconnect_picker.is_none()
        }) else {
            return (response, false);
        };
        let duty = ui
            .interact(
                marker,
                ui.make_persistent_id(("pr76-duty", &unit.unit_id)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = locale::tr(self.locale, "编辑热负荷", "Edit heat duty");
        duty.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("{label} · {}", unit.unit_id),
            )
        });
        let color = egui::Color32::from_rgb(161, 73, 12);
        ui.painter().line_segment(
            [marker.left_bottom(), marker.right_bottom()],
            egui::Stroke::new(
                if duty.has_focus() || duty.hovered() {
                    2.0
                } else {
                    1.0
                },
                color,
            ),
        );
        (response, duty.on_hover_text(label).clicked())
    }
}
