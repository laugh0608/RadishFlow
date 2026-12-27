//! A broken package can only be repaired outside Studio. Mutate the temporary
//! files and drive the editor's actual validation, confirmation and resume controls.
use super::*;
use egui::accesskit::Role;

const MISSING_PAIR: &str = "thermo.pr76.missing_binary_parameter";

fn package_bytes(s: &Session) -> [Vec<u8>; 2] {
    ["full-manifest.json", "full-payload.json"]
        .map(|name| fs::read(s.root.path().join(name)).unwrap())
}

fn restore_files(s: &Session, original: &[Vec<u8>; 2]) {
    for (name, bytes) in ["full-manifest.json", "full-payload.json"]
        .iter()
        .zip(original)
    {
        fs::write(s.root.path().join(name), bytes).unwrap();
    }
}

pub(super) fn remove_explicit_zero(s: &Session) {
    let payload = s.root.path().join("full-payload.json");
    let manifest = s.root.path().join("full-manifest.json");
    let mut p = rf_store::read_pr76_property_package_payload(&payload).unwrap();
    let pair = p.binary_interactions.remove(0);
    assert_eq!(
        (pair.component_a.as_str(), pair.component_b.as_str()),
        ("comp-c", "comp-a")
    );
    assert_eq!(pair.k_ij, 0.);
    // Keep integrity valid so loading reaches the binary parameter check.
    let mut m = rf_store::read_property_package_manifest(&manifest).unwrap();
    let integrity = rf_store::pr76_property_package_payload_integrity(&p).unwrap();
    m.hash = integrity.hash;
    m.size_bytes = integrity.size_bytes;
    rf_store::write_pr76_property_package_payload(&payload, &p).unwrap();
    rf_store::write_property_package_manifest(&manifest, &m).unwrap();
}

pub(super) fn assert_validation_focus(tree: &TreeUpdate) {
    let focus = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
    assert_eq!(
        focus.and_then(|(_, n)| n.label()),
        Some("校验物性包"),
        "{}",
        labels(tree)
    );
}

fn await_selection(s: &mut Session) -> TreeUpdate {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let tree = s.frame(vec![]);
        if !labels(&tree).contains("正在校验物性包") {
            return tree;
        }
        assert!(Instant::now() < deadline, "{}", labels(&tree));
        std::thread::yield_now();
    }
}

fn has_button(tree: &TreeUpdate, label: &str) -> bool {
    tree.nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Button && n.label() == Some(label))
}

fn assert_blocked(s: &mut Session, starts: usize) -> TreeUpdate {
    let tree = await_selection(s);
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Paused);
    assert!(s.app.pr76_basis.binding().is_none());
    assert_eq!(s.app.pr76_auto.starts, starts);
    assert!(s.app.pr76_auto.session.state().result.is_none() && !s.app.pr76_auto.busy());
    let text = labels(&tree);
    for expected in [
        "暂停 · 计算受阻",
        "查看问题",
        "property_package.invalid_data",
        MISSING_PAIR,
        "comp-c",
        "comp-a",
    ] {
        assert!(text.contains(expected), "missing {expected} in {text}");
    }
    assert!(!has_button(&tree, "恢复自动"));
    tree
}

#[test]
fn rejected_worker_drops_the_stale_component_candidate_at_the_confirmed_paths() {
    let mut s = Session::new(true);
    s.settle();
    s.click("查看物性与组分");
    s.click("编辑组分");
    assert!(has_button(&await_selection(&mut s), "确认并应用"));
    s.click("返回流程图");
    s.heat(40_000.);
    s.tick();
    s.queued();
    remove_explicit_zero(&s);
    s.settle();
    s.click("查看问题");
    let tree = s.frame(vec![]);
    assert!(!has_button(&tree, "确认并应用") && !labels(&tree).contains("候选包"));
    assert_blocked(&mut s, 2);
}

#[test]
fn view_issues_scrolls_the_validation_button_back_into_view() {
    use egui::{Event, MouseWheelUnit, pos2, vec2};
    let mut s = Session::new(true);
    s.tick();
    s.queued();
    remove_explicit_zero(&s);
    s.settle();
    s.click("查看问题");
    s.ctx.style_mut(|style| style.animation_time = 0.);
    let size = vec2(900., 360.);
    let draw = |s: &mut Session, events| s.frame_at(size, events);
    let button = |tree: &TreeUpdate, name: &str| {
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .unwrap();
        (*id, node.bounds().unwrap())
    };
    for _ in 0..4 {
        draw(&mut s, vec![]);
    }
    let before = draw(&mut s, vec![]);
    let (_, validate) = button(&before, "校验物性包");
    let (_, header) = button(&before, "返回流程图");
    let point = pos2((validate.x0 + 5.) as f32, (validate.y0 + 5.) as f32);
    draw(
        &mut s,
        vec![
            Event::PointerMoved(point),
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
    let scrolled = draw(&mut s, vec![]);
    let (_, hidden) = button(&scrolled, "校验物性包");
    assert!(hidden.y1 < header.y1, "{hidden:?} {header:?} {validate:?}");
    let (target, issues) = button(&scrolled, "查看问题");
    draw(
        &mut s,
        vec![
            Event::PointerMoved(pos2(issues.x0 as f32 + 4., issues.y0 as f32 + 4.)),
            Event::AccessKitActionRequest(ActionRequest {
                target,
                action: Action::Click,
                data: None,
            }),
        ],
    );
    for _ in 0..24 {
        draw(&mut s, vec![]);
    }
    let after = draw(&mut s, vec![]);
    assert_validation_focus(&after);
    let (_, visible) = button(&after, "校验物性包");
    assert!(
        visible.y0 > header.y1 && visible.y1 < size.y as f64,
        "{visible:?} {hidden:?} {header:?}"
    );
    assert_eq!(s.app.pr76_auto.starts, 1);
}

#[test]
fn missing_pair_recheck_withdraws_readings_until_confirmed_and_explicitly_resumed() {
    let mut s = Session::new(true);
    s.heat(39_000.);
    s.heat(35_000.);
    s.heat(40_000.);
    s.app.dispatch_ui_command("edit.undo");
    s.settle();
    s.verify(35_000.);
    let old = s.app.pr76_basis.binding().unwrap();
    let original = package_bytes(&s);
    let project = fs::read(&s.path).unwrap();
    let before = s.app.platform_host.modeling_inputs().workspace.clone();
    assert!(before.flow_plan.can_undo() && before.flow_plan.can_redo());
    s.click("查看物性与组分");
    remove_explicit_zero(&s);
    let broken = package_bytes(&s);
    s.click("重新核对");
    s.settle();
    readings::check_empty(&mut s, "property_package.invalid_data");
    s.click("查看问题");
    assert_eq!(s.app.screen, StudioShellScreen::Property);
    let tree = assert_blocked(&mut s, 1);
    assert_validation_focus(&tree);
    assert!(labels(&tree).contains("缺少二元交互参数 · comp-a / comp-c"));
    s.click("校验物性包");
    let rejected = assert_blocked(&mut s, 1);
    assert!(!has_button(&rejected, "确认并应用"));
    assert_eq!(package_bytes(&s), broken);

    restore_files(&s, &original);
    s.click("校验物性包");
    let preview = assert_blocked(&mut s, 1);
    assert!(has_button(&preview, "确认并应用"));
    s.click("取消选择");
    assert_blocked(&mut s, 1);

    // Files can change between preview and confirmation.
    s.click("校验物性包");
    assert!(has_button(&assert_blocked(&mut s, 1), "确认并应用"));
    remove_explicit_zero(&s);
    s.click("确认并应用");
    let rejected = assert_blocked(&mut s, 1);
    assert!(!has_button(&rejected, "确认并应用"));
    assert_eq!(package_bytes(&s), broken);

    restore_files(&s, &original);
    s.click("校验物性包");
    assert_blocked(&mut s, 1);
    s.click("确认并应用");
    let applied = labels(&await_selection(&mut s));
    assert!(
        applied.contains("已绑定物性包") && applied.contains("暂停 · 待计算"),
        "{applied}"
    );
    assert!(applied.contains("点「恢复自动」"), "{applied}");
    assert!(!applied.contains(MISSING_PAIR));
    let new = s.app.pr76_basis.binding().unwrap();
    assert_ne!(old, new);
    assert_eq!(old.fingerprint(), new.fingerprint());
    assert_eq!(s.app.pr76_auto.starts, 1);
    assert!(s.app.pr76_auto.session.state().result.is_none() && !s.app.pr76_auto.busy());
    let after = &s.app.platform_host.modeling_inputs().workspace;
    assert_eq!(after.document, before.document);
    assert_eq!(after.flow_plan, before.flow_plan);
    assert_eq!(after.command_history, before.command_history);
    assert_eq!(fs::read(&s.path).unwrap(), project);
    s.click("返回流程图");
    readings::check_empty(&mut s, "已暂停");
    s.click("恢复自动");
    s.settle();
    s.verify(35_000.);
    s.click("查看结果");
    assert!(labels(&s.frame(vec![])).contains("4.878461"));
    assert_eq!(s.app.pr76_auto.starts, 2);
    assert_eq!(package_bytes(&s), original);
    assert!(
        s.app
            .background_runs
            .as_ref()
            .unwrap()
            .borrow()
            .history()
            .is_empty()
    );
}
