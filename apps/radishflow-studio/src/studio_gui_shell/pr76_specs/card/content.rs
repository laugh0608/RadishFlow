use super::*;
use radishflow_studio::StudioGuiWindowInspectorTargetDetailModel as Detail;

impl ReadyAppState {
    pub(super) fn paint_pr76_card(
        &mut self,
        ctx: &egui::Context,
        bounds: egui::Rect,
        window: &StudioGuiWindowModel,
        detail: &Detail,
    ) {
        let Some(card) = &self.pr76_specs.card else {
            return;
        };
        // Only the first layout determines the vertical center. Keep space
        // below the tabs on a short viewport or after a downward drag.
        let mut bounds = bounds.shrink(4.0);
        let screen = ctx.screen_rect().shrink(6.0);
        let width = 326.0_f32.min(screen.width());
        let min_height = ctx.style().spacing.interact_size.y * 3.0 + 52.0;
        if bounds.height() < min_height {
            bounds.max.y = screen.bottom();
            bounds.min.y = bounds
                .top()
                .min(bounds.bottom() - min_height)
                .max(screen.top());
        }
        let first = card.position.is_none();
        let initial_x = if bounds.width() < width + 220.0 {
            screen.right() - width
        } else {
            bounds.right() - width
        };
        let mut pos = card.position.unwrap_or(egui::pos2(initial_x, bounds.top()));
        pos.x = pos
            .x
            .clamp(screen.left(), (screen.right() - width).max(screen.left()));
        pos.y = pos.y.clamp(
            bounds.top(),
            (bounds.bottom() - min_height).max(bounds.top()),
        );
        let height = bounds.bottom() - pos.y;
        let mut drag = egui::Vec2::ZERO;
        let mut close = false;
        let l = self.locale;
        let enabled = self.pr76_controls_enabled();
        let target = card.target.clone();
        let area = egui::Area::new(egui::Id::new("pr76-properties"))
            .fixed_pos(pos)
            .constrain(false)
            .fade_in(false)
            .default_size(egui::vec2(width, height))
            .enabled(enabled)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().combo_width = 72.0;
                ui.set_max_height(height);
                let measuring = ui.is_sizing_pass();
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    let card = self.pr76_specs.card.as_mut().unwrap();
                    let stream = matches!(target, InspectorTarget::Stream(_));
                    ui.horizontal(|ui| {
                        let title = ui
                            .add_sized(
                                [(ui.available_width() - 130.0).max(48.0), 24.0],
                                egui::Label::new(egui::RichText::new(&detail.title).strong())
                                    .truncate()
                                    .sense(egui::Sense::drag()),
                            )
                            .on_hover_text(&detail.title)
                            .on_hover_cursor(egui::CursorIcon::Grab);
                        if card.focus_title && !ui.is_sizing_pass() && enabled {
                            title.request_focus();
                            card.focus_title = false;
                        }
                        drag = title.drag_delta();
                        close = ui
                            .small_button(tr(l, "返回流程图", "Back to flowsheet"))
                            .clicked();
                    });
                    ui.horizontal(|ui| {
                        let tabs = if stream {
                            [tr(l, "状态", "State"), tr(l, "组成", "Composition")]
                        } else {
                            [tr(l, "规格", "Specs"), tr(l, "结果", "Results")]
                        };
                        ui.selectable_value(&mut card.page, Page::Main, tabs[0]);
                        ui.selectable_value(&mut card.page, Page::Data, tabs[1]);
                        ui.selectable_value(
                            &mut card.page,
                            Page::Connections,
                            tr(l, "连接", "Connections"),
                        );
                    });
                    let page = card.page;
                    let details = card.details;
                    if let InspectorTarget::Stream(id) = &target {
                        self.render_pr76_card_navigation(ui, id);
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt((
                            "pr76-card-body",
                            &detail.target.command_id,
                            page as u8,
                            details,
                        ))
                        .auto_shrink([false, true])
                        .animated(false)
                        .show(ui, |ui| {
                            ui.push_id(&detail.target.command_id, |ui| {
                                self.render_pr76_card_page(
                                    ui, window, detail, &target, page, details,
                                );
                            });
                        });
                });
                if close {
                    Self::consume_link_activation(ui);
                }
                measuring
            });
        if area.inner {
            ctx.request_discard("measure the card once with normal widget spacing");
            return;
        }
        if close {
            self.close_pr76_card(ctx);
        } else if let Some(card) = &mut self.pr76_specs.card {
            if first {
                pos.y += (height - area.response.rect.height()).max(0.0) * 0.5;
                ctx.request_discard("center PR76 card after measuring its initial page");
                ctx.request_repaint();
            }
            card.position = Some(pos + drag);
            if drag != egui::Vec2::ZERO {
                ctx.request_repaint();
            }
        }
    }

    fn render_pr76_card_page(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
        detail: &Detail,
        target: &InspectorTarget,
        page: Page,
        details: bool,
    ) {
        let l = self.locale;
        match (target, page) {
            (InspectorTarget::Unit(id), Page::Main) if self.pr76_spec_owner(target).is_some() => {
                let surface = if details {
                    Surface::Detail
                } else {
                    Surface::Card
                };
                self.render_pr76_spec(ui, id, surface);
            }
            (InspectorTarget::Unit(_), Page::Main) => {
                let view = self.current_window_id().map(rf_ui::DisplayUnitViewId);
                for field in &detail.property_fields {
                    self.render_inspector_property_field(ui, field, view);
                }
            }
            (InspectorTarget::Unit(id), Page::Data) => self.render_pr76_unit_readings(ui, id),
            (InspectorTarget::Unit(_), Page::Connections) => {
                for port in &detail.unit_ports {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} · {}", port.name, port.direction));
                        if let Some(id) = &port.stream_id {
                            self.card_neighbor(ui, InspectorTarget::Stream(id.as_str().into()));
                        } else {
                            ui.weak(tr(l, "未连接", "Not connected"));
                        }
                    });
                }
            }
            (InspectorTarget::Stream(id), Page::Main) => {
                self.sync_pr76_inputs();
                self.render_pr76_stream_readings(ui, id);
            }
            (InspectorTarget::Stream(id), Page::Data) => {
                self.sync_pr76_inputs();
                ui.small(self.pr76_reading_note());
                project_read_only::pr76::results::phase_details(
                    ui,
                    l,
                    self.pr76_auto.stream(id),
                    self.platform_host.document().flowsheet.components.keys(),
                );
            }
            (InspectorTarget::Stream(id), Page::Connections) => {
                let line = window
                    .canvas
                    .widget
                    .view()
                    .stream_lines
                    .iter()
                    .find(|s| s.stream_id == id.as_str());
                for (label, endpoint) in [
                    (
                        tr(l, "上游", "Upstream"),
                        line.and_then(|s| s.source.as_ref()),
                    ),
                    (
                        tr(l, "下游", "Downstream"),
                        line.and_then(|s| s.sink.as_ref()),
                    ),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label);
                        if let Some(endpoint) = endpoint {
                            self.card_neighbor(
                                ui,
                                InspectorTarget::Unit(endpoint.unit_id.as_str().into()),
                            );
                            ui.small(&endpoint.port_name);
                        } else {
                            ui.weak(tr(l, "未连接", "Not connected"));
                        }
                    });
                }
            }
        }
    }

    fn card_neighbor(&mut self, ui: &mut egui::Ui, target: InspectorTarget) {
        let id = match &target {
            InspectorTarget::Unit(id) => id.as_str(),
            InspectorTarget::Stream(id) => id.as_str(),
        };
        if ui.button(id).clicked() {
            Self::consume_link_activation(ui);
            self.select_canvas_stream(&radishflow_studio::inspector_target_command_id(&target));
            ui.ctx().request_repaint();
        }
    }
}
