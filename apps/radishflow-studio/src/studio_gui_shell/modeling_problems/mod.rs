use super::*;
use radishflow_studio::modeling_recommendations::ModelingRecommendationSession;
use radishflow_studio::modeling_specifications::*;
use rf_ui::variable_browser::{ObjectId, VariableField, VariableId};

mod presentation;
use presentation::*;

pub(super) fn variable_for_draft_key(
    key: &str,
    document: &rf_ui::DocumentId,
) -> Option<VariableId> {
    draft_target(key).and_then(|target| target.variable(document))
}

enum ProblemSelectionFocus {
    None,
    Restore,
    Widget(egui::Id),
}

pub(super) struct ModelingProblemsState {
    pub recommendations: ModelingRecommendationSession,
    pub recommendation_ui: super::modeling_recommendations::RecommendationUiState,
    pub(super) show_run_draft_notice: bool,
    selected: Option<SpecificationProblemKey>,
    destination: Option<SpecificationTarget>,
    pending_focus: Option<SpecificationTarget>,
    field_page: bool,
    embedded_fields: bool,
    runtime_details: bool,
    selection_focus: ProblemSelectionFocus,
}

impl ModelingProblemsState {
    pub fn new(document: &rf_ui::FlowsheetDocument) -> Self {
        Self {
            recommendations: ModelingRecommendationSession::new(document),
            recommendation_ui: Default::default(),
            show_run_draft_notice: false,
            selected: None,
            destination: None,
            pending_focus: None,
            field_page: false,
            embedded_fields: false,
            runtime_details: false,
            selection_focus: ProblemSelectionFocus::None,
        }
    }

    pub fn is_field_page(&self) -> bool {
        self.field_page
    }

    pub(super) fn runtime_details(&self) -> bool {
        self.runtime_details
    }

    pub(super) fn set_runtime_details(&mut self, enabled: bool) {
        self.runtime_details = enabled;
    }

    pub(super) fn show_destination(&mut self, target: SpecificationTarget) {
        self.pending_focus = Some(target.clone());
        self.destination = Some(target);
        self.field_page = true;
    }

    pub(super) fn is_destination(&self, target: &SpecificationTarget) -> bool {
        self.destination.as_ref() == Some(target)
    }

    pub(super) fn clear_destination(&mut self) {
        self.destination = None;
        self.pending_focus = None;
        self.field_page = false;
        self.embedded_fields = false;
    }

    pub fn select_problem(&mut self, key: Option<SpecificationProblemKey>) {
        self.selected = key;
        self.selection_focus = ProblemSelectionFocus::None;
    }

    fn track_selection_focus(&mut self, response: &egui::Response) {
        // Undo/redo can replace a row with its resolution notice and back.
        // Transfer focus only if it still belongs to the previous widget.
        let restore = match self.selection_focus {
            ProblemSelectionFocus::None => false,
            ProblemSelectionFocus::Restore => true,
            ProblemSelectionFocus::Widget(previous) => {
                previous != response.id && response.ctx.memory(|m| m.has_focus(previous))
            }
        };
        if restore {
            response.scroll_to_me(None);
            response.request_focus();
        }
        self.selection_focus = ProblemSelectionFocus::Widget(response.id);
    }

    pub fn checks(&self) -> &ModelingCheckSession {
        self.recommendations.checks()
    }

    pub fn replace_document(&mut self, document: &rf_ui::FlowsheetDocument) {
        self.recommendations.replace_document(document);
        self.recommendation_ui = Default::default();
        self.show_run_draft_notice = false;
        self.select_problem(None);
        self.clear_destination();
        self.runtime_details = false;
    }
}

impl ReadyAppState {
    pub(super) fn prepare_modeling_problem_field_layout(
        &mut self,
        problem_width: f32,
        body_height: f32,
    ) {
        self.modeling_problems.embedded_fields = self.bottom_drawer_tab
            == StudioShellBottomDrawerTab::Diagnostics
            && !self.modeling_problems.runtime_details
            && self.modeling_problems.field_page
            && problem_width < 700.0 * (body_height / 18.0).max(1.0);
    }

    pub(super) fn modeling_problem_fields_embedded(&self) -> bool {
        self.modeling_problems.embedded_fields
    }

    pub(super) fn modeling_problem_scroll_page(&self) -> &'static str {
        if self.bottom_drawer_tab != StudioShellBottomDrawerTab::Diagnostics {
            "standard"
        } else if self.modeling_problems.runtime_details {
            "run-diagnostics"
        } else if self.modeling_problems.field_page {
            "problem-field"
        } else {
            "problem-list"
        }
    }
    pub(super) fn refresh_modeling_problems(&mut self) {
        let inputs = self.platform_host.modeling_inputs();
        self.modeling_problems.recommendations.refresh(inputs);
        if self.modeling_problems.show_run_draft_notice
            && inputs.workspace.drafts.pending_count() == 0
        {
            self.modeling_problems.show_run_draft_notice = false;
        }
    }

    pub(super) fn open_modeling_problems(&mut self) {
        self.modeling_problems.field_page = false;
        self.modeling_problems.embedded_fields = false;
        self.modeling_problems.runtime_details = false;
        self.modeling_problems.selection_focus = ProblemSelectionFocus::Restore;
        self.screen = StudioShellScreen::Workbench;
        self.bottom_drawer_tab = StudioShellBottomDrawerTab::Diagnostics;
    }

    pub(super) fn render_modeling_problem_entry(&mut self, ui: &mut egui::Ui) {
        self.refresh_modeling_problems();
        let label = phase_label(self.locale, self.modeling_problems.checks());
        if ui.button(label).clicked() {
            self.open_modeling_problems();
        }
    }

    pub(super) fn render_feed_package_problem_entry(&mut self, ui: &mut egui::Ui) {
        let checks = self.modeling_problems.checks();
        if checks.phase() != &ModelingCheckPhase::Current {
            return;
        }
        let mut mismatches = checks.entries().iter().filter(|entry| {
            entry.state == SpecificationEntryState::Current
                && matches!(
                    entry.problem,
                    SpecificationProblem::FeedPackageCompositionMismatch { .. }
                )
        });
        if let Some(first) = mismatches.next() {
            let count = 1 + mismatches.count();
            let label = if self.locale == StudioShellLocale::ZhCn {
                format!("{count} 股进料的组成与物性包不一致，查看差异")
            } else {
                format!("Review feed compositions that differ from the package ({count})")
            };
            if ui.button(label).clicked() {
                self.modeling_problems
                    .select_problem(Some(first.key.clone()));
                self.open_modeling_problems();
            }
        }
    }

    pub(super) fn render_modeling_problem_return(&mut self, ui: &mut egui::Ui) {
        if !self.at_run_diagnostic_target()
            && !self.at_execution_trace_target()
            && self.modeling_problems.destination.is_some()
            && ui
                .button(tr(
                    self.locale,
                    "← 返回当前问题",
                    "← Return to current problems",
                ))
                .clicked()
        {
            self.open_modeling_problems();
        }
    }

    pub(super) fn locate_specification_target(&mut self, target: SpecificationTarget) -> bool {
        if !self.open_specification_target(&target) {
            return false;
        }
        self.modeling_problems.show_destination(target);
        true
    }

    fn open_specification_target(&mut self, target: &SpecificationTarget) -> bool {
        if !target.exists(self.platform_host.document()) {
            return false;
        }
        let inspector = match target {
            SpecificationTarget::Unit(id)
            | SpecificationTarget::Port(rf_types::DiagnosticPortTarget { unit_id: id, .. }) => {
                Some(rf_ui::InspectorTarget::Unit(id.clone()))
            }
            SpecificationTarget::Stream(id) | SpecificationTarget::Composition(id) => {
                Some(rf_ui::InspectorTarget::Stream(id.clone()))
            }
            SpecificationTarget::Field { object, .. } => Some(match object {
                ObjectId::Unit(id) => rf_ui::InspectorTarget::Unit(id.clone()),
                ObjectId::Stream(id) => rf_ui::InspectorTarget::Stream(id.clone()),
            }),
            _ => None,
        };
        if let Some(inspector) = inspector {
            let unit_field = matches!(
                target,
                SpecificationTarget::Field {
                    object: ObjectId::Unit(_),
                    ..
                }
            );
            self.screen = StudioShellScreen::Workbench;
            self.select_canvas_stream(&radishflow_studio::inspector_target_command_id(&inspector));
            self.right_sidebar_tab = if unit_field {
                StudioShellRightSidebarTab::ModuleSettings
            } else {
                StudioShellRightSidebarTab::Inspector
            };
            if let Some(view) = self.current_window_id().map(rf_ui::DisplayUnitViewId) {
                self.unit_settings.closed_inspectors.remove(&view);
            }
        } else {
            match target {
                SpecificationTarget::ProjectComponents => self.screen = StudioShellScreen::Property,
                SpecificationTarget::Palette => {
                    self.screen = StudioShellScreen::Workbench;
                    self.left_sidebar_tab = StudioShellLeftSidebarTab::Palette;
                }
                _ => unreachable!(),
            }
        }
        self.run_diagnostic_navigation = None;
        true
    }

    pub(super) fn apply_specification_field_focus(
        &mut self,
        response: &egui::Response,
        variable: &VariableId,
    ) -> bool {
        let matches = self.modeling_problems.pending_focus.as_ref().is_some_and(|target| {
            target.variable(&variable.document).as_ref() == Some(variable)
                || matches!((target, &variable.object, &variable.field), (SpecificationTarget::Composition(a), ObjectId::Stream(b), VariableField::MoleFraction(_)) if a == b)
        });
        if matches {
            response.scroll_to_me(Some(egui::Align::Center));
            response.request_focus();
            self.modeling_problems.pending_focus = None;
        }
        matches
    }

    pub(super) fn apply_specification_key_focus(&mut self, response: &egui::Response, key: &str) {
        if let Some(variable) = draft_target(key)
            .and_then(|target| target.variable(&self.platform_host.document().metadata.document_id))
        {
            self.apply_specification_field_focus(response, &variable);
        }
    }

    pub(super) fn render_specification_port(
        &mut self,
        ui: &mut egui::Ui,
        unit_id: &str,
        port: &str,
    ) {
        let selected = if self.at_run_diagnostic_target() {
            self.current_run_diagnostic_port(unit_id) == Some(port)
        } else {
            matches!(self.modeling_problems.destination.as_ref().or(self.modeling_problems.pending_focus.as_ref()), Some(SpecificationTarget::Port(target))
                if target.unit_id.as_str() == unit_id && target.port_name == port)
        };
        let response = ui.add(
            egui::Label::new(if selected {
                format!("→ {port}")
            } else {
                port.into()
            })
            .wrap()
            .sense(egui::Sense::focusable_noninteractive()),
        );
        if selected && self.modeling_problems.pending_focus.is_some() {
            response.scroll_to_me(Some(egui::Align::Center));
            response.request_focus();
            self.modeling_problems.pending_focus = None;
        }
    }

    pub(super) fn focus_specification_inspector(
        &mut self,
        response: &egui::Response,
        inspector: &rf_ui::InspectorTarget,
    ) {
        if self.modeling_problems.pending_focus.is_none() {
            return;
        }
        let target = match inspector {
            rf_ui::InspectorTarget::Unit(id) => SpecificationTarget::Unit(id.clone()),
            rf_ui::InspectorTarget::Stream(id) => SpecificationTarget::Stream(id.clone()),
        };
        self.focus_specification_section(response, target);
    }

    pub(super) fn focus_specification_section(
        &mut self,
        response: &egui::Response,
        target: SpecificationTarget,
    ) {
        if self.modeling_problems.pending_focus.as_ref() == Some(&target) {
            response.scroll_to_me(Some(egui::Align::Center));
            response.request_focus();
            self.modeling_problems.pending_focus = None;
        }
    }

    pub(super) fn render_modeling_problems(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        self.refresh_modeling_problems();
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.modeling_problems.runtime_details,
                false,
                tr(self.locale, "当前问题", "Current problems"),
            );
            ui.selectable_value(
                &mut self.modeling_problems.runtime_details,
                true,
                tr(self.locale, "运行诊断详情", "Run diagnostic details"),
            );
        });
        if self.modeling_problems.runtime_details {
            self.render_bottom_diagnostics(ui, window);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(phase_label(self.locale, self.modeling_problems.checks()));
            if ui
                .add_enabled(
                    !matches!(
                        self.modeling_problems.checks().phase(),
                        ModelingCheckPhase::Checking
                    ),
                    egui::Button::new(tr(self.locale, "重新检查", "Recheck")),
                )
                .clicked()
            {
                self.modeling_problems
                    .recommendations
                    .recheck(self.platform_host.modeling_inputs());
            }
            self.render_modeling_draft_access(ui);
        });
        if let ModelingCheckPhase::Failed(error) = self.modeling_problems.checks().phase() {
            ui.label(format!(
                "{}: {error:?}",
                tr(
                    self.locale,
                    "检查失败；上次依据已保留",
                    "Check failed; previous evidence retained"
                )
            ));
        }
        if self.modeling_problems.checks().current_count() == Some(0) {
            ui.label(tr(
                self.locale,
                "本批已执行的局部检查未发现问题。",
                "No problems found in the local checks performed.",
            ));
        }
        let narrow = ui.available_width()
            < 700.0 * (ui.text_style_height(&egui::TextStyle::Body) / 18.0).max(1.0);
        if narrow && self.modeling_problems.destination.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.modeling_problems.field_page,
                    false,
                    tr(self.locale, "当前问题", "Current problems"),
                );
                ui.selectable_value(
                    &mut self.modeling_problems.field_page,
                    true,
                    tr(self.locale, "对象字段", "Object fields"),
                );
            });
        }
        if narrow && self.modeling_problems.field_page {
            // Re-project after navigation, never render the previous object's fields.
            let current = self.platform_host.snapshot().window_model();
            match &self.modeling_problems.destination {
                Some(SpecificationTarget::Field {
                    object: ObjectId::Unit(_),
                    ..
                }) => self.render_runtime_module_settings_tab(ui, &current),
                Some(SpecificationTarget::ProjectComponents | SpecificationTarget::Palette) => {
                    ui.label(tr(
                        self.locale,
                        "目标已在对应工作区打开。",
                        "The target is open in its workspace.",
                    ));
                }
                Some(_) => self.render_runtime_inspector_tab(ui, &current),
                None => (),
            }
        } else if narrow {
            self.render_specification_rows(ui);
            ui.separator();
            self.render_selected_specification(ui);
        } else {
            ui.columns(2, |columns| {
                self.render_specification_rows(&mut columns[0]);
                self.render_selected_specification(&mut columns[1]);
            });
        }
        self.render_specification_coverage(ui);
        ui.small(tr(self.locale, "检查只读已提交输入。结构自由度 / 数值可解性未分析；结果与输出仍需当前求解。", "Checks read committed inputs. Structural DOF / numerical solvability are not analyzed; results and export require a current solve."));
    }

    fn render_specification_rows(&mut self, ui: &mut egui::Ui) {
        let entries = self.modeling_problems.checks().entries().to_vec();
        let identity = self.modeling_problems.checks().identity();
        egui::ScrollArea::vertical()
            .id_salt((
                "specification-list",
                identity.document_id.as_str(),
                identity.session.0,
            ))
            .max_height(220.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if let Some(key) = self.modeling_problems.selected.as_ref()
                    && !entries.iter().any(|entry| {
                        &entry.key == key && entry.state != SpecificationEntryState::TargetRemoved
                    })
                {
                    let label = if key
                        .targets
                        .iter()
                        .any(|target| !target.exists(self.platform_host.document()))
                    {
                        tr(
                            self.locale,
                            "原问题目标已移除。",
                            "The original problem target was removed.",
                        )
                    } else if self
                        .modeling_problems
                        .checks()
                        .current_report()
                        .is_some_and(|report| {
                            report.coverage.iter().any(|entry| {
                                entry.scope == key.scope
                                    && entry.coverage == SpecificationCoverage::Evaluated
                            })
                        })
                    {
                        tr(
                            self.locale,
                            "原问题已解决。",
                            "The original problem was resolved.",
                        )
                    } else {
                        tr(
                            self.locale,
                            "检查已更新，原条目不可用。",
                            "The check changed. The original entry is unavailable.",
                        )
                    };
                    let response = ui.add(
                        egui::Label::new(label)
                            .wrap()
                            .sense(egui::Sense::focusable_noninteractive()),
                    );
                    self.modeling_problems.track_selection_focus(&response);
                }
                for entry in entries {
                    let selected = self.modeling_problems.selected.as_ref() == Some(&entry.key);
                    let label = format!(
                        "! {}\n{}",
                        problem_title(self.locale, &entry.problem, self.platform_host.document()),
                        entry_currency(
                            self.locale,
                            &entry,
                            self.modeling_problems.checks().phase()
                        )
                    );
                    let response = ui
                        .push_id(format!("{:?}", entry.key), |ui| {
                            ui.add(egui::Button::new(label).selected(selected).wrap())
                        })
                        .inner;
                    let activated = response.clicked();
                    if activated {
                        self.modeling_problems.recommendation_ui.review = None;
                        self.modeling_problems.select_problem(Some(entry.key));
                        response.request_focus();
                    }
                    if selected || activated {
                        self.modeling_problems.track_selection_focus(&response);
                    }
                }
            });
    }

    fn render_selected_specification(&mut self, ui: &mut egui::Ui) {
        self.render_recommendation_notice(ui);
        if self.render_recommendation_review(ui) {
            return;
        }
        let entry = self
            .modeling_problems
            .checks()
            .entries()
            .iter()
            .chain(self.modeling_problems.checks().changes())
            .find(|entry| Some(&entry.key) == self.modeling_problems.selected.as_ref())
            .cloned();
        let Some(entry) = entry else {
            ui.label(tr(
                self.locale,
                "选择问题查看依据；显式定位才切换对象。",
                "Select a problem to read its evidence; Locate changes the object.",
            ));
            return;
        };
        ui.strong(problem_title(
            self.locale,
            &entry.problem,
            self.platform_host.document(),
        ));
        ui.label(entry_currency(
            self.locale,
            &entry,
            self.modeling_problems.checks().phase(),
        ));
        let presentation = self
            .platform_host
            .snapshot()
            .runtime
            .workspace_document
            .presentation;
        let mut units = presentation.display_units().clone();
        for &quantity in rf_types::units::ALL_QUANTITIES {
            units
                .set_unit(
                    quantity,
                    presentation.effective_unit(
                        self.current_window_id().map(rf_ui::DisplayUnitViewId),
                        quantity,
                    ),
                )
                .expect("validated presentation units");
        }
        let current_document = (entry.state == SpecificationEntryState::Current
            && self.modeling_problems.checks().current_report().is_some())
        .then(|| self.platform_host.document());
        ui.label(problem_evidence(
            self.locale,
            &entry.problem,
            &units,
            current_document,
        ));
        for target in entry.key.targets.clone() {
            let enabled = target.exists(self.platform_host.document())
                && entry.state != SpecificationEntryState::TargetRemoved;
            let label = if enabled {
                format!(
                    "{} {}",
                    tr(self.locale, "定位", "Locate"),
                    target_label(self.locale, &target, self.platform_host.document())
                )
            } else {
                tr(
                    self.locale,
                    "定位不可用：原目标已删除",
                    "Cannot locate: original target removed",
                )
                .into()
            };
            if ui
                .add_enabled(enabled, egui::Button::new(label).wrap())
                .clicked()
            {
                Self::consume_link_activation(ui);
                self.locate_specification_target(target);
            }
        }
        self.render_problem_recommendations(ui, &entry.key);
        ui.collapsing(
            tr(self.locale, "技术依据 / SI", "Technical evidence / SI"),
            |ui| {
                ui.label(format!(
                    "{} v{} · r{}",
                    entry.key.rule.id(),
                    entry.key.rule_version,
                    entry.observed_revision
                ));
                ui.label(format!("{:?}", entry.problem));
            },
        );
    }

    fn render_specification_coverage(&self, ui: &mut egui::Ui) {
        let Some(report) = self.modeling_problems.checks().report() else {
            return;
        };
        for item in &report.coverage {
            if matches!(
                item.coverage,
                SpecificationCoverage::Evaluated | SpecificationCoverage::NotAnalyzed
            ) {
                continue;
            }
            ui.label(coverage_label(self.locale, item));
        }
        let resolved = self
            .modeling_problems
            .checks()
            .changes()
            .iter()
            .filter(|e| e.state == SpecificationEntryState::Resolved)
            .count();
        let removed = self.modeling_problems.checks().changes().len() - resolved;
        if resolved + removed > 0 {
            ui.small(if self.locale == StudioShellLocale::ZhCn { format!("本次变化：同范围检查已解决 {resolved} 项；目标移除 {removed} 项。") } else { format!("This check: {resolved} resolved in evaluated scopes; {removed} targets removed.") });
        }
    }

    pub(super) fn render_run_draft_notice(&mut self, ui: &mut egui::Ui, has_current: bool) {
        if !self.modeling_problems.show_run_draft_notice {
            return;
        }
        let fields = &self.platform_host.modeling_inputs().workspace.drafts.fields;
        let keys = rf_ui::InputDiscardScope::All.pending_keys(fields);
        let hint = match keys.as_slice() {
            [] => return,
            [key] => draft_run_hint(self.locale, &fields[key]),
            _ => tr(
                self.locale,
                "请逐项应用或取消未提交的输入。",
                "Apply or revert each pending edit.",
            ),
        };
        // Other toolbar rows may have extended the panel past its visible width.
        let width = ui
            .available_rect_before_wrap()
            .intersect(ui.clip_rect())
            .width()
            .max(0.0);
        let row = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
        ui.allocate_ui_with_layout(egui::vec2(width, 0.0), row, |ui| {
            ui.strong(tr(self.locale, "本次未运行", "Run not started"));
            ui.add(egui::Label::new(hint).wrap());
            if let [key] = keys.as_slice() {
                self.render_draft_link(ui, key, tr(self.locale, "返回编辑", "Return to editing"));
            } else {
                self.render_draft_menu(ui, &keys);
            }
            if has_current {
                ui.add(
                    egui::Label::new(tr(
                        self.locale,
                        "当前结果仍对应已提交的输入。",
                        "Current results still reflect the committed inputs.",
                    ))
                    .wrap(),
                );
            }
        });
    }

    pub(super) fn render_modeling_draft_access(&mut self, ui: &mut egui::Ui) {
        let keys = rf_ui::InputDiscardScope::All
            .pending_keys(&self.platform_host.modeling_inputs().workspace.drafts.fields);
        self.render_draft_menu(ui, &keys);
    }

    fn render_draft_menu(&mut self, ui: &mut egui::Ui, keys: &[String]) {
        let specs = if self.is_pr76_authoring() {
            self.pr76_drafts().pending_count()
        } else {
            0
        };
        ui.menu_button(
            format!(
                "{} · {}",
                tr(self.locale, "草稿", "Drafts"),
                keys.len() + specs
            ),
            |ui| {
                ui.label(tr(
                    self.locale,
                    "草稿未参与检查；定位保留输入。",
                    "Drafts are not checked; navigation preserves edits.",
                ));
                if specs > 0 {
                    let units: Vec<_> = self.pr76_drafts().pending_units().cloned().collect();
                    for unit in units {
                        let label = format!(
                            "{} · {unit}",
                            tr(self.locale, "设备规格", "Unit specification")
                        );
                        if self.render_input_link(ui, Some(SpecificationTarget::Unit(unit)), &label)
                        {
                            ui.close_menu();
                        }
                    }
                }
                for (key, label) in keys.iter().zip(self.describe_affected_inputs(keys)) {
                    if self.render_draft_link(ui, key, &label) {
                        ui.close_menu();
                    }
                }
            },
        );
    }

    pub(super) fn focus_first_inspector_draft(&mut self) -> bool {
        let w = &self.platform_host.modeling_inputs().workspace;
        let target = rf_ui::InputDiscardScope::All
            .pending_keys(&w.drafts.fields)
            .iter()
            .filter_map(|key| draft_target(key))
            .find(|target| target.exists(&w.document));
        target.is_some_and(|target| self.focus_input_target(target))
    }

    fn render_draft_link(&mut self, ui: &mut egui::Ui, key: &str, label: &str) -> bool {
        self.render_input_link(ui, draft_target(key), label)
    }

    fn render_input_link(
        &mut self,
        ui: &mut egui::Ui,
        target: Option<SpecificationTarget>,
        label: &str,
    ) -> bool {
        let target = target.filter(|t| t.exists(self.platform_host.document()));
        let button = ui.add_enabled(target.is_some(), egui::Button::new(label).wrap());
        let button = button.on_hover_ui(|ui| {
            if let Some(target) = &target {
                ui.label(target_label(
                    self.locale,
                    target,
                    self.platform_host.document(),
                ));
            }
        });
        if button.clicked()
            && let Some(target) = target
            && self.focus_input_target(target)
        {
            Self::consume_link_activation(ui);
            return true;
        }
        false
    }

    /// A draft or authoring hint needs one focus transfer without a return
    /// link to the general problems list.
    pub(super) fn focus_input_target(&mut self, target: SpecificationTarget) -> bool {
        if !self.open_specification_target(&target) {
            return false;
        }
        if self.browser_expanded() {
            self.close_variable_browser();
        }
        self.pr76_specs.close_detail();
        self.modeling_problems.clear_destination();
        self.modeling_problems.pending_focus = Some(target);
        true
    }

    pub(super) fn consume_link_activation(ui: &mut egui::Ui) {
        // The input receiving focus must not also process the activation key.
        ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            input.consume_key(egui::Modifiers::NONE, egui::Key::Space);
        });
    }
}
