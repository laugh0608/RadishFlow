mod reopen;

use super::super::tests::{ready_app_state, synced_workspace_config};
use super::*;
use radishflow_studio::design_specifications::{CompositionInput, forward::Restoration};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn example(name: &str) -> ReadyAppState {
    let mut config = synced_workspace_config();
    config.project_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../examples/flowsheets/fixed-tp-{name}-binary-hydrocarbon.rfproj.json"
    ));
    let mut app = ready_app_state(&config);
    app.screen = StudioShellScreen::Run;
    app.locale = StudioShellLocale::En;
    app.enable_background_runs();
    app.design_spec.reset(app.platform_host.modeling_inputs());
    app
}

fn settle(app: &mut ReadyAppState) {
    let ctx = egui::Context::default();
    let start = Instant::now();
    while app.design_spec.busy() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "worker did not settle"
        );
        app.poll_background_runs(&ctx);
        app.poll_design(&ctx);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn perform(app: &mut ReadyAppState, command: Command) {
    app.design_action(command);
    settle(app);
    let s = app.design_spec.session.as_ref().unwrap().borrow();
    assert!(s.problem().is_none(), "{command:?} {:?}", s.problem());
}

fn target(app: &mut ReadyAppState, value: f64) {
    let mut s = app.design_spec.session.as_ref().unwrap().borrow_mut();
    s.edit(|t, _| {
        t.edit(|settings| settings.target = CompositionInput::MolPerMol(value));
        true
    });
    app.design_spec.editor = Some(editor::Editor::new(s.task()));
}

fn candidate(app: &mut ReadyAppState) {
    perform(app, Command::Check);
    perform(app, Command::Start);
    let s = app.design_spec.session.as_ref().unwrap().borrow();
    s.report().unwrap().outcome().unwrap();
}

#[test]
fn both_starting_plans_adopt_once_restore_and_verify_a_fresh_forward_run() {
    for (name, applied) in [("cross-recycle", false), ("product-composition", true)] {
        let mut app = example(name);
        let s = app.design_spec.session.clone().unwrap();
        let plan = app
            .platform_host
            .modeling_inputs()
            .workspace
            .flow_plan
            .current()
            .clone();
        if !applied {
            target(&mut app, 0.35);
        }
        candidate(&mut app);
        perform(&mut app, Command::Preview);
        let alpha = s.borrow().preview().unwrap().diff().proposed;
        assert!((alpha - 0.5).abs() < 1e-7);
        perform(&mut app, Command::Confirm);
        assert_eq!(
            app.platform_host
                .modeling_inputs()
                .workspace
                .flow_plan
                .current(),
            &plan
        );
        assert!(s.borrow().report().is_none());
        assert!(!app.background_busy());
        perform(&mut app, Command::Restore);
        assert_eq!(
            matches!(
                s.borrow().forward().unwrap().restored(),
                Some(Restoration::RemovedComposition { .. })
            ),
            applied
        );
        assert!(!app.background_busy());
        perform(&mut app, Command::RunForward);
        assert!(
            s.borrow()
                .forward()
                .unwrap()
                .result()
                .unwrap()
                .1
                .unwrap()
                .meets_target()
        );
        assert!(DesignTask::can_import(app.platform_host.modeling_inputs()));
        app.design_spec.reset(app.platform_host.modeling_inputs());
        perform(&mut app, Command::FromResult);
        let imported = app.design_spec.session.as_ref().unwrap().borrow();
        assert!((imported.observed().unwrap() - 0.35).abs() < 1e-7);
        assert_eq!(imported.task().settings().target, CompositionInput::Empty);
        let reading = imported.observed();
        drop(imported);
        app.design_action(Command::Check);
        app.design_action(Command::Cancel);
        settle(&mut app);
        app.poll_design(&egui::Context::default());
        let cancelled = app.design_spec.session.as_ref().unwrap().borrow();
        assert!(cancelled.cancelled() && cancelled.problem().is_none());
        assert_eq!(cancelled.observed(), reading);
    }
}

#[test]
fn cancel_during_binding_trial_confirmation_and_host_replacement_drains_the_slot() {
    let mut app = example("product-composition");
    let input = app
        .platform_host
        .modeling_inputs()
        .workspace
        .document
        .clone();
    let s = app.design_spec.session.clone().unwrap();
    for cmd in [Command::Check, Command::Start, Command::Confirm] {
        if cmd == Command::Start {
            perform(&mut app, Command::Check);
        }
        if cmd == Command::Confirm {
            candidate(&mut app);
            perform(&mut app, Command::Preview);
        }
        app.design_action(cmd);
        assert!(app.background_busy());
        app.design_action(Command::Cancel);
        assert!(app.background_busy());
        settle(&mut app);
        assert!(!app.background_busy());
        assert_eq!(
            input,
            app.platform_host.modeling_inputs().workspace.document
        );
        assert!(s.borrow().forward().is_none());
    }
    app.design_action(Command::Check);
    let next = example("cross-recycle");
    app.replace_background_host(next.platform_host);
    settle(&mut app);
    assert!(app.design_spec.session.is_none());
    assert!(!app.background_busy());
    assert!(s.borrow().cancelled());
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn frame(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 720.),
            )),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| app.update(ctx),
    )
}

fn click_text(app: &mut ReadyAppState, ctx: &egui::Context, label: &str) {
    frame(app, ctx, vec![]);
    let out = frame(app, ctx, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(app, ctx, vec![egui::Event::PointerMoved(pos), button(true)]);
    frame(app, ctx, vec![button(false)]);
}

#[test]
fn shortcuts_and_default_cancel_do_not_dispatch_a_formal_run_or_accept_a_stale_dialog() {
    let mut app = example("product-composition");
    let s = app.design_spec.session.clone().unwrap();
    let ctx = egui::Context::default();
    let input = app
        .platform_host
        .modeling_inputs()
        .workspace
        .document
        .clone();
    frame(&mut app, &ctx, vec![key(egui::Key::F5)]);
    settle(&mut app);
    assert!(s.borrow().checked().is_some(), "{:?}", s.borrow().problem());
    frame(&mut app, &ctx, vec![key(egui::Key::F5)]);
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    settle(&mut app);
    assert!(s.borrow().cancelled());
    assert!(s.borrow().report().is_none());
    candidate(&mut app);
    click_text(&mut app, &ctx, "Review candidate");
    settle(&mut app);
    assert!(app.design_spec.confirming());
    let stale = Request::new(&s, Command::Confirm, FlowEditAccess::Editable, false);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    assert!(!app.design_spec.confirming());
    assert_eq!(
        input,
        app.platform_host.modeling_inputs().workspace.document
    );
    perform(&mut app, Command::Preview);
    assert!(
        app.platform_host
            .background_run_action(StudioBackgroundRunAction::Design(stale))
            .is_err()
    );
    assert!(app.design_spec.confirming());
    app.design_action(Command::Confirm);
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    settle(&mut app);
    assert_eq!(
        input,
        app.platform_host.modeling_inputs().workspace.document
    );
    assert!(s.borrow().report().is_some());
    perform(&mut app, Command::Preview);
    click_text(&mut app, &ctx, "Confirm adoption");
    settle(&mut app);
    assert!(s.borrow().forward().is_some());
    assert_ne!(
        input,
        app.platform_host.modeling_inputs().workspace.document
    );
}

#[test]
fn failed_trial_links_back_to_target_and_an_edit_revokes_the_report() {
    let mut app = example("cross-recycle");
    let ctx = egui::Context::default();
    let session = app.design_spec.session.clone().unwrap();
    target(&mut app, 0.45);
    perform(&mut app, Command::Check);
    perform(&mut app, Command::Start);
    assert!(session.borrow().report().unwrap().outcome().is_err());
    click_text(&mut app, &ctx, "Edit target");
    frame(&mut app, &ctx, vec![]);
    assert!(ctx.memory(|m| m.has_focus(egui::Id::new(("design-spec", "target")))));
    frame(&mut app, &ctx, vec![egui::Event::Text("0".into())]);
    assert!(session.borrow().report().is_none());
}

#[test]
fn expanded_variable_browser_owns_keys_and_blocks_deferred_review() {
    let mut app = example("product-composition");
    let ctx = egui::Context::default();
    let s = app.design_spec.session.clone().unwrap();
    candidate(&mut app);
    app.design_action(Command::Preview);
    app.open_variable_browser();
    settle(&mut app);
    assert!(!app.design_spec.confirming());
    assert!(s.borrow().cancelled());
    app.design_spec.reset(app.platform_host.modeling_inputs());
    frame(&mut app, &ctx, vec![key(egui::Key::F5)]);
    settle(&mut app);
    assert!(
        app.design_spec
            .session
            .as_ref()
            .unwrap()
            .borrow()
            .checked()
            .is_none()
    );
}

#[test]
fn cancel_forward_then_retry_and_reject_old_results_after_an_input_undo() {
    let mut app = example("product-composition");
    let ctx = egui::Context::default();
    let s = app.design_spec.session.clone().unwrap();
    candidate(&mut app);
    for cmd in [Command::Preview, Command::Confirm, Command::Restore] {
        perform(&mut app, cmd);
    }
    app.design_action(Command::RunForward);
    assert!(s.borrow().forward_pending());
    app.design_action(Command::Cancel);
    settle(&mut app);
    assert!(s.borrow().forward().unwrap().result().unwrap().1.is_none());
    perform(&mut app, Command::RunForward);
    assert!(
        s.borrow()
            .forward()
            .unwrap()
            .result()
            .unwrap()
            .1
            .unwrap()
            .meets_target()
    );
    app.dispatch_ui_command("edit.undo");
    app.poll_design(&ctx);
    let session = s.borrow();
    assert!(session.forward().unwrap().stale());
    assert!(session.forward().unwrap().result().is_none());
}

#[test]
fn narrow_task_column_fits_controls_editor_and_full_candidate_in_both_languages() {
    let mut app = example("product-composition");
    candidate(&mut app);
    for locale in [StudioShellLocale::ZhCn, StudioShellLocale::En] {
        app.locale = locale;
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(300.);
                    assert!(app.render_design_page(ui));
                    assert!(ui.min_rect().width() <= 300., "{:?}", ui.min_rect());
                });
            });
        });
    }
}
