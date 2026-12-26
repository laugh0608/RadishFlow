//! Navigation, preview and Apply must agree with actual editor starts.
use super::*;
use std::path::Path;

mod review;

pub(super) fn converged() -> Session {
    converge(Session::new())
}

pub(super) fn converge(mut s: Session) -> Session {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic");
    let dir = s._dir.path().canonicalize().unwrap();
    for file in ["full-manifest.json", "full-payload.json"] {
        fs::copy(base.join(file), dir.join(file)).unwrap();
    }
    s.app.bind_auto_test_package(&dir);
    s.wait_for_run(1);
    s
}

fn focused(s: &mut Session, field: &str, text: &str) {
    let tree = s.frame(vec![]);
    let (id, node) = input(&tree, field);
    assert_eq!(tree.focus, *id, "{field}");
    assert_eq!(node.value(), Some(text));
}

#[test]
fn pending_group_beats_results_and_keyboard_navigation_does_not_apply() {
    let mut s = converged();
    s.click("查看结果");
    assert_eq!(s.app.screen, StudioShellScreen::Results);
    assert!(labels(&s.frame(vec![])).contains("354.382482"));
    s.click("查看结果");
    s.wait_for_run(1);
    s.app.screen = StudioShellScreen::Workbench;
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.click("详细设置");
    assert!(!button(&s.frame(vec![]), "应用并复算").1.is_disabled());
    s.app.screen = StudioShellScreen::Results;
    let tree = s.frame(vec![]);
    assert!(labels(&tree).contains("354.382482"));
    let draft = button(&tree, "查看草稿").0;
    s.action(draft, Action::Focus);
    s.press(egui::Key::Enter);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    focused(&mut s, "热负荷", "40 kW");
    s.heater(None, Some(35_000.0));
    s.wait_for_run(1);
    s.click("应用并复算");
    s.wait_for_run(2);
    s.heater(None, Some(40_000.0));
    s.click("查看结果");
    assert!(labels(&s.frame(vec![])).contains("357.577817"));
    s.wait_for_run(2);
}

#[test]
fn paused_group_keeps_its_count_and_resume_uses_only_the_latest_specification() {
    let mut s = converged();
    s.select("u-heater");
    s.click("暂停自动");
    s.click("查看结果");
    s.wait_for_run(1);
    s.app.screen = StudioShellScreen::Workbench;
    s.replace("热负荷", "30 kW");
    s.click("仅应用");
    s.heater(None, Some(30_000.0));
    s.replace("出口压力", "4.9 MPa");
    s.replace("热负荷", "40 kW");
    let tree = s.frame(vec![]);
    assert!(labels(&tree).contains("已暂停。应用后需手动恢复自动计算。"));
    s.click("应用 2 项修改");
    s.heater(None, Some(40_000.0));
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
    s.click("恢复自动");
    s.wait_for_run(2);
    s.click("查看结果");
    s.wait_for_run(2);
}

#[test]
fn candidate_preflight_detects_new_gaps_and_the_last_repair_without_mutating_input() {
    let mut s = converged();
    s.select("u-heater");
    let before = s.app.project_departure_checkpoint();
    s.click("未指定");
    let clear = s.frame(vec![]);
    assert!(!button(&clear, "应用").1.is_disabled());
    assert_eq!(s.app.project_departure_checkpoint(), before);
    s.wait_for_run(1);
    s.click("应用");
    s.heater(None, None);
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
    s.app.screen = StudioShellScreen::Results;
    s.click("检查");
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    s.click("定负荷");
    s.replace("热负荷", "35 kW");
    s.click("详细设置");
    let before = s.app.project_departure_checkpoint();
    let filled = s.frame(vec![]);
    assert!(labels(&filled).contains("应用后自动复算。"));
    assert_eq!(s.app.project_departure_checkpoint(), before);
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
    s.click("应用 2 项修改");
    s.wait_for_run(2);
}

#[test]
fn a_second_group_defers_scheduling_and_invalid_drafts_keep_their_focus() {
    let mut s = converged();
    s.select("u-feed");
    s.replace("压力", "1e-");
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.replace("出口压力", "4.9 MPa");
    let tree = s.frame(vec![]);
    assert!(labels(&tree).contains("还有其他规格草稿，处理完后再自动计算。"));
    s.click("应用 2 项修改");
    s.heater(None, Some(40_000.0));
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
    s.click("查看草稿");
    focused(&mut s, "压力", "1e-");
    assert!(button(&s.frame(vec![]), "应用").1.is_disabled());
    s.click("还原");
    s.wait_for_run(2);
}

#[test]
fn package_repair_focuses_the_first_missing_path_before_validation() {
    let mut s = converged();
    s.click("查看物性与组分");
    fs::write(s._dir.path().join("full-payload.json"), b"invalid").unwrap();
    s.click("重新核对");
    s.settle_editor();
    assert!(s.app.pr76_basis.binding_failure().is_some());
    for field in ["清单", "数据"] {
        s.select_all(field);
        s.press(egui::Key::Backspace);
    }
    for (field, path) in [
        ("清单", "full-manifest.json"),
        ("数据", "full-payload.json"),
    ] {
        s.click("查看问题");
        let tree = s.frame(vec![]);
        assert!(button(&tree, "校验物性包").1.is_disabled());
        assert_eq!(tree.focus, input(&tree, field).0);
        s.frame(vec![egui::Event::Text(path.into())]);
        focused(&mut s, field, path);
    }
    s.click("查看问题");
    let tree = s.frame(vec![]);
    let (id, validate) = button(&tree, "校验物性包");
    assert_eq!(tree.focus, *id);
    assert!(!validate.is_disabled());
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
}

#[test]
fn failure_goes_to_feed_temperature_and_fix_needs_explicit_resume() {
    let mut s = converged();
    s.select("u-feed");
    s.replace("温度", "299");
    s.click("应用并复算");
    s.settle_editor();
    s.app.screen = StudioShellScreen::Results;
    let tree = s.frame(vec![]);
    let failed = labels(&tree);
    assert!(failed.contains("thermo.pr76.temperature_outside_cp_domain"));
    assert!(!failed.contains("354.382482"));
    assert!(
        !tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("恢复自动"))
    );
    s.click("查看问题");
    focused(&mut s, "温度", "299");
    s.replace("温度", "330");
    s.click("仅应用");
    s.settle_editor();
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, None));
    s.click("恢复自动");
    s.wait_for_run(3);
}

#[test]
fn review_previews_the_first_edit_and_switches_to_auto_only_after_apply() {
    let mut s = converged();
    assert!(s.app.save_project());
    s.app.open_recent_project(s.path.clone());
    s.settle_editor();
    s.select("u-heater");
    let ready = s.frame(vec![]);
    assert!(labels(&ready).contains("查阅中"));
    assert!(!button(&ready, "恢复自动").1.is_disabled());
    s.replace("热负荷", "35 kW");
    assert!(button(&s.frame(vec![]), "应用").1.is_disabled());
    s.replace("热负荷", "38 kW");
    let draft = s.frame(vec![]);
    assert!(!button(&draft, "应用并复算").1.is_disabled());
    assert!(labels(&draft).contains("查阅中"));
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
    s.click("应用并复算");
    s.wait_for_run(1);
    s.heater(None, Some(38_000.0));
    assert!(labels(&s.frame(vec![])).contains("自动 · 已收敛"));
}

#[test]
fn primary_check_goes_from_empty_palette_to_the_exact_missing_port() {
    let (dir, app, ctx) = pr76_basis_ui::blank_with_package_picker();
    let (app, ctx) = pr76_basis_ui::select_all_components(app, ctx);
    let mut s = Session {
        path: dir.path().join("empty.rfproj.json"),
        _dir: dir,
        app,
        ctx,
    };
    s.app.screen = StudioShellScreen::Property;
    s.click("检查");
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert_eq!(s.app.left_sidebar_tab, StudioShellLeftSidebarTab::Palette);
    s.app.dispatch_ui_command("canvas.begin_place_unit.feed");
    s.app
        .dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(64.0, 40.0));
    s.app.screen = StudioShellScreen::Results;
    let before = s.app.project_departure_checkpoint();
    s.click("检查");
    let tree = s.frame(vec![]);
    assert!(
        tree.nodes
            .iter()
            .any(|(id, n)| tree.focus == *id
                && n.value().is_some_and(|value| value.contains("outlet"))),
        "focus {:?}",
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .map(|(_, n)| (n.role(), n.label(), n.value()))
    );
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert_eq!(s.app.project_departure_checkpoint(), before);
    assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
}

#[test]
fn draft_action_focuses_the_unit_name_even_for_a_grouped_spec_owner() {
    use radishflow_studio::inspector_draft_update_command_id;
    let mut s = converged();
    s.select("u-heater");
    let key =
        rf_ui::unit_inspector_draft_key(&"u-heater".into(), &rf_ui::UnitInspectorDraftField::Name);
    s.app
        .dispatch_inspector_field_draft_update(inspector_draft_update_command_id(&key), "New name");
    s.app.screen = StudioShellScreen::Results;
    s.click("查看草稿");
    let tree = s.frame(vec![]);
    assert!(
        tree.nodes
            .iter()
            .any(|(id, n)| tree.focus == *id && n.value() == Some("New name"))
    );
    assert_eq!(s.app.window_save_state().pending_input_count, 1);
    s.wait_for_run(1);
}

#[test]
fn primary_button_stays_right_aligned_and_separate_from_status_in_both_languages() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    for (locale, label) in [
        (StudioShellLocale::ZhCn, "查看草稿"),
        (StudioShellLocale::En, "View drafts"),
    ] {
        s.app.locale = locale;
        for width in [520.0, 900.0, 1440.0] {
            let mut draw = || {
                s.ctx
                    .run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 900.0),
                            )),
                            focused: true,
                            ..Default::default()
                        },
                        |ctx| s.app.update(ctx),
                    )
                    .platform_output
                    .accesskit_update
                    .unwrap()
            };
            draw();
            let tree = draw();
            let (_, node) = button(&tree, label);
            let r = node.bounds().unwrap();
            assert!(
                r.x1 <= width as f64 && r.x1 >= width as f64 - 20.0 && r.y1 < 100.0,
                "{label} {width} {r:?}"
            );
            for (_, n) in &tree.nodes {
                if n.role() == Role::Label
                    && let Some(b) = n.bounds()
                {
                    assert!(
                        b.y0 >= r.y1 || b.y1 <= r.y0 || b.x1 <= r.x0 || b.x0 >= r.x1,
                        "{r:?} overlaps {:?} {b:?}",
                        n.value()
                    );
                }
            }
        }
    }
    s.wait_for_run(1);
}

#[test]
fn feed_outlet_draft_hands_focus_to_the_unit_after_the_inspector_changes() {
    let mut s = converged();
    s.app.dispatch_ui_command("inspector.focus_stream:s-feed");
    s.frame(vec![]);
    s.replace("压力", "1e-");
    s.click("查看草稿");
    focused(&mut s, "压力", "1e-");
    focused(&mut s, "压力", "1e-");
    s.wait_for_run(1);
}
