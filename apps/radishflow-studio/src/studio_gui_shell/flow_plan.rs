//! The reviewed run-page plan editor. Formal configuration and raw drafts live
//! in WorkspaceState; the shell owns only connection selections and feedback.
use super::*;
use radishflow_studio::{
    StudioBackgroundRunAction as Action,
    flow_actions::{FlowAction, FlowActionRequest, FlowEditAccess, FlowEditContext},
    modeling_actions::{MaterialConnectionTarget, MaterialPortTarget},
};
use rf_solver::partitioned::{FixedRecycleBoundary, RecycleSolveOptions, TearSpecification};
use rf_solver::single_phase_recycle::SinglePhaseTearBinding;
use rf_types::units::{ALL_UNITS, MeasurementUnit, from_canonical};
use rf_types::{DiagnosticPortTarget, PortDirection, PortKind, StreamId};
use rf_ui::flow_plan::*;
mod balance_failure;
mod connection;
mod equation_oriented;
pub(super) mod equation_results;
mod mixed;
mod mixed_recycle;
pub(super) mod mixed_results;
mod partitioned;
pub(super) mod partitioned_residuals;
mod partitioned_results;
mod readiness;
mod recycle_review;
mod results;
mod sensible_energy;
mod sensible_tear;
mod sensible_unit_balance;
mod simultaneous;
mod single_phase;
mod tear_bindings;
use simultaneous::PlanMethod;
pub(super) mod modular_results;

#[derive(Default)]
pub(super) struct FlowPlanPanelState {
    recycle: recycle_review::RecycleReview,
    applied_readiness: readiness::AppliedPlanReadiness,
    notice: Option<String>,
    restore_apply_focus: bool,
    restore_tear_picker_focus: bool,
    pub(super) adoption: Option<radishflow_studio::equation_actions::EquationAdoptionPreview>,
    adoption_focus_first: bool,
    stream: String,
    source: Option<MaterialPortTarget>,
    sink: Option<MaterialPortTarget>,
}
fn tr(zh: bool, cn: &'static str, en: &'static str) -> &'static str {
    if zh { cn } else { en }
}
impl ReadyAppState {
    pub(super) fn flow_plan_draft_blocks_run_and_output(&self) -> bool {
        self.platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .draft_blocks_run_and_output()
    }

    fn plan_action(&mut self, action: Action) -> bool {
        match self.platform_host.background_run_action(action) {
            Ok(_) => {
                self.flow_plan.notice = None;
                true
            }
            Err(error) => {
                self.flow_plan.notice = Some(error.to_string());
                false
            }
        }
    }
    pub(super) fn render_run_plan_page(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        use flow_diagnostics::RunDiagnosticSurface;
        if self.render_design_page(ui) {
            return;
        }
        let page = self
            .pr76_page_scroll("material-balance-page")
            .show(ui, |ui| {
                self.render_flow_plan(ui);
                self.render_sensible_failure_targets(ui, window);
                self.render_run_diagnostic_return_notice(ui, RunDiagnosticSurface::FlowPlan);
                ui.separator();
                ui.collapsing(
                    locale::tr(
                        self.locale,
                        "物料衡算（独立任务）",
                        "Material balance (independent task)",
                    ),
                    |ui| self.render_material_balance(ui),
                );
                self.render_run_diagnostic_return_notice(ui, RunDiagnosticSurface::MaterialBalance);
            });
        self.record_pr76_page_offset(page.state.offset.y);
    }

    pub(super) fn render_flow_plan(&mut self, ui: &mut egui::Ui) {
        // egui resolves backward tab focus on the next pass, even in an idle window.
        if ui.input(|input| input.key_pressed(egui::Key::Tab)) {
            ui.ctx().request_repaint();
        }
        let zh = self.locale == StudioShellLocale::ZhCn;
        ui.heading(tr(zh, "稳态运行计划", "Steady-state run plan"));
        if self.is_pr76_authoring() {
            self.render_pr76_guide(ui);
            self.render_pr76_results(ui);
            return;
        }
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let access = if self.read_only_project.is_some() {
            FlowEditAccess::ReadOnly
        } else {
            FlowEditAccess::Editable
        };
        let editable = access == FlowEditAccess::Editable;
        let current = workspace.flow_plan.current().clone();
        let expected = FlowPlanEditContext::capture(workspace);
        let mut draft = workspace
            .flow_plan
            .draft()
            .cloned()
            .unwrap_or_else(|| FlowPlanDraft::new(workspace, current.clone()));
        let original = draft.clone();
        let mut candidate = draft.candidate().clone();
        let applied_method = PlanMethod::of(&current);
        let applied_recycle =
            matches!(&current, FlowPlanConfiguration::Mixed(options) if options.recycle.is_some());
        let applied_serial = matches!(&current, FlowPlanConfiguration::Mixed(options) if options.serial_recycle().is_some());
        let saved_serial = workspace
            .flow_plan
            .saved_capabilities()
            .contains_key(rf_store::project_v4::MIXED_SERIAL_RECYCLE_CAPABILITY);
        let saved_recycle = workspace
            .flow_plan
            .saved_capabilities()
            .contains_key(rf_store::project_v4::MIXED_RECYCLE_CAPABILITY);
        let saved_composition = workspace
            .flow_plan
            .saved_capabilities()
            .get(rf_store::project_v4::EQUATION_ORIENTED_CAPABILITY)
            == Some(&rf_store::project_v4::PRODUCT_COMPOSITION_VERSION);
        let applied_composition = matches!(&current,
            FlowPlanConfiguration::EquationOriented(options) if options.requires_product_composition());
        ui.horizontal_wrapped(|ui| {
            let run = ui.add_enabled(
                editable && self.background_command_enabled("run_panel.run_manual"),
                egui::Button::new(tr(zh, "运行 F5", "Run F5")),
            );
            reveal_plan_focus(&run);
            if run.clicked() {
                self.dispatch_ui_command("run_panel.run_manual");
            }
            self.start_paused_button(ui);
            ui.label(format!(
                "{}: {}",
                tr(zh, "已应用", "Applied"),
                if applied_serial {
                    tr(
                        zh,
                        "混合分区 · 两区串联回流",
                        "Mixed partition · Two serial recycle regions",
                    )
                } else if applied_recycle {
                    tr(
                        zh,
                        "混合分区 · 单撕裂回流",
                        "Mixed partition · Single tear recycle",
                    )
                } else {
                    applied_method.label(zh)
                }
            ));
            ui.label(
                if self
                    .platform_host
                    .modeling_inputs()
                    .workspace
                    .flow_plan
                    .is_dirty()
                {
                    tr(zh, "尚未保存", "Unsaved")
                } else {
                    tr(zh, "与保存基线一致", "Matches saved baseline")
                },
            );
        });
        if editable && self.background_runs.is_some() && current == FlowPlanConfiguration::Acyclic {
            self.render_temperature_watch(ui);
        }
        self.render_feed_package_problem_entry(ui);
        if applied_recycle {
            ui.small(tr(
                zh,
                "仅显式运行。Active 下也须点击 Run 或按 F5。",
                "Manual run only, including in Active mode. Select Run or press F5.",
            ));
        }
        if saved_serial && !applied_serial {
            ui.small(tr(
                zh,
                "将当前计划另存到新路径以保留原串联回流工程。",
                "Save this plan to a new path to preserve the original serial recycle project.",
            ));
        } else if saved_recycle && !applied_recycle {
            ui.small(tr(
                zh,
                "使用另存为保存当前计划，保留原混合回流工程。",
                "Use Save As for this plan to keep the original mixed-recycle project.",
            ));
        } else if saved_composition && !applied_composition {
            ui.small(tr(
                zh,
                "使用另存为保存当前计划，保留原产品组成工程。",
                "Use Save As for this plan to keep the original product composition project.",
            ));
        }
        let mut method = PlanMethod::of(&candidate);
        let numeric_pending = draft.has_modified_numbers();
        ui.add_enabled_ui(editable && !numeric_pending, |ui| {
            let method_picker = egui::ComboBox::from_id_salt("flow-method")
                .selected_text(method.label(zh))
                .show_ui(ui, |ui| {
                    for choice in [
                        PlanMethod::Acyclic,
                        PlanMethod::Partitioned,
                        PlanMethod::Simultaneous,
                        PlanMethod::EquationOriented,
                        PlanMethod::Mixed,
                        PlanMethod::SinglePhase,
                        PlanMethod::SinglePhaseRecycle,
                    ] {
                        ui.selectable_value(&mut method, choice, choice.label(zh));
                    }
                });
            reveal_plan_focus(&method_picker.response);
        });
        if numeric_pending {
            if matches!(candidate, FlowPlanConfiguration::Partitioned(_)) {
                ui.small(tr(
                    zh,
                    "切换方法、初值或尺度规则，改绑或移除绑定前，请先应用或放弃数值草稿。",
                    "Apply or discard numeric drafts before changing the method, initial values policy or scale policy, or removing or replacing a binding.",
                ));
            } else {
                ui.small(tr(
                    zh,
                    "切换方法或尺度规则前，请先应用或放弃数值草稿。",
                    "Apply or discard numeric drafts before changing method or scale policy.",
                ));
            }
        }
        if method != PlanMethod::of(&candidate) {
            let mut next = method.default_configuration();
            if let Some(properties) = candidate.single_phase_properties() {
                match &mut next {
                    FlowPlanConfiguration::SinglePhase(options) => *options = properties.clone(),
                    FlowPlanConfiguration::SinglePhaseRecycle(options) => {
                        options.properties = properties.clone()
                    }
                    _ => {}
                }
            }
            candidate = next;
            draft.replace_candidate(candidate.clone());
        }
        let components: Vec<_> = self
            .platform_host
            .modeling_inputs()
            .workspace
            .document
            .flowsheet
            .components
            .keys()
            .cloned()
            .collect();
        let flow = &self
            .platform_host
            .modeling_inputs()
            .workspace
            .document
            .flowsheet;
        let bindings = tear_bindings::candidates(flow);
        let mut apply_requested = false;
        let sensible_tears: Vec<_> = bindings
            .iter()
            .filter(|tear| tear_bindings::is_splitter_return(flow, tear))
            .map(|tear| SinglePhaseTearBinding {
                stream_id: tear.stream_id.clone(),
                source: tear.source.clone(),
                sink: tear.sink.clone(),
            })
            .collect();
        let submitted_number = match &mut candidate {
            FlowPlanConfiguration::Partitioned(options) => {
                ui.add_enabled_ui(editable, |ui| {
                    self.render_partitioned_plan(ui, &mut draft, options, &components, &bindings)
                })
                .inner
            }
            FlowPlanConfiguration::EquationOriented(options) => {
                ui.add_enabled_ui(editable, |ui| {
                    self.render_equation_plan(ui, &mut draft, options)
                })
                .inner
            }
            _ => None,
        };
        if let FlowPlanConfiguration::Simultaneous(options) = &mut candidate {
            ui.add_enabled_ui(editable, |ui| {
                apply_requested |= self.render_simultaneous_plan(ui, &mut draft, options);
            });
        }
        if let FlowPlanConfiguration::Mixed(options) = &mut candidate {
            ui.add_enabled_ui(editable, |ui| {
                apply_requested |= self.render_mixed_plan(ui, &mut draft, options, &bindings);
            });
        }
        if candidate.project_model_method().is_some() {
            let thermal = self.single_phase_thermal_units();
            let (submit, clear) = ui
                .add_enabled_ui(editable, |ui| {
                    let (properties, recycle_submit) = match &mut candidate {
                        FlowPlanConfiguration::SinglePhase(options) => (options, false),
                        FlowPlanConfiguration::SinglePhaseRecycle(options) => {
                            let submit = self.render_single_phase_recycle_options(
                                ui,
                                &mut draft,
                                &mut options.recycle,
                                &components,
                                &sensible_tears,
                            );
                            (&mut options.properties, submit)
                        }
                        _ => unreachable!("project property plan"),
                    };
                    let (submit, clear) = self.render_single_phase_plan(
                        ui,
                        &mut draft,
                        properties,
                        &components,
                        &thermal,
                        current.project_model_method().is_some(),
                    );
                    (submit || recycle_submit, clear)
                })
                .inner;
            apply_requested |= submit;
            if let Some(unit) = clear {
                let expected =
                    FlowEditContext::capture(&self.platform_host.modeling_inputs().workspace);
                self.plan_action(Action::EditFlow {
                    access,
                    request: FlowActionRequest {
                        expected,
                        action: FlowAction::ClearHeaterCoolerOutletTemperature(unit),
                    },
                });
            }
        }
        draft.replace_candidate(candidate);
        let configuration = draft.configuration();
        let pending = draft.is_pending(&current);
        if draft != original {
            self.plan_action(Action::FlowPlanDraft {
                access,
                draft: Some(draft.clone()),
            });
        }
        if pending && self.flow_plan_draft_blocks_run_and_output() {
            ui.label(tr(zh, "先应用或放弃草稿，才可 Run / F5 或输出当前结果；保存仅写正式配置。", "Apply or discard the draft before Run / F5 or current output. Save writes only formal configuration."));
        } else if pending {
            ui.label(tr(zh,"草稿未应用；Run/F5 使用已应用计划。保存保留草稿，只写正式配置。","Draft is not applied. Run/F5 uses the applied plan. Save writes formal configuration and preserves drafts."));
        }
        if let Err(error) = &configuration {
            let message =
                partitioned::component_draft_hint(&draft, zh).unwrap_or_else(|| error.to_string());
            ui.colored_label(egui::Color32::DARK_RED, message);
        }
        let can_apply_configuration = editable && configuration.is_ok();
        ui.horizontal_wrapped(|ui| {
            let can_apply = can_apply_configuration && pending;
            let restore_focus = std::mem::take(&mut self.flow_plan.restore_apply_focus);
            let title = tr(zh, "应用计划", "Apply plan");
            let apply = if editable
                && !pending
                && (restore_focus || ui.memory(|m| m.has_focus(ui.next_auto_id())))
            {
                // Keep the just-used button in the tab sequence until focus moves on.
                let response = ui.add(
                    egui::Button::new(egui::RichText::new(title).weak())
                        .sense(egui::Sense::focusable_noninteractive()),
                );
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_disabled());
                response
            } else {
                ui.add_enabled(can_apply, egui::Button::new(title))
            };
            if restore_focus {
                apply.request_focus();
            }
            reveal_plan_focus(&apply);
            let rejected = if can_apply
                && (apply.clicked() || apply_requested || submitted_number.is_some())
            {
                let applied = self.plan_action(Action::ConfigureFlowPlan {
                    expected: draft.context().clone(),
                    access,
                    command: FlowPlanCommand::Apply(
                        configuration.clone().expect("enabled valid draft"),
                    ),
                });
                if applied && apply.clicked() && apply.has_focus() {
                    self.flow_plan.restore_apply_focus = true;
                }
                !applied
            } else {
                configuration.is_err()
            };
            if rejected && let Some(field) = submitted_number {
                ui.memory_mut(|memory| memory.request_focus(field));
                if let Some(response) = ui.ctx().read_response(field) {
                    // Enter can restore the same ID without a focus-change event.
                    response.scroll_to_me(None);
                }
            }
            for (title, command) in [
                (
                    tr(zh, "恢复已保存", "Restore saved"),
                    FlowPlanCommand::RestoreSaved,
                ),
                (tr(zh, "撤销计划", "Undo plan"), FlowPlanCommand::Undo),
                (tr(zh, "重做计划", "Redo plan"), FlowPlanCommand::Redo),
            ] {
                let allowed = editable
                    && match command {
                        FlowPlanCommand::Undo => self
                            .platform_host
                            .modeling_inputs()
                            .workspace
                            .flow_plan
                            .can_undo(),
                        FlowPlanCommand::Redo => self
                            .platform_host
                            .modeling_inputs()
                            .workspace
                            .flow_plan
                            .can_redo(),
                        _ => true,
                    };
                let button = ui.add_enabled(allowed, egui::Button::new(title));
                reveal_plan_focus(&button);
                if button.clicked() {
                    self.plan_action(Action::ConfigureFlowPlan {
                        expected: expected.clone(),
                        access,
                        command,
                    });
                }
            }
            let discard = ui.add_enabled(
                editable && pending,
                egui::Button::new(tr(zh, "放弃草稿", "Discard draft")),
            );
            reveal_plan_focus(&discard);
            if discard.clicked() {
                self.plan_action(Action::FlowPlanDraft {
                    access,
                    draft: None,
                });
            }
        });
        let workspace = &self.platform_host.modeling_inputs().workspace;
        readiness::render_applied_plan(
            ui,
            workspace,
            &mut self.flow_plan.applied_readiness,
            can_apply_configuration,
            zh,
        );
        self.render_exact_connection(ui, access);
        self.render_flow_results(ui);
        self.render_equation_adoption(ui.ctx());
        if let Some(message) = &self.flow_plan.notice {
            ui.label(message);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.screen = StudioShellScreen::Workbench;
        }
    }
}
fn reveal_plan_focus(response: &egui::Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

fn number(
    ui: &mut egui::Ui,
    draft: &mut FlowPlanDraft,
    field: FlowPlanNumericField,
    label: &str,
    value: f64,
    unit: MeasurementUnit,
    notice: &mut Option<String>,
) -> Option<egui::Id> {
    ui.push_id(&field, |ui| {
        ui.label(label);
        let input = draft.edit_number(field.clone(), value, unit).ok()?;
        let response = ui.add(
            egui::TextEdit::singleline(&mut input.raw)
                .id_salt("plan-number")
                .desired_width(ui.available_width().min(260.0)),
        );
        reveal_plan_focus(&response);
        let submitted = response.lost_focus()
            && ui.input(|i| {
                i.key_pressed(egui::Key::Enter)
                    && !i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))
            });
        let mut selected = input.unit;
        if let Some(quantity) = field.quantity() {
            let unit_picker = egui::ComboBox::from_id_salt("unit")
                .selected_text(selected.definition().symbol)
                .show_ui(ui, |ui| {
                    for unit in ALL_UNITS
                        .iter()
                        .filter(|u| from_canonical(1.0, quantity, **u).is_ok())
                    {
                        ui.selectable_value(&mut selected, *unit, unit.definition().symbol);
                    }
                });
            reveal_plan_focus(&unit_picker.response);
            if selected != draft.numbers()[&field].unit
                && let Err(error) = draft.change_input_unit(&field, selected)
            {
                *notice = Some(error.to_string());
            }
        }
        submitted.then_some(response.id)
    })
    .inner
}
