//! One editable task. Only user edits reach the shared model; conversions and
//! redraws must not round the canonical target or invalidate an accepted check.
use super::super::{StudioShellLocale, egui, locale::tr};
use radishflow_studio::design_specifications::{
    AddedScales, Capability, CheckedDesign, CompositionInput, DesignTask, Field, Settings, Strategy,
};
use rf_types::units::MeasurementUnit;
use rf_ui::{AppState, flow_plan::FlowPlanConfiguration};

mod diagnostics;
pub(super) use diagnostics::issue_text;
#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(super) struct Editor {
    target: String,
    unit: MeasurementUnit,
    lower: String,
    upper: String,
    iterations: String,
    parameter_scale: String,
    row_scale: String,
    focus: Option<Field>,
    reset_inputs: bool,
}

impl Editor {
    pub(super) fn new(task: &DesignTask) -> Self {
        let s = task.settings();
        let percent = MeasurementUnit::MolePercent;
        let (unit, target) = match &s.target {
            CompositionInput::Empty => (percent, String::new()),
            CompositionInput::Invalid { text, unit, .. } => (*unit, text.clone()),
            CompositionInput::MolPerMol(value) => match s.target.display(percent) {
                Ok(x) => (percent, x.to_string()),
                Err(_) => (MeasurementUnit::MolePerMole, value.to_string()),
            },
        };
        Self {
            target,
            unit,
            lower: s.release.lower.to_string(),
            upper: s.release.upper.to_string(),
            iterations: s.release.max_iterations.to_string(),
            parameter_scale: s
                .added_scales
                .map(|v| v.parameter.to_string())
                .unwrap_or_default(),
            row_scale: s
                .added_scales
                .map(|v| v.composition_row_mol_s.to_string())
                .unwrap_or_default(),
            focus: None,
            reset_inputs: true,
        }
    }

    pub(super) fn focus(&mut self, field: Field) {
        self.focus = Some(field);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        locale: StudioShellLocale,
        app: &AppState,
        task: &mut DesignTask,
        capabilities: Option<&[Capability; 4]>,
    ) -> bool {
        if self.reset_inputs {
            for name in [
                "target",
                "lower",
                "upper",
                "iterations",
                "parameter-scale",
                "row-scale",
            ] {
                reset_input(ui.ctx(), name);
            }
            self.reset_inputs = false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            ui.ctx().request_repaint();
        }
        let mut draft = task.settings().clone();
        let focus = if ui.is_enabled() {
            self.focus.take()
        } else {
            None
        };
        let changed = ui
            .scope(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let target_focus = matches!(
                    focus,
                    Some(
                        Field::TargetValue
                            | Field::Product
                            | Field::Component
                            | Field::ForwardResult
                    )
                );
                let mut edited = self.target_section(ui, locale, &mut draft, target_focus);
                ui.separator();
                edited |= self.release_section(ui, locale, app, &mut draft, focus);
                ui.separator();
                edited |= strategy_section(
                    ui,
                    locale,
                    &mut draft.strategy,
                    capabilities.filter(|_| !edited),
                    focus == Some(Field::Strategy),
                );
                edited
            })
            .inner;
        if changed && draft != *task.settings() {
            task.edit(|s| *s = draft);
            true
        } else {
            false
        }
    }

    fn target_section(
        &mut self,
        ui: &mut egui::Ui,
        locale: StudioShellLocale,
        draft: &mut Settings,
        focus: bool,
    ) -> bool {
        ui.strong(tr(
            locale,
            "目标 · 产品摩尔分率",
            "Target · product mole fraction",
        ));
        let p = &draft.product.producer;
        ui.label(format!(
            "{}.{} → {} · {}",
            p.unit,
            p.port.name(),
            p.stream,
            draft.product.component
        ));
        let mut unit = self.unit;
        let valid = draft.target == CompositionInput::Empty || draft.target.mol_mol().is_ok();
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(locale, "目标单位", "Target unit"));
            ui.add_enabled_ui(valid, |ui| {
                for choice in [MeasurementUnit::MolePercent, MeasurementUnit::MolePerMole] {
                    let response =
                        ui.selectable_value(&mut unit, choice, choice.definition().symbol);
                    reveal(&response, false);
                }
            });
        });
        if unit != self.unit {
            self.change_unit(&draft.target, unit);
            // Undo text from the previous unit must not be reinterpreted.
            reset_input(ui.ctx(), "target");
        }
        let title = format!(
            "{} / {}",
            tr(locale, "目标值", "Target value"),
            self.unit.definition().symbol
        );
        let edited = number(ui, "target", &title, &mut self.target, focus);
        if edited {
            draft.target = CompositionInput::parse(&self.target, self.unit);
        }
        if draft.target != CompositionInput::Empty && draft.target.mol_mol().is_err() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(
                    locale,
                    "请先修正当前单位下的目标值，再换单位。",
                    "Correct the target before switching units.",
                ),
            );
        } else {
            let other = match self.unit {
                MeasurementUnit::MolePercent => MeasurementUnit::MolePerMole,
                _ => MeasurementUnit::MolePercent,
            };
            if let Ok(value) = draft.target.display(other) {
                ui.small(format!("= {value} {}", other.definition().symbol));
            }
        }
        let tolerance = rf_solver::equation_oriented::COMPOSITION_TOLERANCE_MOL_MOL;
        ui.small(format!(
            "{}  {tolerance:e} mol/mol",
            tr(locale, "验收容差", "Acceptance tolerance")
        ));
        edited
    }

    fn change_unit(&mut self, target: &CompositionInput, unit: MeasurementUnit) {
        if *target == CompositionInput::Empty {
            self.target.clear();
        } else if let Ok(value) = target.display(unit) {
            self.target = value.to_string();
        } else {
            return;
        }
        self.unit = unit;
    }

    fn release_section(
        &mut self,
        ui: &mut egui::Ui,
        locale: StudioShellLocale,
        app: &AppState,
        draft: &mut Settings,
        focus: Option<Field>,
    ) -> bool {
        let workspace = &app.workspace;
        let plan = workspace.flow_plan.current();
        let forward = matches!(plan, FlowPlanConfiguration::Simultaneous(_))
            || matches!(plan, FlowPlanConfiguration::EquationOriented(o) if o.released.is_none() && o.target.is_none());
        let release = &mut draft.release;
        ui.strong(tr(
            locale,
            "试算可调量 · A 出口比例",
            "Adjustable input · outlet A fraction",
        ));
        let mut edited = false;
        let adjustable = forward
            && ["splitter-1", "splitter-2"].iter().all(|id| {
                workspace
                    .document
                    .flowsheet
                    .units
                    .contains_key(&(*id).into())
            });
        if adjustable {
            ui.horizontal_wrapped(|ui| {
                for (id, label) in [
                    ("splitter-1", "α · splitter-1"),
                    ("splitter-2", "β · splitter-2"),
                ] {
                    let response = ui.radio_value(&mut release.binding.unit, id.into(), label);
                    reveal(
                        &response,
                        focus == Some(Field::Release) && release.binding.unit.as_str() == id,
                    );
                    edited |= response.changed();
                }
            });
        }
        ui.label(format!("{}.outlet_a_split_fraction", release.binding.unit));
        let original = |id: &str| {
            workspace
                .document
                .flowsheet
                .units
                .get(&id.into())
                .and_then(|u| u.parameters.outlet_a_split_fraction)
                .map(|x| x.to_string())
                .unwrap_or_else(|| "—".into())
        };
        let current = original(release.binding.unit.as_str());
        let held = match release.binding.unit.as_str() {
            "splitter-1" => format!("β = {}", original("splitter-2")),
            "splitter-2" => format!("α = {}", original("splitter-1")),
            _ => "—".into(),
        };
        ui.label(format!(
            "{} {current}   ·   {} {held}",
            tr(locale, "原值", "Stored"),
            tr(locale, "保持", "Fixed")
        ));
        let boundary = match plan {
            FlowPlanConfiguration::Simultaneous(o) => Some(o.boundary),
            FlowPlanConfiguration::EquationOriented(o) => Some(o.boundary),
            _ => None,
        };
        if let Some(b) = boundary {
            ui.small(format!(
                "{}  {} K  ·  {} Pa",
                tr(locale, "固定温压", "Fixed T/P"),
                b.temperature_k,
                b.pressure_pa
            ));
        }
        ui.columns(3, |cols| {
            if number(
                &mut cols[0],
                "lower",
                tr(locale, "下限", "Lower"),
                &mut self.lower,
                focus == Some(Field::Lower) || (!adjustable && focus == Some(Field::Release)),
            ) {
                release.lower = decimal(&self.lower);
                edited = true;
            }
            if number(
                &mut cols[1],
                "upper",
                tr(locale, "上限", "Upper"),
                &mut self.upper,
                focus == Some(Field::Upper),
            ) {
                release.upper = decimal(&self.upper);
                edited = true;
            }
            if number(
                &mut cols[2],
                "iterations",
                tr(locale, "迭代上限", "Iterations"),
                &mut self.iterations,
                focus == Some(Field::Iterations),
            ) {
                // Zero is rejected by the shared preflight, including for partial text.
                release.max_iterations = self.iterations.trim().parse().unwrap_or(0);
                edited = true;
            }
        });
        ui.small(tr(
            locale,
            "比例 0–1 · 从区间端点开始，最多 128 次。",
            "Fraction 0–1 · starts at both bounds, up to 128 iterations.",
        ));
        if forward
            && matches!(plan, FlowPlanConfiguration::EquationOriented(o) if o.scales.is_some())
        {
            ui.strong(tr(locale, "补充 EO 显式尺度", "Additional EO scales"));
            let row_focus = positive(&self.parameter_scale) && !positive(&self.row_scale);
            let scales_edited = ui.columns(2, |cols| {
                let parameter = number(
                    &mut cols[0],
                    "parameter-scale",
                    tr(locale, "参数列", "Parameter column"),
                    &mut self.parameter_scale,
                    focus == Some(Field::Scales) && !row_focus,
                );
                let row = number(
                    &mut cols[1],
                    "row-scale",
                    tr(locale, "组成行 / mol/s", "Composition row / mol/s"),
                    &mut self.row_scale,
                    focus == Some(Field::Scales) && row_focus,
                );
                parameter || row
            });
            if scales_edited {
                draft.added_scales = Some(AddedScales {
                    parameter: decimal(&self.parameter_scale),
                    composition_row_mol_s: decimal(&self.row_scale),
                });
                edited = true;
            }
        }
        edited
    }
}

// Never retain a previously accepted value when the new text is incomplete.
fn decimal(text: &str) -> f64 {
    text.trim().parse().unwrap_or(f64::NAN)
}

fn positive(text: &str) -> bool {
    let x = decimal(text);
    x.is_finite() && x > 0.0
}

fn number(ui: &mut egui::Ui, name: &str, label: &str, text: &mut String, focus: bool) -> bool {
    let caption = ui.label(label);
    let response = ui
        .add(
            egui::TextEdit::singleline(text)
                .id(input_id(name))
                .desired_width(ui.available_width().min(280.0)),
        )
        .labelled_by(caption.id);
    reveal(&response, focus);
    response.changed()
}

fn input_id(name: &str) -> egui::Id {
    egui::Id::new(("design-spec", name))
}

fn reset_input(ctx: &egui::Context, name: &str) {
    egui::text_edit::TextEditState::default().store(ctx, input_id(name));
}

fn reveal(response: &egui::Response, request: bool) {
    if request {
        response.request_focus();
        response.scroll_to_me(Some(egui::Align::Center));
    } else if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

fn strategy_section(
    ui: &mut egui::Ui,
    locale: StudioShellLocale,
    selected: &mut Strategy,
    capabilities: Option<&[Capability; 4]>,
    focus: bool,
) -> bool {
    ui.strong(tr(locale, "求解策略", "Solution strategy"));
    let before = *selected;
    for (index, strategy) in Strategy::ALL.into_iter().enumerate() {
        let label = match strategy {
            Strategy::EquationOriented => tr(locale, "联立方程 (EO)", "Equation-oriented (EO)"),
            Strategy::SequentialModular => tr(locale, "序贯模块", "Sequential modular"),
            Strategy::SimultaneousModular => tr(locale, "联立模块", "Simultaneous modular"),
            Strategy::Mixed => tr(locale, "混合分区", "Mixed partition"),
        };
        let capability = capabilities.map(|all| &all[index]);
        let status = match capability {
            None => tr(locale, "待检查", "Unchecked"),
            Some(Capability::Available) => tr(locale, "可用", "Available"),
            Some(Capability::MissingRequirements(_)) => tr(locale, "缺少条件", "Needs input"),
            Some(Capability::Unsupported(_)) => tr(locale, "不支持", "Unsupported"),
        };
        let response = ui.radio_value(selected, strategy, format!("{label}  ·  {status}"));
        reveal(&response, focus && *selected == strategy);
        if *selected == strategy
            && let Some(Capability::Unsupported(issue) | Capability::MissingRequirements(issue)) =
                capability
        {
            ui.colored_label(ui.visuals().warn_fg_color, issue_text(locale, issue));
        }
    }
    *selected != before
}

pub(super) fn ready(ui: &mut egui::Ui, locale: StudioShellLocale, checked: &CheckedDesign) {
    let (variables, equations) = checked.dimensions();
    ui.label(format!(
        "{} · {variables} {} / {equations} {}",
        tr(locale, "EO 已就绪", "EO ready"),
        tr(locale, "个变量", "variables"),
        tr(locale, "条方程", "equations")
    ));
    ui.small(format!(
        "{}  {} mol/s",
        tr(locale, "新鲜进料合计", "Total fresh feed"),
        checked.fresh_total_mol_s()
    ));
    ui.small(checked.expected_backend());
}
