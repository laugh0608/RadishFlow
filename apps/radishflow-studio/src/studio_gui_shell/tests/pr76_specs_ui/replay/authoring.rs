//! Start from Home with only a local package. Drive the same controls across a fresh editor.
use super::*;
use cards::{hit, rect, settle};
use egui::{Event, Key};

fn blank() -> Session {
    let dir = pr76_basis_ui::package_files();
    let (app, ctx) = pr76_basis_ui::home_with_package_picker(dir.path());
    let mut s = Session {
        app,
        ctx,
        path: dir.path().join("新工程.rfproj.json"),
        _dir: dir,
    };
    s.click("新建空白 PR76 工程");
    assert!(s.app.platform_host.document().flowsheet.units.is_empty());
    assert!(s.app.current_project_path().is_none());
    s
}

impl Session {
    fn assert_blank_parameter(&self, key: &str) {
        let field = self
            .app
            .platform_host
            .snapshot()
            .runtime
            .active_inspector_detail
            .unwrap()
            .property_fields
            .into_iter()
            .find(|f| f.key == key)
            .unwrap();
        assert!(field.original_value.is_empty() && field.current_value.is_empty());
        assert!(!field.is_dirty && field.commit_command_id.is_none());
        let numeric = field.numeric.unwrap().unwrap();
        assert!(numeric.text.is_empty() && !numeric.pending && !numeric.can_apply);
    }

    fn place(&mut self, label: &str, x: f32, y: f32) {
        let count = self.app.platform_host.document().flowsheet.units.len();
        self.click(label);
        let canvas = rect(&settle(self), "流程图画布");
        let point = canvas.min + egui::vec2(canvas.width() * x, canvas.height() * y);
        assert!(
            self.ctx.available_rect().contains(point),
            "{point:?} in {canvas:?}"
        );
        hit(self, point);
        let tree = settle(self);
        assert_eq!(
            self.app.platform_host.document().flowsheet.units.len(),
            count + 1,
            "{label}\n{}",
            labels(&tree)
        );
    }

    fn connect(&mut self, target: &str, accept: &str) {
        let previous = self.app.platform_host.document().clone();
        let preview = if accept == "接受并创建" {
            "预览创建"
        } else {
            "预览连接"
        };
        self.click(&format!("{preview} · {target}"));
        let tree = settle(self);
        assert!(
            labels(&tree).lines().any(|s| s == target),
            "{}",
            labels(&tree)
        );
        assert_eq!(self.app.platform_host.document(), &previous);
        self.click(accept);
        assert_eq!(
            self.app.platform_host.document().revision,
            previous.revision + 1
        );
        let after = labels(&settle(self));
        assert!(
            after.contains("已应用推荐，可撤销") && !after.contains(accept),
            "{after}"
        );
        assert_eq!(self.app.pr76_auto.accepted_run(), (0, None));
    }

    fn save_shortcut(&mut self) {
        let save = |pressed| Event::Key {
            key: Key::S,
            physical_key: Some(Key::S),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        self.frame(vec![save(true), save(false)]);
        if self.app.pending_format_upgrade.is_some() {
            self.click("继续保存");
        }
        let tree = settle(self);
        assert_eq!(
            self.app.current_project_path(),
            Some(self.path.as_path()),
            "{}",
            labels(&tree)
        );
        assert!(self.app.pending_format_upgrade.is_none());
    }
}

#[test]
fn blank_to_first_run_via_saved_half_graph_and_visible_specifications() {
    let mut s = blank();
    s.place("放置进料", 0.12, 0.24);
    s.place("放置加热器", 0.4, 0.7);
    s.place("放置阀门", 0.64, 0.24);
    s.place("放置闪蒸罐", 0.83, 0.7);
    s.connect("feed-1.outlet", "接受并创建");
    s.connect("feed-1.outlet → heater-1.inlet", "接受此连接");
    s.connect("heater-1.outlet", "接受并创建");
    s.connect("heater-1.outlet → valve-1.inlet", "接受此连接");
    s.save_shortcut();
    let half = s.app.platform_host.document().clone();
    assert_eq!(half.flowsheet.streams.len(), 2);
    assert!(half.flowsheet.property_package_id().is_none());
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));

    (s.app, s.ctx) = pr76_basis_ui::home_with_package_picker(s.path.parent().unwrap());
    assert_eq!(s.app.project_open.recent_projects.first(), Some(&s.path));
    settle(&mut s);
    let title = rendered_text_rects(&s.output(vec![]))
        .into_iter()
        .find(|(t, _)| t == &half.metadata.title)
        .unwrap()
        .1;
    hit(&mut s, title.center());
    assert_eq!(s.app.home_selected_recent_project.as_ref(), Some(&s.path));
    s.click("打开项目");
    let text = s.settle_editor();
    assert_eq!(
        s.app.current_project_path(),
        Some(s.path.as_path()),
        "{text}"
    );
    assert!(text.contains("查阅中 · 待补全"), "{text}");
    assert_eq!(s.app.platform_host.document().flowsheet, half.flowsheet);
    s.assert_saved_layout();
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
    s.connect("valve-1.outlet", "接受并创建");
    s.connect("valve-1.outlet → flash-1.inlet", "接受此连接");
    s.connect("flash-1.liquid", "接受并创建");
    s.connect("flash-1.vapor", "接受并创建");

    (s.app, s.ctx) = pr76_basis_ui::select_all_components(s.app, s.ctx);
    s.click("检查");
    settle(&mut s);
    for (field, value) in [
        ("温度", "330 K"),
        ("压力", "5 MPa"),
        ("摩尔流量", "10 mol/s"),
        ("comp-a", "0.22"),
        ("comp-b", "0.18"),
        ("comp-c", "0.25"),
        ("comp-d", "0.35"),
    ] {
        s.replace(field, value);
    }
    s.click("应用");
    s.click("检查");
    settle(&mut s);
    s.click("定负荷");
    s.replace("热负荷", "35 kW");
    s.click("应用 2 项修改");
    let valve = &s.app.platform_host.document().flowsheet.units[&UnitId::from("valve-1")];
    s.click(&format!("{} · {}", valve.name, valve.id));
    let tree = settle(&mut s);
    assert!(
        labels(&tree).contains("未指定时沿用入口压力，无压降"),
        "{}",
        labels(&tree)
    );
    s.assert_blank_parameter("unit:valve-1:outlet_pressure_pa");
    let (id, field) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TextInput && n.label() == Some("出口压力 Pa"))
        .unwrap_or_else(|| panic!("{}", labels(&tree)));
    assert_eq!(field.value(), Some(""));
    s.action(*id, Action::Focus);
    s.frame(vec![Event::Text("2 MPa".into())]);
    s.press(Key::Enter);
    s.click("检查");
    let tree = settle(&mut s);
    let text = labels(&tree);
    assert!(
        text.contains("闪蒸压力必填") && text.contains("未指定温度时按绝热定压闪蒸"),
        "{text}"
    );
    assert!(
        tree.nodes.iter().any(|(id, n)| *id == tree.focus
            && n.label() == Some("闪蒸压力 Pa")
            && n.value() == Some("")),
        "{text}"
    );
    s.assert_blank_parameter("unit:flash-1:outlet_pressure_pa");
    s.assert_blank_parameter("unit:flash-1:outlet_temperature_k");
    let revision = s.app.platform_host.document().revision;
    s.press(Key::Enter);
    assert_eq!(s.app.platform_host.document().revision, revision);
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
    s.click("检查");
    settle(&mut s);
    s.frame(vec![Event::Text("2 MPa".into())]);
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
    assert_eq!(
        s.app.platform_host.document().flowsheet.units[&UnitId::from("flash-1")]
            .parameters
            .outlet_pressure_pa,
        None
    );
    s.press(Key::Enter);
    s.wait_for_run(1);
    let summary = labels(&settle(&mut s));
    for expected in [
        "已收敛",
        "气相 · stream-flash-1-vapor  4.878461 mol/s",
        "液相 · stream-flash-1-liquid  5.121539 mol/s",
    ] {
        assert!(summary.contains(expected), "{summary}");
    }
    s.save_shortcut();
    s.wait_for_run(1);
    s.compare_saved(35_000.0, None);
}

#[test]
fn palette_preview_scrolls_into_reach_and_ignore_can_be_reversed_without_writing() {
    use egui::{MouseWheelUnit, pos2, vec2};
    let mut s = blank();
    s.place("放置进料", 0.25, 0.25);
    let original = s.app.platform_host.document().clone();
    let tab = s.app.bottom_drawer_tab;
    s.ctx.style_mut(|style| style.animation_time = 0.);
    let draw = |s: &mut Session, events| {
        s.output_at(vec2(1280., 730.), events)
            .platform_output
            .accesskit_update
            .unwrap()
    };
    for _ in 0..4 {
        draw(&mut s, vec![]);
    }
    let stage = s.ctx.available_rect();
    let sidebar = pos2(stage.left() * 0.5, stage.center().y);
    draw(
        &mut s,
        vec![
            Event::PointerMoved(sidebar),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., -600.),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..16 {
        draw(&mut s, vec![]);
    }
    let tree = draw(&mut s, vec![]);
    let label = "预览创建 · feed-1.outlet";
    let bounds = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Button && n.label() == Some(label))
        .filter_map(|(_, n)| n.bounds())
        .find(|b| b.x1 <= stage.left() as f64)
        .unwrap_or_else(|| panic!("{stage:?} {}", labels(&tree)));
    let point = pos2(
        (bounds.x0 + bounds.x1) as f32 / 2.,
        (bounds.y0 + bounds.y1) as f32 / 2.,
    );
    assert!(
        (stage.top()..stage.bottom()).contains(&point.y),
        "{point:?} {stage:?}"
    );
    draw(
        &mut s,
        vec![Event::PointerMoved(point), cards::pointer(point, true)],
    );
    draw(&mut s, vec![cards::pointer(point, false)]);
    let preview = draw(&mut s, vec![]);
    assert!(
        labels(&preview).contains("接受并创建"),
        "{}",
        labels(&preview)
    );
    s.press(Key::Escape);
    assert_eq!(s.app.bottom_drawer_tab, tab);
    s.click(label);
    s.click("本修订忽略");
    assert_eq!(s.app.bottom_drawer_tab, tab);
    assert!(!labels(&settle(&mut s)).contains(label));
    s.click("恢复推荐");
    assert!(labels(&settle(&mut s)).contains(label));
    assert_eq!(s.app.platform_host.document(), &original);
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
}

#[test]
fn grouped_draft_blocks_acceptance_and_clearing_it_requires_a_new_preview() {
    let mut s = blank();
    s.place("放置进料", 0.2, 0.25);
    s.place("放置加热器", 0.65, 0.6);
    s.connect("feed-1.outlet", "接受并创建");
    let before = s.app.platform_host.document().clone();
    s.click("Heater · heater-1");
    settle(&mut s);
    s.click("定负荷");
    s.replace("热负荷", "1e-");
    s.click("预览连接 · feed-1.outlet → heater-1.inlet");
    let held = settle(&mut s);
    assert!(button(&held, "接受此连接").1.is_disabled());
    assert!(labels(&held).contains("暂停写入"));
    assert_eq!(input(&held, "热负荷").1.value(), Some("1e-"));
    s.click("还原");
    let cleared = settle(&mut s);
    assert!(button(&cleared, "接受此连接").1.is_disabled());
    assert_eq!(s.app.platform_host.document(), &before);
    s.click("重新生成并查看预览");
    settle(&mut s);
    s.click("接受此连接");
    assert_eq!(s.app.platform_host.document().revision, before.revision + 1);
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
}
