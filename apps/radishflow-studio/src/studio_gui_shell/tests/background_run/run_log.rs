use super::*;
use crate::studio_gui_shell::background_run::START_PAUSED;

fn drawer_text(app: &mut ReadyAppState, message: Option<&str>) -> String {
    app.run_log_origin = Some(RunLogOrigin::ExecutionTrace);
    let mut window = app.platform_host.snapshot().window_model();
    if let Some(message) = message {
        window.runtime.log_entries.push(rf_ui::AppLogEntry {
            level: rf_ui::AppLogLevel::Warning,
            message: message.into(),
        });
    }
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        app.render_bottom_drawer(ctx, &window);
    });
    rendered_text_rects(&output)
        .into_iter()
        .map(|(text, _)| text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn run_log_empty_state_accounts_for_receipts_and_application_messages() {
    for locale in [StudioShellLocale::ZhCn, StudioShellLocale::En] {
        let mut app = flow_app();
        app.locale = locale;
        let empty = locale.text(ShellText::NoRuntimeLog);
        let (history, accepted, cancelled) = match locale {
            StudioShellLocale::ZhCn => ("最近运行", "计算已返回 · 已接收", "已取消 · 结果未接收"),
            StudioShellLocale::En => (
                "Recent runs",
                "Calculation returned · Accepted",
                "Cancelled · Result not accepted",
            ),
        };
        let before = drawer_text(&mut app, None);
        assert!(
            before.contains(empty) && !before.contains(history),
            "{before}"
        );
        let message = "example application message";
        let log_line = format!("[warn] {message}");
        let message_only = drawer_text(&mut app, Some(message));
        assert!(message_only.contains(&log_line) && !message_only.contains(empty));

        app.dispatch_ui_command(START_PAUSED);
        let paused = wait_for_unit(&mut app, 1);
        app.background_action(Action::Cancel(paused.id));
        drain(&mut app);
        let receipt = drawer_text(&mut app, None);
        assert!(
            receipt.contains(history) && receipt.contains(cancelled),
            "{receipt}"
        );
        assert!(!receipt.contains(empty), "{receipt}");
        let both = drawer_text(&mut app, Some(message));
        assert!(
            both.contains(cancelled) && both.contains(&log_line) && !both.contains(empty),
            "{both}"
        );

        start_flow(&mut app);
        drain(&mut app);
        let rerun = drawer_text(&mut app, None);
        assert!(
            rerun.contains(accepted) && rerun.contains(cancelled) && !rerun.contains(empty),
            "{rerun}"
        );
    }
}
