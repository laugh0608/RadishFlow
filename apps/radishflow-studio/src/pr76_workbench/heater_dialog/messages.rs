use super::*;
use crate::{
    design_specifications::heater::{
        HeaterField, HeaterIssue,
        trial::{TrialError, TrialPhase},
    },
    pr76_review::Pr76RunFailure,
};

pub(super) fn issue(error: HeaterIssue) -> Diagnostic {
    use HeaterIssue::*;
    let message = match error {
        Busy => return busy(),
        Model(report) => report
            .issues
            .first()
            .map(|e| e.message.clone())
            .unwrap_or_else(|| "请先完成工作台的建模预检。".into()),
        Editor(error) => return *error,
        Input(field, _) => {
            let name = match field {
                HeaterField::Target => "目标温度",
                HeaterField::Lower => "负荷下限",
                HeaterField::Upper => "负荷上限",
            };
            format!("请检查{name}的数值和单位，温度用 K，负荷用 W 或 kW。")
        }
        UnorderedInterval => "负荷下限必须小于上限。".into(),
        OutsideCpDomain {
            temperature_k,
            domain_k,
            ..
        } => format!(
            "{temperature_k} K 超出共同 Cp 温区 {}–{} K。",
            domain_k.start(),
            domain_k.end()
        ),
        DutyModeRequired(_) => "请先在设备规格中应用热负荷，再反求负荷。".into(),
        InvalidOutlet(_) => "请选择已连接的加热器物料出口。".into(),
        NoCurrentForwardResult => "出口读数已过期或流量无效，请重新计算。".into(),
        PendingReview => "请先处理工作台中的待确认操作。".into(),
        _ => "本次加热器任务不可用，请关闭后重新选择设备。".into(),
    };
    Diagnostic::new("studio.pr76.heater_input", message)
}

pub(super) fn action(error: HeaterActionError) -> Diagnostic {
    match error {
        HeaterActionError::Stale => issue(HeaterIssue::Changed),
        HeaterActionError::Ineligible(error) => issue(error),
        HeaterActionError::Package(error)
        | HeaterActionError::Worker(error)
        | HeaterActionError::Write(error) => *error,
    }
}

fn phase(stage: TrialPhase) -> &'static str {
    match stage {
        TrialPhase::Load => "装配物性包",
        TrialPhase::Temperature => "定温试算",
        TrialPhase::Duty => "定负荷复核",
        TrialPhase::Verify => "接收前复核",
    }
}

pub(super) fn trial(error: &TrialError) -> String {
    match error {
        TrialError::OutsideBounds {
            duty_w,
            bounds_w: (lo, hi),
        } => format!("反求负荷 {duty_w} W 超出 [{lo}, {hi}] W，请复核目标和边界。"),
        TrialError::TemperatureMismatch {
            phase: stage,
            target_k,
            actual_k,
        } => format!(
            "{}温差超限，目标 {target_k} K，实际 {actual_k} K。",
            phase(*stage)
        ),
        TrialError::Package {
            phase: stage,
            diagnostic,
        } => format!("{}失败 · {}", phase(*stage), diagnostic.message),
        TrialError::Solve {
            phase: stage,
            failure,
        } => {
            let message = match failure.as_ref() {
                Pr76RunFailure::Solve(error) => error.error().message(),
                Pr76RunFailure::MissingEnthalpy(error) => error.message(),
                Pr76RunFailure::Package(_) => "请重新确认物性包。",
            };
            format!("{}失败 · {message}", phase(*stage))
        }
        TrialError::Evidence { phase: stage, .. } => {
            format!("{}的出口或收支证据不足。", phase(*stage))
        }
        TrialError::TargetEnthalpy(error) => format!("出口焓流复核失败 · {}", error.message()),
        TrialError::Ineligible(error) => issue(error.clone()).message,
        TrialError::Cancelled(_) => "试算已取消。".into(),
    }
}

pub(super) fn stopped(outcome: &Result<Outcome, Diagnostic>) -> String {
    match outcome {
        Err(error) => error.message.clone(),
        Ok(Outcome::Cancelled) => "试算已取消。自动计算仍暂停。".into(),
        _ => "当前工况没有可复核的结果。".into(),
    }
}
