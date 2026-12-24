use super::*;
use locale::tr;
use project_read_only::pr76::{diagnostics, results};

impl Controller {
    // The editor reports one current blocker. Incomplete inputs and solver
    // information messages are not failures.
    fn has_blocker(&self, binding_failed: bool) -> bool {
        binding_failed || self.failure.is_some() || self.issue.as_ref().is_some_and(|i| i.blocking)
    }

    fn status(&self, l: StudioShellLocale, binding_failed: bool) -> &'static str {
        if self.busy() {
            if self.acceptance.pending().is_none() {
                tr(l, "正在取消", "Cancelling")
            } else {
                tr(l, "正在计算", "Running")
            }
        } else if self.has_blocker(binding_failed) {
            tr(l, "计算受阻", "Blocked")
        } else if self.issue.is_some() {
            tr(l, "待补全", "Incomplete")
        } else if self.result.is_some() {
            tr(l, "已收敛", "Converged")
        } else {
            tr(l, "待计算", "Ready")
        }
    }
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn pr76_run_status(&self) -> String {
        let l = self.locale;
        let mode = match self.pr76_auto.mode {
            Mode::Auto => tr(l, "自动", "Auto"),
            Mode::Paused => tr(l, "暂停", "Paused"),
            Mode::Review => tr(l, "查阅中", "Review"),
        };
        format!(
            "PR76 · {mode} · {}",
            self.pr76_auto
                .status(l, self.pr76_basis.binding_failure().is_some())
        )
    }

    pub(in crate::studio_gui_shell) fn render_pr76_review_counts(&self, ui: &mut egui::Ui) {
        let streams = match &self.pr76_auto.result {
            Some(Outcome::Acyclic(snapshot)) => snapshot.streams.len(),
            _ => 0,
        };
        let blocked = self
            .pr76_auto
            .has_blocker(self.pr76_basis.binding_failure().is_some());
        let results = tr(self.locale, "结果流股", "Result streams");
        let issues = tr(self.locale, "阻断问题", "Blocking issues");
        ui.label(format!("{results} · {streams}"));
        ui.label(format!("{issues} · {}", usize::from(blocked)));
    }

    pub(in crate::studio_gui_shell) fn render_pr76_results_button(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
    ) {
        if self.pr76_auto.result.is_some() && ui.button(label).clicked() {
            self.screen = StudioShellScreen::Results;
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_controls(&mut self, ui: &mut egui::Ui) {
        self.sync_pr76_inputs();
        let l = self.locale;
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.pr76_run_status());
            if self.pr76_auto.mode == Mode::Auto {
                if ui
                    .button(tr(l, "暂停自动", "Pause automatic runs"))
                    .clicked()
                {
                    self.pr76_auto.pause();
                }
            } else {
                let blocked = self.pr76_basis.binding_failure().is_some()
                    || self.pr76_auto.issue.as_ref().is_some_and(|i| i.blocking);
                if ui
                    .add_enabled(
                        !blocked,
                        egui::Button::new(tr(l, "恢复自动", "Resume automatic runs")),
                    )
                    .clicked()
                {
                    self.pr76_auto.resume();
                }
            }
            if self.screen != StudioShellScreen::Results {
                self.render_pr76_results_button(ui, tr(l, "查看流程结果", "View flow results"));
            }
        });
        if self.pr76_auto.mode == Mode::Review {
            ui.small(tr(
                l,
                "重开后先查阅。应用输入或恢复自动后计算。",
                "Reopened for review. Apply an input or resume to run.",
            ));
        }
        if self.pr76_inputs_pending() {
            ui.small(tr(
                l,
                "有未应用的输入。仅使用已应用值，请先应用或放弃草稿。",
                "Only applied values are used. Apply or discard pending edits.",
            ));
        }
        let mut target = None;
        let mut basis = false;
        if let Some(reason) = self.pr76_basis.binding_failure() {
            ui.colored_label(ui.visuals().error_fg_color, reason);
            basis = true;
        } else if let Some(issue) = &self.pr76_auto.issue {
            let label = tr(l, &issue.zh, &issue.en);
            if let Some(unit) = &issue.unit {
                if ui.link(format!("{unit} · {label}")).clicked() {
                    target = Some((unit.clone(), issue.pressure));
                }
            } else {
                ui.label(label);
            }
            basis = issue.basis;
        } else if let Some(failure) = &self.pr76_auto.failure {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(
                    l,
                    "修复后请恢复自动计算。",
                    "Resume automatic runs after correcting the issue.",
                ),
            );
            match failure {
                Failure::Worker(message) => {
                    ui.label(message);
                }
                Failure::Run(error) => {
                    let diagnostic = match error {
                        Pr76RunFailure::Package(e) => {
                            ui.code(e.kind.diagnostic_code());
                            &e.source
                        }
                        Pr76RunFailure::MissingEnthalpy(e) => e,
                        Pr76RunFailure::Solve(e) => e.error(),
                    };
                    diagnostics::diagnostic(
                        ui,
                        l,
                        &self.platform_host.document().flowsheet,
                        diagnostic,
                    );
                    let context = diagnostic.context();
                    if let Some(unit) = context
                        .related_unit_ids()
                        .first()
                        .or_else(|| context.related_port_targets().first().map(|p| &p.unit_id))
                        && ui
                            .link(format!("{} {unit}", tr(l, "定位设备", "Locate unit")))
                            .clicked()
                    {
                        target = Some((unit.clone(), false));
                    }
                    // Some parameter omissions only carry a package error, not a typed pair.
                    basis = true;
                }
            }
        }
        if basis
            && ui
                .link(tr(l, "定位到物性包", "Go to property package"))
                .clicked()
        {
            Self::consume_link_activation(ui);
            self.screen = StudioShellScreen::Property;
        }
        if let Some((unit, pressure)) = target {
            Self::consume_link_activation(ui);
            self.locate_pr76_input(&unit, pressure);
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_run_summary(&mut self, ui: &mut egui::Ui) {
        self.render_pr76_controls(ui);
        if let Some(Outcome::Acyclic(snapshot)) = &self.pr76_auto.result {
            let flow = &self.platform_host.document().flowsheet;
            ui.horizontal_wrapped(|ui| {
                for unit in flow.units.values().filter(|u| u.kind == "flash_drum") {
                    for port in &unit.ports {
                        let label = match port.name.as_str() {
                            "vapor" => tr(self.locale, "气相", "Vapor"),
                            "liquid" => tr(self.locale, "液相", "Liquid"),
                            _ => continue,
                        };
                        if let Some(id) = &port.stream_id
                            && let Some(stream) = snapshot.streams.get(id)
                        {
                            ui.label(format!(
                                "{label} · {id}  {:.6} mol/s",
                                stream.total_molar_flow_mol_s
                            ));
                        }
                    }
                }
            });
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_results(&mut self, ui: &mut egui::Ui) {
        self.sync_pr76_inputs();
        let l = self.locale;
        ui.heading(tr(l, "PR76 流程结果", "PR76 flow results"));
        let auto = &mut self.pr76_auto;
        if let Some(outcome) = &auto.result {
            if let Some(binding) = self.pr76_basis.binding() {
                ui.small(format!(
                    "{} · {}",
                    tr(l, "物性包指纹", "Package fingerprint"),
                    binding.fingerprint()
                ));
            }
            results::render(ui, l, outcome, &mut auto.selected);
        } else {
            ui.label(tr(
                l,
                "当前输入尚无有效计算结果。",
                "No accepted results for the current inputs.",
            ));
        }
    }
}
