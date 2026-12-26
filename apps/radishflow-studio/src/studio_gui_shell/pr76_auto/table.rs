//! Transient navigation for the editable PR76 table. The controller owns
//! selection and the accepted result. A visit only remembers where to return.
use super::*;
use locale::tr;
use pr76_specs::plain_press;
use radishflow_studio::modeling_specifications::SpecificationTarget;
use rf_ui::InspectorTarget;

mod grid;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    Streams,
    Composition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    FocusStream,
    Canvas,
    Card,
    Returning,
}

struct Visit {
    window: Option<StudioWindowHostId>,
    accepted_pass: u64,
    stream: StreamId,
    screen: StudioShellScreen,
    tab: Tab,
    offset: egui::Vec2,
    page_y: f32,
    stage: Stage,
}

#[derive(Clone, Copy)]
enum Expired {
    Project,
    Removed,
    Result,
    Window,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Open,
    Tab,
    SelectedRow,
}

#[derive(Default)]
pub(super) struct Navigation {
    tab: Tab,
    dock: bool,
    focus: Option<Focus>,
    last_click: Option<egui::Id>,
    visit: Option<Visit>,
    expired: Option<Expired>,
}

impl Navigation {
    pub(super) fn after_replacement(&self) -> Self {
        Self {
            expired: self.visit.is_some().then_some(Expired::Project),
            ..Self::default()
        }
    }

    pub(super) fn inputs_changed(&mut self, flow: &rf_model::Flowsheet) {
        self.last_click = None;
        self.focus = None;
        if let Some(visit) = self.visit.take() {
            self.expired = Some(if flow.streams.contains_key(&visit.stream) {
                Expired::Result
            } else {
                Expired::Removed
            });
        }
    }

    fn returning(&self) -> Option<&Visit> {
        self.visit.as_ref().filter(|v| v.stage == Stage::Returning)
    }
}

impl ReadyAppState {
    fn open_pr76_dock(&mut self, stream: Option<&StreamId>) {
        if self.browser_expanded() {
            self.close_variable_browser();
        }
        self.pr76_specs.close_detail();
        self.screen = StudioShellScreen::Workbench;
        self.pr76_auto.table = Navigation {
            dock: true,
            focus: Some(if stream.is_some() {
                Focus::SelectedRow
            } else {
                Focus::Tab
            }),
            ..Navigation::default()
        };
        if let Some(id) = stream {
            self.pr76_auto.selected = Some(id.clone());
        }
    }

    pub(in crate::studio_gui_shell) fn pr76_table_shortcut(
        &mut self,
        ctx: &egui::Context,
        focus: StudioGuiFocusContext,
    ) -> bool {
        if self.screen != StudioShellScreen::Workbench
            || !self.is_pr76_authoring()
            || !self.pr76_controls_enabled()
            || self.reconnect_picker.is_some()
            || !matches!(
                focus,
                StudioGuiFocusContext::Global | StudioGuiFocusContext::Canvas
            )
            || !plain_press(ctx, egui::Key::R)
        {
            return false;
        }
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::R));
        self.open_pr76_dock(None);
        ctx.request_repaint();
        true
    }

    pub(in crate::studio_gui_shell) fn render_pr76_table_button(&mut self, ui: &mut egui::Ui) {
        if self.pr76_auto.snapshot().is_none() {
            return;
        }
        let button = ui
            .add_enabled(
                self.pr76_controls_enabled(),
                egui::Button::new(tr(self.locale, "流程结果表", "Flow results table")),
            )
            .on_hover_text(tr(
                self.locale,
                "在画布下方开表 (R)",
                "Open below the canvas (R)",
            ));
        if self.pr76_auto.table.focus == Some(Focus::Open) {
            self.pr76_auto.table.focus = None;
            button.request_focus();
        }
        if button.clicked() && self.pr76_controls_enabled() {
            Self::consume_link_activation(ui);
            self.open_pr76_dock(None);
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_table_dock(&mut self, ui: &mut egui::Ui) {
        if self.screen != StudioShellScreen::Workbench || !self.pr76_auto.table.dock {
            return;
        }
        let height = (ui.available_height() * 0.46).min(300.0);
        egui::TopBottomPanel::bottom("pr76-table-dock")
            .exact_height(height)
            .show_inside(ui, |ui| {
                self.sync_pr76_inputs();
                ui.add(
                    egui::Label::new(egui::RichText::new(self.pr76_reading_note()).small())
                        .truncate(),
                );
                self.render_pr76_table(ui);
            });
    }

    // The run and results pages scroll independently of the grid within them.
    pub(in crate::studio_gui_shell) fn pr76_page_scroll(&self, salt: &str) -> egui::ScrollArea {
        let area = egui::ScrollArea::vertical().id_salt(salt);
        if let Some(v) = self.pr76_auto.table.returning() {
            area.vertical_scroll_offset(v.page_y)
        } else {
            area
        }
    }

    pub(in crate::studio_gui_shell) fn record_pr76_page_offset(&mut self, offset: f32) {
        if let Some(visit) = &mut self.pr76_auto.table.visit
            && visit.stage == Stage::FocusStream
        {
            visit.page_y = offset;
        }
    }

    fn locate_pr76_row(&mut self, ui: &mut egui::Ui, stream: StreamId, offset: egui::Vec2) {
        self.sync_pr76_inputs();
        if !self.pr76_controls_enabled()
            || self.reconnect_picker.is_some()
            || self.pr76_auto.stream(&stream).is_none()
            || !self
                .platform_host
                .document()
                .flowsheet
                .streams
                .contains_key(&stream)
        {
            return;
        }
        Self::consume_link_activation(ui);
        self.pr76_auto.selected = Some(stream.clone());
        let command = radishflow_studio::inspector_target_command_id(&InspectorTarget::Stream(
            stream.clone(),
        ));
        self.pr76_auto.table.visit = Some(Visit {
            window: self.current_window_id(),
            accepted_pass: self.pr76_auto.accepted_pass,
            stream,
            screen: self.screen,
            tab: self.pr76_auto.table.tab,
            offset,
            page_y: 0.0,
            stage: Stage::FocusStream,
        });
        self.pr76_auto.table.expired = None;
        self.pr76_auto.table.dock = false;
        self.pr76_specs.close_detail();
        self.screen = StudioShellScreen::Workbench;
        self.select_canvas_stream(&command);
        ui.ctx().request_repaint();
    }

    fn reconcile_pr76_visit(&mut self) {
        self.sync_pr76_inputs();
        let Some(visit) = &self.pr76_auto.table.visit else {
            return;
        };
        let w = &self.platform_host.modeling_inputs().workspace;
        let reason = if self.current_window_id() != visit.window {
            Some(Expired::Window)
        } else if !w.document.flowsheet.streams.contains_key(&visit.stream) {
            Some(Expired::Removed)
        } else if !self.is_pr76_authoring()
            || self.pr76_auto.accepted_pass != visit.accepted_pass
            || self.pr76_auto.stream(&visit.stream).is_none()
        {
            Some(Expired::Result)
        } else if visit.stage != Stage::Returning
            && (self.screen != StudioShellScreen::Workbench
                || !w.selection.selected_streams.contains(&visit.stream))
        {
            // The user deliberately moved to a different object or page.
            None
        } else {
            return;
        };
        self.pr76_auto.table.visit = None;
        self.pr76_auto.table.expired = reason;
    }

    pub(in crate::studio_gui_shell) fn render_pr76_table_return(&mut self, ui: &mut egui::Ui) {
        if self.screen != StudioShellScreen::Workbench {
            self.pr76_auto.table.dock = false;
        }
        if self.pr76_auto.table.visit.is_some() {
            self.reconcile_pr76_visit();
        }
        let l = self.locale;
        if let Some(expired) = self.pr76_auto.table.expired {
            let reason = match expired {
                Expired::Project => tr(l, "工程已切换", "Project changed"),
                Expired::Removed => tr(l, "流股已删除", "Stream removed"),
                Expired::Result => tr(l, "原计算结果已失效", "Original result expired"),
                Expired::Window => tr(l, "窗口已切换", "Window changed"),
            };
            ui.horizontal_wrapped(|ui| {
                ui.small(format!(
                    "{} · {reason}",
                    tr(l, "无法返回原表", "Cannot return to table")
                ));
                if ui.small_button(tr(l, "知道了", "Dismiss")).clicked() {
                    self.pr76_auto.table.expired = None;
                }
            });
        } else if let Some(v) = &self.pr76_auto.table.visit
            && v.stage != Stage::Returning
            && (v.stage != Stage::Card
                || self.browser_expanded()
                || self.right_sidebar_tab != StudioShellRightSidebarTab::Inspector
                || v.window.is_some_and(|id| {
                    self.unit_settings
                        .closed_inspectors
                        .contains(&rf_ui::DisplayUnitViewId(id))
                }))
        {
            let id = v.stream.clone();
            ui.horizontal_wrapped(|ui| {
                self.pr76_return_button(ui);
                ui.small(format!(
                    "{id} · {}",
                    tr(l, "按 Enter 查看流股详情", "Press Enter for stream details")
                ));
            });
        }
    }

    fn pr76_return_button(&mut self, ui: &mut egui::Ui) {
        let Some(visit) = &self.pr76_auto.table.visit else {
            return;
        };
        let key = ("pr76-back", visit.accepted_pass, &visit.stream);
        let enabled = self.pr76_controls_enabled();
        let clicked = ui
            .push_id(key, |ui| {
                ui.add_enabled(
                    enabled,
                    egui::Button::new(tr(self.locale, "返回原表", "Return to table")),
                )
                .clicked()
            })
            .inner;
        if !enabled || !clicked {
            return;
        }
        Self::consume_link_activation(ui);
        self.reconcile_pr76_visit();
        let Some(visit) = &mut self.pr76_auto.table.visit else {
            return;
        };
        visit.stage = Stage::Returning;
        self.screen = visit.screen;
        self.pr76_auto.table.dock = self.screen == StudioShellScreen::Workbench;
        self.pr76_auto.table.tab = visit.tab;
        self.pr76_auto.selected = Some(visit.stream.clone());
        if self.browser_expanded() {
            self.close_variable_browser();
        }
        ui.ctx().request_repaint();
    }

    pub(in crate::studio_gui_shell) fn activate_canvas_stream(
        &mut self,
        ui: &mut egui::Ui,
        command: &str,
    ) {
        if self.is_pr76_authoring()
            && self.pr76_controls_enabled()
            && self.reconnect_picker.is_none()
            && !ui.memory(|m| m.any_popup_open())
            && plain_press(ui.ctx(), egui::Key::Enter)
            && let Some(InspectorTarget::Stream(id)) =
                radishflow_studio::inspector_target_from_command_id(command)
        {
            self.open_pr76_stream_card(ui, &id);
        } else {
            self.select_canvas_stream(command);
        }
    }

    fn open_pr76_stream_card(&mut self, ui: &mut egui::Ui, id: &StreamId) {
        if self.focus_input_target(SpecificationTarget::Stream(id.clone())) {
            if let Some(visit) = &mut self.pr76_auto.table.visit
                && visit.stream == *id
            {
                visit.stage = Stage::Card;
            }
            Self::consume_link_activation(ui);
            ui.ctx().request_repaint();
        }
    }

    /// Return true when the stream is selected on the canvas but its card has
    /// not been opened. The inspector follows selection automatically.
    pub(in crate::studio_gui_shell) fn render_pr76_card_navigation(
        &mut self,
        ui: &mut egui::Ui,
        id: &StreamId,
    ) -> bool {
        if !self.is_pr76_authoring() || self.screen != StudioShellScreen::Workbench {
            return false;
        }
        if let Some(visit) = &self.pr76_auto.table.visit
            && &visit.stream == id
        {
            match visit.stage {
                Stage::Card => self.pr76_return_button(ui),
                Stage::FocusStream | Stage::Canvas => {
                    if ui
                        .add_enabled(
                            self.pr76_controls_enabled(),
                            egui::Button::new(tr(
                                self.locale,
                                "查看流股详情",
                                "View stream details",
                            )),
                        )
                        .clicked()
                    {
                        self.open_pr76_stream_card(ui, id);
                    }
                    return true;
                }
                Stage::Returning => {}
            }
        } else if !self.pr76_auto.table.dock {
            let enabled = self.pr76_controls_enabled() && self.pr76_auto.stream(id).is_some();
            if ui
                .push_id(
                    ("pr76-open-stream", self.pr76_auto.accepted_pass, id),
                    |ui| {
                        ui.add_enabled(
                            enabled,
                            egui::Button::new(tr(self.locale, "流股表", "Stream table")),
                        )
                        .clicked()
                    },
                )
                .inner
                && enabled
            {
                Self::consume_link_activation(ui);
                self.open_pr76_dock(Some(id));
                ui.ctx().request_repaint();
            }
        }
        false
    }
}

impl Controller {
    // The workbench toolbar only has a table button for accepted results.
    // The permanent Results tab is also reachable in review and paused mode.
    pub(in crate::studio_gui_shell) fn focus_results_if_unavailable(
        &mut self,
        tab: &egui::Response,
    ) {
        if self.table.focus == Some(Focus::Open) && self.snapshot().is_none() {
            self.table.focus = None;
            tab.request_focus();
        }
    }

    pub(in crate::studio_gui_shell) fn focus_table_stream(
        &mut self,
        response: &egui::Response,
        stream: &str,
    ) {
        if let Some(v) = &mut self.table.visit
            && v.stage == Stage::FocusStream
            && v.stream.as_str() == stream
        {
            response.request_focus();
            v.stage = Stage::Canvas;
        }
    }
}
