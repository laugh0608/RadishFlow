use super::{FlowPlanConfiguration, PortDirection, TearSpecification, egui, recycle_review, tr};
use rf_types::{DiagnosticPortTarget, RfErrorContext, RfResult, UnitId};
use rf_ui::{BuiltinUnitKind, FlowExecutionQualification, WorkspaceState};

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
        if let Some(issue) = TearIssue::from_diagnostic(workspace, context) {
            ui.label(issue.summary(zh));
            if let TearIssue::UnsupportedDirection(tear) = issue {
                ui.label(tr(
                    zh,
                    "撕裂流股须从 Splitter.outlet_a 返回 Mixer 入口。",
                    "The tear stream must return from Splitter.outlet_a to a Mixer inlet.",
                ));
                render_tear_ports(ui, Some(&tear.source), Some(&tear.sink), zh);
            }
            if can_apply_configuration {
                issue.render_hint(ui, workspace, context.related_unit_ids(), zh);
            }
            return;
        }
        let Some(tear) = diagnosed_tear(applied, context)
            .filter(|_| context.diagnostic_code() == Some("solver.partitioned.outside_tear"))
        else {
            ui.label(error.to_string());
            return;
        };
        // A terminal stream can have the same diagnostic code and a configured but absent sink.
        let confirmed = |end, direction| {
            context.related_port_targets().contains(end)
                && recycle_review::material_port_is_bound(flow, &tear.stream_id, end, direction)
        };
        let source = confirmed(&tear.source, PortDirection::Outlet).then_some(&tear.source);
        let sink = confirmed(&tear.sink, PortDirection::Inlet).then_some(&tear.sink);
        if source.is_some() && sink.is_some() {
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
            render_tear_ports(ui, source, sink, zh);
        };
        if ui.available_width() < 600.0 {
            ui.vertical(targets);
        } else {
            ui.horizontal_wrapped(targets);
        }
    });
}

fn render_tear_ports(
    ui: &mut egui::Ui,
    source: Option<&DiagnosticPortTarget>,
    sink: Option<&DiagnosticPortTarget>,
    zh: bool,
) {
    for (title, port) in [
        (tr(zh, "源端口", "Source port"), source),
        (tr(zh, "汇端口", "Sink port"), sink),
    ] {
        if let Some(port) = port {
            ui.label(format!("{title}  {}.{}", port.unit_id, port.port_name));
        }
    }
}

pub(super) enum TearIssue<'a> {
    Missing(&'a [UnitId]),
    UnsupportedDirection(&'a TearSpecification),
}

impl<'a> TearIssue<'a> {
    pub(super) fn from_diagnostic(
        workspace: &'a WorkspaceState,
        context: &'a RfErrorContext,
    ) -> Option<Self> {
        let applied = workspace.flow_plan.current();
        let FlowPlanConfiguration::Partitioned(_) = applied else {
            return None;
        };
        let members = context.related_unit_ids();
        match context.diagnostic_code()? {
            "solver.partitioned.missing_tear" => Some(Self::Missing(members)),
            "solver.partitioned.unsupported_recycle" => {
                // Other unsupported block shapes share this code. Confirm the actual forward edge.
                let tear = diagnosed_tear(applied, context)?;
                let units = &workspace.document.flowsheet.units;
                let source = &tear.source;
                let sink = &tear.sink;
                (members.len() == 2
                    && members.contains(&source.unit_id)
                    && members.contains(&sink.unit_id)
                    && units.get(&source.unit_id)?.kind == BuiltinUnitKind::Mixer.as_str()
                    && units.get(&sink.unit_id)?.kind == BuiltinUnitKind::Splitter.as_str()
                    && context.related_port_targets().contains(source)
                    && context.related_port_targets().contains(sink)
                    && recycle_review::tear_is_bound(workspace, tear))
                .then_some(Self::UnsupportedDirection(tear))
            }
            _ => None,
        }
    }

    pub(super) fn summary(&self, zh: bool) -> String {
        match self {
            Self::Missing(members) => {
                let members = members
                    .iter()
                    .map(UnitId::as_str)
                    .collect::<Vec<_>>()
                    .join(tr(zh, "、", ", "));
                if zh {
                    format!("循环块缺少撕裂流股绑定（{members}）")
                } else {
                    format!("Missing tear stream binding for cyclic block ({members})")
                }
            }
            Self::UnsupportedDirection(tear) => {
                if zh {
                    format!("撕裂方向不受支持（{}）", tear.stream_id)
                } else {
                    format!("Unsupported tear direction ({})", tear.stream_id)
                }
            }
        }
    }

    fn render_hint(
        &self,
        ui: &mut egui::Ui,
        workspace: &WorkspaceState,
        members: &[UnitId],
        zh: bool,
    ) {
        // The draft changes only the instruction, never the applied plan's status.
        let draft = workspace.flow_plan.draft();
        let candidate = draft.map_or(workspace.flow_plan.current(), |d| d.candidate());
        let FlowPlanConfiguration::Partitioned(options) = candidate else {
            return;
        };
        if let Self::UnsupportedDirection(tear) = self
            && options.tears.iter().any(|t| t.stream_id == tear.stream_id)
        {
            if !draft.is_some_and(|d| d.has_modified_numbers()) {
                let stream = &tear.stream_id;
                ui.label(if zh {
                    format!("在 {stream} 下点「移除此绑定」，保留流股连接。")
                } else {
                    format!("Select Remove binding for {stream}. Keep the stream connected.")
                });
            }
            return;
        }
        if draft.is_some()
            && options.tears.iter().any(|tear| {
                members.contains(&tear.source.unit_id) && members.contains(&tear.sink.unit_id)
            })
        {
            ui.label(tr(
                zh,
                "草稿中已有该块的绑定。核对流股和端口后，点「应用计划」。",
                "The draft contains a binding in this block. Check the stream and ports, then select Apply plan.",
            ));
            return;
        }
        ui.label(tr(
            zh,
            "在「添加撕裂流股绑定…」中选择该块的回流流股，再点「应用计划」。",
            "Use Add a tear stream binding… to select the return stream for this block, then select Apply plan.",
        ));
    }
}

fn diagnosed_tear<'a>(
    applied: &'a FlowPlanConfiguration,
    context: &RfErrorContext,
) -> Option<&'a TearSpecification> {
    let FlowPlanConfiguration::Partitioned(options) = applied else {
        return None;
    };
    let [stream] = context.related_stream_ids() else {
        return None;
    };
    options.tears.iter().find(|tear| &tear.stream_id == stream)
}
