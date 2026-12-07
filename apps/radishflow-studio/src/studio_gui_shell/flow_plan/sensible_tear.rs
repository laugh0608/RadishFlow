use super::*;
use rf_solver::single_phase_recycle::{SinglePhaseTearEvaluation, single_phase_enthalpy_flow_w};
use rf_types::units::QuantityKind;
use rf_ui::{FlowResultRecord, result_query::FlowResultView};

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn render_sensible_tear_inspector(
        &self,
        ui: &mut egui::Ui,
        stream: &str,
    ) {
        let workspace = &self.platform_host.modeling_inputs().workspace;
        let FlowPlanConfiguration::SinglePhaseRecycle(plan) = workspace.flow_plan.current() else {
            return;
        };
        let tear = &plan.recycle.tear;
        if stream != tear.stream_id.as_str() {
            return;
        }
        let zh = self.locale == StudioShellLocale::ZhCn;
        ui.strong(tr(
            zh,
            "正式计划的显热回流撕裂边",
            "Sensible recycle tear in applied plan",
        ));
        binding(ui, tear);
        let graph = &workspace.document.flowsheet;
        if !recycle_review::tear_ports_are_bound(graph, &tear.stream_id, &tear.source, &tear.sink) {
            ui.label(tr(
                zh,
                "当前连线与计划端口不一致",
                "Current connections differ from the planned ports",
            ));
            return;
        }
        let FlowResultView::Current {
            snapshot: FlowResultRecord::SinglePhaseRecycle(snapshot),
            ..
        } = workspace.flow_result()
        else {
            return;
        };
        let evaluation = &snapshot.result.verification;
        ui.strong(format!(
            "{} #{}",
            tr(zh, "独立复核", "Independent verification"),
            evaluation.residual.material.evaluation
        ));
        let unit = workspace.project_presentation.effective_unit(
            self.current_window_id().map(rf_ui::DisplayUnitViewId),
            QuantityKind::MolarFlow,
        );
        for (label, state) in [
            (
                tr(zh, "消费端试值", "Assumed at inlet"),
                &evaluation.assumed,
            ),
            (
                tr(zh, "生产端返回值", "Returned at outlet"),
                &evaluation.returned,
            ),
        ] {
            let flow = partitioned_residuals::flow(state.total_molar_flow_mol_s, unit);
            let enthalpy = single_phase_enthalpy_flow_w(state)
                .map(|w| format!("{} W", partitioned_residuals::number(w)))
                .unwrap_or_else(|error| error.to_string());
            render_wrapped_small(ui, format!("{label} · {flow} · {enthalpy}"));
        }
        closure_residuals(ui, evaluation, unit, zh);
    }
}

pub(super) fn binding(ui: &mut egui::Ui, tear: &SinglePhaseTearBinding) {
    ui.label(format!(
        "{} · {}.{} → {}.{}",
        tear.stream_id,
        tear.source.unit_id,
        tear.source.port_name,
        tear.sink.unit_id,
        tear.sink.port_name
    ));
}

pub(super) fn closure_residuals(
    ui: &mut egui::Ui,
    evaluation: &SinglePhaseTearEvaluation,
    unit: MeasurementUnit,
    zh: bool,
) {
    let residual = &evaluation.residual;
    let max_flow = partitioned_residuals::flow(residual.material.max_absolute_mol_s, unit);
    render_wrapped_small(
        ui,
        format!(
            "{} {max_flow}",
            tr(zh, "最大组分残差", "Maximum component residual")
        ),
    );
    render_wrapped_small(
        ui,
        format!(
            "{} {:+.6e} W",
            tr(
                zh,
                "焓流残差（返回减试值）",
                "Enthalpy-flow residual (returned − assumed)"
            ),
            residual.enthalpy_flow_residual_w
        ),
    );
}
