//! Predict scheduling from a private edit. No file reads, run tickets, solver,
//! or mutations to the live workspace. The real Apply always revalidates.
use super::*;
use locale::tr;
use rf_types::UnitId;
use rf_ui::pr76_edit::Specification;

#[derive(Default)]
pub(in crate::studio_gui_shell) struct SpecPreview {
    cached: Option<(Inputs, Specification, Candidate)>,
}

enum Candidate {
    Unchanged,
    Rejected(String),
    Incomplete,
    Ready,
}

pub(in crate::studio_gui_shell) struct ApplyHint {
    pub enabled: bool,
    pub label: &'static str,
    pub summary: String,
}

impl SpecPreview {
    // One cache per unit draft. Keep only the preflight verdict, never a
    // workspace copy, and reconsider pending edits and mode on every paint.
    pub(in crate::studio_gui_shell) fn hint(
        &mut self,
        app: &ReadyAppState,
        unit: &UnitId,
        spec: Specification,
    ) -> ApplyHint {
        let l = app.locale;
        let apply = tr(l, "应用", "Apply");
        if app.pr76_workspace_pending() {
            // The real command explains conflicts and retains the entire draft.
            return ApplyHint {
                enabled: true,
                label: apply,
                summary: tr(
                    l,
                    "请先完成或放弃检查器、画布或计划编辑。",
                    "Resolve inspector, canvas or plan edits first.",
                )
                .into(),
            };
        }
        let inputs = current_inputs(app);
        if !self
            .cached
            .as_ref()
            .is_some_and(|(old, value, _)| old.matches(&inputs) && *value == spec)
        {
            let candidate = preview(app, unit, &spec, inputs.binding().is_some());
            self.cached = Some((inputs, spec, candidate));
        }
        let (_, _, candidate) = self.cached.as_ref().expect("checked candidate");
        let (label, summary) = match candidate {
            Candidate::Rejected(reason) => {
                return ApplyHint {
                    enabled: false,
                    label: apply,
                    summary: reason.clone(),
                };
            }
            Candidate::Unchanged => {
                return ApplyHint {
                    enabled: false,
                    label: apply,
                    summary: String::new(),
                };
            }
            _ if app.pr76_auto.session.state().mode == Mode::Paused => (
                tr(l, "仅应用", "Apply only"),
                tr(
                    l,
                    "已暂停。应用后需手动恢复自动计算。",
                    "Paused. Resume automatic runs after applying.",
                ),
            ),
            Candidate::Incomplete => (
                apply,
                tr(
                    l,
                    "应用后仍有待检查的输入，暂不复算。",
                    "Inputs still need attention. No run yet.",
                ),
            ),
            // The active form is temporarily out of the editor's entries.
            _ if app.pr76_specs.pending_count() != 0 => (
                apply,
                tr(
                    l,
                    "还有其他规格草稿，处理完后再自动计算。",
                    "Resolve other specification drafts before automatic calculation.",
                ),
            ),
            _ if app.pr76_basis.validating() => (
                apply,
                tr(
                    l,
                    "应用后等待物性包校验通过再计算。",
                    "Calculation waits for package validation.",
                ),
            ),
            Candidate::Ready => (
                tr(l, "应用并复算", "Apply and recalculate"),
                tr(
                    l,
                    "应用后自动复算。",
                    "Recalculates automatically after applying.",
                ),
            ),
        };
        ApplyHint {
            enabled: true,
            label,
            summary: summary.into(),
        }
    }
}

fn preview(app: &ReadyAppState, unit: &UnitId, spec: &Specification, bound: bool) -> Candidate {
    let mut copy = app.platform_host.modeling_inputs().clone();
    let expected = copy.workspace.project_departure_checkpoint();
    let at = copy.workspace.document.metadata.updated_at;
    match copy.apply_pr76_specification(&expected, unit, spec.clone(), at) {
        Ok(false) => return Candidate::Unchanged,
        Err(error) => return Candidate::Rejected(error.to_string()),
        Ok(true) => {}
    }
    let w = &copy.workspace;
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = w.flow_plan.current() else {
        unreachable!("PR76 specification requires a PR76 plan")
    };
    if preflight::check(&w.document.flowsheet, heat_duties_w, bound).is_ok() {
        Candidate::Ready
    } else {
        Candidate::Incomplete
    }
}
