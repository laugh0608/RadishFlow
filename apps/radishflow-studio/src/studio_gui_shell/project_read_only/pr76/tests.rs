//! Exercise the desktop renderer, routing and real worker without launching a window.
use super::*;
use crate::studio_gui_shell::{
    ProjectFilePicker, ResultExportFormat, StudioGuiEvent,
    tests::{ready_app_state, synced_workspace_config},
};
use egui::accesskit::{Action as AccessAction, ActionRequest, NodeId, Role, TreeUpdate};
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "rf-pr76-egui-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        for name in [
            "acyclic.rfproj.json",
            "recycle.rfproj.json",
            "full-manifest.json",
            "full-payload.json",
        ] {
            fs::copy(source.join(name), root.join(name)).unwrap();
        }
        Self(root)
    }

    fn inventory(&self) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                (path.clone(), fs::read(path).unwrap())
            })
            .collect()
    }

    fn open(&self, name: &str) -> (ReadyAppState, egui::Context) {
        let mut config = synced_workspace_config();
        config.project_path = self.0.join(name);
        let mut app = ready_app_state(&config);
        app.locale = Locale::En;
        app.project_file_picker = Box::new(Picker(self.0.clone()));
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        (app, ctx)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Picker(PathBuf);
impl ProjectFilePicker for Picker {
    fn pick_pr76_file(&mut self, title: &str, directory: &Path) -> Option<PathBuf> {
        assert_eq!(directory, self.0);
        match title {
            "Choose manifest" => Some(directory.join("full-manifest.json")),
            "Choose payload" => Some(directory.join("full-payload.json")),
            _ => panic!("unknown package action {title}"),
        }
    }
    fn pick_project_file(&mut self) -> Option<PathBuf> {
        panic!("project picker")
    }
    fn pick_save_project_file(&mut self) -> Option<PathBuf> {
        panic!("save picker")
    }
    fn pick_result_export_file(&mut self, _: ResultExportFormat) -> Option<PathBuf> {
        panic!("export picker")
    }
}

fn frame(app: &mut ReadyAppState, ctx: &egui::Context, event: Option<egui::Event>) -> TreeUpdate {
    let mut events: Vec<_> = event.into_iter().collect();
    if let Some(egui::Event::Key {
        key,
        physical_key,
        modifiers,
        ..
    }) = events.first().cloned()
    {
        events.push(egui::Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: false,
            repeat: false,
        });
    }
    frame_with_events(app, ctx, events)
}

fn frame_with_events(
    app: &mut ReadyAppState,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> TreeUpdate {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            events,
            focused: true,
            ..Default::default()
        },
        |ctx| app.update(ctx),
    )
    .platform_output
    .accesskit_update
    .unwrap()
}

fn labels(tree: &TreeUpdate) -> String {
    tree.nodes
        .iter()
        .flat_map(|(_, node)| [node.label(), node.value()].into_iter().flatten())
        .collect::<Vec<_>>()
        .join("\n")
}

fn button(tree: &TreeUpdate, title: &str) -> NodeId {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.role() == Role::Button && node.label().is_some_and(|label| label.contains(title))
        })
        .unwrap_or_else(|| panic!("missing {title}: {}", labels(tree)))
        .0
}

fn click(id: NodeId) -> egui::Event {
    egui::Event::AccessKitActionRequest(ActionRequest {
        target: id,
        action: AccessAction::Click,
        data: None,
    })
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

fn review(app: &ReadyAppState) -> &Review {
    app.read_only_project
        .as_ref()
        .unwrap()
        .pr76
        .as_ref()
        .unwrap()
}

fn choose(app: &mut ReadyAppState, ctx: &egui::Context) -> TreeUpdate {
    let tree = frame(app, ctx, None);
    assert!(review(app).session.package().is_none());
    frame(app, ctx, Some(key(egui::Key::F5)));
    assert!(app.pr76_run.is_none());
    for title in ["Choose manifest", "Choose payload"] {
        frame(app, ctx, Some(click(button(&tree, title))));
    }
    let tree = frame(app, ctx, None);
    assert!(review(app).files.complete(), "{}", labels(&tree));
    assert!(review(app).session.pending().is_none());
    assert!(review(app).session.package().is_none());
    tree
}

fn wait_for_reply(app: &ReadyAppState) {
    let worker = app.pr76_run.as_ref().expect("expected the PR76 worker");
    let until = Instant::now() + Duration::from_secs(10);
    while !worker.handle.is_finished() {
        assert!(Instant::now() < until, "PR76 worker timed out");
        thread::yield_now();
    }
}

fn finish(app: &mut ReadyAppState, ctx: &egui::Context) -> TreeUpdate {
    wait_for_reply(app);
    frame(app, ctx, None);
    assert!(!app.background_busy());
    frame(app, ctx, None)
}

#[test]
fn startup_selects_files_runs_and_reviews_without_writing_or_modifying_the_hidden_workspace() {
    let f = Fixture::new();
    let before = f.inventory();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    let retained = app.platform_host.document().clone();
    let tree = choose(&mut app, &ctx);
    let text = labels(&tree);
    for token in ["radishflow.acyclic-pr76/1", "35000 W", "comp-d"] {
        assert!(text.contains(token), "{text}");
    }
    frame(&mut app, &ctx, Some(click(button(&tree, "Run PR76"))));
    assert!(app.background_busy());
    let tree = finish(&mut app, &ctx);
    let text = labels(&tree);
    for token in [
        "Converged",
        "Streams",
        "Phases and composition",
        "Energy balance",
        "s-heated",
        // Same checked-in v17 run, rounded to the stream table's display precision.
        "354.382482",
        "4.878461",
        "5.121539",
        "synthetic-quaternary-v17",
        "sha256:",
    ] {
        assert!(text.contains(token), "missing {token}: {text}");
    }
    assert!(matches!(
        review(&app).session.result().unwrap().outcome,
        Ok(Pr76FlowExecutionOutcome::Acyclic(_))
    ));
    assert!(!app.request_save_project_as(f.0.join("copy.rfproj.json"), false));
    assert!(
        app.check_project_event_access(&StudioGuiEvent::UiCommandRequested {
            command_id: "run_panel.run_manual".into()
        })
        .is_err()
    );
    frame(&mut app, &ctx, Some(click(button(&tree, "Project source"))));
    assert!(review(&app).original);
    frame(&mut app, &ctx, Some(key(egui::Key::Escape)));
    assert!(!review(&app).original);
    frame(&mut app, &ctx, Some(key(egui::Key::Escape)));
    assert!(app.read_only_project.is_none());
    assert_eq!(app.platform_host.document(), &retained);
    assert_eq!(f.inventory(), before);
}

#[test]
fn returning_from_review_beats_f5_in_the_same_frame() {
    let f = Fixture::new();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    let tree = choose(&mut app, &ctx);
    frame_with_events(
        &mut app,
        &ctx,
        vec![
            click(button(&tree, "Return to workspace")),
            key(egui::Key::F5),
        ],
    );
    assert!(!app.has_pr76_review() && !app.background_busy());
}

#[test]
fn delayed_cancel_click_cannot_stop_a_second_read_only_run() {
    let f = Fixture::new();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    choose(&mut app, &ctx);
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    wait_for_reply(&app);
    let first = frame(&mut app, &ctx, None);
    let stale = button(&first, "Cancel run");
    assert!(review(&app).session.result().is_some());
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    wait_for_reply(&app);
    let second = frame(&mut app, &ctx, Some(click(stale)));
    assert!(review(&app).session.result().is_some());
    assert_ne!(stale, button(&second, "Cancel run"));
    assert!(!app.background_busy());
}

#[test]
fn queued_run_can_be_cancelled_then_retried_and_never_leaks_to_reopened_project() {
    let f = Fixture::new();
    let before = f.inventory();
    let (mut app, ctx) = f.open("recycle.rfproj.json");
    choose(&mut app, &ctx);
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    wait_for_reply(&app);
    frame(&mut app, &ctx, Some(key(egui::Key::Escape)));
    assert!(!app.background_busy());
    assert!(review(&app).session.result().is_none());
    assert!(labels(&frame(&mut app, &ctx, None)).contains("Cancelled"));
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    let text = labels(&finish(&mut app, &ctx));
    assert!(text.contains("Recycle verified"), "{text}");
    for cell in [
        "s-rec", "4.932108", "s-prod", "6.711928", "s-purge", "3.288072",
    ] {
        assert!(text.contains(cell), "missing {cell}: {text}");
    }
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    let page = review(&app).page;
    app.open_project(f.0.join("recycle.rfproj.json"), "reopen");
    assert_ne!(review(&app).page, page);
    assert!(app.background_busy());
    finish(&mut app, &ctx);
    assert!(review(&app).session.result().is_none());
    assert!(!review(&app).files.complete());
    assert_eq!(f.inventory(), before);
}

#[test]
fn a_changed_package_is_invalidated_on_focus_and_a_fresh_run_is_required() {
    let f = Fixture::new();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    choose(&mut app, &ctx);
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    finish(&mut app, &ctx);
    assert!(review(&app).session.result().is_some());
    let path = f.0.join("full-payload.json");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replacen("0.015", "0.016", 1)).unwrap();
    let tree = frame(&mut app, &ctx, Some(egui::Event::WindowFocused(true)));
    let text = labels(&tree);
    assert!(
        text.contains("property_package.integrity_mismatch"),
        "{text}"
    );
    assert!(!text.contains("Converged"));
    assert!(review(&app).session.result().is_none());
    frame(
        &mut app,
        &ctx,
        Some(click(button(&tree, "Go to package files"))),
    );
    frame(&mut app, &ctx, None);
    assert!(ctx.memory(|m| m.focused().is_some()));
    fs::write(&path, original).unwrap();
    frame(&mut app, &ctx, Some(egui::Event::WindowFocused(true)));
    assert!(review(&app).session.result().is_none());
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    assert!(labels(&finish(&mut app, &ctx)).contains("Converged"));
}

#[test]
fn opaque_v4_retains_its_inspection_only_view() {
    let f = Fixture::new();
    let path = f.0.join("acyclic.rfproj.json");
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["requiredCapabilities"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"id":"radishflow.future","version":1}));
    fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    let text = labels(&frame(&mut app, &ctx, Some(key(egui::Key::F5))));
    assert!(text.contains("Editing, calculation and saving are disabled"));
    assert!(!text.contains("Run PR76"));
    assert!(!app.background_busy());
}

#[test]
fn failed_solves_show_typed_diagnostics_without_publishing_partial_streams() {
    let f = Fixture::new();
    for (name, old, new, code, evidence) in [
        (
            "acyclic.rfproj.json",
            "\"temperature_k\": 330.0",
            "\"temperature_k\": 299.0",
            "thermo.pr76.temperature_outside_cp_domain",
            "comp-d  Ideal-gas Cp range  300–1000 K",
        ),
        (
            "recycle.rfproj.json",
            "\"maxIterationEvaluations\": 100",
            "\"maxIterationEvaluations\": 1",
            "solver.pr76_recycle.iteration_limit",
            "Intermediate streams withheld",
        ),
    ] {
        let path = f.0.join(name);
        let source = fs::read_to_string(&path).unwrap();
        assert_eq!(source.matches(old).count(), 1);
        fs::write(&path, source.replace(old, new)).unwrap();
        let before = f.inventory();
        let (mut app, ctx) = f.open(name);
        choose(&mut app, &ctx);
        frame(&mut app, &ctx, Some(key(egui::Key::F5)));
        let text = labels(&finish(&mut app, &ctx));
        assert!(text.contains(code), "{text}");
        assert!(text.contains(evidence), "{text}");
        assert!(!text.contains("Converged") && !text.contains("Energy balance"));
        assert_eq!(before, f.inventory());
    }
}

#[test]
fn replacing_the_selected_files_drops_results_and_missing_enthalpy_identifies_the_component() {
    let f = Fixture::new();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    choose(&mut app, &ctx);
    // Keep F5 down until the reply arrives. egui derives repeat from the held key.
    frame_with_events(&mut app, &ctx, vec![key(egui::Key::F5)]);
    let tree = finish(&mut app, &ctx);
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    assert!(!app.background_busy());
    assert!(review(&app).session.result().unwrap().outcome.is_ok());
    let data_path = f.0.join("full-payload.json");
    let manifest_path = f.0.join("full-manifest.json");
    let mut data = rf_store::read_pr76_property_package_payload(&data_path).unwrap();
    data.components[0].ideal_gas_enthalpy = None;
    let fingerprint = rf_store::pr76_property_package_payload_integrity(&data).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&manifest_path).unwrap();
    manifest.hash = fingerprint.hash;
    manifest.size_bytes = fingerprint.size_bytes;
    rf_store::write_property_package_manifest(manifest_path, &manifest).unwrap();
    rf_store::write_pr76_property_package_payload(data_path, &data).unwrap();
    let before = f.inventory();
    frame(&mut app, &ctx, Some(click(button(&tree, "Choose payload"))));
    assert!(review(&app).session.result().is_none());
    assert!(review(&app).session.package().is_none());
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    let text = labels(&finish(&mut app, &ctx));
    assert!(
        text.contains("property_package.pr76.missing_enthalpy_model"),
        "{text}"
    );
    assert!(text.contains("Missing ideal-gas enthalpy  Heavy (comp-c)"));
    assert!(!text.contains("Energy balance"));
    assert_eq!(before, f.inventory());
}

#[test]
fn relative_keyboard_paths_use_the_review_directory_and_package_errors_block_launch() {
    let f = Fixture::new();
    let (mut app, ctx) = f.open("acyclic.rfproj.json");
    app.locale = Locale::ZhCn;
    let tree = frame(&mut app, &ctx, None);
    let inputs: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::TextInput)
        .collect();
    assert_eq!(inputs.len(), 2);
    // AccessKit updates are not in visual order. Follow the same label relationship as a screen reader.
    for (label, name) in [
        ("清单", "full-manifest.json"),
        ("数据", "full-payload.json"),
    ] {
        let target = inputs
            .iter()
            .find(|(_, input)| {
                tree.nodes.iter().any(|(id, node)| {
                    input.labelled_by().contains(id)
                        && [node.label(), node.value()].contains(&Some(label))
                })
            })
            .unwrap_or_else(|| panic!("missing input labelled {label}"))
            .0;
        frame(
            &mut app,
            &ctx,
            Some(egui::Event::AccessKitActionRequest(ActionRequest {
                target,
                action: AccessAction::Focus,
                data: None,
            })),
        );
        frame(&mut app, &ctx, Some(egui::Event::Text(name.into())));
    }
    let (manifest, payload) = review(&app).files.paths(&f.0.join("acyclic.rfproj.json"));
    assert_eq!(manifest, f.0.join("full-manifest.json"));
    assert_eq!(payload, f.0.join("full-payload.json"));
    let bytes = fs::read(&payload).unwrap();
    fs::write(&payload, b"{}").unwrap();
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    assert!(!app.background_busy());
    let text = labels(&frame(&mut app, &ctx, None));
    assert!(
        text.contains("当前无有效结果") && text.contains("property_package."),
        "{text}"
    );
    assert!(review(&app).session.pending().is_none());
    fs::write(payload, bytes).unwrap();
    frame(&mut app, &ctx, Some(key(egui::Key::F5)));
    let text = labels(&finish(&mut app, &ctx));
    assert!(text.contains("已收敛") && text.contains("流股表"), "{text}");
}

#[test]
fn detached_review_drains_before_the_retained_workspace_can_start_automatic_work() {
    let f = Fixture::new();
    let mut app = ready_app_state(&synced_workspace_config());
    app.enable_background_runs();
    let ctx = egui::Context::default();
    app.open_pr76_review(f.0.join("acyclic.rfproj.json"), "review");
    let session = &mut app
        .read_only_project
        .as_mut()
        .unwrap()
        .pr76
        .as_mut()
        .unwrap()
        .session;
    assert_eq!(
        session
            .prepare(&f.0, &f.0.join("full-payload.json"))
            .unwrap_err()
            .kind,
        rf_property_package::PackageFailureKind::ResourceUnavailable
    );
    let job = session
        .prepare(
            &f.0.join("full-manifest.json"),
            &f.0.join("full-payload.json"),
        )
        .unwrap();
    let (release, wait) = std::sync::mpsc::channel();
    // Hold the job before its first checkpoint so closing the view cannot race the test.
    app.pr76_run = Some(Worker {
        id: job.run_id().clone(),
        progress: Default::default(),
        handle: thread::spawn(move || {
            wait.recv_timeout(Duration::from_secs(10)).unwrap();
            job.execute(|_| panic!("closed review should have signalled cancellation"))
        }),
    });
    app.close_read_only_project();
    assert!(app.background_busy());
    assert!(!app.can_start_background_flow());
    app.dispatch_ui_command("run_panel.set_active");
    let owner = app.background_runs.as_ref().unwrap().clone();
    app.poll_background_runs(&ctx);
    assert!(owner.borrow().is_idle());
    assert!(owner.borrow().history().is_empty());
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.background_busy() {
        app.poll_background_runs(&ctx);
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    let owner = owner.borrow();
    assert_eq!(owner.history().len(), 1);
    assert!(owner.history()[0].applied);
}
