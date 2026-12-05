use super::*;
use crate::studio_gui_shell::recycle_material::UnitMaterialBalance;
use rf_model::Flowsheet;
use rf_solver::single_phase_recycle::SinglePhaseRecycleResult;
use rf_types::units::QuantityKind;

pub(super) fn render(
    ui: &mut egui::Ui,
    result: &SinglePhaseRecycleResult,
    graph: &Flowsheet,
    unit: MeasurementUnit,
    zh: bool,
) {
    let section = egui::CollapsingHeader::new(tr(zh, "逐单元物料衡算", "Unit material balances"))
        .id_salt("sensible-unit-balances")
        .show(ui, |ui| {
            for step in &result.final_units {
                let header =
                    egui::CollapsingHeader::new(format!("{} · {}", step.unit_name, step.unit_id))
                        .id_salt(("sensible-unit-balance", &step.unit_id))
                        .show(ui, |ui| {
                            let balance = UnitMaterialBalance::from_final_step(step);
                            render_row(
                                ui,
                                tr(zh, "总量", "Total"),
                                balance.inlet.as_ref().map(|v| v.flow),
                                balance.outlet.flow,
                                unit,
                                zh,
                            );
                            for component in graph.components.keys() {
                                render_row(
                                    ui,
                                    component.as_str(),
                                    balance.inlet.as_ref().map(|v| v.component_flow(component)),
                                    balance.outlet.component_flow(component),
                                    unit,
                                    zh,
                                );
                            }
                        });
                reveal_plan_focus(&header.header_response);
            }
        });
    reveal_plan_focus(&section.header_response);
}

fn render_row(
    ui: &mut egui::Ui,
    label: &str,
    inlet: Option<f64>,
    outlet: f64,
    unit: MeasurementUnit,
    zh: bool,
) {
    let flow = |value| partitioned_residuals::flow(value, unit);
    let text = match inlet {
        Some(inlet) => {
            let delta = rf_ui::format_quantity_delta(outlet - inlet, QuantityKind::MolarFlow, unit)
                .unwrap_or_else(|error| error.to_string());
            format!(
                "{label} · {} {} · {} {} · {} {delta}",
                tr(zh, "入口", "Inlet"),
                flow(inlet),
                tr(zh, "出口", "Outlet"),
                flow(outlet),
                tr(zh, "出口减入口", "Outlet minus inlet")
            )
        }
        None => format!(
            "{label} · {} {}",
            tr(zh, "外部供给", "External supply"),
            flow(outlet)
        ),
    };
    render_wrapped_small(ui, text);
}
