//! Presentation only. The shared draft owns preview validation and caching.
use super::*;
use locale::tr;
use radishflow_studio::pr76_edit_session::specs::Preview;

pub(in crate::studio_gui_shell) struct ApplyHint {
    pub enabled: bool,
    pub label: &'static str,
    pub summary: String,
}

pub(in crate::studio_gui_shell) fn hint(
    l: StudioShellLocale,
    verdict: Preview,
    paused: bool,
    other_drafts: bool,
    validating: bool,
) -> ApplyHint {
    let apply = tr(l, "应用", "Apply");
    let (label, summary) = match verdict {
        Preview::PendingEdits => {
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
        Preview::Rejected(reason) => {
            return ApplyHint {
                enabled: false,
                label: apply,
                summary: reason.to_string(),
            };
        }
        Preview::Unchanged => {
            return ApplyHint {
                enabled: false,
                label: apply,
                summary: String::new(),
            };
        }
        _ if paused => (
            tr(l, "仅应用", "Apply only"),
            tr(
                l,
                "已暂停。应用后需手动恢复自动计算。",
                "Paused. Resume automatic runs after applying.",
            ),
        ),
        Preview::Incomplete => (
            apply,
            tr(
                l,
                "应用后仍有待检查的输入，暂不复算。",
                "Inputs still need attention. No run yet.",
            ),
        ),
        _ if other_drafts => (
            apply,
            tr(
                l,
                "还有其他规格草稿，处理完后再自动计算。",
                "Resolve other specification drafts before automatic calculation.",
            ),
        ),
        _ if validating => (
            apply,
            tr(
                l,
                "应用后等待物性包校验通过再计算。",
                "Calculation waits for package validation.",
            ),
        ),
        Preview::Ready => (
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
