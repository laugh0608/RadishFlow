use super::*;
use locale::tr;
use project_read_only::pr76::{diagnostics, results};

impl Controller {
    // The editor reports one current blocker. Incomplete inputs and solver
    // information messages are not failures.
    pub(super) fn has_blocker(&self, binding_failed: bool) -> bool {
        binding_failed
            || self.session.state().failure.is_some()
            || self
                .session
                .state()
                .issue
                .as_ref()
                .is_some_and(|i| i.blocking)
    }

    pub(super) fn status(&self, l: StudioShellLocale, binding_failed: bool) -> &'static str {
        if self.busy() {
            if self.session.pending().is_none() {
                tr(l, "正在取消", "Cancelling")
            } else if self.task.as_ref().is_some_and(|worker| worker.verifying) {
                tr(l, "正在核验结果", "Verifying results")
            } else {
                tr(l, "正在计算", "Running")
            }
        } else if self.has_blocker(binding_failed) {
            tr(l, "计算受阻", "Blocked")
        } else if self.session.state().issue.is_some() {
            tr(l, "待补全", "Incomplete")
        } else if self.session.state().result.is_some() {
            tr(l, "已收敛", "Converged")
        } else {
            tr(l, "待计算", "Ready")
        }
    }
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn pr76_run_status(&self) -> String {
        let l = self.locale;
        let mode = match self.pr76_auto.session.state().mode {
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
        let streams = self.pr76_auto.snapshot().map_or(0, |s| s.streams.len());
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
        if self.pr76_auto.session.state().result.is_some() && ui.button(label).clicked() {
            self.screen = StudioShellScreen::Results;
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_controls(&mut self, ui: &mut egui::Ui) {
        self.sync_pr76_inputs();
        let l = self.locale;
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.pr76_run_status());
            if self.pr76_auto.session.state().mode == Mode::Auto && !self.pr76_auto.busy() {
                if ui
                    .add_enabled(
                        self.pr76_controls_enabled(),
                        egui::Button::new(tr(l, "暂停自动", "Pause automatic runs")),
                    )
                    .clicked()
                {
                    self.pr76_auto.pause();
                }
            } else if self.pr76_auto.session.state().mode == Mode::Paused
                && (self.pr76_auto.session.state().result.is_some()
                    || matches!(
                        self.pr76_auto.session.state().failure,
                        Some(Failure::Worker(_))
                    ))
                && ui
                    .add_enabled(
                        self.pr76_controls_enabled() && self.can_resume_pr76(),
                        egui::Button::new(tr(l, "恢复自动", "Resume automatic runs")),
                    )
                    .clicked()
            {
                self.resume_pr76();
            }
            if self.screen != StudioShellScreen::Results {
                self.render_pr76_results_button(ui, tr(l, "查看流程结果", "View flow results"));
            }
        });
        if self.pr76_auto.session.state().mode == Mode::Review {
            ui.small(tr(
                l,
                "重开后先查阅。应用输入或恢复自动后计算。",
                "Reopened for review. Apply an input or resume to run.",
            ));
        }
        if self.pr76_inputs_pending() {
            let pending = tr(
                l,
                "处理完编辑后才能开始新计算。",
                "Resolve edits before a new run.",
            );
            if self.pr76_auto.snapshot().is_some() {
                ui.small(format!("{} · {pending}", self.pr76_reading_note()));
            } else {
                ui.small(pending);
            }
        }
        let mut locate = false;
        let mut basis = false;
        if let Some(reason) = self.pr76_basis.binding_failure() {
            ui.colored_label(ui.visuals().error_fg_color, reason);
            basis = true;
        } else if let Some(issue) = &self.pr76_auto.session.state().issue {
            let label = tr(l, &issue.zh, &issue.en);
            if let Some(unit) = &issue.unit {
                if ui.link(format!("{unit} · {label}")).clicked() {
                    locate = true;
                }
            } else {
                ui.label(label);
            }
            basis = issue.basis;
        } else if let Some(failure) = &self.pr76_auto.session.state().failure {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(
                    l,
                    "计算失败。修复后请恢复自动计算。",
                    "Calculation failed. Resume automatic runs after correcting the issue.",
                ),
            );
            match failure {
                Failure::Worker(message) => {
                    ui.label(message);
                }
                Failure::Run(error) => {
                    let diagnostic = self.render_pr76_run_failure(ui, error);
                    let context = diagnostic.context();
                    if let Some(unit) = context
                        .related_unit_ids()
                        .first()
                        .or_else(|| context.related_port_targets().first().map(|p| &p.unit_id))
                        && ui
                            .link(format!("{} {unit}", tr(l, "定位设备", "Locate unit")))
                            .clicked()
                    {
                        locate = true;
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
            self.locate_pr76_package();
        }
        if locate {
            Self::consume_link_activation(ui);
            self.locate_pr76_problem();
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_property_failure(&self, ui: &mut egui::Ui) {
        if let Some(Failure::Run(error)) = &self.pr76_auto.session.state().failure {
            self.render_pr76_run_failure(ui, error);
        }
    }

    fn render_pr76_run_failure<'a>(
        &self,
        ui: &mut egui::Ui,
        error: &'a Pr76RunFailure,
    ) -> &'a rf_types::RfError {
        let l = self.locale;
        let diagnostic = match error {
            Pr76RunFailure::Package(e) => {
                ui.code(e.kind.diagnostic_code());
                &e.source
            }
            Pr76RunFailure::MissingEnthalpy(e) => e,
            Pr76RunFailure::Solve(e) => e.error(),
        };
        diagnostics::diagnostic(ui, l, &self.platform_host.document().flowsheet, diagnostic);
        diagnostic
    }

    pub(in crate::studio_gui_shell) fn render_pr76_run_summary(&mut self, ui: &mut egui::Ui) {
        self.render_pr76_controls(ui);
        let flow = &self.platform_host.document().flowsheet;
        let mut pair_visible = false;
        ui.horizontal_wrapped(|ui| {
            for unit in flow.units.values().filter(|u| u.kind == "flash_drum") {
                let mut vapor = false;
                let mut liquid = false;
                for port in &unit.ports {
                    let label = match port.name.as_str() {
                        "vapor" => tr(self.locale, "气相", "Vapor"),
                        "liquid" => tr(self.locale, "液相", "Liquid"),
                        _ => continue,
                    };
                    if let Some(id) = &port.stream_id
                        && flow.streams.contains_key(id)
                    {
                        let response =
                            ui.label(format!("{label} · {id}  {}", self.pr76_flow_text(id)));
                        if self.pr76_auto.trace.is_some()
                            && unit.id.as_str() == "u-flash"
                            && ui.is_rect_visible(response.rect)
                            && ui.clip_rect().contains_rect(response.rect)
                            && self.pr76_auto.stream(id).is_some()
                                == self.pr76_auto.session.state().result_id.is_some()
                        {
                            match (port.name.as_str(), id.as_str()) {
                                ("vapor", "s-vap") => vapor = true,
                                ("liquid", "s-liq") => liquid = true,
                                _ => {}
                            }
                        }
                    }
                }
                pair_visible |= vapor && liquid;
            }
        });
        if pair_visible && let Some(trace) = &mut self.pr76_auto.trace {
            trace.summary(self.pr76_auto.session.state().result_id);
        }
    }

    pub(in crate::studio_gui_shell) fn render_pr76_results(&mut self, ui: &mut egui::Ui) {
        self.sync_pr76_inputs();
        let l = self.locale;
        ui.heading(tr(l, "PR76 流程结果", "PR76 flow results"));
        let source = if self.pr76_auto.snapshot().is_some()
            && let Some(binding) = self.pr76_basis.binding()
        {
            format!(
                "{} · {}",
                tr(l, "物性包指纹", "Package fingerprint"),
                binding.fingerprint()
            )
        } else {
            tr(
                l,
                "当前输入尚无有效计算结果。",
                "No accepted results for the current inputs.",
            )
            .to_owned()
        };
        // Keep the table origin fixed. egui exposes the full text on hover.
        for line in [source, self.pr76_reading_note()] {
            ui.add(egui::Label::new(egui::RichText::new(line).small()).truncate());
        }
        if self.render_pr76_table(ui) {
            return;
        }
        let auto = &self.pr76_auto;
        results::render_editor_details(
            ui,
            l,
            &self.platform_host.document().flowsheet,
            auto.snapshot(),
            auto.selected.as_ref(),
        );
    }
}
