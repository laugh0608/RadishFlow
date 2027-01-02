//! One movable property card follows the workspace selection. Its anchor and
//! page are view state only. The inspector still owns the fields and commands.
use super::*;
use rf_types::StreamId;

mod content;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Data,
    Connections,
}

#[derive(PartialEq, Eq)]
enum Origin {
    Inspector,
    FeedOutlet(StreamId),
    Canvas,
    Outlet(egui::Id),
}

pub(super) struct Card {
    window: Option<StudioWindowHostId>,
    target: InspectorTarget,
    origin: Origin,
    page: Page,
    details: bool,
    position: Option<egui::Pos2>,
    focus_title: bool,
}

impl Editor {
    pub(in crate::studio_gui_shell) fn has_stream_card(&self, id: &StreamId) -> bool {
        matches!(&self.card, Some(Card { target: InspectorTarget::Stream(s), .. }) if s == id)
    }

    pub(super) fn has_unit_card(&self, id: &UnitId) -> bool {
        matches!(&self.card, Some(Card { target: InspectorTarget::Unit(u), .. }) if u == id)
    }

    pub(in crate::studio_gui_shell) fn editing_unit(
        &self,
        target: Option<&InspectorTarget>,
    ) -> bool {
        matches!(target, Some(InspectorTarget::Unit(id)) if self.has_unit_card(id))
    }

    pub(in crate::studio_gui_shell) fn on_results(&self) -> bool {
        matches!(
            &self.card,
            Some(Card {
                target: InspectorTarget::Unit(_),
                page: Page::Data,
                ..
            })
        )
    }

    pub(in crate::studio_gui_shell) fn focus_canvas_object(
        &mut self,
        response: &egui::Response,
        command: &str,
    ) {
        if self
            .canvas_focus
            .as_ref()
            .is_some_and(|target| radishflow_studio::inspector_target_command_id(target) == command)
        {
            self.canvas_focus = None;
            response.request_focus();
            response.scroll_to_me(None);
        }
    }
}

impl ReadyAppState {
    fn show_pr76_card(&mut self, target: InspectorTarget, origin: Origin, duty: bool) {
        let position = self.pr76_specs.card.as_ref().and_then(|c| c.position);
        self.pr76_specs.close_detail();
        if duty && let InspectorTarget::Unit(id) = &target {
            self.pr76_specs.request_focus(id.clone(), Focus::Duty);
        }
        self.pr76_specs.card = Some(Card {
            window: self.current_window_id(),
            target,
            details: matches!(origin, Origin::Inspector | Origin::FeedOutlet(_)),
            origin,
            page: Page::Main,
            position,
            focus_title: !duty,
        });
    }

    pub(in crate::studio_gui_shell) fn open_pr76_object_card(
        &mut self,
        ui: &mut egui::Ui,
        target: InspectorTarget,
    ) {
        Self::consume_link_activation(ui);
        self.show_pr76_card(target, Origin::Canvas, false);
        ui.ctx().request_repaint();
    }

    pub(super) fn open_pr76_unit_details(
        &mut self,
        ui: &mut egui::Ui,
        id: &UnitId,
        surface: Surface,
    ) {
        Self::consume_link_activation(ui);
        self.screen = StudioShellScreen::Workbench;
        if surface == Surface::Card
            && let Some(card) = &mut self.pr76_specs.card
        {
            card.details = true;
            card.focus_title = true;
        } else {
            let target = InspectorTarget::Unit(id.clone());
            let origin = if surface == Surface::FeedOutlet
                && let Some(InspectorTarget::Stream(outlet)) = self
                    .platform_host
                    .modeling_inputs()
                    .workspace
                    .drafts
                    .active_target
                    .clone()
            {
                self.dispatch_ui_command(radishflow_studio::inspector_target_command_id(&target));
                Origin::FeedOutlet(outlet)
            } else {
                Origin::Inspector
            };
            self.show_pr76_card(target, origin, false);
        }
        ui.ctx().request_repaint();
    }

    // Both keyboard activation and pointer hits arrive through the same
    // canvas widget. egui counts consecutive clicks across widget boundaries.
    pub(in crate::studio_gui_shell) fn activate_canvas_object(
        &mut self,
        ui: &mut egui::Ui,
        command: &str,
        widget: egui::Id,
        direct: bool,
    ) {
        self.select_canvas_stream(command);
        if self.screen != StudioShellScreen::Workbench
            || !self.is_pr76_authoring()
            || !self.pr76_controls_enabled()
            || self.reconnect_picker.is_some()
            || ui.memory(|m| m.any_popup_open())
        {
            return;
        }
        let Some(target) = radishflow_studio::inspector_target_from_command_id(command) else {
            return;
        };
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if workspace.drafts.active_target.as_ref() != Some(&target)
            || workspace.canvas_interaction.pending_edit.is_some()
        {
            return;
        }
        let double = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        }) && self.pr76_specs.last_click == Some(widget);
        let enter = plain_press(ui.ctx(), egui::Key::Enter);
        if direct || double || enter {
            Self::consume_link_activation(ui);
            let outlet = direct && matches!(target, InspectorTarget::Stream(_));
            let origin = if outlet {
                Origin::Outlet(widget)
            } else {
                Origin::Canvas
            };
            self.show_pr76_card(target, origin, direct && !outlet);
        } else {
            ui.memory_mut(|memory| memory.request_focus(widget));
            self.pr76_specs.last_click = Some(widget);
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn return_from_pr76_detail(&mut self, ctx: &egui::Context) {
        let Some(card) = &mut self.pr76_specs.card else {
            return;
        };
        if card.details
            && card.origin == Origin::Canvas
            && let InspectorTarget::Unit(id) = &card.target
        {
            card.page = Page::Main;
            card.details = false;
            self.pr76_specs.return_focus =
                Some((id.clone(), Surface::Card, ctx.cumulative_pass_nr() + 1));
        } else {
            self.close_pr76_card(ctx);
        }
        ctx.request_repaint();
    }

    fn close_pr76_card(&mut self, ctx: &egui::Context) {
        let Some(card) = self.pr76_specs.card.take() else {
            return;
        };
        self.pr76_specs.close_detail();
        match (card.origin, card.target) {
            (origin @ (Origin::Inspector | Origin::FeedOutlet(_)), InspectorTarget::Unit(id)) => {
                let mut destination = Surface::Unit;
                if let Origin::FeedOutlet(outlet) = origin
                    && self
                        .pr76_spec_owner(&InspectorTarget::Stream(outlet.clone()))
                        .as_ref()
                        == Some(&id)
                {
                    destination = Surface::FeedOutlet;
                    self.select_canvas_stream(&radishflow_studio::inspector_target_command_id(
                        &InspectorTarget::Stream(outlet),
                    ));
                    self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
                } else if self.right_sidebar_tab != StudioShellRightSidebarTab::ModuleSettings {
                    self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
                }
                if let Some(view) = self.current_window_id().map(rf_ui::DisplayUnitViewId) {
                    self.unit_settings.closed_inspectors.remove(&view);
                }
                self.pr76_specs.return_focus =
                    Some((id, destination, ctx.cumulative_pass_nr() + 1));
            }
            (Origin::Outlet(widget), _) => ctx.memory_mut(|m| m.request_focus(widget)),
            (_, target) => self.pr76_specs.canvas_focus = Some(target),
        }
        ctx.request_repaint();
    }

    // Reconcile before the sidebar chooses which editor to render and once
    // more after processing clicks in the canvas. Only the workspace selects.
    pub(in crate::studio_gui_shell) fn reconcile_pr76_card(&mut self) {
        let Some(card) = &self.pr76_specs.card else {
            return;
        };
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if self.screen != StudioShellScreen::Workbench
            || !self.is_pr76_authoring()
            || self.read_only_project.is_some()
            || card.window != self.current_window_id()
            || self.reconnect_picker.is_some()
            || workspace.canvas_interaction.pending_edit.is_some()
        {
            self.pr76_specs.close_detail();
            return;
        }
        match &workspace.drafts.active_target {
            None => self.pr76_specs.close_detail(),
            Some(target) if *target != card.target => {
                self.show_pr76_card(target.clone(), Origin::Canvas, false);
            }
            _ => {}
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_card(
        &mut self,
        ctx: &egui::Context,
        bounds: egui::Rect,
        window: &StudioGuiWindowModel,
    ) {
        self.reconcile_pr76_card();
        let Some(card) = &self.pr76_specs.card else {
            return;
        };
        let Some(detail) = window.runtime.active_inspector_detail.as_ref().filter(|d| {
            radishflow_studio::inspector_target_command_id(&card.target) == d.target.command_id
        }) else {
            // The canvas can change selection after the sidebar was painted.
            ctx.request_discard("rebuild the inspector for the selected object");
            return;
        };
        self.paint_pr76_card(ctx, bounds, window, detail);
    }
}
