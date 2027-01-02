//! Exercise the first workbench walkthrough in one editor and one undo history.
use super::*;
use calculation::converged;
use egui::{Event, Key, accesskit::Toggled};
use rf_ui::InspectorTarget;

fn select(s: &mut Session, name: &str) {
    let tree = s.frame(vec![]);
    let (id, _) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name) && n.toggled().is_some() && !n.is_disabled())
        .unwrap_or_else(|| panic!("missing selection {name}\n{}", labels(&tree)));
    s.action(*id, Action::Click);
}

fn selected(s: &Session, target: InspectorTarget) {
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert_eq!(
        s.app
            .platform_host
            .snapshot()
            .runtime
            .active_inspector_target,
        Some(target)
    );
}

fn outlets(tree: &TreeUpdate, vapor: &str, liquid: &str) {
    let text = labels(tree);
    for line in [
        format!("气相 · s-vap  {vapor} mol/s"),
        format!("液相 · s-liq  {liquid} mol/s"),
    ] {
        assert!(text.contains(&line), "missing {line}\n{text}");
    }
}

#[test]
fn duty_marker_to_both_outlets_then_follow_the_flash_connection_and_undo() {
    let mut s = converged();
    let original = s.app.pr76_auto.accepted_run().1.unwrap().clone();
    let initial = s.frame(vec![]);
    assert!(labels(&initial).contains("结果流股 · 5"));
    outlets(&initial, "4.878461", "5.121539");
    s.heater(None, Some(35_000.0));
    s.click("编辑热负荷 · u-heater");
    let quick = s.frame(vec![]);
    selected(&s, InspectorTarget::Unit("u-heater".into()));
    assert_eq!(quick.focus, input(&quick, "热负荷").0);
    assert_eq!(input(&quick, "热负荷").1.value(), Some("35000"));
    // Type immediately. Only the marker itself can have selected the old value.
    s.frame(vec![Event::Text("40 kW".into())]);
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40 kW"));
    s.click("详细设置");
    s.choose_unit("热负荷 输入单位", Key::Home);
    let detail = s.frame(vec![]);
    assert_eq!(input(&detail, "热负荷").1.value(), Some("40000"));
    let header = button(&detail, "返回流程图").1.bounds().unwrap();
    select(&mut s, "结果");
    let results = s.frame(vec![]);
    assert_eq!(button(&results, "返回流程图").1.bounds(), Some(header));
    let text = labels(&results);
    for expected in [
        "入口 · S-01",
        "出口 · S-02",
        "实际热负荷 · 35000 W",
        "气相 · S-04",
        "液相 · S-05",
        "读数对应已应用工况 · u-heater 35 kW",
    ] {
        assert!(text.contains(expected), "missing {expected}\n{text}");
    }
    select(&mut s, "规格");
    let back = s.frame(vec![]);
    assert_eq!(button(&back, "返回流程图").1.bounds(), Some(header));
    s.action(button(&back, "返回流程图").0, Action::Focus);
    s.press(Key::Escape);
    let quick = s.frame(vec![]);
    assert_eq!(quick.focus, button(&quick, "详细设置").0);
    let (field, value) = input(&quick, "热负荷");
    assert_eq!(value.value(), Some("40000"));
    assert_eq!(s.app.pr76_drafts().pending_count(), 1);
    outlets(&quick, "4.878461", "5.121539");
    s.wait_for_run(1);
    s.action(*field, Action::Focus);
    let applied = labels(&s.press(Key::Enter));
    assert!(!applied.contains("4.878461") && !applied.contains("5.121539"));
    s.heater(None, Some(40_000.0));
    s.wait_for_run(2);
    outlets(&s.frame(vec![]), "5.071318", "4.928682");
    let checkpoint = s.app.project_departure_checkpoint();

    s.click("查看结果");
    select(&mut s, "摩尔组成");
    for id in ["s-vap", "s-liq"] {
        for via_card in [false, true] {
            select(&mut s, id);
            let canvas = s.frame(vec![]);
            selected(&s, InspectorTarget::Stream(id.into()));
            assert!(labels(&canvas).contains("按 Enter 查看流股详情"));
            if via_card {
                s.press(Key::Enter);
                assert!(labels(&s.frame(vec![])).contains("返回流程图"));
            }
            s.click("返回原表");
            let table = s.frame(vec![]);
            assert_eq!(s.app.screen, StudioShellScreen::Results);
            assert_eq!(table.focus, button(&table, id).0);
            assert_eq!(button(&table, "摩尔组成").1.toggled(), Some(Toggled::True));
            assert!(labels(&table).contains(&format!("分相与组成 · {id}")));
        }
    }
    select(&mut s, "s-vap");
    s.frame(vec![]);
    s.press(Key::Enter);
    select(&mut s, "连接");
    s.click("u-flash");
    let flash = s.frame(vec![]);
    selected(&s, InspectorTarget::Unit("u-flash".into()));
    assert!(!labels(&flash).contains("返回原表"));
    s.click("返回流程图");
    s.wait_for_run(2);
    assert_eq!(s.app.project_departure_checkpoint(), checkpoint);

    s.app.dispatch_ui_command("edit.undo");
    s.wait_for_run(3);
    s.heater(None, Some(35_000.0));
    outlets(&s.frame(vec![]), "4.878461", "5.121539");
    assert_eq!(s.app.pr76_auto.accepted_run().1, Some(&original));
}
