//! Exercise the displayed hit targets, not commands dispatched by a test double.
use super::*;
use calculation::converged;
use egui::{Event, Key, Pos2, Rect, pos2, vec2};
use rf_ui::InspectorTarget;

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn hit(s: &mut Session, point: Pos2) {
    s.frame(vec![Event::PointerMoved(point), pointer(point, true)]);
    s.frame(vec![pointer(point, false)]);
}

fn settle(s: &mut Session) -> TreeUpdate {
    for _ in 0..3 {
        s.frame(vec![]);
    }
    s.frame(vec![])
}

fn rect(tree: &TreeUpdate, label: &str) -> Rect {
    let b = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .unwrap_or_else(|| panic!("missing {label} in {}", labels(tree)))
        .1
        .bounds()
        .unwrap();
    Rect::from_min_max(
        pos2(b.x0 as f32, b.y0 as f32),
        pos2(b.x1 as f32, b.y1 as f32),
    )
}

fn selected(s: &Session) -> InspectorTarget {
    s.app
        .platform_host
        .modeling_inputs()
        .workspace
        .drafts
        .active_target
        .clone()
        .unwrap()
}

fn card(s: &Session) -> Rect {
    s.ctx
        .memory(|m| m.area_rect(egui::Id::new("pr76-properties")))
        .unwrap()
}

fn centered(s: &Session) {
    let bounds = s.ctx.available_rect();
    assert!(
        (card(s).center().y - bounds.center().y).abs() < 1.0,
        "card {:?}, bounds {bounds:?}",
        card(s)
    );
}

#[test]
fn unit_single_then_enter_opens_and_closing_refocuses_the_selected_unit() {
    let mut s = converged();
    let initial = settle(&mut s);
    let name = "Heater · u-heater";
    let unit = rect(&initial, name);
    hit(&mut s, unit.center_top() + vec2(0., 14.));
    let single = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Unit("u-heater".into()));
    assert!(!labels(&single).contains("返回流程图"));
    assert_eq!(single.focus, button(&single, name).0);
    s.press(Key::Enter);
    let opened = settle(&mut s);
    assert!(labels(&opened).contains("返回流程图"));
    centered(&s);
    s.press(Key::Escape);
    let closed = settle(&mut s);
    assert!(!labels(&closed).contains("返回流程图"));
    assert_eq!(closed.focus, button(&closed, name).0);
    s.wait_for_run(1);
}

#[test]
fn double_click_and_header_drag_pin_the_tabs_across_pages_and_selection() {
    let mut s = converged();
    let first = settle(&mut s);
    let start = rect(&first, "Heater · u-heater").center_top() + vec2(0., 15.);
    hit(&mut s, start);
    hit(&mut s, start);
    let opened = settle(&mut s);
    assert!(
        labels(&opened).contains("返回流程图"),
        "{}",
        labels(&opened)
    );
    centered(&s);
    let old = card(&s);
    let from = old.min + vec2(65., 19.);
    let to = from + vec2(-100., 175.);
    s.frame(vec![Event::PointerMoved(from), pointer(from, true)]);
    s.frame(vec![Event::PointerMoved(from.lerp(to, 0.3))]);
    s.frame(vec![Event::PointerMoved(to)]);
    s.frame(vec![pointer(to, false)]);
    let dragged = settle(&mut s);
    let moved = card(&s);
    assert!(
        moved.top() > old.top() + 100. && moved.left() < old.left() - 55.,
        "{old:?} -> {moved:?}"
    );
    let tabs = ["规格", "结果", "连接"].map(|name| rect(&dragged, name));
    for i in [1, 2, 0, 2, 1] {
        hit(&mut s, tabs[i].center());
        let tree = settle(&mut s);
        assert!(labels(&tree).contains("返回流程图"));
        assert_eq!(moved.min, card(&s).min);
        assert!(card(&s).bottom() <= s.ctx.available_rect().bottom());
        assert_eq!(tabs, ["规格", "结果", "连接"].map(|name| rect(&tree, name)));
        if i == 2 {
            assert!(card(&s).height() < moved.height());
        }
    }
    s.select("u-feed");
    let feed = settle(&mut s);
    assert_eq!(input(&feed, "温度").1.value(), Some("330"));
    assert_eq!(moved.min, card(&s).min);
    s.click("返回流程图");
    s.click("详细设置");
    settle(&mut s);
    centered(&s);
    s.wait_for_run(1);
}

#[test]
fn outlet_and_line_share_one_selection_but_only_the_outlet_opens_on_a_single_click() {
    let mut s = converged();
    let initial = settle(&mut s);
    let vapor = "Vapor · 4.878461 mol/s";
    hit(&mut s, rect(&initial, vapor).center());
    let line = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Stream("s-vap".into()));
    assert!(!labels(&line).contains("返回流程图"));
    hit(&mut s, rect(&line, "外送 · s-vap").center());
    let opened = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Stream("s-vap".into()));
    assert!(labels(&opened).contains("返回流程图"));
    centered(&s);
    hit(&mut s, rect(&opened, "组成").center());
    assert!(labels(&settle(&mut s)).contains("分相与组成 · s-vap"));
    s.click("返回流程图");
    let closed = settle(&mut s);
    assert_eq!(closed.focus, button(&closed, "外送 · s-vap").0);
    hit(&mut s, rect(&closed, "外送 · s-liq").center());
    let liquid = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Stream("s-liq".into()));
    assert!(labels(&liquid).contains("返回流程图"));
    s.wait_for_run(1);
}

#[test]
fn clicking_the_painted_duty_replaces_only_the_existing_input() {
    let mut s = converged();
    let initial = settle(&mut s);
    hit(&mut s, rect(&initial, "编辑热负荷 · u-heater").center());
    let opened = settle(&mut s);
    assert_eq!(opened.focus, input(&opened, "热负荷").0);
    s.frame(vec![Event::Text("38 kW".into())]);
    assert_eq!(input(&settle(&mut s), "热负荷").1.value(), Some("38 kW"));
    s.heater(None, Some(35000.));
    s.wait_for_run(1);
}

#[test]
fn double_click_on_the_same_line_opens_its_card_and_blank_canvas_closes_it() {
    let mut s = converged();
    let tree = settle(&mut s);
    let line = rect(&tree, "Vapor · 4.878461 mol/s");
    hit(&mut s, line.center());
    hit(&mut s, line.center());
    let open = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Stream("s-vap".into()));
    assert!(labels(&open).contains("返回流程图"));
    let feed = rect(&open, "Feed · u-feed");
    let start = card(&s).min;
    let location = feed.center_top() + vec2(0., 14.);
    assert!(!card(&s).contains(location));
    hit(&mut s, location);
    let switched = settle(&mut s);
    assert_eq!(selected(&s), InspectorTarget::Unit("u-feed".into()));
    assert!(labels(&switched).contains("返回流程图"));
    assert_eq!(card(&s).min, start);
    let unit = rect(&switched, "Feed · u-feed");
    hit(&mut s, unit.left_top() - vec2(4., 12.));
    assert!(!labels(&settle(&mut s)).contains("返回流程图"));
    assert!(
        s.app
            .platform_host
            .modeling_inputs()
            .workspace
            .drafts
            .active_target
            .is_none()
    );
}

#[test]
fn narrow_window_scrolls_only_the_card_body_and_never_hides_the_tab_strip() {
    for (width, height) in [(1060., 635.), (1280., 730.)] {
        let mut s = converged();
        s.ctx.style_mut(|style| style.animation_time = 0.);
        let draw = |s: &mut Session, events| {
            s.ctx
                .run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ctx| s.app.update(ctx),
                )
                .platform_output
                .accesskit_update
                .unwrap()
        };
        s.select("u-feed");
        s.click("详细设置");
        for _ in 0..4 {
            draw(&mut s, vec![]);
        }
        let before = draw(&mut s, vec![]);
        let close = rect(&before, "返回流程图");
        let tabs = rect(&before, "规格");
        let top = card(&s).min;
        let bounds = s.ctx.screen_rect();
        assert!(
            bounds.contains_rect(card(&s)),
            "{:?} {:?}",
            bounds,
            card(&s)
        );
        let before_y = input(&before, "温度").1.bounds().unwrap().y0;
        let body = card(&s).center_bottom() - vec2(0., 46.);
        draw(
            &mut s,
            vec![
                Event::PointerMoved(body),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -148.),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for _ in 0..18 {
            draw(&mut s, vec![]);
        }
        let after = draw(&mut s, vec![]);
        assert_eq!(card(&s).min, top);
        assert_eq!(rect(&after, "返回流程图"), close);
        assert_eq!(rect(&after, "规格"), tabs);
        let after_y = input(&after, "温度").1.bounds().unwrap().y0;
        assert!(
            after_y < before_y - 20.,
            "no scroll {width} {before_y} -> {after_y}, card {:?}, available {:?}",
            card(&s),
            s.ctx.available_rect()
        );
    }
}

#[test]
fn feed_outlet_details_return_to_the_stream_and_keep_the_group_draft() {
    let mut s = converged();
    s.app.select_canvas_stream("inspector.focus_stream:s-feed");
    s.replace("温度", "332 K");
    for escape in [false, true] {
        s.click("详细设置");
        let prepared = settle(&mut s);
        assert_eq!(input(&prepared, "温度").1.value(), Some("332 K"));
        if escape {
            s.press(Key::Escape);
        } else {
            s.click("返回流程图");
        }
        let closed = settle(&mut s);
        assert_eq!(selected(&s), InspectorTarget::Stream("s-feed".into()));
        assert_eq!(closed.focus, button(&closed, "详细设置").0);
        assert_eq!(input(&closed, "温度").1.value(), Some("332 K"));
    }
    s.wait_for_run(1);
}

#[test]
fn valve_and_flash_reuse_the_inspector_pressure_and_port_navigation() {
    let mut s = converged();
    s.app.locale = StudioShellLocale::En;
    for (label, unit, port) in [
        ("JT Valve · u-valve", "u-valve", "s-throttled"),
        ("Adiabatic Flash · u-flash", "u-flash", "s-liq"),
    ] {
        let tree = settle(&mut s);
        s.action(button(&tree, label).0, Action::Click);
        s.press(Key::Enter);
        let specs = settle(&mut s);
        assert_eq!(selected(&s), InspectorTarget::Unit(unit.into()));
        let values = specs
            .nodes
            .iter()
            .filter_map(|(_, n)| (n.role() == Role::TextInput).then(|| n.value()).flatten())
            .collect::<Vec<_>>();
        assert_eq!(
            values.iter().filter(|v| **v == "2000000").count(),
            1,
            "{label} {values:?}"
        );
        let anchor = card(&s).min;
        let connect = rect(&specs, "Connections");
        hit(&mut s, connect.center());
        let ports = settle(&mut s);
        s.action(button(&ports, port).0, Action::Click);
        let stream = settle(&mut s);
        assert_eq!(selected(&s), InspectorTarget::Stream(port.into()));
        assert_eq!(card(&s).min, anchor);
        assert!(labels(&stream).contains("Composition"));
        s.click("Back to flowsheet");
    }
    s.wait_for_run(1);
}

#[test]
fn undo_on_the_composition_card_withdraws_the_result_and_revokes_the_return() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.press(Key::Enter);
    s.wait_for_run(2);
    s.click("暂停自动");
    s.click("查看结果");
    s.click("s-vap");
    settle(&mut s);
    s.press(Key::Enter);
    let stream = settle(&mut s);
    hit(&mut s, rect(&stream, "组成").center());
    let accepted = settle(&mut s);
    assert!(labels(&accepted).contains("分相与组成 · s-vap"));
    let anchor = card(&s).min;
    s.app.dispatch_ui_command("edit.undo");
    let expired = labels(&settle(&mut s));
    assert_eq!(card(&s).min, anchor);
    assert!(expired.contains("无法返回原表 · 原计算结果已失效"));
    assert!(expired.contains("分相与组成 · —") && expired.contains("已暂停"));
    assert!(!expired.contains("5.071318") && !expired.contains("4.928682"));
    s.click("恢复自动");
    s.wait_for_run(3);
    let recovered = settle(&mut s);
    let text = labels(&recovered);
    assert!(text.contains("分相与组成 · s-vap") && text.contains("4.878461"));
    assert!(
        recovered
            .nodes
            .iter()
            .all(|(_, n)| n.label() != Some("返回原表"))
    );
}
