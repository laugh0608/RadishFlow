use super::{
    FlowPlanConfiguration, PortDirection, TearSpecification, egui, recycle_review, tear_bindings,
    tr,
};
use rf_types::{DiagnosticPortTarget, RfErrorContext, RfResult, UnitId};
use rf_ui::{
    BuiltinUnitKind, FlowExecutionQualification, WorkspaceState, flow_plan::FlowPlanGeneration,
};

#[derive(Default)]
pub(super) struct AppliedPlanReadiness {
    checked: Option<PlanCheck>,
}

struct PlanCheck {
    input: FlowExecutionQualification,
    applied: RfResult<()>,
    after_removal: Option<(FlowPlanGeneration, RfResult<()>)>,
}

impl AppliedPlanReadiness {
    fn validation(&mut self, workspace: &WorkspaceState) -> &mut PlanCheck {
        let qualification = workspace.flow_execution_qualification();
        // A run's acceptance epoch can change without changing the graph or applied plan.
        if self
            .checked
            .as_ref()
            .is_some_and(|previous| !previous.input.same_input(&qualification))
        {
            self.checked = None;
        }
        self.checked.get_or_insert_with(|| PlanCheck {
            input: qualification,
            applied: workspace
                .flow_plan
                .current()
                .validate_for(&workspace.document.flowsheet),
            after_removal: None,
        })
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
        let check = readiness.validation(workspace);
        let Err(error) = &check.applied else {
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
            issue.render_readiness(ui, zh);
            if can_apply_configuration {
                issue.render_hint(ui, workspace, context.related_unit_ids(), &mut check.after_removal, zh);
            }
            return;
        }
        ui.label(error.to_string());
        if context.diagnostic_code() != Some("solver.partitioned.outside_tear") {
            return;
        }
        let Some(tear) = diagnosed_tear(applied, context) else {
            return;
        };
        // A terminal stream can have the same diagnostic code and a configured but absent sink.
        let confirmed = |end, direction| {
            context.related_port_targets().contains(end)
                && recycle_review::material_port_is_bound(flow, &tear.stream_id, end, direction)
        };
        let source = confirmed(&tear.source, PortDirection::Outlet).then_some(&tear.source);
        let sink = confirmed(&tear.sink, PortDirection::Inlet).then_some(&tear.sink);
        render_tear_location(ui, tear, source, sink, zh);
    });
}

fn render_tear_location(
    ui: &mut egui::Ui,
    tear: &TearSpecification,
    source: Option<&DiagnosticPortTarget>,
    sink: Option<&DiagnosticPortTarget>,
    zh: bool,
) {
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
    MissingStream(&'a TearSpecification),
    Outside(&'a TearSpecification),
    RemainingCycle {
        tear: &'a TearSpecification,
        members: &'a [UnitId],
    },
    UnsupportedDirection(&'a TearSpecification),
    Multiple(Option<OpposingTears<'a>>),
}

impl<'a> TearIssue<'a> {
    pub(super) fn from_diagnostic(
        workspace: &'a WorkspaceState,
        context: &'a RfErrorContext,
    ) -> Option<Self> {
        let applied = workspace.flow_plan.current();
        let FlowPlanConfiguration::Partitioned(options) = applied else {
            return None;
        };
        let members = context.related_unit_ids();
        match context.diagnostic_code()? {
            "solver.partitioned.missing_tear" => Some(Self::Missing(members)),
            "solver.partitioned.missing_tear_stream" => {
                let tear = diagnosed_tear(applied, context)?;
                (!workspace
                    .document
                    .flowsheet
                    .streams
                    .contains_key(&tear.stream_id))
                .then_some(Self::MissingStream(tear))
            }
            "solver.partitioned.outside_tear" => {
                tear_with_reported_ports(workspace, context).map(Self::Outside)
            }
            "solver.partitioned.remaining_cycle" => {
                // The solver reports the cut and the original block, not a path through
                // the remaining cycle. Its ports come from the applied, connected stream.
                Some(Self::RemainingCycle {
                    tear: bound_tear(workspace, context)?,
                    members,
                })
            }
            "solver.partitioned.multiple_tears" => Some(Self::Multiple(
                OpposingTears::from_diagnostic(workspace, context, &options.tears),
            )),
            "solver.partitioned.unsupported_recycle" => {
                // Other unsupported block shapes share this code. Confirm the actual forward edge.
                let tear = tear_with_reported_ports(workspace, context)?;
                let units = &workspace.document.flowsheet.units;
                (units.get(&tear.source.unit_id)?.kind == BuiltinUnitKind::Mixer.as_str()
                    && units.get(&tear.sink.unit_id)?.kind == BuiltinUnitKind::Splitter.as_str())
                .then_some(Self::UnsupportedDirection(tear))
            }
            _ => None,
        }
    }

    pub(super) fn summary(&self, zh: bool) -> String {
        match self {
            Self::Missing(members) => {
                let members = block_members(members, zh);
                if zh {
                    format!("循环块缺少撕裂流股绑定（{members}）")
                } else {
                    format!("Missing tear stream binding for cyclic block ({members})")
                }
            }
            Self::MissingStream(tear) => {
                if zh {
                    format!("撕裂流股 {} 不存在", tear.stream_id)
                } else {
                    format!("Tear stream {} does not exist", tear.stream_id)
                }
            }
            Self::Outside(tear) => {
                if zh {
                    format!("撕裂流股位于循环块外（{}）", tear.stream_id)
                } else {
                    format!("Tear stream outside a cyclic block ({})", tear.stream_id)
                }
            }
            Self::RemainingCycle { tear, .. } => {
                if zh {
                    format!("切开 {} 后仍有循环依赖", tear.stream_id)
                } else {
                    format!("A cycle remains after cutting {}", tear.stream_id)
                }
            }
            Self::UnsupportedDirection(tear) => {
                if zh {
                    format!("撕裂方向不受支持（{}）", tear.stream_id)
                } else {
                    format!("Unsupported tear direction ({})", tear.stream_id)
                }
            }
            Self::Multiple(pair) => {
                let limit = tr(
                    zh,
                    "同一循环块只能绑定一条撕裂流股",
                    "Only one tear stream per cyclic block",
                );
                let Some(pair) = pair else {
                    return limit.to_owned();
                };
                let returning = &pair.returning.stream_id;
                let forward = &pair.forward.stream_id;
                if zh {
                    format!("{limit}（{returning}、{forward}）")
                } else {
                    format!("{limit} ({returning}, {forward})")
                }
            }
        }
    }

    fn render_readiness(&self, ui: &mut egui::Ui, zh: bool) {
        // The plan panel lists the stream separately alongside its confirmed ports.
        if !matches!(self, Self::Outside(_)) {
            ui.label(self.summary(zh));
        }
        match self {
            Self::Outside(tear) => {
                ui.label(tr(
                    zh,
                    "撕裂流股位于循环块外。",
                    "The tear stream is outside a cyclic block.",
                ));
                render_tear_location(ui, tear, Some(&tear.source), Some(&tear.sink), zh);
            }
            Self::RemainingCycle { tear, members } => {
                ui.label(format!(
                    "{}  {}",
                    tr(zh, "原循环块成员", "Original block members"),
                    block_members(members, zh)
                ));
                render_tear_ports(ui, Some(&tear.source), Some(&tear.sink), zh);
            }
            Self::UnsupportedDirection(tear) => {
                ui.label(tr(
                    zh,
                    "撕裂流股须从 Splitter.outlet_a 返回 Mixer 入口。",
                    "The tear stream must return from Splitter.outlet_a to a Mixer inlet.",
                ));
                render_tear_ports(ui, Some(&tear.source), Some(&tear.sink), zh);
            }
            Self::Multiple(Some(pair)) => {
                for (label, tear) in [
                    (tr(zh, "回流", "Return"), pair.returning),
                    (tr(zh, "正向", "Forward"), pair.forward),
                ] {
                    ui.label(format!(
                        "{label}  {}.{} → {} → {}.{}",
                        tear.source.unit_id,
                        tear.source.port_name,
                        tear.stream_id,
                        tear.sink.unit_id,
                        tear.sink.port_name,
                    ));
                }
            }
            Self::Missing(_) | Self::MissingStream(_) | Self::Multiple(None) => {}
        }
    }

    fn render_hint(
        &self,
        ui: &mut egui::Ui,
        workspace: &WorkspaceState,
        members: &[UnitId],
        after_removal: &mut Option<(FlowPlanGeneration, RfResult<()>)>,
        zh: bool,
    ) {
        // The draft changes only the instruction, never the applied plan's status.
        let draft = workspace.flow_plan.draft();
        let candidate = draft.map_or(workspace.flow_plan.current(), |d| d.candidate());
        let FlowPlanConfiguration::Partitioned(options) = candidate else {
            return;
        };
        let can_remove = !draft.is_some_and(|d| d.has_modified_numbers());
        let binding =
            |tear: &TearSpecification| options.tears.iter().find(|t| t.stream_id == tear.stream_id);
        match self {
            Self::RemainingCycle { .. } => {
                ui.label(tr(
                    zh,
                    "每个循环块只支持一条撕裂绑定。若要串联回流，先核对块间的单向连接，再检查各块的回流绑定。",
                    "Each cyclic block supports one tear. For serial recycle, check the one-way flow between blocks, then review each block's return binding.",
                ));
            }
            Self::Outside(tear) | Self::MissingStream(tear) => {
                if !can_remove {
                    return;
                }
                if let Some(bound) = binding(tear) {
                    if matches!(self, Self::Outside(_))
                        && bound.source == tear.source
                        && bound.sink == tear.sink
                    {
                        render_remove_binding(ui, tear, zh);
                    }
                } else {
                    render_after_removal(ui, workspace, tear, after_removal, zh);
                }
            }
            Self::Multiple(Some(pair)) => pair.render_hint(ui, &options.tears, can_remove, zh),
            Self::Multiple(None) => {}
            Self::UnsupportedDirection(tear) if binding(tear).is_some() => {
                if can_remove {
                    render_remove_binding(ui, tear, zh);
                }
            }
            Self::Missing(_) | Self::UnsupportedDirection(_) => {
                let has_binding = draft.is_some()
                    && options.tears.iter().any(|tear| {
                        members.contains(&tear.source.unit_id)
                            && members.contains(&tear.sink.unit_id)
                    });
                ui.label(if has_binding {
                    tr(
                        zh,
                        "草稿中已有该块的绑定。核对流股和端口后，点「应用计划」。",
                        "The draft contains a binding in this block. Check the stream and ports, then select Apply plan.",
                    )
                } else {
                    tr(
                        zh,
                        "在「添加撕裂流股绑定…」中选择该块的回流流股，再点「应用计划」。",
                        "Use Add a tear stream binding… to select the return stream for this block, then select Apply plan.",
                    )
                });
            }
        }
    }
}

fn block_members(members: &[UnitId], zh: bool) -> String {
    members
        .iter()
        .map(UnitId::as_str)
        .collect::<Vec<_>>()
        .join(tr(zh, "、", ", "))
}

fn render_after_removal(
    ui: &mut egui::Ui,
    workspace: &WorkspaceState,
    tear: &TearSpecification,
    checked: &mut Option<(FlowPlanGeneration, RfResult<()>)>,
    zh: bool,
) {
    // The transfer endpoints do not identify a missing block. Check the remaining
    // bindings once per draft within this applied plan and engineering graph.
    let Some(draft) = workspace.flow_plan.draft() else {
        return;
    };
    let generation = workspace.flow_plan.draft_generation();
    if checked
        .as_ref()
        .is_some_and(|(previous, _)| previous != generation)
    {
        *checked = None;
    }
    let (_, result) = checked.get_or_insert_with(|| {
        (
            generation.clone(),
            draft
                .candidate()
                .validate_for(&workspace.document.flowsheet),
        )
    });
    match result {
        Ok(()) => {
            let stream = &tear.stream_id;
            ui.label(if zh {
                format!("草稿已移除 {stream} 的绑定。核对后，点「应用计划」。")
            } else {
                format!("The draft removes the {stream} binding. Check the plan, then select Apply plan.")
            });
        }
        Err(error)
            if error.context().diagnostic_code() == Some("solver.partitioned.missing_tear") =>
        {
            let members = block_members(error.context().related_unit_ids(), zh);
            ui.label(if zh {
                format!("草稿中的循环块（{members}）缺少绑定。请在「添加撕裂流股绑定…」中选择回流流股。")
            } else {
                format!("The draft needs a return stream for cyclic block ({members}). Use Add a tear stream binding… to select it.")
            });
        }
        Err(_) => {}
    }
}

pub(super) struct OpposingTears<'a> {
    returning: &'a TearSpecification,
    forward: &'a TearSpecification,
}

impl<'a> OpposingTears<'a> {
    fn from_diagnostic(
        workspace: &'a WorkspaceState,
        context: &RfErrorContext,
        tears: &'a [TearSpecification],
    ) -> Option<Self> {
        // multiple_tears identifies the second binding encountered, which can be the return.
        // Its unit targets are just the two endpoints, not necessarily the entire cyclic block.
        let reported = tear_with_reported_ports(workspace, context)?;
        let members = context.related_unit_ids();
        let mut between = tears
            .iter()
            .filter(|t| members.contains(&t.source.unit_id) && members.contains(&t.sink.unit_id));
        let other = between.next()?;
        if between.next()?.stream_id != reported.stream_id
            || between.next().is_some()
            || other.stream_id == reported.stream_id
            || other.source.unit_id != reported.sink.unit_id
            || other.sink.unit_id != reported.source.unit_id
            || !recycle_review::tear_is_bound(workspace, other)
        {
            return None;
        }
        let flow = &workspace.document.flowsheet;
        let (returning, forward) = if tear_bindings::is_splitter_return(flow, reported) {
            (reported, other)
        } else if tear_bindings::is_splitter_return(flow, other) {
            (other, reported)
        } else {
            return None;
        };
        (forward.source.port_name == "outlet" && forward.sink.port_name == "inlet")
            .then_some(Self { returning, forward })
    }

    fn render_hint(
        &self,
        ui: &mut egui::Ui,
        tears: &[TearSpecification],
        can_remove: bool,
        zh: bool,
    ) {
        let binding =
            |expected: &TearSpecification| tears.iter().find(|t| t.stream_id == expected.stream_id);
        let returning = binding(self.returning);
        let forward = binding(self.forward);
        // A draft may change vector policies, but a different port is a different binding.
        for (actual, expected) in [(returning, self.returning), (forward, self.forward)] {
            if let Some(tear) = actual
                && (tear.source != expected.source || tear.sink != expected.sink)
            {
                return;
            }
        }
        let stream = &self.returning.stream_id;
        if forward.is_some() {
            if !can_remove {
                return;
            }
            if returning.is_some() {
                ui.label(if zh {
                    format!("保留 {stream} 的绑定。")
                } else {
                    format!("Keep {stream} bound.")
                });
            }
            render_remove_binding(ui, self.forward, zh);
        } else if returning.is_some() {
            ui.label(if zh {
                format!("草稿已保留 {stream} 的绑定。核对端口后，点「应用计划」。")
            } else {
                format!("The draft keeps {stream}. Check the ports, then select Apply plan.")
            });
        } else {
            ui.label(if zh {
                format!("在「添加撕裂流股绑定…」中选择 {stream}，再点「应用计划」。")
            } else {
                format!("Select {stream} in Add a tear stream binding…, then select Apply plan.")
            });
        }
    }
}

fn render_remove_binding(ui: &mut egui::Ui, tear: &TearSpecification, zh: bool) {
    let stream = &tear.stream_id;
    ui.label(if zh {
        format!("在 {stream} 下点「移除此绑定」，保留流股连接。")
    } else {
        format!("Select Remove binding for {stream}. Keep the stream connected.")
    });
}

fn tear_with_reported_ports<'a>(
    workspace: &'a WorkspaceState,
    context: &RfErrorContext,
) -> Option<&'a TearSpecification> {
    let tear = bound_tear(workspace, context)?;
    (context.related_unit_ids().len() == 2
        && context.related_port_targets().contains(&tear.source)
        && context.related_port_targets().contains(&tear.sink))
    .then_some(tear)
}

fn bound_tear<'a>(
    workspace: &'a WorkspaceState,
    context: &RfErrorContext,
) -> Option<&'a TearSpecification> {
    let tear = diagnosed_tear(workspace.flow_plan.current(), context)?;
    let members = context.related_unit_ids();
    (members.contains(&tear.source.unit_id)
        && members.contains(&tear.sink.unit_id)
        && recycle_review::tear_is_bound(workspace, tear))
    .then_some(tear)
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
