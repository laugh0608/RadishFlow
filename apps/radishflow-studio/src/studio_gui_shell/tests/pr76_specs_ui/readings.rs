//! Assert the output delivered for the edit itself, including content painted
//! before a detailed specification can commit at the end of the workspace.
use super::*;
use calculation::converged;

const APPLIED: &str = "读数对应已应用工况 · u-heater 35 kW";

#[test]
fn draft_then_detail_enter_withdraws_earlier_panels_in_the_commit_frame() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "1e-");
    let invalid = labels(&s.frame(vec![]));
    assert!(
        invalid.contains(APPLIED) && invalid.contains("4.878461"),
        "{invalid}"
    );
    s.click("详细设置");
    s.replace("热负荷", "40 kW");
    let pending = labels(&s.frame(vec![]));
    for expected in [
        APPLIED,
        "实际热负荷 · 35000 W",
        "气相 · s-vap  4.878461 mol/s",
    ] {
        assert!(pending.contains(expected), "{expected} in {pending}");
    }
    s.wait_for_run(1);
    let keys = [true, false].map(|pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: Some(egui::Key::Enter),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let output = s.output(keys.into());
    let text = labels(output.platform_output.accesskit_update.as_ref().unwrap());
    for old in [APPLIED, "35000 W", "4.878461", "5.121539", "结果流股 · 5"] {
        assert!(!text.contains(old), "{old} in {text}");
        assert!(
            !rendered_text_rects(&output)
                .iter()
                .any(|(t, _)| t.contains(old))
        );
    }
    for expected in [
        "实际热负荷 · — W",
        "气相 · s-vap  — mol/s",
        "液相 · s-liq  — mol/s",
        "返回流程图",
    ] {
        assert!(text.contains(expected), "{expected} in {text}");
    }
    s.heater(None, Some(40_000.0));
    s.wait_for_run(2);
    let updated = labels(&s.frame(vec![]));
    for expected in ["实际热负荷 · 40000 W", "5.071318", "4.928682"] {
        assert!(updated.contains(expected), "{expected} in {updated}");
    }
}

#[test]
fn canvas_and_stream_inspector_keep_their_target_and_share_the_accepted_result() {
    let mut s = converged();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.app.dispatch_ui_command("inspector.focus_stream:s-vap");
    let text = labels(&s.frame(vec![]));
    for expected in [APPLIED, "Vapor · 4.878461 mol/s", "Pa · 4.878461 mol/s"] {
        assert!(text.contains(expected), "{expected} in {text}");
    }
    assert!(!text.contains("尚无求解结果"));
    s.app.screen = StudioShellScreen::Results;
    let table = labels(&s.frame(vec![]));
    assert!(table.contains(APPLIED) && table.contains("354.382482"));
    s.click("暂停自动");
    s.click("查看草稿");
    s.click("仅应用");
    s.app.dispatch_ui_command("inspector.focus_stream:s-vap");
    let paused = labels(&s.frame(vec![]));
    for expected in ["已暂停", "Vapor · — mol/s", "— K · — Pa · — mol/s"] {
        assert!(paused.contains(expected), "{expected} in {paused}");
    }
    assert!(!paused.contains("4.878461") && !paused.contains(APPLIED));
    s.assert_heater_caption("40000 W");
    s.click("恢复自动");
    s.wait_for_run(2);
    let resumed = labels(&s.frame(vec![]));
    for expected in ["Vapor · 5.071318 mol/s", "Pa · 5.071318 mol/s"] {
        assert!(resumed.contains(expected), "{expected} in {resumed}");
    }
    assert!(!resumed.contains("4.878461"));
}

#[test]
fn hovering_the_same_canvas_label_cannot_keep_the_pre_edit_tooltip() {
    let mut s = converged();
    s.select("u-heater");
    s.click("暂停自动");
    s.replace("热负荷", "40 kW");
    s.app.select_canvas_stream("inspector.focus_stream:s-vap");
    let ctx = egui::Context::default();
    ctx.style_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
        style.animation_time = 0.0;
    });
    let canvas = |s: &mut Session, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 800.0),
            )),
            focused: true,
            events,
            ..Default::default()
        };
        rendered_text_rects(&ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                s.app.render_canvas_drop_surface(ui, ui.available_width());
            });
        }))
    };
    canvas(&mut s, vec![]);
    let first = canvas(&mut s, vec![]);
    let label = first
        .iter()
        .find(|(t, _)| t == "Vapor · 4.878461 mol/s")
        .unwrap_or_else(|| panic!("missing vapor readout in {first:?}"))
        .1;
    let point = label.left_center() + egui::vec2(10., 0.);
    canvas(&mut s, vec![egui::Event::PointerMoved(point)]);
    let hover = |s: &mut Session| {
        canvas(s, vec![]);
        canvas(s, vec![])
            .into_iter()
            .map(|(text, _)| text)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let old = hover(&mut s);
    assert!(
        old.contains("Pa · 4.878461 mol/s") && old.contains(APPLIED),
        "{old}"
    );
    s.click("查看草稿");
    s.click("仅应用");
    s.app.select_canvas_stream("inspector.focus_stream:s-vap");
    let empty = hover(&mut s);
    assert!(
        empty.contains("— K · — Pa · — mol/s") && empty.contains("已暂停"),
        "{empty}"
    );
    assert!(!empty.contains("4.878461") && !empty.contains("5.121539"));
    s.click("恢复自动");
    s.wait_for_run(2);
    let new = hover(&mut s);
    assert!(
        new.contains("Pa · 5.071318 mol/s") && !new.contains("4.878461"),
        "{new}"
    );
}

#[test]
fn narrow_scrolled_table_keeps_columns_and_rows_across_invalidation() {
    let mut s = converged();
    commit_unit_parameter(
        &mut s.app,
        "u-flash",
        "unit:u-flash:outlet_pressure_pa",
        "2000000.123456",
    );
    s.wait_for_run(2);
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.0);
    let draw = |s: &mut Session, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 960.0),
            )),
            focused: true,
            events,
            ..Default::default()
        };
        rendered_text_rects(&ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                s.app.render_pr76_results(ui);
            });
        }))
    };
    let cell = |rows: &[(String, egui::Rect)], name: &str| {
        rows.iter()
            .find(|(t, _)| t == name)
            .unwrap_or_else(|| panic!("{name} in {rows:?}"))
            .1
            .min
    };
    draw(&mut s, vec![]);
    let first = draw(&mut s, vec![]);
    let pos = cell(&first, "s-vap") + egui::vec2(6., 6.);
    let scroll = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-800., 0.),
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut s, vec![egui::Event::PointerMoved(pos), scroll]);
    for _ in 0..12 {
        draw(&mut s, vec![]);
    }
    let current = draw(&mut s, vec![]);
    assert!(first.iter().any(|(t, _)| t == "2000000.123456"));
    assert!(!first.iter().any(|(t, _)| t == "名称"));
    assert!(cell(&current, "名称").x < 360.);
    assert!(!current.iter().any(|(t, _)| t == "s-vap"));
    s.click("暂停自动");
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.click("仅应用");
    draw(&mut s, vec![]);
    let empty = draw(&mut s, vec![]);
    assert!(!empty.iter().any(|(t, _)| t == "2000000.123456"));
    s.click("恢复自动");
    s.wait_for_run(3);
    draw(&mut s, vec![]);
    let restored = draw(&mut s, vec![]);
    for name in ["摩尔焓 (J/mol)", "名称", "Vapor", "Liquid", "能量衡算"] {
        let a = cell(&current, name);
        let b = cell(&empty, name);
        assert!(a.distance(b) <= 1., "{name} moved from {a:?} to {b:?}");
        let c = cell(&restored, name);
        assert!(a.distance(c) <= 1., "{name} moved from {a:?} to {c:?}");
    }
}
