//! egui owns cards, keyboard focus and localized errors. The Rust edit session
//! holds the single draft for every inspector, outlet and detail view.
use super::*;
use locale::tr;
use rf_types::UnitId;
use rf_ui::{InspectorTarget, flow_plan::FlowPlanConfiguration};

mod card;
mod forms;
mod keys;
use forms::{Action, FormView};
pub(super) use keys::plain_press;
use radishflow_studio::{
    flow_actions::FlowEditAccess,
    pr76_edit_session::{Mode, specs::Drafts},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Unit,
    FeedOutlet,
    Card,
    Detail,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Focus {
    Edited,
    Pressure,
    Temperature,
    Duty,
    Missing,
}

#[derive(Default)]
pub(super) struct Editor {
    errors: BTreeMap<UnitId, String>,
    card: Option<card::Card>,
    canvas_focus: Option<InspectorTarget>,
    last_click: Option<egui::Id>,
    focus: Option<(UnitId, Focus)>,
    return_focus: Option<(UnitId, Surface, u64)>,
}

impl Editor {
    pub(super) fn request_focus(&mut self, unit: UnitId, focus: Focus) {
        self.focus = Some((unit, focus));
    }
    pub(super) fn close_detail(&mut self) {
        self.focus = None;
        self.card = None;
        self.canvas_focus = None;
        self.last_click = None;
        self.return_focus = None;
    }
}

impl ReadyAppState {
    pub(super) fn pr76_drafts(&self) -> &Drafts {
        &self.pr76_auto.session.drafts
    }

    pub(super) fn pr76_pending_names(&self) -> String {
        self.pr76_drafts()
            .pending_units()
            .map(UnitId::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Show the applied specification even while the inspector has a pending draft.
    pub(super) fn pr76_heater_caption(
        &self,
        unit: &radishflow_studio::StudioGuiCanvasUnitBlockViewModel,
    ) -> Option<String> {
        use rf_types::units::QuantityKind::Power;
        if !matches!(unit.kind.as_str(), "heater" | "Heater") {
            return None;
        }
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            return None;
        };
        let watts = heat_duties_w.get(&UnitId::from(unit.unit_id.as_str()))?;
        let label = tr(self.locale, "加热器", "Heater");
        Some(
            match rf_ui::format_quantity(*watts, Power, forms::display(self, Power)) {
                Ok(text) => format!("{label} · {text}"),
                Err(_) => tr(self.locale, "热负荷无法显示", "Duty unavailable").into(),
            },
        )
    }

    pub(super) fn guard_pr76_drafts(&mut self, scope: &rf_ui::InputDiscardScope) -> bool {
        let affected = self
            .pr76_drafts()
            .affected(&self.platform_host.modeling_inputs().workspace, scope)
            .into_iter()
            .map(UnitId::as_str)
            .collect::<Vec<_>>();
        if affected.is_empty() {
            return false;
        }
        self.project_open.notice = Some(ProjectOpenNotice {
            level: ProjectOpenNoticeLevel::Warning,
            title: tr(self.locale, "仍有规格待应用", "Pending specifications").into(),
            detail: format!(
                "{} {}",
                tr(
                    self.locale,
                    "请先应用或放弃以下设备的规格更改。",
                    "Apply or discard the changes for"
                ),
                affected.join(", ")
            ),
        });
        true
    }

    /// Both the Feed and its outlet resolve to the same input owner.
    pub(super) fn pr76_spec_owner(&self, target: &InspectorTarget) -> Option<UnitId> {
        if self.read_only_project.is_some() {
            return None;
        }
        self.platform_host
            .modeling_inputs()
            .workspace
            .pr76_spec_owner(target)
    }

    pub(super) fn render_pr76_spec(&mut self, ui: &mut egui::Ui, id: &UnitId, surface: Surface) {
        let locale = self.locale;
        let title = if self.platform_host.document().flowsheet.units[id].kind == "feed" {
            tr(locale, "进料规格", "Feed specification")
        } else {
            tr(locale, "加热器规格", "Heater specification")
        };
        ui.separator();
        ui.strong(format!("{title} · {}", id.as_str()));
        if surface == Surface::Unit
            && self.screen == StudioShellScreen::Workbench
            && self.pr76_specs.has_unit_card(id)
        {
            ui.small(tr(locale, "正在详细编辑", "Editing details"));
            if !self.pr76_specs.on_results() {
                self.render_pr76_unit_readings(ui, id);
            }
            return;
        }
        self.render_pr76_form(ui, id, surface);
        if surface == Surface::Unit {
            self.render_pr76_unit_readings(ui, id);
        }
    }

    fn render_pr76_form(&mut self, ui: &mut egui::Ui, id: &UnitId, surface: Surface) {
        let locale = self.locale;
        let detail = surface == Surface::Detail;
        // An outlet and its Feed share one draft but have different widget IDs.
        // The snapshot painted in the navigation frame may still be the outlet.
        let return_focus =
            self.pr76_specs
                .return_focus
                .as_ref()
                .is_some_and(|(unit, destination, expiry)| {
                    surface == *destination
                        && unit == id
                        && ui.ctx().cumulative_pass_nr() <= *expiry
                });
        if return_focus {
            self.pr76_specs.return_focus = None;
        }
        let focus = self
            .pr76_specs
            .focus
            .take_if(|(unit, _)| {
                !ui.is_sizing_pass() && surface != Surface::FeedOutlet && unit == id
            })
            .map(|(_, focus)| focus);
        let enabled = !self.has_modal_dialog()
            && !self.command_palette.open
            && self.pending_identity_initialization.is_none();
        let view = self.current_window_id().map(rf_ui::DisplayUnitViewId);
        let binding = self.pr76_basis.binding();
        let app = self.platform_host.modeling_inputs();
        let session = &mut self.pr76_auto.session;
        let paused = session.state().mode == Mode::Paused;
        let other_drafts = session.drafts.pending_units().any(|other| other != id);
        let draft = match session
            .drafts
            .review(&app.workspace, id, view, binding.as_ref())
        {
            Ok(draft) => draft,
            Err(error) => {
                if error.context().diagnostic_code() == Some("studio.pr76.feed_outlet") {
                    ui.label(tr(
                        locale,
                        "请先连接进料的出口流股。",
                        "Connect a Feed outlet stream first.",
                    ));
                } else {
                    ui.label(error.to_string());
                }
                return;
            }
        };
        if draft.stale() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(
                    locale,
                    "规格、组分或连接已变化，请放弃草稿后重新编辑。",
                    "Inputs, components or connections changed. Discard this draft and edit again.",
                ),
            );
        }
        let action = ui
            .push_id(("pr76-spec", id, detail), |ui| {
                if !enabled {
                    ui.disable();
                }
                forms::render(
                    draft,
                    ui,
                    FormView {
                        app,
                        locale,
                        detail,
                        return_focus,
                        focus,
                        other_drafts,
                        paused,
                        validating: self.pr76_basis.validating(),
                    },
                )
            })
            .inner;
        if !draft.form().dirty() {
            self.pr76_specs.errors.remove(id);
        }
        match action {
            Some(Action::Apply(intent)) => {
                let access = if self.read_only_project.is_some() {
                    FlowEditAccess::ReadOnly
                } else {
                    FlowEditAccess::Editable
                };
                let result = draft.prepare(intent).and_then(|request| {
                    self.platform_host
                        .apply_pr76_draft(session, access, binding.as_ref(), request)
                });
                match result {
                    Ok(changed) => {
                        if changed && let Some(trace) = &mut self.pr76_auto.trace {
                            trace.applied();
                        }
                        self.pr76_specs.errors.remove(id);
                        self.project_open.notice = Some(ProjectOpenNotice {
                            level: ProjectOpenNoticeLevel::Info,
                            title: tr(locale, "规格已应用", "Specification applied").into(),
                            detail: id.as_str().into(),
                        });
                        return;
                    }
                    Err(error) => {
                        let message = if error.context().diagnostic_code()
                            == Some("studio.pr76.pending_edits")
                        {
                            tr(
                                locale,
                                "请先完成或放弃其他检查器、画布或计划编辑。",
                                "Resolve other inspector, canvas or plan edits first.",
                            )
                            .into()
                        } else {
                            error.to_string()
                        };
                        self.pr76_specs.errors.insert(id.clone(), message);
                    }
                }
            }
            Some(Action::Discard) => {
                session.drafts.discard(id);
                self.pr76_specs.errors.remove(id);
                return;
            }
            Some(Action::Details) => self.open_pr76_unit_details(ui, id, surface),
            None => {}
        }
        if let Some(error) = self.pr76_specs.errors.get(id) {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}
