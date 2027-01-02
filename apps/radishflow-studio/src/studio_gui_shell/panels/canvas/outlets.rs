//! An open material outlet is a second hit target for the stream itself.
//! Topology alone does not distinguish a product from a vent.
use super::*;
use crate::studio_gui_shell::locale::tr;
use egui::{Color32, Pos2, Rect, Stroke, vec2};
use radishflow_studio::StudioGuiCanvasViewModel;
use rf_model::Flowsheet;
use rf_types::{PortDirection, PortKind};

// The line view can show just the first source when bindings conflict. Count
// the actual material bindings once, even in a partially connected project.
// A second binding (a sink or a competing source) always disqualifies the ID.
fn outlet_sources(flow: &Flowsheet) -> BTreeMap<&str, Option<(&str, &str)>> {
    let mut sources = BTreeMap::new();
    for (unit_id, unit) in &flow.units {
        for port in &unit.ports {
            let (PortKind::Material, Some(id)) = (port.kind, &port.stream_id) else {
                continue;
            };
            let source = (port.direction == PortDirection::Outlet
                && unit_id == &unit.id
                && flow.streams.get(id).is_some_and(|stream| stream.id == *id)
                && matches!(
                    (unit.kind.as_str(), port.name.as_str()),
                    ("feed" | "heater" | "valve", "outlet") | ("flash_drum", "liquid" | "vapor")
                ))
            .then_some((unit_id.as_str(), port.name.as_str()));
            sources
                .entry(id.as_str())
                .and_modify(|previous| *previous = None)
                .or_insert(source);
        }
    }
    sources
}

impl ReadyAppState {
    pub(super) fn pr76_outlet_buttons(
        &self,
        ui: &mut egui::Ui,
        canvas: Rect,
        transform: &CanvasViewportTransform,
        view: &StudioGuiCanvasViewModel,
        labels: &[Rect],
    ) -> Option<(String, egui::Id)> {
        if !self.is_pr76_authoring()
            || self.read_only_project.is_some()
            || self.screen != StudioShellScreen::Workbench
            || self.reconnect_picker.is_some()
            || view.pending_edit.is_some()
            || !self.pr76_controls_enabled()
        {
            return None;
        }
        let painter = ui.painter_at(canvas);
        let sources = outlet_sources(&self.platform_host.document().flowsheet);
        let mut occupied = labels.to_vec();
        occupied.extend(view.unit_blocks.iter().map(|unit| {
            canvas_displayed_unit_rect(canvas, transform, unit, self.canvas_unit_drag.as_ref())
                .expand(6.)
        }));
        let mut clicked = None;
        for stream in &view.stream_lines {
            let (Some(source), None) = (&stream.source, &stream.sink) else {
                continue;
            };
            let id = stream.stream_id.as_str();
            if sources.get(id).copied().flatten()
                != Some((source.unit_id.as_str(), source.port_name.as_str()))
            {
                continue;
            }
            let geometry = canvas_stream_line_geometry(canvas, transform, stream, None);
            let upper = source.port_side_index * 2 < source.port_side_count;
            let Some(rect) = outlet_rect(canvas, geometry, upper, &occupied) else {
                continue;
            };
            occupied.push(rect);
            let key = ui.make_persistent_id(("pr76-outlet", id));
            let response = ui.interact(rect, key, egui::Sense::click());
            let selected = stream.is_active_inspector_target;
            let label = format!("{} · {id}", tr(self.locale, "外送", "Outlet"));
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &label)
            });
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
            if response.clicked() {
                clicked = Some((stream.command_id.clone(), key));
            }
            paint_outlet(&painter, geometry, rect, selected, &response);
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| self.canvas_hover(ui, &label, Some(id), None));
        }
        clicked
    }
}

// Prefer a continuation of the outlet. For a crowded right edge, try the
// space just above/below the label, keeping the two flash outlets apart.
fn outlet_rect(
    canvas: Rect,
    line: CanvasStreamLineGeometry,
    upper: bool,
    occupied: &[Rect],
) -> Option<Rect> {
    streams::clip_stream_segment(line, canvas)?;
    let sign = if upper { -1. } else { 1. };
    let size = vec2(24., 18.);
    let safe = canvas.shrink(3.);
    let right = safe.right() - size.x * 0.5;
    for dy in [4., 18., 40., 64., -40., -64.] {
        for dx in [12., 38., 64., 90., 116., -16., -42., -68., -100., -128.] {
            let center = egui::pos2((line.end.x + dx).min(right), line.end.y + sign * dy);
            let rect = Rect::from_center_size(center, size);
            if safe.contains_rect(rect) && !occupied.iter().any(|r| r.expand(1.).intersects(rect)) {
                return Some(rect);
            }
        }
    }
    None
}

fn paint_outlet(
    painter: &egui::Painter,
    line: CanvasStreamLineGeometry,
    rect: Rect,
    selected: bool,
    response: &egui::Response,
) {
    let color = if selected || response.hovered() {
        Color32::from_rgb(32, 102, 176)
    } else {
        Color32::from_rgb(25, 117, 100)
    };
    let stem = Pos2::new(line.start.x + 9., rect.center().y);
    if (rect.center().y - line.end.y).abs() > 5. {
        painter.line(
            vec![line.start + vec2(9., 0.), stem, rect.center()],
            Stroke::new(1.5, color),
        );
    } else if rect.left() > line.end.x {
        painter.line_segment([line.end, rect.left_center()], Stroke::new(1.5, color));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.),
            4.,
            Stroke::new(2., Color32::from_rgb(210, 128, 38)),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_filled(rect, 4., color);
    let center = rect.center();
    let arrow = Stroke::new(1.8, Color32::WHITE);
    painter.line_segment([center - vec2(7., 0.), center + vec2(6., 0.)], arrow);
    painter.line(
        vec![
            center + vec2(1., -5.),
            center + vec2(6., 0.),
            center + vec2(1., 5.),
        ],
        arrow,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use rf_model::{MaterialStreamState, UnitNode, UnitPort};
    use rf_types::{
        PortDirection::{Inlet, Outlet},
        StreamId, UnitId,
    };

    fn flash() -> Flowsheet {
        let mut flow = Flowsheet::new("incomplete");
        for id in ["top", "bottom", "orphan"] {
            flow.insert_stream(MaterialStreamState::new(id, "same name"))
                .unwrap();
        }
        flow.insert_unit(UnitNode::new(
            "drum",
            "Flash",
            "flash_drum",
            vec![
                UnitPort::new("liquid", Outlet, PortKind::Material, Some("bottom".into())),
                UnitPort::new("inlet", Inlet, PortKind::Material, None),
                UnitPort::new("vapor", Outlet, PortKind::Material, Some("top".into())),
            ],
        ))
        .unwrap();
        flow
    }

    fn outlets(flow: &Flowsheet) -> Vec<(&str, &str, &str)> {
        outlet_sources(flow)
            .into_iter()
            .filter_map(|(stream, source)| source.map(|(unit, port)| (stream, unit, port)))
            .collect()
    }

    #[test]
    fn only_material_consumption_hides_an_outlet_and_disconnect_restores_it() {
        let mut flow = flash();
        let expected = [("bottom", "drum", "liquid"), ("top", "drum", "vapor")];
        assert_eq!(outlets(&flow), expected);
        flow.insert_unit(UnitNode::new(
            "ref",
            "Observer",
            "observer",
            vec![UnitPort::new(
                "ref",
                Inlet,
                PortKind::Information,
                Some("top".into()),
            )],
        ))
        .unwrap();
        assert_eq!(outlets(&flow), expected);
        for kind in ["valve", "product"] {
            flow.insert_unit(UnitNode::new(
                "sink",
                "Boundary",
                kind,
                vec![UnitPort::new(
                    "inlet",
                    Inlet,
                    PortKind::Material,
                    Some("top".into()),
                )],
            ))
            .unwrap();
            assert_eq!(outlets(&flow), &expected[..1]);
            flow.remove_unit(&UnitId::from("sink")).unwrap();
            assert_eq!(outlets(&flow), expected);
        }
    }

    #[test]
    fn missing_conflicting_and_unbound_sources_are_not_outlets() {
        let mut flow = flash();
        let removed = flow.remove_stream(&StreamId::from("top")).unwrap();
        assert_eq!(outlets(&flow), [("bottom", "drum", "liquid")]);
        flow.insert_stream(removed).unwrap();
        flow.insert_unit(UnitNode::new(
            "other",
            "Feed",
            "feed",
            vec![UnitPort::new(
                "outlet",
                Outlet,
                PortKind::Material,
                Some("top".into()),
            )],
        ))
        .unwrap();
        assert_eq!(outlets(&flow), [("bottom", "drum", "liquid")]);
        let drum = flow.units.get_mut(&UnitId::from("drum")).unwrap();
        drum.ports[0].stream_id = None;
        drum.ports[1].stream_id = Some("orphan".into());
        assert!(outlets(&flow).is_empty());
    }

    #[test]
    fn two_arrows_clear_the_unit_and_the_labels_near_the_right_edge() {
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(400., 280.));
        let mut occupied = vec![
            Rect::from_min_size(egui::pos2(190., 99.), vec2(168., 82.)).expand(6.),
            Rect::from_min_size(egui::pos2(330., 108.), vec2(62., 20.)),
            Rect::from_min_size(egui::pos2(330., 152.), vec2(62., 20.)),
        ];
        for upper in [true, false] {
            let start = egui::pos2(358., if upper { 132. } else { 148. });
            let line = CanvasStreamLineGeometry {
                start,
                end: start + vec2(88., 0.),
            };
            let rect = outlet_rect(canvas, line, upper, &occupied).unwrap();
            assert!(canvas.contains_rect(rect));
            assert!(occupied.iter().all(|r| !rect.intersects(*r)));
            assert_eq!(rect.center().y < 140., upper);
            occupied.push(rect);
        }
    }
}
