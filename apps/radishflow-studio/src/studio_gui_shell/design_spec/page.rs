use super::*;
use radishflow_studio::design_specifications::{
    StartPlan, desktop::Forward, forward::Restoration, trial::TrialPhase,
};

impl ReadyAppState {
    pub(in super::super) fn render_design_import(&mut self, ui: &mut egui::Ui) {
        if self.read_only_project.is_some()
            || self.is_pr76_authoring()
            || !DesignTask::can_import(self.platform_host.modeling_inputs())
        {
            return;
        }
        let l = self.locale;
        if ui
            .add_enabled(
                !self.background_busy(),
                egui::Button::new(tr(
                    l,
                    "从产品 B 甲烷组成新建反算任务",
                    "New design task from product B methane",
                )),
            )
            .clicked()
        {
            self.screen = StudioShellScreen::Run;
            self.design_spec.reset(self.platform_host.modeling_inputs());
            self.design_action(Command::FromResult);
            ui.ctx().request_repaint();
        }
    }

    pub(in super::super) fn render_design_page(&mut self, ui: &mut egui::Ui) -> bool {
        if self.is_pr76_authoring() || self.read_only_project.is_some() {
            return false;
        }
        let l = self.locale;
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr(l, "计算任务", "Calculation tasks"));
            ui.selectable_value(
                &mut self.design_spec.open,
                false,
                tr(l, "稳态计划", "Steady-state plan"),
            );
            ui.add_enabled_ui(!self.design_spec.draining, |ui| {
                ui.selectable_value(
                    &mut self.design_spec.open,
                    true,
                    tr(l, "通用反算", "Design specification"),
                );
            });
            if self.design_spec.busy() && !self.design_spec.open {
                ui.spinner();
                if ui.button(tr(l, "取消反算", "Cancel design task")).clicked() {
                    self.design_action(Command::Cancel);
                }
            }
        });
        ui.separator();
        if !self.design_spec.open {
            return false;
        }
        self.enable_background_runs();
        let app = self.platform_host.modeling_inputs();
        if self.design_spec.session.is_none() {
            self.design_spec.reset(app);
        }
        let session = self.design_spec.session.clone().unwrap();
        let mut s = session.borrow_mut();
        let mut command = None;
        let mut reset = false;
        let mut locate = None;
        let blocked = self.background_busy();
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        if s.busy() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                if ui
                    .add_enabled(
                        !s.cancelled(),
                        egui::Button::new(tr(l, "取消 · Esc", "Cancel · Esc")),
                    )
                    .clicked()
                {
                    command = Some(Command::Cancel);
                }
                ui.label(stage(l, &s));
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                let mut button = |cmd, enabled, zh, en| {
                    if ui
                        .add_enabled(!blocked && enabled, egui::Button::new(tr(l, zh, en)))
                        .clicked()
                    {
                        command = Some(cmd);
                    }
                };
                if let Some(f) = s.forward() {
                    if f.restored().is_some() {
                        button(Command::RunForward, !f.stale(), "正向复算", "Run forward");
                    } else {
                        button(
                            Command::Restore,
                            !f.stale(),
                            "切回正向",
                            "Return to forward plan",
                        );
                    }
                } else {
                    button(Command::Check, true, "检查", "Check");
                    button(
                        Command::Start,
                        s.checked().is_some(),
                        "隔离试算",
                        "Run trial",
                    );
                    button(
                        Command::Preview,
                        s.report().is_some_and(|r| r.outcome().is_ok()),
                        "预览采纳",
                        "Review candidate",
                    );
                    if DesignTask::can_import(app) && s.observed().is_none() {
                        button(
                            Command::FromResult,
                            true,
                            "从正向结果新建",
                            "New from result",
                        );
                    }
                }
                reset = ui
                    .add_enabled(!blocked, egui::Button::new(tr(l, "新建任务", "New task")))
                    .clicked();
            });
            if blocked {
                ui.label(tr(
                    l,
                    "另一项计算尚未结束。",
                    "Another calculation is still active.",
                ));
            }
        }
        ui.separator();
        let editor = self.design_spec.editor.as_mut().unwrap();
        let mut scroll = egui::ScrollArea::vertical().id_salt("design-task");
        if std::mem::take(&mut self.design_spec.reveal_status) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let page = scroll.show(ui, |ui| {
            ui.small(format!(
                "{} · {} {}",
                app.workspace.document.metadata.title,
                tr(l, "输入修订", "Input revision"),
                app.workspace.flow_run_qualification().revision(),
            ));
            if let Some(problem) = s.problem() {
                problem_card(ui, l, problem, editor);
            } else if s.cancelled() && !s.busy() {
                ui.label(tr(
                    l,
                    "已取消，本次未采纳或发布结果。",
                    "Cancelled. No adoption or result published.",
                ));
            }
            if let Some(f) = s.forward() {
                forward(ui, l, f);
                return;
            }
            if let Some(checked) = s.checked() {
                editor::ready(ui, l, checked);
            }
            if let Some(p) = s.progress()
                && s.phase() == Some(TrialPhase::Solve)
            {
                report::progress(ui, l, &p);
            }
            if let Some(value) = s.observed() {
                ui.strong(format!(
                    "{}  {} mol%",
                    tr(l, "当前正向结果（只读）", "Forward result (read only)"),
                    100. * value
                ));
            }
            ui.horizontal_wrapped(|ui| {
                let settings = s.task().settings();
                for (target, label) in [
                    (
                        SpecificationTarget::Unit(settings.release.binding.unit.clone()),
                        tr(l, "定位分流器", "Find splitter"),
                    ),
                    (
                        SpecificationTarget::Stream(settings.product.producer.stream.clone()),
                        tr(l, "定位产品流", "Find product"),
                    ),
                ] {
                    if ui
                        .add_enabled(
                            !s.busy() && target.exists(self.platform_host.document()),
                            egui::Button::new(label),
                        )
                        .clicked()
                    {
                        locate = Some(target);
                    }
                }
            });
            ui.separator();
            if ui.available_width() >= 780. {
                ui.columns(2, |cols| {
                    draft(&mut cols[0], l, app, &mut s, editor);
                    evidence(&mut cols[1], l, &s, editor);
                });
            } else {
                evidence(ui, l, &s, editor);
                draft(ui, l, app, &mut s, editor);
            }
        });
        drop(s);
        self.record_pr76_page_offset(page.state.offset.y);
        if let Some(target) = locate {
            self.locate_specification_target(target);
        } else if reset {
            self.design_spec.reset(self.platform_host.modeling_inputs());
        } else if let Some(command) = command {
            self.design_action(command);
        } else {
            return true;
        }
        ui.ctx().request_repaint();
        true
    }
}

fn draft(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    app: &rf_ui::AppState,
    s: &mut Session,
    editor: &mut editor::Editor,
) {
    ui.add_enabled_ui(!s.busy(), |ui| {
        s.edit(|task, caps| editor.show(ui, l, app, task, caps));
    });
}

fn evidence(ui: &mut egui::Ui, l: StudioShellLocale, s: &Session, editor: &mut editor::Editor) {
    if let Some(r) = s.report() {
        report::trial(ui, l, r);
        if r.outcome().is_err() && ui.button(tr(l, "返回目标值", "Edit target")).clicked() {
            editor.focus(Field::TargetValue);
            ui.ctx().request_repaint();
        }
        ui.separator();
    } else {
        ui.small(tr(l,"F5 检查，再按 F5 在副本试算。试算不会改动工程或替换正式结果。",
            "F5 checks the task. Press F5 again to run on a copy. Trials leave project inputs and results intact."));
    }
}

fn stage(l: StudioShellLocale, s: &Session) -> &'static str {
    if s.cancelled() {
        return tr(l, "正在取消", "Cancelling");
    }
    if s.forward_pending() {
        return tr(l, "正向复算中", "Running forward");
    }
    match s.phase() {
        None => tr(l, "核对物性与任务", "Checking package and task"),
        Some(TrialPhase::Load) => tr(l, "加载试算物性", "Loading trial package"),
        Some(TrialPhase::Solve) => tr(l, "副本试算中", "Solving on a copy"),
        Some(TrialPhase::VerifyPackage) => tr(l, "复核试算依据", "Verifying trial evidence"),
        Some(TrialPhase::Preview | TrialPhase::Confirm) => {
            tr(l, "复核采纳资格", "Checking adoption eligibility")
        }
    }
}

fn forward(ui: &mut egui::Ui, l: StudioShellLocale, f: &Forward) {
    let d = f.diff();
    if f.stale() {
        ui.label(tr(
            l,
            "采纳后的依据已变更，请新建任务。",
            "The basis has changed since adoption. Start a new task.",
        ));
        return;
    }
    ui.strong(format!(
        "{}  α = {}",
        tr(l, "已采纳", "Adopted"),
        d.proposed
    ));
    ui.label(match f.restored() {
        None if d.start_plan == StartPlan::AppliedComposition => tr(l,
            "切回正向将另行移除组成目标、α 释放及对应尺度，保留其余设置。",
            "Returning to forward removes the target, released α and matching scales in a separate plan edit."),
        None => tr(l,"切回正向将结束反算草稿，保留原计划。","Returning to forward closes the draft and keeps the plan."),
        Some(Restoration::Retained(_)) => tr(l,"已保留正向计划。","Forward plan retained."),
        Some(Restoration::RemovedComposition { .. }) => tr(l,"已移除组成目标与 α 释放。","Removed the composition target and released α."),
    });
    if let Some((summary, comparison)) = f.result() {
        ui.separator();
        report::forward(ui, l, summary, comparison);
    } else {
        ui.small(tr(l,"采纳和切换计划均不会保存或自动运行。仅以新正向结果核对目标。",
            "Neither adoption nor plan changes save or run the project. Only a new forward result can verify the target."));
    }
}

fn problem_card(
    ui: &mut egui::Ui,
    l: StudioShellLocale,
    problem: &Problem,
    editor: &mut editor::Editor,
) {
    use radishflow_studio::design_specifications::{
        forward::ForwardError as F, trial::AdoptionError as A,
    };
    let text = match problem {
        Problem::Input(issue) => editor::issue_text(l, issue),
        Problem::Source(error) => format!(
            "{} · {error}",
            tr(
                l,
                "核对工程物性包与本地缓存后重试",
                "Check the selected package and local cache, then retry"
            )
        ),
        Problem::Adoption(error) => {
            let detail = match error {
                A::Package(e) => e.to_string(),
                A::Worker(message) => message.clone(),
                A::Edit(e) => e.to_string(),
                A::Ineligible(issue) => editor::issue_text(l, issue),
                A::Busy => tr(l, "计算尚未结束", "Calculation in progress").into(),
                A::PackageChanged => tr(l, "物性包已变更", "Property package changed").into(),
                A::WrongRun | A::NoCandidate | A::StalePreview => {
                    tr(l, "候选或预览已失效", "Candidate or preview expired").into()
                }
            };
            format!(
                "{} · {detail}",
                tr(l, "未采纳，请重新检查", "Adoption blocked. Check again")
            )
        }
        Problem::Forward(error) => {
            let detail = match error {
                F::Ineligible(issue) => editor::issue_text(l, issue),
                F::Plan(e) | F::Execution(e) => e.to_string(),
                F::WrongStage | F::WrongRun => tr(
                    l,
                    "运行身份或步骤已变更，请新建任务",
                    "Run or stage changed. Start a new task",
                )
                .into(),
                F::Submission(reason) => format!(
                    "{} · {reason:?}",
                    tr(l, "提交被拒绝", "Submission rejected")
                ),
            };
            format!(
                "{} · {detail}",
                tr(l, "正向核对未完成", "Forward check incomplete")
            )
        }
        Problem::Outdated => tr(
            l,
            "任务已过期，请新建任务。",
            "Task expired. Start a new task.",
        )
        .to_owned(),
    };
    ui.colored_label(ui.visuals().warn_fg_color, text);
    if let Problem::Input(issue) = problem
        && matches!(
            issue.field,
            Field::TargetValue
                | Field::Lower
                | Field::Upper
                | Field::Iterations
                | Field::Scales
                | Field::Strategy
                | Field::Release
        )
        && ui.button(tr(l, "定位输入", "Go to field")).clicked()
    {
        editor.focus(issue.field);
        ui.ctx().request_repaint();
    }
}
