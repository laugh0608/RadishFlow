//! Read-only projections. Keep trial measurements separate from the fresh,
//! qualified forward comparison and never use formatted values for decisions.
use super::super::{
    StudioShellLocale, background_run::cancellation_text, egui,
    flow_plan::equation_results::progress_text, locale::tr,
};
use radishflow_studio::{
    WorkspaceExecutionOutcome, WorkspaceRunSummary,
    design_specifications::{
        forward::TargetComparison,
        trial::{AdoptionDiff, TrialReport},
    },
};
use rf_solver::equation_oriented::{
    EquationProgress, ProductMoleFractionTarget, VerifiedCompositionTarget,
};
use rf_types::units::{MeasurementUnit, QuantityKind};
use rf_ui::{
    FlowRunDisposition,
    result_query::{ExecutedPropertyPackage, ResultDataOrigin},
    variable_browser::ObjectId,
};

mod diagnostics;
#[cfg(test)]
mod tests;

pub(super) fn progress(ui: &mut egui::Ui, locale: StudioShellLocale, p: &EquationProgress) {
    let mut stage = progress_text(p, locale == StudioShellLocale::ZhCn);
    if let Some(row) = p.row {
        stage.push_str(&format!(" · {} {}", tr(locale, "行", "row"), row + 1));
    }
    ui.label(stage);
}

pub(super) fn trial(ui: &mut egui::Ui, locale: StudioShellLocale, report: &TrialReport) {
    let candidate = match report.outcome() {
        Ok(candidate) => candidate,
        Err(error) => return diagnostics::failure(ui, locale, report.checked().options(), error),
    };
    ui.strong(tr(
        locale,
        "试算候选 · 尚未采纳",
        "Trial candidate · not adopted",
    ));
    let split = candidate.split();
    split_change(
        ui,
        locale,
        report.checked().original_alpha(),
        split.value,
        split.interval,
    );
    verified(ui, locale, candidate.target());
    let result = candidate.result();
    ui.collapsing(tr(locale, "试算依据", "Trial evidence"), |ui| {
        ui.label(result.backend);
        ui.label(format!(
            "{} v{} · {} v{}",
            tr(locale, "方程", "Equations"),
            result.equation_contract_version,
            tr(locale, "验收", "Acceptance"),
            result.acceptance_contract_version
        ));
        ui.label(format!(
            "{} {} · {} {}",
            tr(locale, "区间更新", "Interval updates"),
            result.costs.interval_updates,
            tr(locale, "目标评价", "Target evaluations"),
            result.costs.target_evaluations
        ));
        let composition = &candidate.target().composition;
        product(
            ui,
            locale,
            "B",
            composition.total_mol_s,
            composition.component_mol_s,
        );
        if let Some(material) = &result.evidence.global_material {
            ui.label(format!(
                "{} {:+.3e} mol/s",
                tr(locale, "总物料残差", "Total balance error"),
                material.total_residual_mol_s
            ));
        }
        package(ui, locale, candidate.package());
    });
    diagnostics::samples(ui, locale, &result.evidence.conditional_evaluations);
}

pub(super) fn diff(ui: &mut egui::Ui, locale: StudioShellLocale, d: &AdoptionDiff) {
    ui.strong(format!(
        "{} · {} {}",
        tr(locale, "仅写入分流比 α", "Write split α only"),
        tr(locale, "输入修订", "Input revision"),
        d.input_revision,
    ));
    if let ObjectId::Unit(unit) = &d.variable.object {
        ui.label(format!("{unit}.outlet_a_split_fraction"));
    }
    split_change(ui, locale, d.original, d.proposed, d.interval);
    verified(ui, locale, &d.target);
    ui.collapsing(tr(locale, "物性依据", "Package evidence"), |ui| {
        package(ui, locale, &d.package);
    });
    ui.separator();
    ui.label(if d.changes_input() {
        tr(
            locale,
            "一次可撤销的修改，已有结果将过期。",
            "One undoable edit. Existing results will become stale.",
        )
    } else {
        tr(
            locale,
            "与原值相同，保留输入修订和正式结果。",
            "Same value. Input revision and formal results stay unchanged.",
        )
    });
    ui.label(tr(
        locale,
        "确认后候选失效，保留原计划，暂停自动计算，不保存工程。",
        "Confirmation uses the candidate once and pauses automatic runs. No plan change or save.",
    ));
}

fn split_change(
    ui: &mut egui::Ui,
    locale: StudioShellLocale,
    original: f64,
    proposed: f64,
    (low, high): (f64, f64),
) {
    // Display both inputs at round-trip precision even for a one-ULP change.
    ui.label(format!(
        "{} α = {original} · {}",
        tr(locale, "原值", "Original"),
        tr(locale, "无量纲", "dimensionless"),
    ));
    ui.strong(format!(
        "{} α = {proposed}",
        tr(locale, "候选", "Candidate")
    ));
    ui.label(format!(
        "Δα = {} · [{low}, {high}]",
        number(proposed - original)
    ));
    ui.label(format!(
        "{} {} · {} {}",
        tr(locale, "距下限", "Above lower"),
        number(proposed - low),
        tr(locale, "距上限", "Below upper"),
        number(high - proposed),
    ));
}

fn number(value: f64) -> String {
    rf_ui::format_display_number(value).unwrap_or_else(|error| error.to_string())
}

fn percent(value: f64) -> String {
    rf_ui::format_quantity(
        value,
        QuantityKind::MoleFraction,
        MeasurementUnit::MolePercent,
    )
    .unwrap_or_else(|error| error.to_string())
}

fn target_label(ui: &mut egui::Ui, locale: StudioShellLocale, target: &ProductMoleFractionTarget) {
    let source = &target.source;
    ui.small(format!(
        "{} · {}.{} · {}",
        source.stream,
        source.unit,
        source.port.name(),
        target.component
    ));
    ui.label(format!(
        "{} {}",
        tr(locale, "目标", "Target"),
        percent(target.value_mol_mol)
    ));
}

fn verified(ui: &mut egui::Ui, locale: StudioShellLocale, v: &VerifiedCompositionTarget) {
    target_label(ui, locale, &v.target);
    ui.label(format!(
        "{} {}",
        tr(locale, "试算值", "Trial value"),
        percent(v.composition.actual_mol_mol)
    ));
    residuals(
        ui,
        locale,
        v.composition.residual_mol_mol,
        v.residual_mol_s,
        v.scaled_residual,
    );
}

fn residuals(ui: &mut egui::Ui, locale: StudioShellLocale, fraction: f64, flow: f64, scaled: f64) {
    ui.label(format!(
        "{} {fraction:+.3e} mol/mol",
        tr(locale, "组成偏差", "Fraction error")
    ));
    ui.label(format!(
        "{} {flow:+.3e} mol/s",
        tr(locale, "目标方程残差", "Target residual")
    ));
    ui.small(format!(
        "{} {scaled:+.3e}",
        tr(locale, "缩放残差", "Scaled residual")
    ));
}

fn package(ui: &mut egui::Ui, locale: StudioShellLocale, p: &ExecutedPropertyPackage) {
    let origin = match p.origin {
        ResultDataOrigin::InMemory => tr(locale, "内存", "Memory"),
        ResultDataOrigin::Cache => tr(locale, "缓存", "Cache"),
        ResultDataOrigin::LocalFiles => tr(locale, "本地文件", "Local files"),
        ResultDataOrigin::Bundled => tr(locale, "内置资源", "Bundled"),
    };
    ui.label(format!(
        "{} {} · {} · {origin}",
        tr(locale, "物性包", "Property package"),
        p.package_id,
        p.version,
    ));
    ui.add(egui::Label::new(&p.payload_fingerprint).wrap());
}

fn product(ui: &mut egui::Ui, locale: StudioShellLocale, name: &str, total: f64, methane: f64) {
    ui.label(format!(
        "{} {name} · {} {} mol/s · {} {} mol/s",
        tr(locale, "产品", "Product"),
        tr(locale, "总量", "Total"),
        number(total),
        tr(locale, "甲烷", "Methane"),
        number(methane),
    ));
}

pub(super) fn forward(
    ui: &mut egui::Ui,
    locale: StudioShellLocale,
    summary: &WorkspaceRunSummary,
    comparison: Option<&TargetComparison>,
) {
    let applied = matches!(summary.disposition, FlowRunDisposition::Applied);
    let succeeded = matches!(summary.outcome, WorkspaceExecutionOutcome::Succeeded);
    let Some(c) = comparison.filter(|_| applied && succeeded && summary.cancellation.is_none())
    else {
        let reason = if let Some(reason) = summary.cancellation {
            cancellation_text(locale, reason)
        } else if matches!(summary.outcome, WorkspaceExecutionOutcome::Cancelled) {
            tr(locale, "正向复算已取消", "Forward run cancelled")
        } else if !applied {
            tr(locale, "正向复算回执已丢弃", "Forward result discarded")
        } else if succeeded {
            tr(
                locale,
                "未能核对本次正式结果",
                "Forward result could not be verified",
            )
        } else {
            tr(locale, "正向复算失败", "Forward run failed")
        };
        ui.colored_label(ui.visuals().warn_fg_color, reason);
        ui.label(tr(
            locale,
            "目标尚未核对。请检查诊断后重新复算。",
            "Target unchecked. Review diagnostics and run again.",
        ));
        if let Some(code) = &summary.diagnostic_code {
            ui.label(code);
        }
        if let Some(failure) = &summary.equation_diagnostic {
            diagnostics::equation(ui, locale, failure);
        }
        if let Some(failure) = &summary.simultaneous_diagnostic {
            ui.label(failure.to_string());
        }
        return;
    };
    confirmed_result(ui, locale, c);
}

fn confirmed_result(ui: &mut egui::Ui, locale: StudioShellLocale, c: &TargetComparison) {
    ui.strong(tr(locale, "正向复算已收敛", "Forward run converged"));
    if c.meets_target() {
        ui.strong(tr(locale, "目标达标", "Target met"));
    } else {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            tr(locale, "目标未达标", "Target not met"),
        );
    }
    target_label(ui, locale, &c.target);
    ui.label(format!(
        "{} {}",
        tr(locale, "正向计算值", "Forward value"),
        percent(c.actual_mol_mol)
    ));
    residuals(
        ui,
        locale,
        c.residual_mol_mol,
        c.residual_mol_s,
        c.scaled_residual,
    );
    let b = &c.balance;
    let heading = if b.conserved {
        tr(locale, "产品物料衡算通过", "Product balances verified")
    } else {
        tr(locale, "产品物料衡算未通过", "Product balances failed")
    };
    ui.collapsing(heading, |ui| {
        ui.label(format!(
            "{} {} mol/mol",
            tr(locale, "原目标", "Original target"),
            c.target.value_mol_mol
        ));
        ui.label(format!(
            "{} {} mol/mol",
            tr(locale, "复算值", "Forward value"),
            c.actual_mol_mol
        ));
        product(
            ui,
            locale,
            "A",
            b.product_a_mol_s,
            b.product_a_methane_mol_s,
        );
        product(
            ui,
            locale,
            "B",
            b.product_b_mol_s,
            b.product_b_methane_mol_s,
        );
        ui.label(format!(
            "{} {:+.3e} mol/s",
            tr(locale, "总物料残差", "Total balance error"),
            b.total_residual_mol_s
        ));
        ui.label(format!(
            "{} {:+.3e} mol/s",
            tr(locale, "甲烷残差", "Methane balance error"),
            b.methane_residual_mol_s
        ));
    });
}
