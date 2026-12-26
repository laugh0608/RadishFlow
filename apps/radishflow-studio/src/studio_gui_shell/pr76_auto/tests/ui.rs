use super::*;
use egui::accesskit::{Action, ActionRequest, TreeUpdate};

impl Session {
    fn frame(&mut self, events: Vec<egui::Event>) -> TreeUpdate {
        self.ctx
            .run(
                egui::RawInput {
                    focused: true,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1440.0, 1100.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| self.app.update(ctx),
            )
            .platform_output
            .accesskit_update
            .unwrap()
    }

    fn click(&mut self, label: &str) {
        let tree = self.frame(vec![]);
        let (target, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap_or_else(|| panic!("missing {label} in {}", labels(&tree)));
        assert!(!node.is_disabled());
        self.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target: *target,
            action: Action::Click,
            data: None,
        })]);
    }
}

fn labels(tree: &TreeUpdate) -> String {
    tree.nodes
        .iter()
        .flat_map(|(_, n)| [n.label(), n.value()].into_iter().flatten())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn flash_link_to_pressure_then_enter_computes_once_and_renders_balances() {
    let mut s = Session::new(false);
    assert!(s.app.save_project());
    s.app.open_recent_project(s.path.clone());
    s.settle();
    assert_eq!(s.app.pr76_auto.mode, Mode::Review);
    assert!(s.app.pr76_basis.binding().is_some());
    s.frame(vec![]);
    let incomplete = labels(&s.frame(vec![]));
    assert!(incomplete.contains("待补全") && incomplete.contains("阻断问题 · 0"));
    s.click("u-flash · 请填写闪蒸罐出口压力");
    s.frame(vec![]);
    s.frame(vec![]);
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    s.frame(vec![egui::Event::Text("2000000".into())]);
    assert_eq!(s.app.pr76_auto.starts, 0);
    assert_eq!(
        s.app.platform_host.document().flowsheet.units[&UnitId::from("u-flash")]
            .parameters
            .outlet_pressure_pa,
        None
    );
    let key = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: Some(egui::Key::Enter),
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    s.frame(vec![key(true), key(false)]);
    assert_eq!(s.app.pr76_auto.mode, Mode::Auto);
    assert_eq!(
        s.app.platform_host.document().flowsheet.units[&UnitId::from("u-flash")]
            .parameters
            .outlet_pressure_pa,
        Some(2_000_000.0)
    );
    s.settle();
    s.verify(35_000.0);
    let summary = labels(&s.frame(vec![]));
    for expected in ["4.878461", "5.121539", "已收敛"] {
        assert!(summary.contains(expected), "{summary}");
    }
    s.click("查看流程结果");
    let result = labels(&s.frame(vec![]));
    for expected in ["物性包指纹", "354.382482", "分相与组成", "能量衡算"] {
        assert!(result.contains(expected), "{result}");
    }
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.click("暂停自动");
    s.heat(40_000.0);
    let after = labels(&s.frame(vec![]));
    assert!(!after.contains("354.382482"));
    assert!(after.contains("当前输入尚无有效计算结果"));
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.click("恢复自动");
    s.settle();
    s.verify(40_000.0);
    assert_eq!(s.app.pr76_auto.starts, 2);
}

#[test]
fn invalid_binary_pair_at_confirmed_paths_stops_before_solver_publication() {
    let mut s = Session::new(true);
    s.tick();
    s.queued();
    let payload = s.root.path().join("full-payload.json");
    let manifest = s.root.path().join("full-manifest.json");
    let mut p = rf_store::read_pr76_property_package_payload(&payload).unwrap();
    p.binary_interactions.remove(0);
    let mut m = rf_store::read_property_package_manifest(&manifest).unwrap();
    let integrity = rf_store::pr76_property_package_payload_integrity(&p).unwrap();
    m.hash = integrity.hash;
    m.size_bytes = integrity.size_bytes;
    rf_store::write_pr76_property_package_payload(&payload, &p).unwrap();
    rf_store::write_property_package_manifest(&manifest, &m).unwrap();
    s.settle();
    assert_eq!(s.app.pr76_auto.mode, Mode::Paused);
    assert!(s.app.pr76_auto.result.is_none());
    assert!(
        s.app
            .pr76_basis
            .binding_failure()
            .unwrap()
            .contains("property_package.invalid_data")
    );
    s.frame(vec![]);
    assert!(s.app.pr76_run_status().contains("暂停 · 计算受阻"));
    assert!(labels(&s.frame(vec![])).contains("阻断问题 · 1"));
    s.click("定位到物性包");
    assert_eq!(s.app.screen, StudioShellScreen::Property);
}

#[test]
fn cp_failure_locates_the_feed_and_waits_for_explicit_resume() {
    let mut s = Session::new(true);
    s.feed(299.0);
    s.settle();
    s.app.screen = StudioShellScreen::Results;
    let blocked = labels(&s.frame(vec![]));
    assert!(
        blocked.contains("thermo.pr76.temperature_outside_cp_domain"),
        "{blocked}"
    );
    s.click("定位设备 u-feed");
    assert_eq!(s.app.screen, StudioShellScreen::Workbench);
    s.feed(330.0);
    s.settle();
    assert_eq!(s.app.pr76_auto.mode, Mode::Paused);
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.click("恢复自动");
    s.settle();
    s.verify(35_000.0);
}

#[test]
fn toolbar_canvas_and_project_review_follow_the_accepted_editor_run() {
    let mut s = Session::new(true);
    s.app.left_sidebar_tab = StudioShellLeftSidebarTab::Project;
    let review = |s: &mut Session, status: &str, streams, issues| {
        // Read the settled layout, not the intermediate sizing pass.
        s.frame(vec![]);
        let frame = s.frame(vec![]);
        let text = labels(&frame);
        for expected in [
            format!("结果流股 · {streams}"),
            format!("阻断问题 · {issues}"),
        ] {
            let counters = frame.nodes.iter().filter(|(_, node)| {
                node.role() == egui::accesskit::Role::Label
                    && node.value() == Some(expected.as_str())
            });
            assert_eq!(counters.count(), 2, "{expected} in {text}");
        }
        assert!(text.contains(status), "{text}");
        for legacy in [
            "缺少快照",
            "无当前结果",
            "运行: 空闲",
            "收敛: 无",
            "无警告/错误标记",
            "运行当前流程",
        ] {
            assert!(!text.contains(legacy), "{legacy} in {text}");
        }
        assert_eq!(text.contains("流程结果表"), streams > 0);
        assert!(text.contains("端口: 8/8") && text.contains("流股: 5"));
        assert!(
            s.app
                .platform_host
                .snapshot()
                .runtime
                .latest_solve_snapshot
                .is_none()
        );
    };
    s.settle();
    s.app.dispatch_ui_command("inspector.focus_unit:u-heater");
    review(&mut s, "已收敛", 5, 0);
    s.click("流程结果表");
    let table = labels(&s.frame(vec![]));
    assert!(table.contains("354.382482"));
    assert!(!table.contains("运行诊断") && !table.contains("计算过程"));
    s.click("暂停自动");
    s.app.screen = StudioShellScreen::Workbench;
    s.heat(40_000.0);
    review(&mut s, "暂停 · 待计算", 0, 0);
    s.feed(299.0);
    s.click("恢复自动");
    s.settle();
    review(&mut s, "计算受阻", 0, 1);
    s.feed(330.0);
    review(&mut s, "暂停 · 待计算", 0, 0);
    s.click("恢复自动");
    s.settle();
    review(&mut s, "已收敛", 5, 0);
    s.verify(40_000.0);
    s.app.select_canvas_stream("inspector.focus_stream:s-feed");
    s.app.canvas_stream_layer = canvas_stream_layer::CanvasStreamLayer::MolarFlow;
    let path = labels(&s.frame(vec![]));
    assert!(
        path.contains("PR76 路径仅显示连接方向") && path.contains("尚未接入 PR76 着色"),
        "{path}"
    );
    assert!(!path.contains("尚无当前结果"));
    s.app.locale = StudioShellLocale::En;
    let en = labels(&s.frame(vec![]));
    for label in [
        "Result streams · 5",
        "Blocking issues · 0",
        "Flow results table",
    ] {
        assert!(en.contains(label), "{en}");
    }
    assert!(!en.contains("Run: Idle") && !en.contains("Snapshot missing"));
}

impl Session {
    // Hold a real completed reply while the UI renders a specific worker stage.
    fn hold_reply(&mut self, verifying: bool) -> (std::sync::mpsc::Sender<()>, Arc<AtomicBool>) {
        self.tick();
        self.queued();
        if verifying {
            self.tick();
            self.queued();
        }
        let mut worker = self.app.pr76_auto.task.take().unwrap();
        assert_eq!(worker.verifying, verifying);
        let (tx, rx) = std::sync::mpsc::channel();
        let finished = worker.handle;
        worker.handle = thread::spawn(move || {
            let reply = finished.join().unwrap();
            rx.recv_timeout(Duration::from_secs(10)).unwrap();
            reply
        });
        let flag = worker.cancel.clone();
        self.app.pr76_auto.task = Some(worker);
        (tx, flag)
    }
}

#[test]
fn primary_cancel_revokes_both_stages_and_stays_disabled_until_collection() {
    for verifying in [false, true] {
        let mut s = Session::new(true);
        let (tx, flag) = s.hold_reply(verifying);
        s.app.dispatch_ui_command("canvas.begin_place_unit.feed");
        assert!(s.app.pr76_inputs_pending());
        let running = labels(&s.frame(vec![]));
        assert!(running.contains(if verifying {
            "正在核验结果"
        } else {
            "正在计算"
        }));
        s.click("取消");
        assert!(flag.load(Ordering::Acquire));
        assert_eq!(s.app.pr76_auto.mode, Mode::Paused);
        assert!(s.app.pr76_auto.acceptance.pending().is_none());
        let cancelling = s.frame(vec![]);
        let (target, button) = cancelling
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("取消中…"))
            .unwrap();
        assert!(button.is_disabled());
        assert!(
            !cancelling
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("恢复自动"))
        );
        s.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target: *target,
            action: Action::Click,
            data: None,
        })]);
        assert!(s.app.pr76_auto.busy());
        tx.send(()).unwrap();
        s.settle();
        assert!(s.app.pr76_auto.result.is_none());
        assert_eq!(s.app.pr76_auto.starts, 1);
        s.click("查看草稿");
        assert!(s.app.pr76_inputs_pending());
        s.app.dispatch_ui_command("canvas.cancel_pending_edit");
        s.click("恢复自动");
        s.settle();
        assert_eq!(s.app.pr76_auto.starts, 2);
        s.verify(35_000.0);
    }
}

#[test]
fn check_and_draft_actions_focus_the_flash_pressure_without_starting_a_run() {
    let mut s = Session::new(false);
    s.settle();
    s.app.screen = StudioShellScreen::Results;
    s.frame(vec![]);
    s.click("检查");
    let focus = s.frame(vec![]);
    assert!(
        focus
            .nodes
            .iter()
            .any(|(id, n)| *id == focus.focus && n.label() == Some("闪蒸压力 Pa"))
    );
    s.frame(vec![egui::Event::Text("1e-".into())]);
    assert!(s.app.pr76_inputs_pending());
    s.app.screen = StudioShellScreen::Property;
    s.click("查看草稿");
    let tree = s.frame(vec![]);
    assert!(tree.nodes.iter().any(|(id, n)| *id == tree.focus
        && n.role() == egui::accesskit::Role::TextInput
        && n.value() == Some("1e-")));
    assert_eq!(s.app.pr76_auto.starts, 0);
    assert_eq!(s.app.pr76_auto.mode, Mode::Auto);
}

#[test]
fn review_check_routes_to_missing_package_and_stale_controls_cannot_resume() {
    let mut s = Session::new(true);
    assert!(s.app.save_project());
    s.app.open_recent_project(s.path.clone());
    s.settle();
    assert_eq!(s.app.pr76_auto.mode, Mode::Review);
    s.frame(vec![]);
    let tree = s.frame(vec![]);
    let old = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("恢复自动"))
        .unwrap()
        .0;
    s.app
        .pr76_basis
        .reject_binding("package.test.invalid".into());
    s.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
        target: old,
        action: Action::Click,
        data: None,
    })]);
    assert_eq!(s.app.pr76_auto.mode, Mode::Paused);
    assert_ne!(s.app.screen, StudioShellScreen::Property);
    s.click("查看问题");
    assert_eq!(s.app.screen, StudioShellScreen::Property);
    assert!(labels(&s.frame(vec![])).contains("package.test.invalid"));
    s.app.create_pr76_project();
    s.frame(vec![]);
    s.click("检查");
    assert_eq!(s.app.screen, StudioShellScreen::Property);
    assert_eq!(s.app.pr76_auto.starts, 0);
}

mod readings;
