use super::*;
use egui::accesskit::{Node, NodeId, Role};
use radishflow_studio::{
    StudioRunId, StudioRunOutcome, WorkspaceRunCancelReason, WorkspaceRunPhase,
};
use rf_ui::result_query::FlowResultView;
use rf_ui::{FlowResultRecord, FlowRunDiscardReason, FlowRunDisposition, FlowRunId};

struct CancellationLabels {
    cancel: &'static str,
    preparation: &'static str,
    waiting: &'static str,
    log: &'static str,
    discarded: &'static str,
    reason: &'static str,
}

impl CancellationLabels {
    fn for_locale(locale: StudioShellLocale) -> Self {
        match locale {
            StudioShellLocale::En => Self {
                cancel: "Cancel this run",
                preparation: "Preparing",
                waiting: "Cancelling · waiting for the current calculation",
                log: "Run log",
                discarded: "Cancelled · Result not accepted",
                reason: "Cancelled by user",
            },
            StudioShellLocale::ZhCn => Self {
                cancel: "取消本次运行",
                preparation: "准备中",
                waiting: "正在取消 · 等待当前计算结束",
                log: "运行日志",
                discarded: "已取消 · 结果未接收",
                reason: "用户取消",
            },
        }
    }
}

pub(super) fn verify_cancel_button(app: &mut ReadyAppState) {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let labels = CancellationLabels::for_locale(app.locale);
    dispatch_shortcut_for_test(app, egui::Key::F5, egui::Modifiers::NONE);
    drain(app, &ctx);
    let (snapshot, baseline) = current(app);
    let previous = snapshot.clone();
    let baseline = baseline.clone();
    let revision = app.platform_host.document().revision;

    dispatch_shortcut_for_test(app, egui::Key::F5, egui::Modifiers::NONE);
    let owner = app.background_runs.as_ref().unwrap().clone();
    let activity = owner.borrow().activity().unwrap();
    let StudioRunId::Flow(cancelled) = activity.id else {
        panic!("expected an active flowsheet run");
    };
    assert_ne!(cancelled, baseline);
    assert_eq!(activity.phase, WorkspaceRunPhase::Preparing);
    // Keep the owner from granting Ready while exercising the activity controls.
    let preparing = activity_frame(app, &ctx, vec![]);
    assert_drawn(&preparing, labels.preparation);
    click_activity_button(app, &ctx, &preparing, labels.cancel);
    let waiting = activity_frame(app, &ctx, vec![]);
    assert_drawn(&waiting, labels.waiting);
    assert!(activity_button(&waiting, labels.cancel).1.is_disabled());
    assert_eq!(
        owner.borrow().activity().unwrap().phase,
        WorkspaceRunPhase::CancelRequested
    );
    assert!(!app.background_command_enabled("run_panel.run_manual"));
    assert!(owner.borrow().flow_run_summary(&cancelled).is_none());
    assert_eq!(current(app), (&previous, &baseline));

    click_activity_button(app, &ctx, &waiting, labels.log);
    assert!(app.background_run_details_open);
    drain(app, &ctx);
    assert_eq!(current(app), (&previous, &baseline));
    {
        let owner = owner.borrow();
        let terminal = owner.history().back().unwrap();
        assert_eq!(terminal.activity.id, StudioRunId::Flow(cancelled.clone()));
        assert_eq!(terminal.outcome, StudioRunOutcome::Cancelled);
        assert_eq!(
            terminal.cancellation,
            Some(WorkspaceRunCancelReason::UserRequested)
        );
        assert!(!terminal.applied);
        let summary = owner.flow_run_summary(&cancelled).unwrap();
        assert!(summary.started_at.is_none());
        assert_eq!(
            summary.disposition,
            FlowRunDisposition::Discarded(FlowRunDiscardReason::AcceptanceRevoked)
        );
    }
    let history = egui::Context::default().run(frame_input(vec![]), |ctx| app.update(ctx));
    assert_drawn(&history, &format!("#{} ·", activity.number));
    assert_drawn(&history, labels.discarded);
    assert_drawn(&history, labels.reason);

    dispatch_shortcut_for_test(app, egui::Key::F5, egui::Modifiers::NONE);
    drain(app, &ctx);
    let (latest, rerun) = current(app);
    assert_ne!(rerun, &cancelled);
    assert_eq!(latest.sequence, previous.sequence + 1);
    assert_eq!(latest.streams, previous.streams);
    assert_eq!(app.platform_host.document().revision, revision);
}

fn current(app: &ReadyAppState) -> (&FlowResultRecord, &FlowRunId) {
    let FlowResultView::Current { snapshot, origin } =
        app.platform_host.modeling_inputs().workspace.flow_result()
    else {
        panic!("expected a current result");
    };
    (snapshot, &origin.execution().unwrap().run_id)
}

fn frame_input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280., 858.),
        )),
        focused: true,
        events,
        ..Default::default()
    }
}

fn activity_frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(frame_input(events), |ctx| {
        app.render_background_activity(ctx)
    })
}

fn click_activity_button(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    output: &egui::FullOutput,
    label: &str,
) {
    let (id, button) = activity_button(output, label);
    assert!(!button.is_disabled());
    activity_frame(app, ctx, vec![super::super::reconnect_picker::click(id)]);
}

fn activity_button<'a>(output: &'a egui::FullOutput, label: &str) -> (NodeId, &'a Node) {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find_map(|(id, node)| {
            (node.role() == Role::Button && node.label() == Some(label)).then_some((*id, node))
        })
        .unwrap_or_else(|| panic!("expected activity button {label}"))
}

fn assert_drawn(frame: &egui::FullOutput, expected: &str) {
    let texts: Vec<_> = rendered_text_rects(frame)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert!(
        texts.iter().any(|text| text.contains(expected)),
        "missing {expected:?} in {texts:?}"
    );
}
