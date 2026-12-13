//! Fixed-T/P tear settings. Numeric drafts belong to the workspace.
use super::*;
use rf_types::{ComponentId, units::QuantityKind};
use rf_ui::{InputUnitOrigin, NumericParseError, NumericParseOutcome, parse_numeric_input};

// Only explain a rejected draft. FlowPlanDraft::configuration remains the
// authority for applying the plan, including all non-component errors.
pub(super) fn component_draft_hint(draft: &FlowPlanDraft, zh: bool) -> Option<String> {
    if !matches!(draft.candidate(), FlowPlanConfiguration::Partitioned(_)) {
        return None;
    }
    draft.numbers().iter().find_map(|(field, input)| {
        let (stream, component, label, allow_zero) = match field {
            FlowPlanNumericField::InitialComponent { stream, component } => {
                (stream, component, tr(zh, "初值", "Initial"), true)
            }
            FlowPlanNumericField::ResidualScale { stream, component } => {
                (stream, component, tr(zh, "尺度", "Scale"), false)
            }
            _ => return None,
        };
        let reason = match parse_numeric_input(
            &input.raw,
            QuantityKind::MolarFlow,
            input.unit,
            InputUnitOrigin::Explicit,
        ) {
            NumericParseOutcome::Value { si, .. } if si > 0.0 || (allow_zero && si == 0.0) => {
                return None;
            }
            NumericParseOutcome::Incomplete => tr(zh, "请补全数值", "Complete the number"),
            NumericParseOutcome::Invalid(NumericParseError::UnitConflict { .. }) => {
                tr(zh, "请使用所选单位", "Use the selected unit")
            }
            _ if allow_zero => tr(
                zh,
                "请输入大于或等于 0 的有限数",
                "Enter a finite value of 0 or more",
            ),
            _ => tr(
                zh,
                "请输入大于 0 的有限数",
                "Enter a finite value greater than 0",
            ),
        };
        Some(format!("{stream} · {label} {component} · {reason}"))
    })
}

fn unbound_streams<'a>(
    bindings: &'a [TearSpecification],
    tears: &[TearSpecification],
) -> impl Iterator<Item = &'a TearSpecification> {
    bindings.iter().filter(move |candidate| {
        !tears
            .iter()
            .any(|tear| tear.stream_id == candidate.stream_id)
    })
}

fn binding_choices<'a>(
    ui: &mut egui::Ui,
    choices: impl Iterator<Item = &'a TearSpecification>,
) -> Option<&'a TearSpecification> {
    // Render the full list even on selection. egui remembers this popup's height.
    let mut selected = None;
    for binding in choices {
        let label = format!(
            "{}: {}.{} → {}.{}",
            binding.stream_id,
            binding.source.unit_id,
            binding.source.port_name,
            binding.sink.unit_id,
            binding.sink.port_name
        );
        if ui.button(label).clicked() {
            selected = Some(binding);
        }
    }
    if selected.is_some() {
        // Keyboard and AccessKit activation do not click outside the popup.
        ui.memory_mut(|memory| memory.close_popup());
        ui.ctx().request_repaint();
    }
    selected
}

fn missing_stream_replacement<'a>(
    ui: &mut egui::Ui,
    tear: &TearSpecification,
    returns: impl Iterator<Item = &'a TearSpecification>,
    can_change: bool,
    zh: bool,
) -> Option<&'a TearSpecification> {
    let choices: Vec<_> = returns.collect();
    if choices.is_empty() {
        ui.label(tr(
            zh,
            "没有可改绑的回流流股。请检查连接和其他绑定，或移除此绑定。",
            "No return stream is available. Check connections and other bindings, or remove this binding.",
        ));
        return None;
    }
    ui.small(tr(
        zh,
        "改绑会保留初值和尺度。请核对新流股的源端口和汇端口。",
        "Rebinding keeps the initial values and scales. Check both ports of the new stream.",
    ));
    let picker = ui
        .add_enabled_ui(can_change, |ui| {
            egui::ComboBox::from_id_salt(("rebind-tear", &tear.stream_id, choices.len()))
                .selected_text(tr(zh, "改绑回流流股…", "Rebind return stream…"))
                .show_ui(ui, |ui| binding_choices(ui, choices.into_iter()))
        })
        .inner;
    reveal_plan_focus(&picker.response);
    picker.inner.flatten()
}

impl ReadyAppState {
    pub(super) fn render_partitioned_plan(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut FlowPlanDraft,
        options: &mut RecycleSolveOptions,
        components: &[ComponentId],
        bindings: &[TearSpecification],
    ) -> Option<egui::Id> {
        let zh = self.locale == StudioShellLocale::ZhCn;
        let mut submission = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            for (field, title, value, unit) in [
                (
                    FlowPlanNumericField::Temperature,
                    tr(zh, "温度", "Temperature"),
                    options.boundary.temperature_k,
                    MeasurementUnit::Kelvin,
                ),
                (
                    FlowPlanNumericField::Pressure,
                    tr(zh, "压力", "Pressure"),
                    options.boundary.pressure_pa,
                    MeasurementUnit::Pascal,
                ),
                (
                    FlowPlanNumericField::IterationBudget,
                    tr(zh, "迭代预算", "Iteration budget"),
                    options.max_iteration_evaluations as f64,
                    MeasurementUnit::One,
                ),
            ] {
                submission = number(
                    ui,
                    draft,
                    field,
                    title,
                    value,
                    unit,
                    &mut self.flow_plan.notice,
                )
                .or(submission);
            }
            ui.small(tr(
                zh,
                "独立最终复核另计 1 次；验收容差随方法固定。",
                "One independent final verification; method acceptance tolerances are fixed.",
            ));
        });
        // Replacing a binding or an explicit vector drops its fields from the draft.
        let can_change = !draft.has_modified_numbers();
        let mut remove = None;
        let mut replacement = None;
        for i in 0..options.tears.len() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let tear = &options.tears[i];
                ui.strong(format!("{} {}", tr(zh, "撕裂绑定", "Tear binding"), i + 1));
                let flow = &self.platform_host.document().flowsheet;
                if flow.streams.contains_key(&tear.stream_id) {
                    ui.label(format!(
                        "{} / {} → {} → {} / {}",
                        tear.source.unit_id,
                        tear.source.port_name,
                        tear.stream_id,
                        tear.sink.unit_id,
                        tear.sink.port_name
                    ));
                } else {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!(
                            "{}  {}",
                            tr(zh, "失效的流股 ID", "Missing stream ID"),
                            tear.stream_id
                        ),
                    );
                    ui.label(format!(
                        "{}  {}.{} → {}.{}",
                        tr(zh, "计划记录的端口", "Ports recorded in the plan"),
                        tear.source.unit_id,
                        tear.source.port_name,
                        tear.sink.unit_id,
                        tear.sink.port_name
                    ));
                    let returns = unbound_streams(bindings, &options.tears)
                        .filter(|candidate| tear_bindings::is_splitter_return(flow, candidate));
                    if let Some(binding) =
                        missing_stream_replacement(ui, tear, returns, can_change, zh)
                    {
                        replacement = Some((i, binding));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    for (label, unit) in [
                        (tr(zh, "定位源单元", "Locate source"), &tear.source.unit_id),
                        (tr(zh, "定位汇单元", "Locate sink"), &tear.sink.unit_id),
                    ] {
                        let exists = self
                            .platform_host
                            .document()
                            .flowsheet
                            .units
                            .contains_key(unit);
                        if ui.add_enabled(exists, egui::Button::new(label)).clicked() {
                            self.dispatch_ui_command(
                                radishflow_studio::inspector_target_command_id(
                                    &rf_ui::InspectorTarget::Unit(unit.clone()),
                                ),
                            );
                        }
                    }
                    if ui
                        .add_enabled(
                            can_change,
                            egui::Button::new(tr(zh, "移除此绑定", "Remove binding")),
                        )
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
                let tear = &mut options.tears[i];
                for (values, label, default) in [
                    (
                        &mut tear.initial_component_flows_mol_s,
                        tr(
                            zh,
                            "显式组分初值（否则零组分流量）",
                            "Explicit component initial values (otherwise zero)",
                        ),
                        0.0,
                    ),
                    (
                        &mut tear.component_scales_mol_s,
                        tr(
                            zh,
                            "显式逐组分尺度（否则本次新鲜总量）",
                            "Explicit component scales (otherwise evaluated fresh total)",
                        ),
                        1.0,
                    ),
                ] {
                    let mut explicit = values.is_some();
                    if ui
                        .add_enabled(can_change, egui::Checkbox::new(&mut explicit, label))
                        .changed()
                    {
                        *values = explicit
                            .then(|| components.iter().cloned().map(|c| (c, default)).collect());
                    }
                }
                for (initial, values) in [
                    (true, &tear.initial_component_flows_mol_s),
                    (false, &tear.component_scales_mol_s),
                ] {
                    let Some(values) = values else { continue };
                    for (component, value) in values {
                        let stream = tear.stream_id.clone();
                        let (field, label) = if initial {
                            (
                                FlowPlanNumericField::InitialComponent {
                                    stream,
                                    component: component.clone(),
                                },
                                tr(zh, "初值", "Initial"),
                            )
                        } else {
                            (
                                FlowPlanNumericField::ResidualScale {
                                    stream,
                                    component: component.clone(),
                                },
                                tr(zh, "尺度", "Scale"),
                            )
                        };
                        submission = number(
                            ui,
                            draft,
                            field,
                            &format!("{label} {component}"),
                            *value,
                            MeasurementUnit::MolePerSecond,
                            &mut self.flow_plan.notice,
                        )
                        .or(submission);
                    }
                }
            });
        }
        if let Some((i, binding)) = replacement {
            // Change only the selected identity and endpoints. Per-component SI values
            // and the order of all other bindings stay in the same draft.
            let tear = &mut options.tears[i];
            tear.stream_id = binding.stream_id.clone();
            tear.source = binding.source.clone();
            tear.sink = binding.sink.clone();
            self.flow_plan.restore_apply_focus = true;
        } else if let Some(i) = remove {
            options.tears.remove(i);
        }
        // egui reuses the popup height. Removing a binding can otherwise hide the
        // newly available last row below the previous popup's scroll boundary.
        let picker_id = ("add-tear", bindings.len(), options.tears.len());
        let picker = egui::ComboBox::from_id_salt(picker_id)
            .selected_text(tr(zh, "添加撕裂流股绑定…", "Add a tear stream binding…"))
            .show_ui(ui, |ui| {
                binding_choices(ui, unbound_streams(bindings, &options.tears))
            });
        if std::mem::take(&mut self.flow_plan.restore_tear_picker_focus) {
            picker.response.request_focus();
        }
        if let Some(binding) = picker.inner.flatten() {
            options.tears.push(binding.clone());
            self.flow_plan.restore_tear_picker_focus = true;
        }
        reveal_plan_focus(&picker.response);
        submission
    }
}
