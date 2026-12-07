use super::*;
use rf_solver::{UnitEnergyBalance, single_phase_recycle::SinglePhaseRecycleResult};

pub(super) fn render(ui: &mut egui::Ui, result: &SinglePhaseRecycleResult, zh: bool) {
    ui.strong(tr(
        zh,
        "全流程显热衡算",
        "Flowsheet sensible energy balance",
    ));
    render_balance(
        ui,
        &result.overall_energy_balance,
        tr(zh, "整体能量残差", "Overall energy residual"),
        zh,
    );
    let units =
        egui::CollapsingHeader::new(tr(zh, "逐单元显热衡算", "Unit sensible energy balances"))
            .id_salt("sensible-unit-energy-balances")
            .show(ui, |ui| {
                for step in &result.final_units {
                    if let Some(balance) = &step.energy_balance {
                        ui.strong(format!("{} · {}", step.unit_name, step.unit_id));
                        render_balance(ui, balance, tr(zh, "能量残差", "Energy residual"), zh);
                    }
                }
            });
    reveal_plan_focus(&units.header_response);
}

fn render_balance(ui: &mut egui::Ui, balance: &UnitEnergyBalance, residual_label: &str, zh: bool) {
    render_wrapped_small(
        ui,
        format!(
            "{} {:.6} W · {} {:.6} W",
            tr(zh, "入口焓流", "Inlet enthalpy flow"),
            balance.inlet_enthalpy_flow_w,
            tr(zh, "出口焓流", "Outlet enthalpy flow"),
            balance.outlet_enthalpy_flow_w,
        ),
    );
    render_wrapped_small(
        ui,
        format!(
            "{} {:+.6} W · {residual_label} {:+.6e} W",
            tr(zh, "热负荷", "Heat duty"),
            balance.heat_duty_w,
            balance.residual_w,
        ),
    );
    render_wrapped_small(
        ui,
        format!(
            "{} {:.6e} W · {} {:+.6e}",
            tr(zh, "残差尺度", "Residual scale"),
            balance.residual_scale_w,
            tr(zh, "缩放残差", "Scaled residual"),
            balance.scaled_residual,
        ),
    );
}
