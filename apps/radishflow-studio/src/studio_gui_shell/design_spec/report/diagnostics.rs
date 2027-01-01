use super::{StudioShellLocale, egui, percent, progress, target_label, tr};
use radishflow_studio::design_specifications::trial::TrialFailure;
use rf_solver::equation_oriented::{
    ConditionalLinearEvaluation, EquationFailure, EquationFailureKind, EquationOptions,
    ProductTarget,
};

pub(super) fn failure(
    ui: &mut egui::Ui,
    locale: StudioShellLocale,
    options: &EquationOptions,
    error: &TrialFailure,
) {
    ui.colored_label(
        ui.visuals().warn_fg_color,
        tr(locale, "试算未生成候选", "Trial produced no candidate"),
    );
    match error {
        TrialFailure::Package(e) => {
            ui.label(tr(
                locale,
                "物性包读取失败。请检查本地资源和绑定后重试。",
                "Cannot load the property package. Check local files and package binding.",
            ));
            ui.small(e.kind.diagnostic_code());
            ui.label(e.to_string());
        }
        TrialFailure::PackageChanged => {
            ui.label(tr(
                locale,
                "试算期间物性包已变更。请核对物性来源并重新预检。",
                "Package changed during the trial. Verify the source and repeat preflight.",
            ));
        }
        TrialFailure::Worker(message) => {
            ui.label(tr(
                locale,
                "后台任务异常，请重试。",
                "Worker failed. Retry the trial.",
            ));
            ui.label(message);
        }
        TrialFailure::Evidence(reason) => {
            ui.label(tr(
                locale,
                "试算证据未通过复核。请核对任务和工程后重新预检。",
                "Trial evidence was rejected. Check the task and project, then repeat preflight.",
            ));
            ui.small(format!("{reason:?}"));
        }
        TrialFailure::Equation(failure) => {
            if let Some(ProductTarget::MoleFraction(target)) = &options.target {
                target_label(ui, locale, target);
            }
            if let Some(s) = &options.released {
                ui.label(format!(
                    "{} · α ∈ [{}, {}] · {} {}",
                    s.binding.unit,
                    s.lower,
                    s.upper,
                    tr(locale, "迭代上限", "Iteration limit"),
                    s.max_iterations
                ));
            }
            equation(ui, locale, failure);
        }
    }
}

pub(super) fn equation(ui: &mut egui::Ui, locale: StudioShellLocale, e: &EquationFailure) {
    progress(ui, locale, &e.progress);
    ui.label(recovery(locale, e.kind));
    ui.small(format!("{:?}", e.kind));
    if let Some(code) = e.error.context().diagnostic_code() {
        ui.small(code);
    }
    ui.label(e.error.message());
    let points = &e.evidence.conditional_evaluations;
    if e.kind == EquationFailureKind::TargetNotBracketed {
        // Show the actual two endpoint readings, including the sign of each deviation.
        readings(ui, locale, points);
    } else {
        samples(ui, locale, points);
    }
}

fn recovery(locale: StudioShellLocale, kind: EquationFailureKind) -> &'static str {
    use EquationFailureKind::*;
    let (zh, en) = match kind {
        TargetNotBracketed => (
            "两端偏差同号，当前区间未括根。请核对产品 B 的目标或调整 α 区间。",
            "Endpoint errors have the same sign. No root bracket was established. Check the product B target or change the α interval.",
        ),
        UndefinedComposition => (
            "产品 B 无有效正流量，组成未定义。请检查出口、分流比和区间端点。",
            "Product B has no valid positive flow. Composition is undefined. Check the outlet, split and bounds.",
        ),
        BudgetExceeded => (
            "迭代次数已用尽。请提高迭代上限或缩小括根区间。",
            "Iteration budget exhausted. Raise the limit or narrow the bracket.",
        ),
        Stagnated => (
            "区间已无法继续缩小。请复核目标和尺度。",
            "The interval cannot shrink further. Review the target and scales.",
        ),
        UnsupportedModel | Capacity => (
            "当前模型或规模超出求解能力。请检查模型与流程范围。",
            "Model or size unsupported. Check the model and flowsheet scope.",
        ),
        InvalidSpecification | InvalidBinding => (
            "请核对规格以及设备、出口与组分的绑定。",
            "Check the specification, unit, outlet and component bindings.",
        ),
        StructuralUnder | StructuralOver | StructuralSingular => (
            "方程结构不匹配。请检查缺失、冗余或相互依赖的规格。",
            "Structural mismatch. Check for missing, redundant or dependent specifications.",
        ),
        LinearSingular | IllConditioned | LinearVerification => (
            "线性子问题求解或复核失败。请检查变量依赖和尺度。",
            "Linear solution or verification failed. Check variable dependencies and scales.",
        ),
        PhysicalDomain | NonFinite => (
            "数值越域。请检查进料、分流比和流量的有效范围。",
            "Invalid numerical state. Check feeds, split fractions and flows.",
        ),
        LocalVerification | GlobalVerification => (
            "验收失败。请核对真实单元和全流程物料衡算。",
            "Verification failed. Check unit operations and overall material balances.",
        ),
        Cancelled => (
            "计算已取消。可重新运行。",
            "Calculation cancelled. Run again when ready.",
        ),
    };
    tr(locale, zh, en)
}

pub(super) fn samples(
    ui: &mut egui::Ui,
    locale: StudioShellLocale,
    points: &[ConditionalLinearEvaluation],
) {
    if !points.is_empty() {
        let title = format!(
            "{} · {}",
            tr(locale, "评价记录", "Evaluations"),
            points.len()
        );
        ui.collapsing(title, |ui| readings(ui, locale, points));
    }
}

fn readings(ui: &mut egui::Ui, locale: StudioShellLocale, points: &[ConditionalLinearEvaluation]) {
    for (i, point) in points.iter().enumerate() {
        ui.separator();
        let mut title = format!("#{}", i + 1);
        if let Some(value) = point.fraction {
            title.push_str(&format!(" · α = {value}"));
        }
        if !point.completed {
            title.push_str(tr(locale, " · 未完成", " · Incomplete"));
        }
        ui.label(title);
        if let Some(c) = &point.composition {
            ui.label(format!(
                "{} · {} {:+.3e} mol/mol",
                percent(c.actual_mol_mol),
                tr(locale, "偏差", "Error"),
                c.residual_mol_mol,
            ));
        }
        if let Some(value) = point.target_residual_mol_s {
            ui.small(format!(
                "{} {value:+.3e} mol/s",
                tr(locale, "目标方程残差", "Target residual")
            ));
        }
        if let Some(linear) = &point.linear {
            if let Some(rcond) = linear.rcond_indicator {
                ui.small(format!("rcond ≈ {rcond:.3e}"));
            }
            if let Some(error) = linear.backward_error {
                ui.small(format!(
                    "{} {error:.3e}",
                    tr(locale, "后向误差", "Backward error")
                ));
            }
        }
    }
}
