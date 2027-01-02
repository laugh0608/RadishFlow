//! The workbench gets a bounded summary. The complete typed failure and
//! evaluated samples remain available only to the issuing task and run.
use super::*;
use crate::{design_specifications::heater::vapor::VaporProbeError, pr76_review::Pr76RunFailure};
use rf_solver::bounded::Stop;

pub(super) fn failure_stage(error: &VaporError, stage: VaporStage) -> VaporStage {
    match error {
        VaporError::Search(failure) => match failure.reason {
            Stop::Evaluation { input, .. } | Stop::NonFiniteResidual { input } => {
                VaporStage::Probe { duty_w: input }
            }
            _ => VaporStage::Search,
        },
        VaporError::Replay(_) | VaporError::ReplayMismatch { .. } => match stage {
            VaporStage::VerifyReplay { duty_w } => VaporStage::Replay { duty_w },
            _ => stage,
        },
        _ => stage,
    }
}

fn probe(error: &VaporProbeError) -> Diagnostic {
    match error {
        VaporProbeError::Inner(inner) => match &**inner {
            TrialError::Solve { failure, .. } => match &**failure {
                Pr76RunFailure::Solve(e) => Diagnostic::model(e.error()),
                Pr76RunFailure::MissingEnthalpy(e) => Diagnostic::model(e),
                Pr76RunFailure::Package(_) => {
                    Diagnostic::new("studio.pr76.vapor_package", "内层计算无法使用当前物性包。")
                }
            },
            TrialError::Evidence { .. } => balance(),
            _ => Diagnostic::new("studio.pr76.vapor_inner", "定负荷正向计算失败。"),
        },
        VaporProbeError::Balance(_) => balance(),
        VaporProbeError::InvalidProducts => Diagnostic::new(
            "studio.pr76.vapor_products",
            "气液产品与闪蒸罐端口或相态记录不符。",
        ),
        VaporProbeError::NotTwoPhase => Diagnostic::new(
            "studio.pr76.vapor_phase",
            "闪蒸罐未同时产出正流量的气液两相，请缩小负荷区间。",
        ),
        VaporProbeError::TargetOutsideFlow { inlet_mol_s } => Diagnostic::new(
            "studio.pr76.vapor_flow",
            format!("目标气量必须小于闪蒸罐入口流量 {inlet_mol_s} mol/s。"),
        ),
    }
}

fn balance() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.vapor_balance",
        "正向计算的端口或收支核对未通过。",
    )
}

fn search(reason: &Stop<VaporProbeError>) -> Diagnostic {
    let (code, message) = match reason {
        Stop::Evaluation { error, .. } => return probe(error),
        Stop::InvalidSettings => (
            "studio.pr76.vapor_settings",
            "求解区间、容差或迭代限额无效。",
        ),
        Stop::NonFiniteResidual { .. } => ("studio.pr76.vapor_residual", "气量残差不是有限数。"),
        Stop::NoBracket => (
            "studio.pr76.vapor_no_bracket",
            "采样未找到命中点或变号段，请复核目标和负荷区间。",
        ),
        Stop::Ambiguous => (
            "studio.pr76.vapor_ambiguous",
            "发现多个候选或变号段，请缩小负荷区间。",
        ),
        Stop::ResolutionLimit => (
            "studio.pr76.vapor_resolution",
            "负荷区间已无法细分，气量残差仍超限。",
        ),
        Stop::IterationLimit => (
            "studio.pr76.vapor_iterations",
            "达到二分上限，气量残差仍超限。",
        ),
    };
    Diagnostic::new(code, message)
}

pub(super) fn vapor(checked: &CheckedVapor, error: &VaporError, stage: VaporStage) -> Diagnostic {
    let mut d = match error {
        VaporError::Package(d) => (**d).clone(),
        VaporError::Ineligible(_) => Diagnostic::new(
            "studio.pr76.vapor_changed",
            "工程或物性依据已变化，请重新预检。",
        ),
        VaporError::Cancelled => Diagnostic::new("studio.pr76.vapor_cancelled", "气量试算已取消。"),
        VaporError::Search(f) => search(&f.reason),
        VaporError::Replay(e) => probe(e),
        VaporError::ReplayMismatch { residual_mol_s, .. } => Diagnostic::new(
            "studio.pr76.vapor_replay",
            format!("候选负荷或气量未通过复算，残差 {residual_mol_s} mol/s。"),
        ),
    };
    let location = match stage {
        VaporStage::Load => "装配物性包".into(),
        VaporStage::Probe { duty_w } => format!("试算 {duty_w} W"),
        VaporStage::Search => {
            let (lo, hi) = checked.bounds_w();
            format!("搜索 [{lo}, {hi}] W")
        }
        VaporStage::VerifySearch => "搜索后复核物性包".into(),
        VaporStage::Replay { duty_w } => format!("复算 {duty_w} W"),
        VaporStage::VerifyReplay { .. } => "复算后复核物性包".into(),
        VaporStage::Receive => "接收前复核物性包".into(),
    };
    d.message = format!("{location} · {}", d.message);
    let outlet = &checked.goal().outlet;
    for unit in [&checked.product().unit, &outlet.flash] {
        if !d.unit_ids.iter().any(|v| v == unit.as_str()) {
            d.unit_ids.push(unit.to_string());
        }
    }
    for stream in [&outlet.vapor, &outlet.liquid] {
        if !d.stream_ids.iter().any(|v| v == stream.as_str()) {
            d.stream_ids.push(stream.to_string());
        }
    }
    d
}
