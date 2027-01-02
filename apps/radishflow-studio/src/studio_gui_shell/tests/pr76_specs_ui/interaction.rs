//! Exercise the real shortcut dispatcher and editor widgets across egui frames.
use super::*;
use egui::{Event, ImeEvent, Key, Modifiers};

fn heater_editor() -> Session {
    let mut s = Session::new();
    s.select("u-heater");
    s
}

fn assert_text(s: &mut Session, label: &str, expected: &str) {
    assert_eq!(input(&s.frame(vec![]), label).1.value(), Some(expected));
}

fn assert_pressure(s: &Session, expected: Option<f64>) {
    let flow = &s.app.platform_host.document().flowsheet;
    assert_eq!(
        flow.units[&UnitId::from("u-heater")]
            .parameters
            .outlet_pressure_pa,
        expected
    );
}

#[test]
fn only_plain_enter_on_a_single_valid_duty_can_apply() {
    let mut s = heater_editor();
    let original = s
        .app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .clone();
    for text in ["35 kW", "1e-", "38 kWh"] {
        s.replace("热负荷", text);
        s.press(Key::Enter);
        assert_text(&mut s, "热负荷", text);
    }
    s.replace("热负荷", "38 kW");
    for modifiers in [Modifiers::SHIFT, Modifiers::COMMAND, Modifiers::ALT] {
        s.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
        s.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        }]);
        assert_text(&mut s, "热负荷", "38 kW");
    }
    assert_eq!(
        s.app.platform_host.modeling_inputs().workspace.flow_plan,
        original
    );
    s.press(Key::Enter);
    s.heater(None, Some(38_000.0));
    assert_text(&mut s, "热负荷", "38000");
    s.app.dispatch_ui_command("edit.undo");
    s.heater(None, Some(35_000.0));
}

#[test]
fn enter_accepting_an_ime_candidate_does_not_apply_the_duty() {
    let mut s = heater_editor();
    s.click("详细设置");
    s.select_all("热负荷");
    s.frame(vec![
        Event::Ime(ImeEvent::Enabled),
        Event::Ime(ImeEvent::Preedit("38000".into())),
    ]);
    assert!(button(&s.frame(vec![]), "应用").1.is_disabled());
    s.frame(vec![
        Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Ime(ImeEvent::Commit("38000".into())),
        Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    s.heater(None, Some(35_000.0));
    assert_text(&mut s, "热负荷", "38000");
    assert_eq!(s.app.pr76_drafts().pending_count(), 1);
    s.press(Key::Enter);
    s.heater(None, Some(38_000.0));
    assert_eq!(s.app.pr76_drafts().pending_count(), 0);
}

#[test]
fn cancelled_preedit_never_becomes_a_pending_edit_or_overwrites_a_draft() {
    let mut s = heater_editor();
    for cancel_with_escape in [false, true] {
        if cancel_with_escape {
            s.replace("热负荷", "37 kW");
        }
        s.select_all("热负荷");
        s.frame(vec![
            Event::Ime(ImeEvent::Enabled),
            Event::Ime(ImeEvent::Preedit("38000".into())),
        ]);
        assert_text(&mut s, "热负荷", "38000");
        assert_eq!(
            s.app.pr76_drafts().pending_count(),
            usize::from(cancel_with_escape)
        );
        if cancel_with_escape {
            s.press(Key::Escape);
            assert_text(&mut s, "热负荷", "37 kW");
            s.press(Key::Escape);
        } else {
            s.frame(vec![Event::Ime(ImeEvent::Disabled)]);
            s.press(Key::Enter);
        }
        assert_text(&mut s, "热负荷", "35000");
        assert_eq!(s.app.pr76_drafts().pending_count(), 0);
        s.heater(None, Some(35_000.0));
    }
}

#[test]
fn unit_dialog_has_priority_over_focused_specification_keys() {
    let mut s = heater_editor();
    s.click("详细设置");
    s.replace("热负荷", "38 kW");
    let view = rf_ui::DisplayUnitViewId(s.app.current_window_id().unwrap());
    s.app.open_view_unit_settings(view);
    s.press(Key::Enter);
    s.heater(None, Some(35_000.0));
    assert!(s.app.unit_settings.is_open());
    s.press(Key::Escape);
    assert!(!s.app.unit_settings.is_open());
    assert_text(&mut s, "热负荷", "38 kW");
    assert!(labels(&s.frame(vec![])).contains("返回流程图"));
}

#[test]
fn multiple_edits_share_one_review_and_one_undo_across_inspector_and_details() {
    let mut s = heater_editor();
    s.click("详细设置");
    s.replace("出口压力", "4.9 MPa");
    s.press(Key::Enter);
    assert_pressure(&s, None);
    s.click("返回流程图");
    s.replace("热负荷", "40 kW");
    s.press(Key::Enter);
    s.heater(None, Some(35_000.0));
    assert_pressure(&s, None);
    let tree = s.frame(vec![]);
    let text = labels(&tree);
    for summary in [
        "热负荷  35000 W → 40000 W",
        "出口压力  沿用入口 → 4900000 Pa",
    ] {
        assert!(text.contains(summary), "{summary}\n{text}");
    }
    assert!(!button(&tree, "应用 2 项修改").1.is_disabled());
    s.click("应用 2 项修改");
    s.heater(None, Some(40_000.0));
    assert_pressure(&s, Some(4_900_000.0));
    s.app.dispatch_ui_command("edit.undo");
    s.heater(None, Some(35_000.0));
    assert_pressure(&s, None);
    s.app.dispatch_ui_command("edit.redo");
    s.heater(None, Some(40_000.0));
    assert_pressure(&s, Some(4_900_000.0));
}

#[test]
fn escape_peels_menu_then_field_then_details_and_revert_only_drops_this_object() {
    let mut s = heater_editor();
    s.select("u-feed");
    s.replace("温度", "333 K");
    s.select("u-heater");
    s.click("详细设置");
    s.replace("出口压力", "4.9 MPa");
    s.choose_unit("热负荷 输入单位", Key::End);
    s.replace("热负荷", "1e-");
    let selector = s.focus_unit("热负荷 输入单位");
    s.press(Key::Enter);
    s.frame(vec![]);
    assert!(s.ctx.memory(|m| m.any_popup_open()));
    let closed = s.press(Key::Escape);
    assert_eq!(closed.focus, selector);
    assert!(!s.ctx.memory(|m| m.any_popup_open()));
    assert_text(&mut s, "热负荷", "1e-");
    s.press(Key::Escape);
    assert_text(&mut s, "热负荷", "35000");
    assert_text(&mut s, "出口压力", "4.9 MPa");
    assert!(labels(&s.frame(vec![])).contains("返回流程图"));
    s.press(Key::Escape);
    let tree = s.frame(vec![]);
    assert_eq!(tree.focus, button(&tree, "详细设置").0);
    assert_text(&mut s, "出口压力", "4.9 MPa");
    s.replace("热负荷", "38 kW");
    s.press(Key::Escape);
    assert_text(&mut s, "热负荷", "35000");
    assert_text(&mut s, "出口压力", "4.9 MPa");
    s.replace("热负荷", "37 kW");
    s.click("还原");
    assert_text(&mut s, "热负荷", "35000");
    assert_text(&mut s, "出口压力", "");
    assert_pressure(&s, None);
    assert_eq!(s.app.pr76_drafts().pending_count(), 1);
    s.select("u-feed");
    assert_text(&mut s, "温度", "333 K");
}

#[test]
fn mode_changes_require_explicit_apply_and_inactive_text_is_not_submitted() {
    let mut s = heater_editor();
    s.click("定温");
    s.replace("出口温度", "370 K");
    s.click("应用 2 项修改");
    s.click("定负荷");
    s.replace("热负荷", "38 kW");
    s.press(Key::Enter);
    s.heater(Some(370.0), None);
    s.replace("出口压力", "4.9 MPa");
    let tree = s.frame(vec![]);
    assert!(labels(&tree).contains("规格模式  定温 → 定负荷"));
    assert!(labels(&tree).contains("热负荷  未指定 → 38000 W"));
    assert!(!button(&tree, "应用 3 项修改").1.is_disabled());
    s.click("定温");
    s.click("应用");
    s.heater(Some(370.0), None);
    assert_pressure(&s, Some(4_900_000.0));
}

#[test]
fn rejected_application_retains_all_draft_values_and_can_be_retried() {
    use radishflow_studio::{
        inspector_draft_discard_command_id, inspector_draft_update_command_id,
    };
    let mut s = heater_editor();
    let field = "unit:u-flash:outlet_pressure_pa";
    s.select("u-flash");
    s.app
        .dispatch_inspector_field_draft_update(inspector_draft_update_command_id(field), "1e-");
    s.select("u-heater");
    s.replace("出口压力", "4.9 MPa");
    s.replace("热负荷", "38 kW");
    s.click("应用 2 项修改");
    assert!(labels(&s.frame(vec![])).contains("请先完成或放弃其他检查器"));
    assert_text(&mut s, "热负荷", "38 kW");
    assert_text(&mut s, "出口压力", "4.9 MPa");
    s.heater(None, Some(35_000.0));
    assert_pressure(&s, None);
    s.select("u-flash");
    s.app
        .dispatch_inspector_field_draft_discard(inspector_draft_discard_command_id(field));
    s.select("u-heater");
    s.click("应用 2 项修改");
    s.heater(None, Some(38_000.0));
    assert_pressure(&s, Some(4_900_000.0));
}

#[test]
fn delayed_apply_or_revert_cannot_target_the_next_equal_draft() {
    let mut s = heater_editor();
    s.replace("热负荷", "40 kW");
    let old = s.frame(vec![]);
    let apply = button(&old, "应用").0;
    let revert = button(&old, "还原").0;
    s.replace("热负荷", "42 kW");
    s.replace("热负荷", "40 kW");
    let current = s.frame(vec![]);
    assert_ne!(apply, button(&current, "应用").0);
    assert_ne!(revert, button(&current, "还原").0);
    s.action(apply, Action::Click);
    s.action(revert, Action::Click);
    assert_text(&mut s, "热负荷", "40 kW");
    s.heater(None, Some(35_000.0));
    s.click("应用");
    s.heater(None, Some(40_000.0));
}
