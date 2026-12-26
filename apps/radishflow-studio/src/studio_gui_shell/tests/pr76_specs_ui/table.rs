//! Drive the real editor, table, canvas widgets and inspector. Keyboard focus
//! and clipboard text are read from egui output, not inferred from selection.
use super::*;
use calculation::converged;
use egui::{Event, Key, Pos2, Rect};
use rf_ui::InspectorTarget;

fn control(tree: &TreeUpdate, name: &str) -> NodeId {
    tree.nodes
        .iter()
        .find(|(_, node)| node.label() == Some(name) && !node.is_disabled())
        .unwrap_or_else(|| panic!("missing {name} in {}", labels(tree)))
        .0
}

fn activate(s: &mut Session, name: &str) {
    let id = control(&s.frame(vec![]), name);
    s.action(id, Action::Click);
}

fn focus(tree: &TreeUpdate) -> &Node {
    &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .unwrap_or_else(|| panic!("missing focus in {}", labels(tree)))
        .1
}

fn assert_canvas(s: &mut Session, id: &str) {
    let tree = s.frame(vec![]);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    let target = s
        .app
        .platform_host
        .snapshot()
        .runtime
        .active_inspector_target
        .unwrap();
    assert_eq!(target, InspectorTarget::Stream(id.into()));
    let anchor = s
        .app
        .canvas_viewport_navigation
        .active_anchor
        .as_ref()
        .unwrap();
    assert!(anchor.anchor_label.starts_with(&format!("{id}:")));
    let name = &s.app.platform_host.document().flowsheet.streams[&StreamId::from(id)].name;
    let focused = focus(&tree);
    assert!(
        focused
            .label()
            .is_some_and(|t| t.starts_with(&format!("{name} · "))),
        "{focused:?}"
    );
    assert_eq!(focused.role(), Role::Button);
    assert!(labels(&tree).contains("返回原表"));
}

fn assert_return(s: &mut Session, screen: StudioShellScreen, id: &str) {
    s.click("返回原表");
    let tree = s.frame(vec![]);
    assert_eq!(s.app.screen, screen);
    assert_eq!(tree.focus, control(&tree, id), "{:?}", focus(&tree));
    assert!(labels(&tree).contains("合计 (mol%)"));
    assert!(!labels(&tree).contains("返回原表"));
    if screen != StudioShellScreen::Workbench {
        assert!(labels(&tree).contains(&format!("分相与组成 · {id}")));
    }
}

#[test]
fn both_composition_returns_restore_the_original_row_after_applying_once() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.press(Key::Enter);
    s.wait_for_run(2);
    let before = s.app.project_departure_checkpoint();
    s.click("查看结果");
    activate(&mut s, "摩尔组成");
    for (id, detail) in [("s-vap", false), ("s-liq", true)] {
        activate(&mut s, id);
        assert_canvas(&mut s, id);
        if detail {
            s.press(Key::Enter);
            let card = s.frame(vec![]);
            let title = s
                .app
                .platform_host
                .snapshot()
                .window_model()
                .runtime
                .active_inspector_detail
                .unwrap()
                .title;
            assert_eq!(focus(&card).value(), Some(title.as_str()));
            assert!(!labels(&card).contains("按 Enter 查看流股详情"));
            assert!(labels(&card).contains("4.928682 mol/s"));
        }
        assert_return(&mut s, StudioShellScreen::Results, id);
    }
    s.wait_for_run(2);
    assert_eq!(s.app.project_departure_checkpoint(), before);
}

#[test]
fn dock_shortcut_resize_and_close_restore_focus_without_stealing_draft_input() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.press(Key::R);
    assert!(!labels(&s.frame(vec![])).contains("收起结果"));
    s.click("定位 s-vap");
    s.click("流股表");
    let direct = s.frame(vec![]);
    assert!(!labels(&direct).contains("返回原表"));
    assert_eq!(direct.focus, control(&direct, "s-vap"));
    assert!(labels(&direct).contains("展开结果"));
    s.click("收起结果");
    let closed = s.frame(vec![]);
    assert_eq!(closed.focus, control(&closed, "流程结果表"));
    s.press(Key::R);
    let dock = s.frame(vec![]);
    assert_eq!(dock.focus, control(&dock, "流股表"));
    activate(&mut s, "摩尔组成");
    s.click("展开结果");
    let full = s.frame(vec![]);
    assert_eq!(s.app.screen, StudioShellScreen::Results);
    assert!(labels(&full).contains("合计 (mol%)"));
    s.click("缩小");
    activate(&mut s, "s-vap");
    assert_canvas(&mut s, "s-vap");
    s.press(Key::Enter);
    assert_return(&mut s, StudioShellScreen::Workbench, "s-vap");
    assert!(labels(&s.frame(vec![])).contains("展开结果"));
    s.click("收起结果");
    s.click("查看草稿");
    assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40 kW"));
    s.heater(None, Some(35_000.0));
    s.wait_for_run(1);
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click_at(s: &mut Session, pos: Pos2) {
    s.frame(vec![Event::PointerMoved(pos), pointer(pos, true)]);
    s.frame(vec![pointer(pos, false)]);
}

fn copy(s: &mut Session) -> Vec<String> {
    s.output(vec![Event::Copy])
        .platform_output
        .commands
        .into_iter()
        .filter_map(|command| {
            if let egui::OutputCommand::CopyText(text) = command {
                Some(text)
            } else {
                None
            }
        })
        .collect()
}

fn cell(s: &mut Session, text: &str) -> Rect {
    let painted = rendered_text_rects(&s.output(vec![]));
    painted
        .iter()
        .find(|(label, _)| label == text)
        .unwrap_or_else(|| panic!("missing {text} in {painted:?}"))
        .1
}

#[test]
fn click_and_drag_copy_text_while_double_clicking_a_value_locates_its_row() {
    let mut s = converged();
    s.click("查看结果");
    activate(&mut s, "摩尔组成");
    s.frame(vec![]);
    let fraction = s.app.pr76_auto.accepted_run().1.unwrap();
    let rf_solver::pr76_execution::Pr76FlowExecutionOutcome::Acyclic(result) = fraction else {
        unreachable!()
    };
    let stream = &result.streams[&StreamId::from("s-vap")];
    let value = project_read_only::pr76::results::number_text(
        stream.overall_mole_fractions[&ComponentId::from("comp-a")] * 100.,
    );
    let rect = cell(&mut s, &value);
    click_at(&mut s, rect.center());
    assert_eq!(copy(&mut s).as_slice(), std::slice::from_ref(&value));
    assert!(labels(&s.frame(vec![])).contains("分相与组成 · s-vap"));
    for _ in 0..24 {
        s.frame(vec![]);
    }
    let from = rect.left_center() + egui::vec2(2., 0.);
    let to = rect.center();
    s.frame(vec![Event::PointerMoved(from)]);
    s.frame(vec![Event::PointerMoved(from), pointer(from, true)]);
    s.frame(vec![Event::PointerMoved(from.lerp(to, 0.55))]);
    s.frame(vec![Event::PointerMoved(to)]);
    s.frame(vec![pointer(to, false)]);
    let fragment = copy(&mut s);
    assert_eq!(fragment.len(), 1);
    assert!(
        !fragment[0].is_empty() && value.starts_with(&fragment[0]) && fragment[0] != value,
        "{fragment:?}"
    );
    assert_eq!(s.app.screen, StudioShellScreen::Results);
    click_at(&mut s, rect.center());
    click_at(&mut s, rect.center());
    assert_canvas(&mut s, "s-vap");
    assert_return(&mut s, StudioShellScreen::Results, "s-vap");
    s.wait_for_run(1);
}

mod scroll;

#[test]
fn paused_plan_change_and_new_result_reject_both_old_buttons() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.press(Key::Enter);
    s.wait_for_run(2);
    s.click("暂停自动");
    s.click("查看结果");
    let old_row = control(&s.frame(vec![]), "s-vap");
    s.action(old_row, Action::Click);
    assert_canvas(&mut s, "s-vap");
    s.press(Key::Enter);
    let old_back = control(&s.frame(vec![]), "返回原表");
    let rev = s.app.platform_host.document().revision;
    s.app.dispatch_ui_command("edit.undo");
    assert_eq!(s.app.platform_host.document().revision, rev);
    s.action(old_back, Action::Click);
    let stale = labels(&s.frame(vec![]));
    assert!(stale.contains("无法返回原表 · 原计算结果已失效"), "{stale}");
    assert!(!stale.contains("5.071318") && !stale.contains("4.928682"));
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    s.click("恢复自动");
    s.wait_for_run(3);
    s.click("查看结果");
    s.action(old_row, Action::Click);
    assert_eq!(s.app.screen, StudioShellScreen::Results);
    activate(&mut s, "s-vap");
    assert_canvas(&mut s, "s-vap");
    s.press(Key::Enter);
    s.action(old_back, Action::Click);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    s.click("返回原表");
    assert_eq!(s.app.screen, StudioShellScreen::Results);
}

#[test]
fn removing_and_restoring_a_stream_or_reopening_the_same_file_expires_the_visit() {
    let mut s = converged();
    s.click("暂停自动");
    s.click("查看结果");
    activate(&mut s, "s-vap");
    let old = control(&s.frame(vec![]), "返回原表");
    s.app.dispatch_ui_command("canvas.delete_selected_stream");
    s.action(old, Action::Click);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert!(labels(&s.frame(vec![])).contains("无法返回原表 · 流股已删除"));
    s.app.dispatch_ui_command("edit.undo");
    s.click("恢复自动");
    s.wait_for_run(2);
    assert!(s.app.save_project());
    s.click("查看结果");
    activate(&mut s, "s-vap");
    let back = control(&s.frame(vec![]), "返回原表");
    s.app.open_recent_project(s.path.clone());
    s.settle_editor();
    s.action(back, Action::Click);
    let reopened = labels(&s.frame(vec![]));
    assert!(reopened.contains("无法返回原表 · 工程已切换"), "{reopened}");
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
    s.click("恢复自动");
    s.wait_for_run(1);
    s.click("查看结果");
    activate(&mut s, "s-vap");
    s.action(back, Action::Click);
    assert_canvas(&mut s, "s-vap");
}

#[test]
fn run_page_row_returns_to_run_and_switching_streams_opens_an_ordinary_card() {
    let mut s = converged();
    s.app.screen = StudioShellScreen::Run;
    activate(&mut s, "摩尔组成");
    activate(&mut s, "s-liq");
    assert_canvas(&mut s, "s-liq");
    assert_return(&mut s, StudioShellScreen::Run, "s-liq");
    activate(&mut s, "s-liq");
    s.app.select_canvas_stream("inspector.focus_stream:s-vap");
    let ordinary = s.frame(vec![]);
    assert!(!labels(&ordinary).contains("返回原表"));
    s.click("流股表");
    let table = s.frame(vec![]);
    assert!(labels(&table).contains("温度 (K)"));
    assert!(!labels(&table).contains("合计 (mol%)"));
    s.wait_for_run(1);
}

#[test]
fn opening_and_returning_from_the_expanded_browser_reveals_the_actual_grid() {
    let mut s = converged();
    s.app.open_variable_browser();
    assert!(s.app.browser_expanded());
    s.click("流程结果表");
    assert!(!s.app.browser_expanded());
    activate(&mut s, "摩尔组成");
    activate(&mut s, "s-vap");
    assert_canvas(&mut s, "s-vap");
    s.app.open_variable_browser();
    assert_return(&mut s, StudioShellScreen::Workbench, "s-vap");
    assert!(!s.app.browser_expanded());
    s.wait_for_run(1);
}

#[test]
fn unavailable_composition_shows_no_numbers_and_closing_focuses_the_permanent_tab() {
    let mut s = converged();
    s.click("暂停自动");
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.click("仅应用");
    let canvas = control(&s.frame(vec![]), "流程图");
    s.action(canvas, Action::Focus);
    s.press(Key::R);
    activate(&mut s, "摩尔组成");
    let stale = s.frame(vec![]);
    let text = labels(&stale);
    assert!(text.contains("已暂停") && text.contains("合计 (mol%)"));
    assert!(!text.contains("40.395058") && !text.contains("4.878461"));
    for id in ["s-feed", "s-heated", "s-liq", "s-throttled", "s-vap"] {
        let target = stale
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(id))
            .unwrap();
        assert!(target.1.is_disabled());
    }
    let blanks = stale
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Label && n.value() == Some("—"))
        .count();
    assert_eq!(blanks, 25, "{text}");
    s.click("收起结果");
    let closed = s.frame(vec![]);
    assert_eq!(closed.focus, control(&closed, "流程结果"));
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
}

#[test]
fn locating_an_outlet_and_following_its_upstream_port_clears_the_old_return() {
    let mut s = converged();
    s.app.locale = StudioShellLocale::En;
    s.click("View results");
    activate(&mut s, "Mole composition");
    let tree = s.frame(vec![]);
    for id in ["s-feed", "s-heated", "s-liq", "s-throttled", "s-vap"] {
        control(&tree, &format!("Locate · {id}"));
    }
    s.action(control(&tree, "Locate · s-vap"), Action::Click);
    let canvas = s.frame(vec![]);
    assert!(labels(&canvas).contains("Return to table"));
    assert_eq!(
        s.app
            .platform_host
            .snapshot()
            .runtime
            .active_inspector_target,
        Some(InspectorTarget::Stream("s-vap".into()))
    );
    s.click("Locate upstream");
    let unit = s.frame(vec![]);
    assert_eq!(
        s.app
            .platform_host
            .snapshot()
            .runtime
            .active_inspector_target,
        Some(InspectorTarget::Unit("u-flash".into()))
    );
    assert!(!labels(&unit).contains("Return to table"));
    s.wait_for_run(1);
}
