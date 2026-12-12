use super::{FlowPlanConfiguration, PortDirection, TearSpecification, egui, recycle_review, tr};
use rf_types::{RfErrorContext, RfResult, UnitId};
use rf_ui::{FlowExecutionQualification, WorkspaceState};

#[derive(Default)]
pub(super) struct AppliedPlanReadiness {
    checked: Option<(FlowExecutionQualification, RfResult<()>)>,
}

impl AppliedPlanReadiness {
    fn validation(&mut self, workspace: &WorkspaceState) -> &RfResult<()> {
        let qualification = workspace.flow_execution_qualification();
        // A run's acceptance epoch can change without changing the graph or applied plan.
        if self
            .checked
            .as_ref()
            .is_some_and(|(previous, _)| !previous.same_input(&qualification))
        {
            self.checked = None;
        }
        let (_, result) = self.checked.get_or_insert_with(|| {
            (
                qualification,
                workspace
                    .flow_plan
                    .current()
                    .validate_for(&workspace.document.flowsheet),
            )
        });
        result
    }
}

pub(super) fn render_applied_plan(
    ui: &mut egui::Ui,
    workspace: &WorkspaceState,
    readiness: &mut AppliedPlanReadiness,
    can_apply_configuration: bool,
    zh: bool,
) {
    let applied = workspace.flow_plan.current();
    let flow = &workspace.document.flowsheet;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr(zh, "已应用计划", "Applied plan"));
            ui.small(format!(
                "{} {}",
                tr(zh, "计划修订", "Plan revision"),
                workspace.flow_plan.revision()
            ));
        });
        let Err(error) = readiness.validation(workspace) else {
            ui.strong(tr(zh, "拓扑与绑定已就绪", "Topology and bindings ready"));
            ui.label(if applied.single_phase_properties().is_some() {
                tr(zh, "运行时使用工程气相热容，并检查输入是否在模型适用范围内。",
                    "Run uses the project vapor heat capacities and checks the model's input range.")
            } else {
                tr(zh, "运行时继续检查输入与物性。",
                    "Run also checks physical inputs and the property package.")
            });
            return;
        };
        ui.colored_label(
            ui.visuals().error_fg_color,
            tr(zh, "拓扑与绑定未就绪", "Topology and bindings not ready"),
        );
        let context = error.context();
        if matches!(applied, FlowPlanConfiguration::Partitioned(_))
            && let Some(reason) = missing_tear_reason(context, zh)
        {
            ui.label(reason);
            if can_apply_configuration {
                render_missing_tear_hint(ui, workspace, context.related_unit_ids(), zh);
            }
            return;
        }
        let Some(tear) = outside_tear(applied, context) else {
            ui.label(error.to_string());
            return;
        };
        // A terminal stream can have the same diagnostic code and a configured but absent sink.
        let confirmed = |end, direction| {
            context.related_port_targets().contains(end)
                && recycle_review::material_port_is_bound(flow, &tear.stream_id, end, direction)
        };
        let source = confirmed(&tear.source, PortDirection::Outlet);
        let sink = confirmed(&tear.sink, PortDirection::Inlet);
        if source && sink {
            ui.label(tr(
                zh,
                "撕裂流股位于循环块外。",
                "The tear stream is outside a cyclic block.",
            ));
        } else {
            ui.label(error.to_string());
        }
        ui.separator();
        let targets = |ui: &mut egui::Ui| {
            ui.label(format!("{}  {}", tr(zh, "流股", "Stream"), tear.stream_id));
            for (visible, title, port) in [
                (source, tr(zh, "源端口", "Source port"), &tear.source),
                (sink, tr(zh, "汇端口", "Sink port"), &tear.sink),
            ] {
                if visible {
                    ui.label(format!("{title}  {}.{}", port.unit_id, port.port_name));
                }
            }
        };
        if ui.available_width() < 600.0 {
            ui.vertical(targets);
        } else {
            ui.horizontal_wrapped(targets);
        }
    });
}

// The solver identifies the cyclic block, not a specific stream or port.
pub(super) fn missing_tear_reason(context: &RfErrorContext, zh: bool) -> Option<String> {
    if context.diagnostic_code() != Some("solver.partitioned.missing_tear") {
        return None;
    }
    let members = context
        .related_unit_ids()
        .iter()
        .map(UnitId::as_str)
        .collect::<Vec<_>>()
        .join(tr(zh, "、", ", "));
    Some(if zh {
        format!("循环块缺少撕裂流股绑定（{members}）")
    } else {
        format!("Missing tear stream binding for cyclic block ({members})")
    })
}

fn render_missing_tear_hint(
    ui: &mut egui::Ui,
    workspace: &WorkspaceState,
    members: &[UnitId],
    zh: bool,
) {
    // The draft changes only the instruction, never the applied plan's status.
    if let Some(draft) = workspace.flow_plan.draft() {
        let FlowPlanConfiguration::Partitioned(options) = draft.candidate() else {
            return;
        };
        if options.tears.iter().any(|tear| {
            members.contains(&tear.source.unit_id) && members.contains(&tear.sink.unit_id)
        }) {
            ui.label(tr(
                zh,
                "草稿中已有该块的绑定。核对流股和端口后，点「应用计划」。",
                "The draft contains a binding in this block. Check the stream and ports, then select Apply plan.",
            ));
            return;
        }
    }
    ui.label(tr(
        zh,
        "在「添加撕裂流股绑定…」中选择该块的回流流股，再点「应用计划」。",
        "Use Add a tear stream binding… to select the return stream for this block, then select Apply plan.",
    ));
}

fn outside_tear<'a>(
    applied: &'a FlowPlanConfiguration,
    context: &RfErrorContext,
) -> Option<&'a TearSpecification> {
    if context.diagnostic_code() != Some("solver.partitioned.outside_tear") {
        return None;
    }
    let FlowPlanConfiguration::Partitioned(options) = applied else {
        return None;
    };
    let [stream] = context.related_stream_ids() else {
        return None;
    };
    options.tears.iter().find(|tear| &tear.stream_id == stream)
}
