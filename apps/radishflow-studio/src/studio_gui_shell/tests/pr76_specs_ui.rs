//! Drive both PR76 editors using accessible labels and keyboard input.
use super::*;
use egui::accesskit::{Action, ActionRequest, Node, NodeId, Role, TreeUpdate};
use radishflow_studio::PropertyPackageCacheRoot;
use rf_types::ComponentId;
use rf_ui::{flow_plan::FlowPlanConfiguration, pr76_feed::FeedInput};

struct Session {
    app: ReadyAppState,
    ctx: egui::Context,
    path: PathBuf,
    _dir: PropertyPackageCacheRoot,
}

fn labels(tree: &TreeUpdate) -> String {
    tree.nodes
        .iter()
        .flat_map(|(_, n)| [n.label(), n.value()].into_iter().flatten())
        .collect::<Vec<_>>()
        .join("\n")
}

fn input<'a>(tree: &'a TreeUpdate, name: &str) -> &'a (NodeId, Node) {
    tree.nodes
        .iter()
        .find(|(_, n)| {
            n.role() == Role::TextInput
                && tree.nodes.iter().any(|(id, label)| {
                    n.labelled_by().contains(id)
                        && [label.label(), label.value()].contains(&Some(name))
                })
        })
        .unwrap_or_else(|| panic!("missing input {name}\n{}", labels(tree)))
}

fn button<'a>(tree: &'a TreeUpdate, name: &str) -> &'a (NodeId, Node) {
    tree.nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Button && n.label() == Some(name))
        .unwrap_or_else(|| panic!("missing button {name}\n{}", labels(tree)))
}

impl Session {
    fn focus_unit(&mut self, selector: &str) -> NodeId {
        let tree = self.frame(vec![]);
        let target = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::ComboBox && node.label() == Some(selector))
            .unwrap_or_else(|| panic!("missing {selector}\n{}", labels(&tree)))
            .0;
        self.action(target, Action::Focus);
        target
    }

    fn press(&mut self, key: egui::Key) -> TreeUpdate {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![event(true), event(false)])
    }

    fn choose_unit(&mut self, selector: &str, key: egui::Key) {
        self.focus_unit(selector);
        for key in [egui::Key::Enter, key, egui::Key::Enter] {
            self.press(key);
            self.frame(vec![]);
        }
    }

    fn new() -> Self {
        let dir = PropertyPackageCacheRoot::temporary("pr76-specs-ui").unwrap();
        let path = dir.path().join("acyclic.rfproj.json");
        fs::write(
            &path,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"
            )),
        )
        .unwrap();
        let mut app = ReadyAppState::from_config_with_project_file_picker(
            &synced_workspace_config(),
            dir.path().join("preferences.json"),
            Box::new(TestProjectFilePicker::new(Some(path.clone()))),
        )
        .unwrap();
        app.enable_background_runs();
        app.locale = StudioShellLocale::ZhCn;
        app.open_project_from_picker();
        assert_eq!(app.current_project_path(), Some(path.as_path()));
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            app,
            ctx,
            path,
            _dir: dir,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> TreeUpdate {
        self.output(events)
            .platform_output
            .accesskit_update
            .unwrap()
    }

    fn output(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.output_at(egui::vec2(1440.0, 1200.0), events)
    }

    fn output_at(&mut self, size: egui::Vec2, events: Vec<egui::Event>) -> egui::FullOutput {
        let output = self.ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                focused: true,
                events,
                ..Default::default()
            },
            |ctx| self.app.update(ctx),
        );
        let runs = self.app.background_runs.as_ref().unwrap().borrow();
        assert!(runs.activity().is_none() && runs.history().is_empty());
        output
    }

    fn assert_heater_caption(&mut self, duty: &str) {
        let text = rendered_text_rects(&self.output(vec![]));
        let caption = format!("加热器 · {duty}");
        assert!(text.iter().any(|(t, _)| t == &caption), "missing {caption}");
    }

    fn select(&mut self, unit: &str) {
        self.app
            .dispatch_ui_command(format!("inspector.focus_unit:{unit}"));
        self.frame(vec![]);
    }

    fn action(&mut self, target: NodeId, action: Action) {
        self.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target,
            action,
            data: None,
        })]);
    }

    fn click(&mut self, name: &str) {
        let tree = self.frame(vec![]);
        let (target, node) = button(&tree, name);
        assert!(!node.is_disabled(), "disabled {name}\n{}", labels(&tree));
        self.action(*target, Action::Click);
    }

    fn select_all(&mut self, name: &str) {
        let target = input(&self.frame(vec![]), name).0;
        self.action(target, Action::Focus);
        let key = |pressed| egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        self.frame(vec![key(true), key(false)]);
    }

    fn replace(&mut self, name: &str, value: &str) {
        self.select_all(name);
        self.frame(vec![egui::Event::Text(value.to_owned())]);
        assert_eq!(input(&self.frame(vec![]), name).1.value(), Some(value));
    }

    fn heater(&self, temperature: Option<f64>, duty: Option<f64>) {
        let workspace = &self.app.platform_host.modeling_inputs().workspace;
        let id = UnitId::from("u-heater");
        let unit = workspace.document.flowsheet.unit(&id).unwrap();
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = workspace.flow_plan.current() else {
            panic!("expected PR76")
        };
        assert_eq!(unit.parameters.outlet_temperature_k, temperature);
        assert_eq!(heat_duties_w.get(&id).copied(), duty);
    }
}

#[test]
fn feed_inspector_and_details_share_one_draft_and_commit_only_the_complete_group() {
    let mut session = Session::new();
    let original = session.app.platform_host.document().clone();
    session.select("u-feed");
    session.replace("温度", "335 K");
    session.click("详细设置");
    assert_eq!(
        input(&session.frame(vec![]), "温度").1.value(),
        Some("335 K")
    );
    session.replace("压力", "4.9 MPa");
    session.replace("摩尔流量", "12 mol/s");
    session.replace("comp-a", "0.20");
    let invalid = session.frame(vec![]);
    assert!(labels(&invalid).contains("分率之和应为 1"));
    assert!(button(&invalid, "应用").1.is_disabled());
    assert_eq!(session.app.platform_host.document(), &original);
    session.click("返回流程图");
    session
        .app
        .dispatch_ui_command("inspector.focus_stream:s-feed");
    assert_eq!(
        input(&session.frame(vec![]), "comp-a").1.value(),
        Some("0.20")
    );
    session.replace("comp-b", "0.20");
    session.click("应用");
    let applied = session.app.platform_host.document();
    assert_eq!(applied.revision, original.revision + 1);
    let feed = FeedInput::read(&applied.flowsheet, &"u-feed".into()).unwrap();
    assert_eq!(feed.temperature_k, 335.0);
    assert_eq!(feed.pressure_pa, 4_900_000.0);
    assert_eq!(feed.molar_flow_mol_s, 12.0);
    assert_eq!(feed.fractions[&ComponentId::from("comp-a")], 0.20);
    assert_eq!(feed.fractions[&ComponentId::from("comp-b")], 0.20);
    session.app.dispatch_ui_command("edit.undo");
    assert_eq!(
        session.app.platform_host.document().flowsheet,
        original.flowsheet
    );
}

#[test]
fn heater_power_input_and_view_units_have_independent_lifetimes() {
    let mut s = Session::new();
    s.select("u-heater");
    let initial = s
        .app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .clone();
    let original = s.app.platform_host.document().clone();
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("35000"));
    s.choose_unit("热负荷 输入单位", egui::Key::End);
    let tree = s.frame(vec![]);
    assert_eq!(input(&tree, "热负荷").1.value(), Some("35"));
    assert!(labels(&tree).contains("已应用 35000 W"));
    assert!(button(&tree, "应用").1.is_disabled());
    assert_eq!(s.app.pr76_drafts().pending_count(), 0);
    s.replace("热负荷", "1e-");
    s.choose_unit("热负荷 输入单位", egui::Key::Home);
    s.click("详细设置");
    let tree = s.frame(vec![]);
    assert_eq!(input(&tree, "热负荷").1.value(), Some("1e-"));
    assert!(button(&tree, "应用").1.is_disabled());
    s.replace("热负荷", "40000 W");
    assert!(button(&s.frame(vec![]), "应用").1.is_disabled());
    s.replace("热负荷", "-2.5");
    s.click("返回流程图");
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("-2.5"));
    s.assert_heater_caption("35000 W");
    assert_eq!(
        s.app.platform_host.modeling_inputs().workspace.flow_plan,
        initial
    );
    s.click("应用");
    s.heater(None, Some(-2500.0));
    s.assert_heater_caption("-2500 W");
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("-2500"));
    s.app.dispatch_ui_command("edit.undo");
    s.heater(None, Some(35_000.0));

    s.click("本视图显示单位…");
    s.choose_unit("检查器显示单位：功率", egui::Key::End);
    s.click("应用本视图");
    let tree = s.frame(vec![]);
    assert_eq!(input(&tree, "热负荷").1.value(), Some("35"));
    assert!(labels(&tree).contains("已应用 35 kW"));
    s.assert_heater_caption("35 kW");
    let workspace = &s.app.platform_host.modeling_inputs().workspace;
    assert!(!workspace.project_presentation.is_dirty());
    assert!(!workspace.flow_plan.is_dirty());
    assert_eq!(s.app.platform_host.document(), &original);
    s.select("u-feed");
    s.select("u-heater");
    s.replace("热负荷", "40000 W");
    s.click("应用");
    s.heater(None, Some(40_000.0));
    s.assert_heater_caption("40 kW");
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40"));
}

#[test]
fn heater_duty_and_temperature_switch_replay_together_in_the_workbench() {
    let mut session = Session::new();
    let original = session.app.platform_host.document().clone();
    session.select("u-heater");
    session.replace("热负荷", "40000");
    session.click("应用");
    session.heater(None, Some(40_000.0));
    assert_eq!(session.app.platform_host.document(), &original);
    session.click("定温");
    session.replace("出口温度", "370 K");
    session.click("应用 2 项修改");
    session.heater(Some(370.0), None);
    assert_eq!(
        session.app.platform_host.document().revision,
        original.revision + 1
    );
    assert!(session.app.save_project());
    session.app.dispatch_ui_command("edit.undo");
    session.heater(None, Some(40_000.0));
    assert_eq!(
        input(&session.frame(vec![]), "热负荷").1.value(),
        Some("40000")
    );
    session.app.dispatch_ui_command("edit.undo");
    session.heater(None, Some(35_000.0));
    session.app.dispatch_ui_command("edit.redo");
    session.heater(None, Some(40_000.0));
    session.app.dispatch_ui_command("edit.redo");
    session.heater(Some(370.0), None);
    session.click("定负荷");
    session.replace("热负荷", "0");
    session.click("应用 2 项修改");
    session.heater(None, Some(0.0));
}

#[test]
fn saving_excludes_unapplied_text_and_switching_projects_requires_confirmation() {
    use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};
    let mut session = Session::new();
    let other = session.path.with_file_name("other.rfproj.json");
    fs::copy(&session.path, &other).unwrap();
    session.select("u-heater");
    session.replace("热负荷", "40000");
    session.click("应用");
    session.replace("热负荷", "1e-");
    assert!(button(&session.frame(vec![]), "应用").1.is_disabled());
    session.app.dispatch_ui_command("edit.undo");
    session.heater(None, Some(40_000.0));
    assert!(session.app.save_project());
    let ProjectV4Read::Editable(saved) =
        project_v4::read_with_support(&session.path, FlowPlanSupport::Pr76).unwrap()
    else {
        panic!("expected editable PR76");
    };
    let StoredFlowPlan::Pr76(plan) = saved.steady_state_plan else {
        panic!("expected PR76 plan");
    };
    assert_eq!(plan.heat_duties_w[&UnitId::from("u-heater")], 40_000.0);
    assert!(!session.app.close_current_window_for_viewport_request());
    assert!(
        session
            .app
            .project_open
            .pending_close_window_confirmation
            .is_some()
    );
    session.app.cancel_pending_close_window();
    assert_eq!(
        input(&session.frame(vec![]), "热负荷").1.value(),
        Some("1e-")
    );

    session
        .app
        .request_open_project(other.clone(), "project picker");
    assert!(session.app.project_open.pending_confirmation.is_some());
    assert_eq!(
        session.app.current_project_path(),
        Some(session.path.as_path())
    );
    session.app.cancel_pending_project_open();
    assert_eq!(
        input(&session.frame(vec![]), "热负荷").1.value(),
        Some("1e-")
    );
    session.click("还原");
    session.heater(None, Some(40_000.0));
    session.app.dispatch_ui_command("edit.undo");
    session.heater(None, Some(35_000.0));
    session.replace("热负荷", "39000");
    session.app.dispatch_ui_command("edit.redo");
    session.heater(None, Some(35_000.0));
    session
        .app
        .request_open_project(other.clone(), "project picker");
    assert!(session.app.project_open.pending_confirmation.is_some());
    session.app.confirm_pending_project_open();
    assert_eq!(session.app.current_project_path(), Some(other.as_path()));
    session.select("u-heater");
    assert_eq!(
        input(&session.frame(vec![]), "热负荷").1.value(),
        Some("35000")
    );
    assert!(button(&session.frame(vec![]), "应用").1.is_disabled());
}

#[test]
fn first_feed_on_a_partial_flowsheet_starts_blank_and_round_trips() {
    let (dir, app, ctx) = super::pr76_basis_ui::blank_with_package_picker();
    let (app, ctx) = super::pr76_basis_ui::select_all_components(app, ctx);
    let mut session = Session {
        path: dir.path().join("新工程.rfproj.json"),
        _dir: dir,
        app,
        ctx,
    };
    session
        .app
        .dispatch_ui_command("canvas.begin_place_unit.feed");
    session
        .app
        .dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
    session.select("feed-1");
    assert!(labels(&session.frame(vec![])).contains("请先连接进料"));
    accept_canvas_suggestion_by_id(&mut session.app, "local.feed.create_outlet.feed-1");
    session.select("feed-1");
    let blank = session.frame(vec![]);
    let original = session.app.platform_host.document().clone();
    for (field, value) in [
        ("温度", "330 K"),
        ("压力", "5 MPa"),
        ("摩尔流量", "10 mol/s"),
        ("comp-a", "0.22"),
        ("comp-b", "0.18"),
        ("comp-c", "0.25"),
        ("comp-d", "0.35"),
    ] {
        assert_eq!(input(&blank, field).1.value().unwrap_or_default(), "");
        assert!(button(&session.frame(vec![]), "应用").1.is_disabled());
        session.replace(field, value);
        assert_eq!(session.app.platform_host.document(), &original);
    }
    assert_eq!(session.app.pr76_auto.accepted_run().0, 0);
    session.click("应用并复算");
    session.wait_for_run(1);
    let applied = session.app.platform_host.document().clone();
    assert_eq!(applied.revision, original.revision + 1);
    let feed = FeedInput::read(&applied.flowsheet, &"feed-1".into()).unwrap();
    assert_eq!(
        (feed.temperature_k, feed.pressure_pa, feed.molar_flow_mol_s),
        (330.0, 5_000_000.0, 10.0)
    );
    assert_eq!(feed.fractions[&ComponentId::from("comp-d")], 0.35);
    assert!(!session.app.save_project());
    // egui sizes the new modal on its first pass, before accepting input.
    session.frame(vec![]);
    session.click("继续保存");
    assert_eq!(
        session.app.current_project_path(),
        Some(session.path.as_path())
    );
    session
        .app
        .request_open_project(session.path.clone(), "recent");
    assert_eq!(
        &session.app.platform_host.document().flowsheet,
        &applied.flowsheet
    );
    assert!(
        session
            .app
            .platform_host
            .modeling_inputs()
            .workspace
            .command_history
            .is_empty()
    );
}

#[test]
fn deletion_discloses_the_plan_effect_and_undo_restores_it() {
    let mut session = Session::new();
    session.select("u-feed");
    session.replace("温度", "345 K");
    session
        .app
        .dispatch_ui_command("canvas.delete_selected_unit");
    assert!(session.app.pending_unit_deletion.is_none());
    session.select("u-heater");
    let old = session.app.platform_host.document().flowsheet.clone();
    session
        .app
        .dispatch_ui_command("canvas.delete_selected_unit");
    assert!(labels(&session.frame(vec![])).contains("35000 W"));
    session.click("确认删除单元");
    let w = &session.app.platform_host.modeling_inputs().workspace;
    assert!(
        !w.document
            .flowsheet
            .units
            .contains_key(&UnitId::from("u-heater"))
    );
    assert!(
        matches!(w.flow_plan.current(),FlowPlanConfiguration::Pr76{heat_duties_w} if heat_duties_w.is_empty())
    );
    session.select("u-feed");
    assert_eq!(
        input(&session.frame(vec![]), "温度").1.value(),
        Some("345 K")
    );
    session.click("还原");
    session.app.dispatch_ui_command("edit.undo");
    session.heater(None, Some(35_000.0));
    assert_eq!(session.app.platform_host.document().flowsheet, old);
}

#[test]
fn selecting_components_later_keeps_unsubmitted_feed_values_and_adds_blank_rows() {
    let (dir, app, ctx) = super::pr76_basis_ui::blank_with_package_picker();
    let mut session = Session {
        path: dir.path().join("新工程.rfproj.json"),
        _dir: dir,
        app,
        ctx,
    };
    session
        .app
        .dispatch_ui_command("canvas.begin_place_unit.feed");
    session
        .app
        .dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
    accept_canvas_suggestion_by_id(&mut session.app, "local.feed.create_outlet.feed-1");
    session.select("feed-1");
    session.replace("温度", "330 K");
    session.replace("压力", "5 MPa");
    session.replace("摩尔流量", "10 mol/s");
    assert!(button(&session.frame(vec![]), "应用").1.is_disabled());
    (session.app, session.ctx) =
        super::pr76_basis_ui::select_all_components(session.app, session.ctx);
    session.select("feed-1");
    let tree = session.frame(vec![]);
    assert_eq!(input(&tree, "温度").1.value(), Some("330 K"));
    assert!(button(&tree, "应用").1.is_disabled());
    for key in ["comp-a", "comp-b", "comp-c", "comp-d"] {
        assert_eq!(input(&tree, key).1.value().unwrap_or_default(), "");
        session.replace(key, "0.25");
    }
    assert_eq!(session.app.pr76_auto.accepted_run().0, 0);
    session.click("应用并复算");
    session.wait_for_run(1);
    let values = FeedInput::read(
        &session.app.platform_host.document().flowsheet,
        &"feed-1".into(),
    )
    .unwrap();
    assert_eq!(values.fractions.len(), 4);
    assert_eq!(
        (
            values.temperature_k,
            values.pressure_pa,
            values.molar_flow_mol_s
        ),
        (330.0, 5_000_000.0, 10.0)
    );
}

#[test]
fn draft_menu_counts_each_unit_once_and_navigates_without_applying() {
    use radishflow_studio::{
        inspector_draft_discard_command_id, inspector_draft_update_command_id,
    };
    let mut session = Session::new();
    let original = session.app.platform_host.document().clone();
    session.select("u-heater");
    session.replace("热负荷", "40000");
    session.select("u-feed");
    session.replace("温度", "331");
    session.replace("压力", "4990000");
    session.click("详细设置");
    let field = "unit:u-flash:outlet_pressure_pa";
    assert_eq!(session.app.pr76_drafts().pending_count(), 2);
    session.select("u-flash");
    session
        .app
        .dispatch_inspector_field_draft_update(inspector_draft_update_command_id(field), "1e-");
    assert_eq!(session.app.window_save_state().pending_input_count, 3);
    session.click("草稿 · 3");
    let items = labels(&session.frame(vec![]));
    for unit in ["u-feed", "u-heater"] {
        assert_eq!(
            items.matches(&format!("设备规格 · {unit}")).count(),
            1,
            "{items}"
        );
    }
    session.click("设备规格 · u-heater");
    let editor = session.frame(vec![]);
    assert_eq!(input(&editor, "热负荷").1.value(), Some("40000"));
    assert!(!labels(&editor).contains("返回流程图"));
    assert_eq!(session.app.platform_host.document(), &original);
    session.heater(None, Some(35_000.0));
    session.click("还原");
    session.select("u-flash");
    session
        .app
        .dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(field));
    session.click("草稿 · 1");
    session.click("设备规格 · u-feed");
    let feed = session.frame(vec![]);
    assert_eq!(input(&feed, "温度").1.value(), Some("331"));
    assert_eq!(input(&feed, "压力").1.value(), Some("4990000"));
    session.click("应用");
    let after = labels(&session.frame(vec![]));
    assert!(
        after.contains("草稿 · 0") && !after.contains("规格待应用"),
        "{after}"
    );
    assert_eq!(session.app.window_save_state().pending_input_count, 0);
}

mod calculation;
mod card_workflow;
mod cards;
mod interaction;
mod readings;
mod replay;
mod sampling;
mod table;
mod unit_results;
