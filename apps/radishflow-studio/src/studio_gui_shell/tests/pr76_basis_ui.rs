//! Drive the editable PR76 property page through egui without native dialogs.
use super::*;
use egui::accesskit::{Action, ActionRequest, Role, TreeUpdate};
use radishflow_studio::PropertyPackageCacheRoot;
use std::{
    path::Path,
    time::{Duration, Instant},
};

const PACKAGE: &str = "synthetic-quaternary-v17";

struct PackagePicker(PathBuf);

impl ProjectFilePicker for PackagePicker {
    fn pick_pr76_file(&mut self, title: &str, _: &Path) -> Option<PathBuf> {
        let name = match title {
            "选择清单" => "full-manifest.json",
            "选择数据" => "full-payload.json",
            _ => panic!("unexpected package picker {title}"),
        };
        Some(self.0.join(name))
    }

    fn pick_project_file(&mut self) -> Option<PathBuf> {
        Some(self.0.join("acyclic.rfproj.json"))
    }

    fn pick_save_project_file(&mut self) -> Option<PathBuf> {
        Some(self.0.join("新工程.rfproj.json"))
    }

    fn pick_result_export_file(&mut self, _: ResultExportFormat) -> Option<PathBuf> {
        panic!("unexpected export")
    }
}

fn fixture() -> PropertyPackageCacheRoot {
    let dir = package_files();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"),
        dir.path().join("acyclic.rfproj.json"),
    )
    .unwrap();
    dir
}

pub(super) fn package_files() -> PropertyPackageCacheRoot {
    let dir = PropertyPackageCacheRoot::temporary("pr76-basis-ui").unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic");
    for name in ["full-manifest.json", "full-payload.json"] {
        fs::copy(source.join(name), dir.path().join(name)).unwrap();
    }
    dir
}

fn labels(tree: &TreeUpdate) -> String {
    tree.nodes
        .iter()
        .flat_map(|(_, node)| [node.label(), node.value()].into_iter().flatten())
        .collect::<Vec<_>>()
        .join("\n")
}

struct Session {
    app: ReadyAppState,
    ctx: egui::Context,
}

impl Session {
    fn new(root: &Path) -> Self {
        let mut app = ReadyAppState::from_config_with_project_file_picker(
            &synced_workspace_config(),
            root.join("preferences.json"),
            Box::new(PackagePicker(root.to_owned())),
        )
        .unwrap();
        app.enable_background_runs();
        app.locale = StudioShellLocale::ZhCn;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self { app, ctx }
    }

    fn reopen(root: &Path, path: &Path) -> Self {
        let mut session = Self::new(root);
        let recent = session.app.project_open.recent_projects.first().unwrap();
        assert_eq!(recent, path);
        session.app.open_recent_project(path.to_owned());
        assert_eq!(session.app.current_project_path(), Some(path));
        session.click("查看物性与组分");
        session
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> TreeUpdate {
        let tree = self
            .ctx
            .run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 1024.0),
                    )),
                    focused: !matches!(events.first(), Some(egui::Event::WindowFocused(false))),
                    events,
                    ..Default::default()
                },
                |ctx| self.app.update(ctx),
            )
            .platform_output
            .accesskit_update
            .unwrap();
        let runs = self.app.background_runs.as_ref().unwrap().borrow();
        assert!(runs.activity().is_none());
        assert!(runs.history().is_empty());
        assert!(
            self.app
                .platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
        tree
    }

    fn wait_for(&mut self, label: &str, ready: impl Fn(&TreeUpdate) -> bool) -> TreeUpdate {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let tree = self.frame(vec![]);
            if ready(&tree) {
                return tree;
            }
            assert!(
                Instant::now() < deadline,
                "missing {label}\n{}",
                labels(&tree)
            );
            std::thread::yield_now();
        }
    }

    fn wait_text(&mut self, text: &str) -> TreeUpdate {
        self.wait_for(text, |tree| labels(tree).contains(text))
    }

    fn activate(&mut self, role: Role, label: &str) {
        let target = |tree: &TreeUpdate| {
            tree.nodes
                .iter()
                .find(|(_, n)| {
                    n.role() == role
                        && !n.is_disabled()
                        && n.label().is_some_and(|s| match role {
                            Role::CheckBox => s.contains(label),
                            _ => s == label,
                        })
                })
                .map(|(id, _)| *id)
        };
        let tree = self.wait_for(label, |tree| target(tree).is_some());
        self.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target: target(&tree).unwrap(),
            data: None,
        })]);
    }

    fn click(&mut self, label: &str) {
        self.activate(Role::Button, label);
    }

    fn select_all(&mut self) {
        self.choose_package();
        self.click("全选组分");
        self.click("确认并应用");
        self.wait_text("已绑定物性包");
        self.click("返回流程图");
    }

    fn choose_package(&mut self) {
        self.click("查看物性与组分");
        self.click("选择清单");
        self.click("选择数据");
        self.click("校验物性包");
        self.wait_text(PACKAGE);
    }
}

#[test]
fn blank_selection_persists_only_after_apply_and_save_and_can_be_forgotten() {
    let dir = fixture();
    let root = dir.path();
    let path = root.join("新工程.rfproj.json");
    let mut session = Session::new(root);
    session.app.create_pr76_project();
    let initial = session.app.platform_host.document().clone();
    session.choose_package();
    session.click("全选组分");
    session.activate(Role::CheckBox, "comp-c");
    assert_eq!(session.app.platform_host.document(), &initial);
    session.click("确认并应用");
    session.wait_text("已绑定物性包");
    let applied = session.app.platform_host.document().clone();
    assert_eq!(applied.revision, initial.revision + 1);
    assert_eq!(applied.flowsheet.property_package_id(), Some(PACKAGE));
    assert_eq!(
        applied
            .flowsheet
            .components
            .keys()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["comp-a", "comp-b", "comp-d"]
    );
    assert!(!path.exists());
    session.click("返回流程图");
    assert!(!session.app.save_project());
    session.click("继续保存");
    assert_eq!(session.app.current_project_path(), Some(path.as_path()));
    let saved = fs::read_to_string(&path).unwrap();
    let preferences = fs::read_to_string(root.join("preferences.json")).unwrap();
    for file in [&saved, &preferences] {
        assert!(!file.contains("full-manifest.json"));
        assert!(!file.contains("full-payload.json"));
    }
    drop(session);

    let mut reopened = Session::reopen(root, &path);
    reopened.wait_text("已绑定物性包");
    assert_eq!(reopened.app.platform_host.document(), &applied);
    reopened.click("忘记本机绑定");
    reopened.wait_text("待确认物性包");
    assert_eq!(reopened.app.platform_host.document(), &applied);
    assert!(
        !reopened
            .app
            .platform_host
            .snapshot()
            .runtime
            .workspace_document
            .has_unsaved_changes
    );
    drop(reopened);

    let mut forgotten = Session::reopen(root, &path);
    forgotten.wait_text("待确认物性包");
    assert_eq!(forgotten.app.platform_host.document(), &applied);
    assert_eq!(fs::read_to_string(path).unwrap(), saved);
}

#[test]
fn selecting_the_basis_before_or_after_connecting_the_canvas_gives_the_same_inputs() {
    fn connect(session: &mut Session) {
        let app = &mut session.app;
        app.dispatch_ui_command("canvas.begin_place_unit.feed");
        app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
        accept_canvas_suggestion_by_id(app, "local.feed.create_outlet.feed-1");
        app.dispatch_ui_command("canvas.begin_place_unit.heater");
        app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(180.0, 40.0));
        accept_canvas_suggestion_by_id(
            app,
            "local.heater.connect_inlet.heater-1.stream-feed-1-outlet",
        );
        session.frame(vec![]);
    }

    let dir = fixture();
    let mut basis_first = Session::new(dir.path());
    basis_first.app.create_pr76_project();
    basis_first.select_all();
    connect(&mut basis_first);

    let mut canvas_first = Session::new(dir.path());
    canvas_first.app.create_pr76_project();
    connect(&mut canvas_first);
    canvas_first.select_all();

    let first = &basis_first.app.platform_host.modeling_inputs().workspace;
    let second = &canvas_first.app.platform_host.modeling_inputs().workspace;
    let graph = &first.document.flowsheet;
    assert_eq!(graph, &second.document.flowsheet);
    assert_eq!(first.flow_plan.current(), second.flow_plan.current());
    assert_eq!(graph.components.len(), 4);
    assert_eq!(graph.property_package_id(), Some(PACKAGE));
    let stream_id = StreamId::new("stream-feed-1-outlet");
    let stream = graph.stream(&stream_id).unwrap();
    assert!(stream.overall_mole_fractions.is_empty());
    assert_eq!(stream.total_molar_flow_mol_s, 0.0);
    let heater = graph.unit(&UnitId::new("heater-1")).unwrap();
    assert!(
        heater
            .ports
            .iter()
            .any(|port| port.name == "inlet" && port.stream_id.as_ref() == Some(&stream_id))
    );
}

#[test]
fn reordered_manifest_preserves_feed_and_rejects_removing_referenced_component() {
    let dir = fixture();
    let root = dir.path();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("full-manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["componentIds"],
        serde_json::json!(["comp-c", "comp-a", "comp-d", "comp-b"])
    );
    let mut session = Session::new(root);
    session.app.open_project_from_picker();
    let original = session.app.platform_host.document().clone();
    assert_eq!(
        original
            .flowsheet
            .components
            .keys()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["comp-a", "comp-b", "comp-c", "comp-d"]
    );
    session.choose_package();
    session.activate(Role::CheckBox, "comp-c");
    let tree = session.wait_text("s-feed");
    assert!(!tree.nodes.iter().any(|(_, n)| n.role() == Role::Button
        && n.label() == Some("确认并应用")
        && !n.is_disabled()));
    assert_eq!(session.app.platform_host.document(), &original);
    session.activate(Role::CheckBox, "comp-c");
    session.click("确认并应用");
    session.wait_text("已绑定物性包");
    let mut expected = original.flowsheet;
    expected
        .set_property_package_id(Some(PACKAGE.to_owned()))
        .unwrap();
    let updated = session.app.platform_host.document();
    assert_eq!(updated.revision, original.revision + 1);
    assert_eq!(updated.flowsheet, expected);
}

#[test]
fn regaining_focus_rechecks_content_even_when_the_id_and_version_match() {
    let dir = fixture();
    let root = dir.path();
    let mut session = Session::new(root);
    session.app.open_project_from_picker();
    session.choose_package();
    session.click("确认并应用");
    session.wait_text("已绑定物性包");
    let applied = session.app.platform_host.document().clone();
    let payload_path = root.join("full-payload.json");
    let manifest_path = root.join("full-manifest.json");
    let mut payload = rf_store::read_pr76_property_package_payload(&payload_path).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&manifest_path).unwrap();

    session.frame(vec![egui::Event::WindowFocused(false)]);
    payload.components[0].acentric_factor = 0.17;
    rf_store::write_pr76_property_package_payload(&payload_path, &payload).unwrap();
    session.frame(vec![egui::Event::WindowFocused(true)]);
    let invalid = session.wait_text("property_package.integrity_mismatch");
    assert!(labels(&invalid).contains("待确认物性包"));
    assert_eq!(session.app.platform_host.document(), &applied);

    let integrity = rf_store::pr76_property_package_payload_integrity(&payload).unwrap();
    assert_ne!(integrity.hash, manifest.hash);
    manifest.hash = integrity.hash;
    manifest.size_bytes = integrity.size_bytes;
    rf_store::write_property_package_manifest(&manifest_path, &manifest).unwrap();
    session.click("校验物性包");
    session.click("确认并应用");
    session.wait_text("已绑定物性包");
    assert_eq!(session.app.platform_host.document(), &applied);

    // A valid replacement at the original paths is still a new choice.
    session.frame(vec![egui::Event::WindowFocused(false)]);
    payload.components[0].acentric_factor = 0.18;
    let integrity = rf_store::pr76_property_package_payload_integrity(&payload).unwrap();
    let previous = std::mem::replace(&mut manifest.hash, integrity.hash);
    manifest.size_bytes = integrity.size_bytes;
    rf_store::write_pr76_property_package_payload(&payload_path, &payload).unwrap();
    rf_store::write_property_package_manifest(&manifest_path, &manifest).unwrap();
    session.frame(vec![egui::Event::WindowFocused(true)]);
    let text = labels(&session.wait_text("待确认物性包"));
    assert!(
        text.contains(&previous) && text.contains(&manifest.hash),
        "{text}"
    );
    session.click("确认并应用");
    session.wait_text("已绑定物性包");
    assert_eq!(session.app.platform_host.document(), &applied);
}

pub(super) fn home_with_package_picker(root: &Path) -> (ReadyAppState, egui::Context) {
    let mut session = Session::new(root);
    session.app.screen = StudioShellScreen::Home;
    (session.app, session.ctx)
}

pub(super) fn blank_with_package_picker() -> (PropertyPackageCacheRoot, ReadyAppState, egui::Context)
{
    let dir = package_files();
    let mut session = Session::new(dir.path());
    session.app.create_pr76_project();
    (dir, session.app, session.ctx)
}

pub(super) fn select_all_components(
    app: ReadyAppState,
    ctx: egui::Context,
) -> (ReadyAppState, egui::Context) {
    let mut session = Session { app, ctx };
    session.select_all();
    (session.app, session.ctx)
}
