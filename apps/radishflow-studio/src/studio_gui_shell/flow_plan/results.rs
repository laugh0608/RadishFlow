use super::*;
use crate::studio_gui_shell::recycle_material::{MaterialTotal, fresh_feed_streams};
use rf_solver::single_phase_recycle::{SinglePhaseRecycleResult, single_phase_enthalpy_flow_w};
use rf_types::units::{DisplayUnitSet, QuantityKind};
use rf_ui::result_query::FlowResultView;
impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn render_sensible_failure_targets(
        &mut self,
        ui: &mut egui::Ui,
        window: &StudioGuiWindowModel,
    ) {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        if workspace.single_phase_recycle_failure_evidence().is_none()
            || !window
                .runtime
                .result_review
                .guard
                .as_ref()
                .is_some_and(|guard| guard.is_current_failure(workspace))
        {
            return;
        }
        let Some(detail) = window
            .runtime
            .latest_failure
            .as_ref()
            .and_then(|f| f.diagnostic_detail.as_ref())
        else {
            return;
        };
        if detail.related_units.is_empty()
            && detail.related_streams.is_empty()
            && detail.related_ports.is_empty()
        {
            return;
        }
        let zh = self.locale == StudioShellLocale::ZhCn;
        let surface = flow_diagnostics::RunDiagnosticSurface::FlowPlan;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(zh, "在流程图中定位", "Locate on flowsheet"));
            for (kind, targets) in [
                (tr(zh, "单元", "Unit"), &detail.related_units),
                (tr(zh, "流股", "Stream"), &detail.related_streams),
            ] {
                for target in targets {
                    let label = format!("{kind} {}", target.target_id);
                    let button = self.render_named_run_diagnostic_action(
                        ui,
                        &target.action,
                        &label,
                        surface,
                        None,
                    );
                    reveal_plan_focus(&button);
                }
            }
            for target in &detail.related_ports {
                let port = rf_types::DiagnosticPortTarget::new(
                    target.unit_id.as_str(),
                    target.port_name.clone(),
                );
                let label = format!(
                    "{} {}.{}",
                    tr(zh, "端口", "Port"),
                    port.unit_id,
                    port.port_name
                );
                let button = self.render_named_run_diagnostic_action(
                    ui,
                    &target.unit_action,
                    &label,
                    surface,
                    Some(port),
                );
                reveal_plan_focus(&button);
            }
        });
    }

    pub(super) fn render_flow_results(&mut self, ui: &mut egui::Ui) {
        let zh = self.locale == StudioShellLocale::ZhCn;
        let workspace = &self.platform_host.modeling_inputs().workspace;
        ui.separator();
        ui.heading(tr(zh, "流程结果", "Flow results"));
        let mut recycle_action = None;
        let units = workspace.project_presentation.display_units();
        let unit = units.unit_for(QuantityKind::MolarFlow);
        let mut adopt = false;
        let mut locate = None;
        match workspace.flow_result() {
            FlowResultView::Current { snapshot, origin } => {
                if !matches!(snapshot, rf_ui::FlowResultRecord::Partitioned(_)) {
                    ui.strong("Current");
                }
                if let Some(snapshot) = snapshot.acyclic().filter(|s| !s.energy_balances.is_empty())
                {
                    ui.strong(tr(zh, "能量衡算", "Energy balance"));
                    for (id, balance) in &snapshot.energy_balances {
                        ui.label(format!(
                            "{id} · {} {:+.6} W",
                            tr(zh, "热负荷", "Heat duty"),
                            balance.heat_duty_w
                        ));
                        for output in snapshot
                            .steps
                            .iter()
                            .filter(|step| &step.unit_id == id)
                            .flat_map(|step| &step.streams)
                        {
                            ui.label(format!(
                                "{} {:.6} K",
                                tr(zh, "出口温度", "Outlet temperature"),
                                output.temperature_k
                            ));
                        }
                        ui.label(format!(
                            "Ḣin {:.6} W · Ḣout {:.6} W",
                            balance.inlet_enthalpy_flow_w, balance.outlet_enthalpy_flow_w
                        ));
                        ui.label(format!(
                            "{} {:.6e} W · {} {:.6e}",
                            tr(zh, "能量残差", "Energy residual"),
                            balance.residual_w,
                            tr(zh, "缩放残差", "Scaled residual"),
                            balance.scaled_residual
                        ));
                    }
                }
                if let rf_ui::FlowResultRecord::Partitioned(part) = snapshot {
                    let source = self.recycle_source_text(origin, zh);
                    ui.strong(format!(
                        "Current · {} {}",
                        part.result.streams.len(),
                        tr(zh, "股正式结果已发布", "formal stream results published")
                    ));
                    ui.label(source);
                    recycle_action = partitioned_results::Panel::new(
                        workspace,
                        &mut self.flow_plan.recycle,
                        unit,
                        zh,
                    )
                    .current(ui, &part.result);
                }
                if let rf_ui::FlowResultRecord::Mixed(s) = snapshot {
                    locate = self.render_mixed_current(ui, &s.result, origin);
                }
                if let rf_ui::FlowResultRecord::SinglePhaseRecycle(s) = snapshot
                    && let Some(stream) = render_single_phase_recycle(
                        ui,
                        &s.result,
                        &workspace.document.flowsheet,
                        units,
                        zh,
                    )
                {
                    self.screen = StudioShellScreen::Workbench;
                    self.right_sidebar_tab = StudioShellRightSidebarTab::Inspector;
                    self.variable_browser.open = false;
                    self.select_canvas_stream(&radishflow_studio::inspector_target_command_id(
                        &rf_ui::InspectorTarget::Stream(stream),
                    ));
                    if let Some(view) = self.current_window_id().map(rf_ui::DisplayUnitViewId) {
                        self.unit_settings.closed_inspectors.remove(&view);
                    }
                    return;
                }
                if let rf_ui::FlowResultRecord::EquationOriented(s) = snapshot {
                    adopt = self.render_equation_current(ui, &s.result);
                }
                if let rf_ui::FlowResultRecord::Simultaneous(s) = snapshot {
                    self.render_modular_current(ui, &s.result);
                }
                ui.collapsing(tr(zh, "执行依据", "Execution evidence"), |ui| {
                    for (key, value) in radishflow_studio::flow_origin_lines(Some(origin)) {
                        ui.label(format!("{key}: {value}"));
                    }
                });
            }
            FlowResultView::Stale { .. } => {
                ui.label(tr(
                    zh,
                    "Stale · 输入或计划已改变；重新运行后查看数值。",
                    "Stale · input or plan changed; rerun to read values.",
                ));
            }
            FlowResultView::Missing { .. } => {
                ui.label(tr(
                    zh,
                    "Missing · 尚无本次会话的合格结果。",
                    "Missing · no qualified result in this session.",
                ));
            }
            FlowResultView::Failed { diagnostic, origin } => {
                if workspace.partitioned_failure_evidence().is_none() {
                    ui.label(format!("Failed · {}", diagnostic.primary_message));
                }
                if let Some(failure) = workspace.single_phase_recycle_failure_evidence() {
                    single_phase_recycle_failure(ui, failure, zh);
                }
                if let Some(failure) = workspace.mixed_failure_evidence() {
                    ui.strong(tr(
                        zh,
                        "仅失败诊断；没有发布部分结果。",
                        "Failure diagnostics only; no partial results published.",
                    ));
                    ui.label(super::mixed_results::progress_text(&failure.progress, zh));
                    if let Some(code) = failure.error.context().diagnostic_code() {
                        ui.label(code);
                    }
                    let unit = workspace
                        .project_presentation
                        .display_units()
                        .unit_for(rf_types::units::QuantityKind::MolarFlow);
                    locate = super::mixed_results::render_serial_regions(
                        ui,
                        &failure.serial_recycles,
                        unit,
                        zh,
                    );
                    if let Some(report) = &failure.recycle {
                        if super::mixed_results::render_recycle_report(ui, report, unit, zh, false)
                        {
                            locate = Some(report.tear.stream_id.clone());
                        }
                    } else {
                        for id in failure.error.context().related_stream_ids() {
                            let button = ui.add_enabled(
                                workspace.document.flowsheet.streams.contains_key(id),
                                egui::Button::new(format!("{} {id}", tr(zh, "定位", "Locate"))),
                            );
                            reveal_plan_focus(&button);
                            if button.clicked() {
                                locate = Some(id.clone());
                            }
                        }
                    }
                    for line in radishflow_studio::mixed_evidence::failure_lines(
                        failure,
                        workspace.project_presentation.display_units(),
                    )
                    .lines
                    {
                        ui.label(line);
                    }
                }
                if let Some(failure) = workspace.equation_failure_evidence() {
                    ui.strong(tr(
                        zh,
                        "仅失败诊断；没有发布部分结果。",
                        "Failure diagnostics only; no partial results published.",
                    ));
                    ui.label(super::equation_results::progress_text(
                        &failure.progress,
                        zh,
                    ));
                    for line in radishflow_studio::equation_evidence::failure_lines(
                        failure,
                        workspace.project_presentation.display_units(),
                    )
                    .lines
                    {
                        ui.label(line);
                    }
                }
                if let Some(failure) = workspace.simultaneous_failure_evidence() {
                    ui.strong(tr(
                        zh,
                        "仅失败诊断；没有发布部分结果。",
                        "Failure diagnostics only; no partial results published.",
                    ));
                    ui.label(super::modular_results::progress_text(&failure.progress, zh));
                    for line in radishflow_studio::modular_evidence::failure_lines(
                        failure,
                        workspace.project_presentation.display_units(),
                    )
                    .lines
                    {
                        ui.label(line);
                    }
                }
                if let Some(failure) = workspace.partitioned_failure_evidence() {
                    let source = self.recycle_source_text(origin, zh);
                    partitioned_results::failure_summary(
                        ui,
                        workspace,
                        failure,
                        &diagnostic.primary_message,
                        zh,
                    );
                    ui.label(source);
                    recycle_action = partitioned_results::Panel::new(
                        workspace,
                        &mut self.flow_plan.recycle,
                        unit,
                        zh,
                    )
                    .failed(ui, failure, &mut locate);
                }
            }
        }
        if let Some((stream, action)) = recycle_action {
            self.open_recycle_stream(stream, action);
        }
        if let Some(stream) = locate {
            self.dispatch_ui_command(radishflow_studio::inspector_target_command_id(
                &rf_ui::InspectorTarget::Stream(stream),
            ));
        }
        if adopt {
            let access = if self.read_only_project.is_some() {
                FlowEditAccess::ReadOnly
            } else {
                FlowEditAccess::Editable
            };
            match radishflow_studio::equation_actions::preview_equation_adoption(
                self.platform_host.modeling_inputs(),
                access,
                self.background_busy(),
            ) {
                Ok(p) => {
                    self.flow_plan.adoption = Some(p);
                    self.flow_plan.adoption_focus_first = true;
                }
                Err(e) => self.flow_plan.notice = Some(e.to_string()),
            }
        }
    }
}

fn single_phase_recycle_failure(
    ui: &mut egui::Ui,
    failure: &rf_solver::single_phase_recycle::SinglePhaseRecycleFailure,
    zh: bool,
) {
    ui.strong(tr(zh, "显热回流失败诊断", "Sensible recycle failure"));
    ui.label(format!(
        "{} · {}",
        tr(zh, "失败阶段", "Failure stage"),
        super::partitioned_residuals::stage_text(&failure.stage, zh)
    ));
    let Some(evaluation) = &failure.last_evaluation else {
        ui.label(tr(
            zh,
            "尚无已完成的撕裂评价",
            "No completed tear evaluation",
        ));
        return;
    };
    let residual = &evaluation.residual;
    ui.label(format!(
        "{} · {} · {} {}",
        tr(zh, "最后完成的撕裂评价", "Last completed tear evaluation"),
        evaluation.returned.id,
        super::partitioned_residuals::phase(residual.material.phase, zh),
        residual.material.evaluation
    ));
    let scaled = tr(zh, "缩放残差", "Scaled residual");
    ui.label(format!(
        "{} {:.6e} mol/s · {scaled} {:.6e}",
        tr(zh, "最大组分残差", "Maximum component residual"),
        residual.material.max_absolute_mol_s,
        residual.material.max_scaled
    ));
    ui.label(format!(
        "{} {:+.6e} W · {scaled} {:+.6e}",
        tr(zh, "撕裂焓流残差", "Tear enthalpy-flow residual"),
        residual.enthalpy_flow_residual_w,
        residual.scaled_enthalpy_flow_residual
    ));
}

fn render_single_phase_recycle(
    ui: &mut egui::Ui,
    result: &SinglePhaseRecycleResult,
    graph: &rf_model::Flowsheet,
    units: &DisplayUnitSet,
    zh: bool,
) -> Option<StreamId> {
    let verification = &result.verification;
    let tear = &result.tear;
    ui.strong(tr(
        zh,
        "单相显热回流复核",
        "Single-vapor recycle verification",
    ));
    sensible_tear::binding(ui, tear);
    let locate = ui.button(tr(
        zh,
        "在流程图中查看撕裂流股",
        "Inspect tear stream on flowsheet",
    ));
    reveal_plan_focus(&locate);
    render_sensible_material_boundary(ui, result, graph, units, zh);
    sensible_unit_balance::render(
        ui,
        result,
        graph,
        units.unit_for(QuantityKind::MolarFlow),
        zh,
    );
    sensible_energy::render(ui, result, zh);
    sensible_tear::closure_residuals(
        ui,
        verification,
        units.unit_for(QuantityKind::MolarFlow),
        zh,
    );
    ui.collapsing(
        tr(zh, "撕裂试值与返回值", "Assumed and returned tear states"),
        |ui| {
            state(
                ui,
                tr(zh, "假设入口", "Assumed inlet"),
                &verification.assumed,
            );
            state(
                ui,
                tr(zh, "返回出口", "Returned outlet"),
                &verification.returned,
            );
            for (id, residual) in &verification.component_residuals_mol_s {
                ui.label(format!("{id} · {residual:.6e} mol/s"));
            }
        },
    );
    ui.collapsing(tr(zh, "残差轨迹", "Residual trace"), |ui| {
        for sample in &result.trace {
            ui.label(format!(
                "{:?} {} · {:.6e} mol/s · {:.6e} W",
                sample.material.phase,
                sample.material.evaluation,
                sample.material.max_absolute_mol_s,
                sample.enthalpy_flow_residual_w
            ));
        }
    });
    locate.clicked().then(|| tear.stream_id.clone())
}

fn render_sensible_material_boundary(
    ui: &mut egui::Ui,
    result: &SinglePhaseRecycleResult,
    graph: &rf_model::Flowsheet,
    units: &DisplayUnitSet,
    zh: bool,
) {
    ui.strong(tr(zh, "全流程物料收支", "Flowsheet material balance"));
    let unit = units.unit_for(QuantityKind::MolarFlow);
    let flow = |value| partitioned_residuals::flow(value, unit);
    let delta = |value| {
        rf_ui::format_quantity_delta(value, QuantityKind::MolarFlow, unit)
            .unwrap_or_else(|error| error.to_string())
    };
    let stream_row = |ui: &mut egui::Ui, role: &str, stream: &rf_model::MaterialStreamState| {
        let temperature = rf_ui::format_quantity(
            stream.temperature_k,
            QuantityKind::AbsoluteTemperature,
            units.unit_for(QuantityKind::AbsoluteTemperature),
        )
        .unwrap_or_else(|e| e.to_string());
        let enthalpy = single_phase_enthalpy_flow_w(stream)
            .map(|w| format!("{} W", partitioned_residuals::number(w)))
            .unwrap_or_else(|e| e.to_string());
        ui.label(format!(
            "{role} · {} · {} · {temperature} · {enthalpy}",
            stream.id,
            flow(stream.total_molar_flow_mol_s)
        ));
    };
    let mut fresh = 0.0;
    for stream in fresh_feed_streams(result) {
        stream_row(ui, tr(zh, "新鲜进料", "Fresh feed"), stream);
        fresh += stream.total_molar_flow_mol_s;
    }
    // Assembly requires the other outlet of the tear's Splitter to be the terminal product.
    let product = result
        .final_units
        .iter()
        .find(|step| step.unit_id == result.tear.source.unit_id)
        .and_then(|step| {
            step.produced_streams
                .iter()
                .find(|s| s.id != result.tear.stream_id)
        });
    if let Some(product) = product {
        stream_row(ui, tr(zh, "外送产品", "External product"), product);
        let product_minus_feed = tr(zh, "产品减进料", "Product minus feed");
        ui.label(format!(
            "{} {} · {} {}",
            tr(zh, "新鲜进料合计", "Total fresh feed"),
            flow(fresh),
            product_minus_feed,
            delta(product.total_molar_flow_mol_s - fresh)
        ));
        let section =
            egui::CollapsingHeader::new(tr(zh, "全流程组分收支", "Flowsheet component balances"))
                .id_salt("sensible-flowsheet-components")
                .show(ui, |ui| {
                    let inlet = MaterialTotal::from_streams(fresh_feed_streams(result));
                    let outlet = MaterialTotal::from_streams([product]);
                    for id in graph.components.keys() {
                        let feed = inlet.component_flow(id);
                        let exported = outlet.component_flow(id);
                        render_wrapped_small(
                            ui,
                            format!(
                                "{id} · {} {} · {} {} · {product_minus_feed} {}",
                                tr(zh, "新鲜进料", "Fresh feed"),
                                flow(feed),
                                tr(zh, "外送产品", "External product"),
                                flow(exported),
                                delta(exported - feed),
                            ),
                        );
                    }
                });
        reveal_plan_focus(&section.header_response);
    }
    stream_row(
        ui,
        tr(zh, "内部回流", "Internal recycle"),
        &result.verification.returned,
    );
}

pub(super) fn state(ui: &mut egui::Ui, title: &str, stream: &rf_model::MaterialStreamState) {
    ui.label(format!(
        "{title} {} · T {} K · P {} Pa · F {:.9e} mol/s",
        stream.id, stream.temperature_k, stream.pressure_pa, stream.total_molar_flow_mol_s
    ));
    ui.label(
        stream
            .overall_mole_fractions
            .iter()
            .map(|(id, value)| format!("{id}: {:.9e} mol/s", value * stream.total_molar_flow_mol_s))
            .collect::<Vec<_>>()
            .join(" · "),
    );
}
