//! Present only typed references from the solver or the validated descriptor.
//! A package error may name a missing pair only in prose. Never parse those names.
use super::{
    Locale, Notice, Pr76RunFailure, Review, Worker, WorkspaceSolveProgress, egui, h3, results, tr,
};
use rf_model::Flowsheet;
use rf_solver::pr76_execution::Pr76FlowExecutionError;
use rf_types::RfError;
use std::time::SystemTime;

impl Review {
    pub(super) fn content(&mut self, ui: &mut egui::Ui, l: Locale, worker: Option<&Worker>) {
        if let Some((descriptor, provenance)) = self.session.package() {
            let m = &descriptor.manifest;
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} · {}", m.package_id, m.version));
                ui.small(&provenance.payload_fingerprint);
            });
            if let Some(expires) = m.expires_at {
                if let Ok(until) = expires.duration_since(SystemTime::now()) {
                    ui.ctx().request_repaint_after(until);
                } else {
                    self.recheck();
                }
            }
        }
        ui.separator();
        if let Some(worker) = worker.filter(|w| self.session.pending() == Some(&w.id)) {
            ui.strong(tr(l, "正在计算", "Running"));
            let progress = worker
                .progress
                .lock()
                .expect("PR76 progress slot poisoned")
                .clone();
            match progress {
                Some(WorkspaceSolveProgress::Solving(p)) => {
                    if let Some(total) = p.total_units {
                        ui.label(format!(
                            "{}  {} / {total}",
                            tr(l, "已完成单元", "Units completed"),
                            p.completed_units
                        ));
                    }
                    if let Some(unit) = p.current_unit {
                        ui.label(unit.as_str());
                    }
                }
                Some(WorkspaceSolveProgress::Partitioned(p)) => {
                    if let Some(n) = p.evaluation {
                        ui.label(format!("{} {n}", tr(l, "回流求值", "Recycle evaluation")));
                    }
                    if let Some(unit) = p.unit {
                        ui.label(unit.as_str());
                    }
                }
                _ => {}
            }
            return;
        }
        let sheet = &self.session.document().flowsheet;
        let failure = match (&self.notice, self.session.result().map(|r| &r.outcome)) {
            (Some(Notice::Cancelled), _) => {
                ui.label(tr(
                    l,
                    "已取消，本次结果已作废。",
                    "Cancelled. This run cannot publish results.",
                ));
                return;
            }
            (Some(Notice::Worker(message)), _) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr(
                        l,
                        "后台任务失败，请重新运行。",
                        "Background worker failed. Run again.",
                    ),
                );
                ui.label(message);
                return;
            }
            (Some(Notice::Package(error)), _) | (_, Some(Err(Pr76RunFailure::Package(error)))) => {
                ui.code(error.kind.diagnostic_code());
                &error.source
            }
            (_, Some(Err(Pr76RunFailure::MissingEnthalpy(error)))) => {
                if let Some((descriptor, _)) = self.session.package() {
                    for c in descriptor
                        .components
                        .iter()
                        .filter(|c| !c.has_ideal_gas_enthalpy)
                    {
                        ui.label(format!(
                            "{}  {} ({})",
                            tr(l, "缺少理想气体焓", "Missing ideal-gas enthalpy"),
                            c.name,
                            c.id
                        ));
                    }
                }
                error
            }
            (_, Some(Err(Pr76RunFailure::Solve(error)))) => {
                if let Pr76FlowExecutionError::Recycle(report) = error {
                    ui.label(format!(
                        "{} {} · {}",
                        tr(l, "回流迭代记录", "Recycle trace entries"),
                        report.trace.len(),
                        tr(l, "未发布中间流股", "Intermediate streams withheld")
                    ));
                    if let Some(unit) = &report.stage.unit
                        && !report.error.context().related_unit_ids().contains(unit)
                    {
                        unit_details(ui, l, sheet, unit);
                    }
                }
                error.error()
            }
            (_, Some(Ok(outcome))) => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr(l, "已收敛", "Converged"));
                    ui.small(tr(
                        l,
                        "显示本次计算快照。外部文件变更后请复核物性包。",
                        "Run snapshot. Recheck the package after external changes.",
                    ));
                });
                results::render(ui, l, outcome, &mut self.selected);
                return;
            }
            (_, None) => {
                ui.label(if self.files.complete() {
                    tr(l, "点击运行以校验物性包并计算。不会写入工程。", "Run to validate the package and solve. The project stays read-only.")
                } else {
                    tr(l, "选择或输入 v2 物性包清单和数据文件，打开工程不会自动计算。", "Choose or enter the v2 manifest and payload. Opening a project does not run it.")
                });
                return;
            }
        };
        ui.colored_label(
            ui.visuals().error_fg_color,
            tr(l, "诊断 · 当前无有效结果", "Diagnostics · No valid results"),
        );
        diagnostic(ui, l, sheet, failure);
        if let Some((descriptor, _)) = self.session.package() {
            for component in &descriptor.components {
                if failure
                    .context()
                    .related_component_ids()
                    .contains(&component.id)
                    && let Some((min, max)) = component.ideal_gas_temperature_domain_k
                {
                    ui.label(format!(
                        "{}  {}  {min}–{max} K",
                        component.id,
                        tr(l, "理想气体 Cp 温区", "Ideal-gas Cp range")
                    ));
                }
            }
        }
        if h3::button(ui, tr(l, "定位到物性包", "Go to package files")).clicked() {
            self.files.focus = true;
            ui.ctx().request_repaint();
        }
    }
}

pub(in crate::studio_gui_shell) fn diagnostic(
    ui: &mut egui::Ui,
    l: Locale,
    sheet: &Flowsheet,
    error: &RfError,
) {
    let context = error.context();
    ui.code(context.diagnostic_code().unwrap_or(error.code().as_str()));
    ui.add(egui::Label::new(error.message()).wrap().selectable(true));
    for id in context.related_unit_ids() {
        unit_details(ui, l, sheet, id);
    }
    for target in context.related_port_targets() {
        ui.label(format!(
            "{}  {} / {}",
            tr(l, "端口", "Port"),
            target.unit_id,
            target.port_name
        ));
        if !context.related_unit_ids().contains(&target.unit_id) {
            unit_details(ui, l, sheet, &target.unit_id);
        }
    }
    for id in context.related_stream_ids() {
        ui.collapsing(
            format!("{}  {id}", tr(l, "定位流股", "Inspect stream")),
            |ui| {
                for unit in sheet.units.values() {
                    for port in unit
                        .ports
                        .iter()
                        .filter(|port| port.stream_id.as_ref() == Some(id))
                    {
                        ui.label(format!("{} ({}) · {}", unit.name, unit.id, port.name));
                    }
                }
            },
        );
    }
    for id in context.related_component_ids() {
        if let Some(component) = sheet.components.get(id) {
            ui.label(format!(
                "{}  {} ({id})",
                tr(l, "组分", "Component"),
                component.name
            ));
        } else {
            ui.label(id.as_str());
        }
    }
}

fn unit_details(ui: &mut egui::Ui, l: Locale, sheet: &Flowsheet, id: &rf_types::UnitId) {
    if let Some(unit) = sheet.units.get(id) {
        ui.collapsing(
            format!(
                "{}  {id} · {}",
                tr(l, "定位设备", "Inspect unit"),
                unit.name
            ),
            |ui| {
                ui.label(&unit.kind);
                for port in &unit.ports {
                    if let Some(stream) = &port.stream_id {
                        ui.label(format!("{} · {stream}", port.name));
                    }
                }
            },
        );
    } else {
        ui.label(id.as_str());
    }
}
