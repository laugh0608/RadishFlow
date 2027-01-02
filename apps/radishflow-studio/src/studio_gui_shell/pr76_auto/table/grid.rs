//! Copyable text has its own drag target. Only explicit links and a completed
//! double click anywhere on the same row leave the table.
use super::*;
use project_read_only::pr76::results;
use rf_model::{Flowsheet, MaterialStreamState};

impl ReadyAppState {
    fn switch_pr76_table(&mut self, ui: &mut egui::Ui) -> bool {
        let l = self.locale;
        let enabled = self.pr76_controls_enabled();
        ui.horizontal_wrapped(|ui| {
            let table = &mut self.pr76_auto.table;
            for (tab, title) in [
                (Tab::Streams, tr(l, "流股表", "Streams")),
                (Tab::Composition, tr(l, "摩尔组成", "Mole composition")),
            ] {
                let response = ui.selectable_value(&mut table.tab, tab, title);
                if table.focus == Some(Focus::Tab) && table.tab == tab {
                    table.focus = None;
                    response.request_focus();
                }
            }
            let resize = if self.screen == StudioShellScreen::Results {
                tr(l, "缩小", "Shrink")
            } else {
                tr(l, "展开结果", "Expand results")
            };
            let toggle = ui.add_enabled(enabled, egui::Button::new(resize).small());
            let close = ui.add_enabled(
                enabled,
                egui::Button::new(tr(l, "收起结果", "Close table")).small(),
            );
            if enabled && (toggle.clicked() || close.clicked()) {
                Self::consume_link_activation(ui);
                table.visit = None;
                self.pr76_specs.close_detail();
                table.dock = toggle.clicked() && self.screen == StudioShellScreen::Results;
                table.focus = Some(if close.clicked() {
                    Focus::Open
                } else {
                    Focus::Tab
                });
                self.screen = if table.dock || close.clicked() {
                    StudioShellScreen::Workbench
                } else {
                    StudioShellScreen::Results
                };
                ui.ctx().request_repaint();
                return true;
            }
            false
        })
        .inner
    }

    pub(in crate::studio_gui_shell::pr76_auto) fn render_pr76_table(
        &mut self,
        ui: &mut egui::Ui,
    ) -> bool {
        if self.switch_pr76_table(ui) {
            return true;
        }
        if self.reconnect_picker.is_some() {
            ui.small(tr(
                self.locale,
                "完成或取消改接后可回图。",
                "Finish or cancel reconnection to locate a stream.",
            ));
        }
        let table = &self.pr76_auto.table;
        let mut scroll = egui::ScrollArea::both()
            .id_salt(("pr76-streams", table.tab))
            .drag_to_scroll(false)
            .animated(false);
        if !table.dock {
            scroll = scroll.max_height(360.0);
        }
        if let Some(v) = table.returning() {
            scroll = scroll.scroll_offset(v.offset);
        }
        // Floating scrollbars intercept text selection on the last row.
        let output = ui
            .scope(|ui| {
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                scroll.show(ui, |ui| self.pr76_stream_rows(ui))
            })
            .inner;
        let outcome = output.inner;
        let table = &mut self.pr76_auto.table;
        if table.returning().is_some() {
            table.visit = None;
        }
        table.focus = None;
        table.last_click = outcome.last_click;
        self.pr76_auto.selected = outcome.selected;
        if let Some(id) = outcome.locate {
            self.locate_pr76_row(ui, id, output.state.offset);
        }
        // Keep rendering the details until the outer page offset is captured.
        false
    }

    fn pr76_stream_rows(&self, ui: &mut egui::Ui) -> RowActions {
        let l = self.locale;
        let auto = &self.pr76_auto;
        let table = &auto.table;
        let flow = &self.platform_host.document().flowsheet;
        let enabled = self.pr76_controls_enabled() && self.reconnect_picker.is_none();
        let available = |id: &StreamId| flow.streams.contains_key(id) && auto.stream(id).is_some();
        let mut actions = RowActions {
            selected: auto
                .selected
                .clone()
                .filter(available)
                .or_else(|| flow.streams.keys().find(|id| available(id)).cloned()),
            locate: None,
            last_click: table.last_click,
        };
        let (clicked, double) = ui.input(|i| {
            (
                i.pointer.primary_clicked(),
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary),
            )
        });
        if clicked {
            actions.last_click = None;
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let width = ui.fonts(|fonts| fonts.glyph_width(&font, '0')) * 15.0;
        egui::Grid::new(("pr76-editor", table.tab))
            .min_col_width(width.ceil())
            .striped(true)
            .spacing([16.0, 5.0])
            .show(ui, |ui| {
                headers(ui, l, table.tab, flow);
                for (id, input) in &flow.streams {
                    let stream = auto.stream(id);
                    let active = stream.is_some() && enabled;
                    let key = (auto.session.state().result_id, table.tab, id, active);
                    let selected = actions.selected.as_ref() == Some(id);
                    let link = ui
                        .push_id(key, |ui| {
                            ui.add_enabled(
                                active,
                                egui::SelectableLabel::new(selected, id.as_str()),
                            )
                        })
                        .inner
                        .on_hover_text(tr(l, "回到画布", "Locate on flowsheet"));
                    if table.returning().is_some_and(|v| &v.stream == id) {
                        // A focus reveal would override the saved horizontal position.
                        link.request_focus();
                    } else if table.focus == Some(Focus::SelectedRow) && selected {
                        link.request_focus();
                        link.scroll_to_me(None);
                    } else if link.gained_focus() {
                        link.scroll_to_me(None);
                    }
                    match table.tab {
                        Tab::Streams => {
                            for value in results::stream_values(stream) {
                                number(ui, value);
                            }
                        }
                        Tab::Composition => composition(ui, l, flow, stream),
                    }
                    ui.add(egui::Label::new(&input.name).selectable(true));
                    let end = ui
                        .push_id(("locate", key), |ui| {
                            ui.add_enabled(
                                active,
                                egui::Button::new(format!("{} · {id}", tr(l, "定位", "Locate")))
                                    .small(),
                            )
                        })
                        .inner;
                    // Include the padding without covering the labels with an
                    // overlapping interaction that would steal their drag.
                    if active && clicked && ui.rect_contains_pointer(link.rect.union(end.rect)) {
                        if double && table.last_click == Some(link.id) {
                            actions.locate = Some(id.clone());
                        }
                        actions.last_click = Some(link.id);
                        actions.selected = Some(id.clone());
                        ui.ctx().request_repaint();
                    }
                    if active && (link.clicked() || end.clicked()) {
                        actions.locate = Some(id.clone());
                    }
                    ui.end_row();
                }
            });
        actions
    }
}

struct RowActions {
    selected: Option<StreamId>,
    locate: Option<StreamId>,
    last_click: Option<egui::Id>,
}

fn headers(ui: &mut egui::Ui, l: StudioShellLocale, tab: Tab, flow: &Flowsheet) {
    let columns = results::stream_headers(l);
    ui.strong(columns[0]);
    match tab {
        Tab::Streams => {
            for title in &columns[1..5] {
                ui.strong(*title);
            }
        }
        Tab::Composition => {
            for id in flow.components.keys() {
                ui.strong(format!("{id} (mol%)"));
            }
            ui.strong(tr(l, "合计 (mol%)", "Total (mol%)"));
        }
    }
    ui.strong(columns[5]);
    ui.strong(tr(l, "画布", "Canvas"));
    ui.end_row();
}

fn composition(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    flow: &Flowsheet,
    stream: Option<&MaterialStreamState>,
) {
    if stream.is_some_and(results::empty_outlet) {
        for _ in flow.components.keys() {
            number(ui, None);
        }
        ui.weak(results::empty_composition(l));
        return;
    }
    let mut total = (!flow.components.is_empty()).then_some(0.0);
    for id in flow.components.keys() {
        let fraction = stream
            .and_then(|s| s.overall_mole_fractions.get(id))
            .copied();
        number(ui, fraction.map(|x| x * 100.0));
        total = total.zip(fraction).map(|(sum, x)| sum + x);
    }
    number(ui, total.map(|sum| sum * 100.0));
}

fn number(ui: &mut egui::Ui, value: Option<f64>) {
    match value {
        Some(number) => {
            let text = egui::RichText::new(results::number_text(number)).monospace();
            ui.add(egui::Label::new(text).selectable(true))
                .on_hover_text(number.to_string());
        }
        None => {
            ui.weak("—");
        }
    }
}
