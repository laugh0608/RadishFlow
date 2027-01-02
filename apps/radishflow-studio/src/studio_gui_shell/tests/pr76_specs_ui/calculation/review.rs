//! The disk view and the retained editor can refer to the very same project.
use super::*;
use std::time::{Duration, Instant};

fn wait_for_review(s: &mut Session) -> TreeUpdate {
    let until = Instant::now() + Duration::from_secs(10);
    while s.app.pr76_run.is_some() {
        s.frame(vec![]);
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
    s.frame(vec![])
}

fn choose_package(s: &mut Session) {
    s.replace("清单", "full-manifest.json");
    s.replace("数据", "full-payload.json");
}

fn select_stream(s: &mut Session, tree: &TreeUpdate, id: &str) {
    let stream = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(id))
        .unwrap()
        .0;
    s.action(stream, Action::Click);
    let text = labels(&s.frame(vec![]));
    assert!(text.contains(&format!("分相与组成 · {id}")), "{text}");
}

#[test]
fn review_reads_disk_without_touching_applied_values_drafts_or_the_editor_result() {
    let mut s = converged();
    let original = fs::read(&s.path).unwrap();
    s.select("u-heater");
    s.replace("热负荷", "40 kW");
    s.click("应用并复算");
    s.wait_for_run(2);
    s.replace("热负荷", "1e-");
    let checkpoint = s.app.project_departure_checkpoint();
    let binding = s.app.pr76_basis.binding().unwrap();
    let editor = s.app.pr76_auto.accepted_run().1.unwrap().clone();
    let revert = button(&s.frame(vec![]), "还原").0;
    let request = |s: &mut Session| {
        s.app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(s.path.clone())));
        s.app.pick_project(ProjectOpenMode::ReviewPr76);
        assert!(!s.app.has_pr76_review());
        let notice = labels(&s.frame(vec![]));
        assert!(
            !notice.contains("放弃") && notice.contains("只读复算"),
            "{notice}"
        );
    };
    request(&mut s);
    s.click("取消打开");
    assert!(!s.app.has_pr76_review());
    assert_eq!(s.app.project_departure_checkpoint(), checkpoint);
    request(&mut s);
    s.click("仍然打开");
    assert!(s.app.has_pr76_review());
    let opened = labels(&s.frame(vec![]));
    assert!(
        opened.contains("35000 W") && !opened.contains("357.577817"),
        "{opened}"
    );
    s.action(revert, Action::Click);
    choose_package(&mut s);
    s.press(egui::Key::F5);
    assert!(s.app.pr76_run.is_some());
    s.press(egui::Key::Escape);
    let cancelled = labels(&wait_for_review(&mut s));
    assert!(
        cancelled.contains("已取消") && !cancelled.contains("354.382482"),
        "{cancelled}"
    );
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, Some(&editor)));
    s.press(egui::Key::F5);
    let solved = wait_for_review(&mut s);
    let text = labels(&solved);
    assert!(
        text.contains("354.382482") && !text.contains("357.577817"),
        "{text}"
    );
    select_stream(&mut s, &solved, "s-vap");
    s.press(egui::Key::R);
    assert!(s.app.has_pr76_review());
    s.click("返回工作区");
    let returned = s.frame(vec![]);
    assert!(!s.app.has_pr76_review() && !s.app.background_busy());
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert_eq!(input(&returned, "热负荷").1.value(), Some("1e-"));
    s.heater(None, Some(40_000.));
    assert_eq!(s.app.project_departure_checkpoint(), checkpoint);
    assert_eq!(s.app.pr76_basis.binding(), Some(binding));
    assert_eq!(s.app.pr76_auto.accepted_run(), (2, Some(&editor)));
    assert_eq!(fs::read(&s.path).unwrap(), original);
}

#[test]
fn recycle_selection_and_a_late_reply_leave_the_paused_editor_on_its_own_row() {
    let mut s = converged();
    assert!(s.app.save_project());
    let original = fs::read(&s.path).unwrap();
    s.click("暂停自动");
    s.click("查看结果");
    let tree = s.frame(vec![]);
    let liquid = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("s-liq"))
        .unwrap()
        .0;
    s.action(liquid, Action::Click);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    assert!(labels(&s.frame(vec![])).contains("返回原表"));
    let saved_path = s.app.project_open.path_input.clone();
    let editor = s.app.pr76_auto.accepted_run().1.unwrap().clone();
    let recycle = s.path.with_file_name("recycle.rfproj.json");
    let bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/automation/pr76-v17-synthetic/recycle.rfproj.json"
    ));
    fs::write(&recycle, bytes).unwrap();
    s.app.project_file_picker = Box::new(TestProjectFilePicker::new(Some(recycle.clone())));
    s.app.pick_project(ProjectOpenMode::ReviewPr76);
    assert!(s.app.has_pr76_review());
    choose_package(&mut s);
    s.press(egui::Key::F5);
    let solved = wait_for_review(&mut s);
    let text = labels(&solved);
    assert!(
        text.contains("回流验证通过") && text.contains("4.932108"),
        "{text}"
    );
    select_stream(&mut s, &solved, "s-rec");
    let close = button(&solved, "返回工作区").0;
    s.press(egui::Key::F5);
    assert!(s.app.pr76_run.is_some());
    // Close before the next poll, even if the worker has already finished.
    s.action(close, Action::Click);
    assert!(!s.app.has_pr76_review());
    let workspace = labels(&wait_for_review(&mut s));
    assert!(workspace.contains("返回原表"), "{workspace}");
    s.click("返回原表");
    let returned = labels(&s.frame(vec![]));
    for expected in ["暂停 · 已收敛", "分相与组成 · s-liq", "354.382482"] {
        assert!(returned.contains(expected), "{returned}");
    }
    assert!(!returned.contains("回流验证通过") && !returned.contains("4.932108"));
    assert_eq!(s.app.screen, StudioShellScreen::Results);
    assert_eq!(s.app.project_open.path_input, saved_path);
    assert_eq!(s.app.current_project_path(), Some(s.path.as_path()));
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, Some(&editor)));
    assert_eq!(fs::read(recycle).unwrap(), bytes);
    assert_eq!(fs::read(&s.path).unwrap(), original);
}
