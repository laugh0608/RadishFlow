//! Object drafts live only in this window. The document and plan are mutated
//! together through the platform host, and only in response to Apply.
use super::*;
use locale::tr;
use rf_types::UnitId;
use rf_ui::{InspectorTarget, flow_plan::FlowPlanConfiguration};

mod forms;
mod keys;
use forms::{Action, Form, FormView};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Unit,
    FeedOutlet,
    Detail,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Focus {
    Edited,
    Pressure,
    Temperature,
    Missing,
}

#[derive(Default)]
pub(super) struct Editor {
    entries: BTreeMap<UnitId, Draft>,
    detail: Option<UnitId>,
    focus: Option<(UnitId, Focus)>,
    return_focus: Option<(UnitId, u64)>,
    departure: BTreeMap<UnitId, Form>,
}

struct Draft {
    form: Form,
    source: Source,
    error: Option<String>,
    preview: pr76_auto::SpecPreview,
}

// Saving, renaming and editing another object should not invalidate the form.
#[derive(PartialEq)]
struct Source {
    parameters: rf_model::UnitOperationParameters,
    ports: Vec<rf_model::UnitPort>,
    duty_w: Option<f64>,
    feed: Option<rf_ui::pr76_feed::FeedInput>,
}

impl Source {
    fn read(app: &ReadyAppState, id: &UnitId) -> RfResult<Self> {
        let workspace = &app.platform_host.modeling_inputs().workspace;
        let flow = &workspace.document.flowsheet;
        let unit = flow.unit(id)?;
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            return Err(rf_types::RfError::invalid_input("Expected a PR76 plan"));
        };
        let feed = (unit.kind == "feed")
            .then(|| rf_ui::pr76_feed::FeedInput::read(flow, id))
            .transpose()?;
        Ok(Self {
            parameters: unit.parameters.clone(),
            ports: unit.ports.clone(),
            duty_w: heat_duties_w.get(id).copied(),
            feed,
        })
    }
}

impl Editor {
    fn pending(&self) -> impl Iterator<Item = (&UnitId, &Form)> {
        self.entries
            .iter()
            .filter(|(_, d)| d.form.dirty())
            .map(|(id, d)| (id, &d.form))
    }
    pub(super) fn pending_units(&self) -> impl Iterator<Item = &UnitId> {
        self.pending().map(|(id, _)| id)
    }
    pub(super) fn request_focus(&mut self, unit: UnitId, focus: Focus) {
        self.focus = Some((unit, focus));
    }
    pub(super) fn close_detail(&mut self) {
        self.focus = None;
        self.detail = None;
        self.return_focus = None;
    }
    pub(super) fn pending_count(&self) -> usize {
        self.pending().count()
    }
    pub(super) fn pending_names(&self) -> String {
        self.pending_units()
            .map(UnitId::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub(super) fn remember_departure(&mut self) {
        self.departure = self
            .pending()
            .map(|(id, form)| (id.clone(), form.clone()))
            .collect();
    }
    pub(super) fn departure_matches(&self) -> bool {
        self.pending().eq(&self.departure)
    }
}

impl ReadyAppState {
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
        use rf_ui::InputDiscardScope::{All, Object};
        let affected = self
            .pr76_specs
            .pending()
            .filter(|(id, _)| match scope {
                All => true,
                Object(InspectorTarget::Unit(target)) => target == *id,
                Object(InspectorTarget::Stream(target)) => self
                    .platform_host
                    .document()
                    .flowsheet
                    .units
                    .get(*id)
                    .is_some_and(|unit| {
                        unit.ports
                            .iter()
                            .any(|port| port.stream_id.as_ref() == Some(target))
                    }),
            })
            .map(|(id, _)| id.as_str())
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

    fn return_from_pr76_detail(&mut self, ctx: &egui::Context) {
        let Some(id) = self.pr76_specs.detail.take() else {
            return;
        };
        let target = InspectorTarget::Unit(id.clone());
        if self.pr76_spec_owner(&target).is_some() {
            self.dispatch_ui_command(radishflow_studio::inspector_target_command_id(&target));
            if self.right_sidebar_tab != StudioShellRightSidebarTab::ModuleSettings {
                self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
            }
            if let Some(view) = self.current_window_id().map(rf_ui::DisplayUnitViewId) {
                self.unit_settings.closed_inspectors.remove(&view);
            }
            // The sidebar may already have been painted when the Back button was clicked.
            self.pr76_specs.return_focus = Some((id, ctx.cumulative_pass_nr() + 1));
            ctx.request_repaint();
        }
    }

    pub(super) fn render_pr76_detail(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(id) = self.pr76_specs.detail.clone() else {
            return false;
        };
        if self
            .pr76_spec_owner(&InspectorTarget::Unit(id.clone()))
            .is_none()
        {
            self.pr76_specs.close_detail();
            return false;
        }
        if ui
            .button(tr(self.locale, "返回流程图", "Back to flowsheet"))
            .clicked()
        {
            self.return_from_pr76_detail(ui.ctx());
            return false;
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(("pr76-specification", &id))
            .show(ui, |ui| {
                self.render_pr76_spec(ui, &id, Surface::Detail);
            });
        true
    }

    pub(super) fn render_pr76_spec(&mut self, ui: &mut egui::Ui, id: &UnitId, surface: Surface) {
        let detail = surface == Surface::Detail;
        let locale = self.locale;
        let title = if self.platform_host.document().flowsheet.units[id].kind == "feed" {
            tr(locale, "进料规格", "Feed specification")
        } else {
            tr(locale, "加热器规格", "Heater specification")
        };
        ui.separator();
        ui.strong(format!("{title} · {}", id.as_str()));
        if !detail
            && self.screen == StudioShellScreen::Workbench
            && self.pr76_specs.detail.as_ref() == Some(id)
        {
            ui.small(tr(locale, "正在详细编辑", "Editing details"));
            return;
        }
        self.render_pr76_form(ui, id, surface);
        if self.platform_host.document().flowsheet.units[id].kind == "heater" {
            self.render_pr76_heater_reading(ui, id);
        }
    }

    fn render_pr76_form(&mut self, ui: &mut egui::Ui, id: &UnitId, surface: Surface) {
        let source = Source::read(self, id);
        let locale = self.locale;
        let detail = surface == Surface::Detail;
        let (mut draft, stale) = match self.pr76_specs.entries.remove(id) {
            Some(old) if source.as_ref().ok() == Some(&old.source) => (old, false),
            Some(old) if old.form.dirty() => (old, true),
            _ => {
                let result = source.and_then(|source| {
                    Ok(Draft {
                        form: Form::new(self, id)?,
                        source,
                        error: None,
                        preview: Default::default(),
                    })
                });
                match result {
                    Ok(draft) => (draft, false),
                    Err(error) => {
                        ui.label(
                            if error.context().diagnostic_code() == Some("studio.pr76.feed_outlet")
                            {
                                tr(
                                    locale,
                                    "请先连接进料的出口流股。",
                                    "Connect a Feed outlet stream first.",
                                )
                                .into()
                            } else {
                                error.to_string()
                            },
                        );
                        return;
                    }
                }
            }
        };
        let stale = stale || !draft.form.reconcile_components(self);
        draft.form.refresh_units(self);
        if stale {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(
                    locale,
                    "规格、组分或连接已变化，请放弃草稿后重新编辑。",
                    "Inputs, components or connections changed. Discard this draft and edit again.",
                ),
            );
        }
        // An outlet and its Feed share one draft but have different widget IDs.
        // The snapshot painted in the navigation frame may still be the outlet.
        let return_focus = surface == Surface::Unit
            && self
                .pr76_specs
                .return_focus
                .as_ref()
                .is_some_and(|(unit, expiry)| {
                    unit == id && ui.ctx().cumulative_pass_nr() <= *expiry
                });
        if return_focus {
            self.pr76_specs.return_focus = None;
        }
        let focus = self
            .pr76_specs
            .focus
            .take_if(|(unit, _)| surface == Surface::Unit && unit == id)
            .map(|(_, focus)| focus);
        let enabled = !self.has_modal_dialog()
            && !self.command_palette.open
            && self.pending_identity_initialization.is_none();
        let action = ui
            .push_id(("pr76-spec", id, detail), |ui| {
                if !enabled {
                    ui.disable();
                }
                draft.form.render(
                    ui,
                    FormView {
                        app: self,
                        id,
                        detail,
                        current: !stale,
                        return_focus,
                        focus,
                        preview: &mut draft.preview,
                    },
                )
            })
            .inner;
        match action {
            Some(Action::Apply) if !stale => {
                let result = draft.form.input().and_then(|spec| {
                    let expected = Box::new(self.project_departure_checkpoint());
                    self.platform_host.background_run_action(
                        radishflow_studio::StudioBackgroundRunAction::EditPr76Specification {
                            access: radishflow_studio::flow_actions::FlowEditAccess::Editable,
                            expected,
                            unit: id.clone(),
                            spec: Box::new(spec),
                        },
                    )
                });
                match result {
                    Ok(reply) => {
                        if reply.changed {
                            self.pr76_auto.applied();
                        }
                        self.project_open.notice = Some(ProjectOpenNotice {
                            level: ProjectOpenNoticeLevel::Info,
                            title: tr(locale, "规格已应用", "Specification applied").into(),
                            detail: id.as_str().into(),
                        });
                        return;
                    }
                    Err(error) => {
                        draft.error = Some(
                            if error.context().diagnostic_code()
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
                            },
                        )
                    }
                }
            }
            Some(Action::Discard) => return,
            Some(Action::Details) => {
                self.pr76_specs.detail = Some(id.clone());
                self.screen = StudioShellScreen::Workbench;
            }
            _ => {}
        }
        if !draft.form.dirty() {
            draft.error = None;
        }
        if let Some(error) = &draft.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        self.pr76_specs.entries.insert(id.clone(), draft);
    }
}
