use super::*;

const BASE: [&str; 3] = ["354.382482", "4.878461", "5.121539"];
const RAISED: [&str; 3] = ["357.577817", "5.071318", "4.928682"];

fn table(s: &mut Session) -> TreeUpdate {
    s.app.screen = StudioShellScreen::Results;
    s.frame(vec![])
}

pub(super) fn check_empty(s: &mut Session, status: &str) {
    let frame = table(s);
    let text = labels(&frame);
    assert!(text.contains(status), "{status} in {text}");
    for old in BASE
        .into_iter()
        .chain(RAISED)
        .chain(["物性包指纹", "35000", "40000"])
    {
        assert!(!text.contains(old), "{old} in {text}");
    }
    for id in ["s-feed", "s-heated", "s-liq", "s-throttled", "s-vap"] {
        let (_, node) = frame
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(id))
            .unwrap();
        assert!(node.is_disabled(), "{id} in {text}");
    }
    for label in [
        "分相与组成 · —",
        "相分率",
        "能量衡算",
        "u-valve",
        "u-flash",
        "u-heater",
        "气相 · s-vap  — mol/s",
        "液相 · s-liq  — mol/s",
    ] {
        assert!(text.contains(label), "{label} in {text}");
    }
    // 5 streams x 4 properties, 7 phase rows x 3, 3 balances x 5.
    assert_eq!(
        frame
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::accesskit::Role::Label
                && node.value() == Some("—"))
            .count(),
        56,
        "{text}"
    );
    assert!(s.app.pr76_auto.selected.is_none());
}

#[test]
fn table_withdraws_all_cells_on_plan_edit_and_undo_and_repopulates_only_on_success() {
    let mut s = Session::new(true);
    s.settle();
    let original = labels(&table(&mut s));
    assert!(BASE.iter().all(|v| original.contains(v)));
    s.click("s-vap");
    assert_eq!(s.app.pr76_auto.selected, Some("s-vap".into()));
    s.click("暂停自动");
    assert!(labels(&table(&mut s)).contains("分相与组成 · s-vap"));
    let revision = s.app.platform_host.document().revision;
    s.heat(40_000.0);
    assert_eq!(s.app.platform_host.document().revision, revision);
    check_empty(&mut s, "已暂停");
    s.click("恢复自动");
    s.settle();
    let raised = labels(&table(&mut s));
    assert!(RAISED.iter().all(|v| raised.contains(v)));
    assert!(!raised.contains("分相与组成 · s-vap"));
    s.click("暂停自动");
    s.app.dispatch_ui_command("edit.undo");
    check_empty(&mut s, "已暂停");
    s.click("恢复自动");
    s.settle();
    let restored = labels(&table(&mut s));
    assert!(BASE.iter().all(|v| restored.contains(v)));
    assert!(RAISED.iter().all(|v| !restored.contains(v)));
    assert_eq!(s.app.pr76_auto.starts, 3);
}

#[test]
fn failed_repaired_and_revoked_binding_never_fall_back_to_an_old_success() {
    let mut s = Session::new(true);
    s.settle();
    s.verify(35_000.0);
    s.feed(299.0);
    s.settle();
    check_empty(
        &mut s,
        "计算失败 · thermo.pr76.temperature_outside_cp_domain",
    );
    s.feed(330.0);
    check_empty(&mut s, "已暂停");
    s.click("恢复自动");
    s.settle();
    s.verify(35_000.0);
    s.app
        .pr76_basis
        .reject_binding("package.test.revoked".into());
    check_empty(&mut s, "package.test.revoked");
    assert_eq!(s.app.pr76_auto.starts, 3);
}

#[test]
fn removing_a_product_drops_its_row_and_undo_restores_only_the_placeholder() {
    let mut s = Session::new(true);
    s.settle();
    table(&mut s);
    s.click("s-vap");
    s.click("暂停自动");
    s.app.screen = StudioShellScreen::Workbench;
    s.app.select_canvas_stream("inspector.focus_stream:s-vap");
    s.app.dispatch_ui_command("canvas.delete_selected_stream");
    assert!(
        !s.app
            .platform_host
            .document()
            .flowsheet
            .streams
            .contains_key(&StreamId::from("s-vap"))
    );
    let frame = table(&mut s);
    assert!(!frame.nodes.iter().any(|(_, n)| n.label() == Some("s-vap")));
    let text = labels(&frame);
    assert!(!text.contains("气相 · s-vap") && !text.contains("4.878461"));
    assert!(text.contains("液相 · s-liq  — mol/s"));
    assert!(s.app.pr76_auto.selected.is_none());
    s.app.dispatch_ui_command("edit.undo");
    check_empty(&mut s, "已暂停");
    assert_eq!(s.app.pr76_auto.starts, 1);
}

#[test]
fn queued_success_is_invisible_until_verified_and_cancellation_keeps_rows_empty() {
    for verifying in [false, true] {
        let mut s = Session::new(true);
        s.settle();
        s.verify(35_000.0);
        s.heat(40_000.0);
        let (tx, _) = s.hold_reply(verifying);
        check_empty(
            &mut s,
            if verifying {
                "正在核验结果"
            } else {
                "正在计算"
            },
        );
        s.click("取消");
        check_empty(&mut s, "正在取消");
        tx.send(()).unwrap();
        s.settle();
        check_empty(&mut s, "已暂停");
        assert_eq!(s.app.pr76_auto.starts, 2);
    }
}

#[test]
fn zero_duty_is_a_result_and_reopening_shows_only_current_topology() {
    let mut s = Session::new(true);
    s.heat(0.0);
    s.settle();
    s.verify(0.0);
    s.app.locale = StudioShellLocale::En;
    s.app.dispatch_ui_command("inspector.focus_unit:u-heater");
    let current = labels(&s.frame(vec![]));
    assert!(current.contains("Actual heat duty · 0 W"), "{current}");
    assert!(!current.contains("Actual heat duty · — W"));
    assert!(s.app.save_project());
    s.app.open_recent_project(s.path.clone());
    s.settle();
    let review = labels(&table(&mut s));
    assert!(review.contains("Reviewing, not yet run"), "{review}");
    assert!(review.contains("Vapor · s-vap  — mol/s"));
    assert!(review.contains("Phases and composition · —"));
    assert!(!review.contains("Package fingerprint"));
    assert!(s.app.pr76_auto.selected.is_none());
    assert_eq!(s.app.pr76_auto.starts, 0);
}

#[test]
fn single_phase_outlet_keeps_zero_flow_but_hides_fallback_composition() {
    let mut s = Session::new(true);
    s.heat(180_000.0);
    s.settle();
    let ids = ["s-vap", "s-liq"];
    let [vapor, liquid] = ids.map(|id| s.app.pr76_auto.stream(&id.into()).unwrap());
    let (empty, product) = if liquid.total_molar_flow_mol_s == 0.0 {
        (liquid, vapor)
    } else {
        (vapor, liquid)
    };
    let id = empty.id.clone();
    assert!(empty.phases.is_empty() && !empty.overall_mole_fractions.is_empty());
    assert_eq!(s.app.pr76_flow_text(&id), "0 mol/s");
    assert!(product.total_molar_flow_mol_s > 0.0);
    table(&mut s);
    s.click(id.as_str());
    let details = labels(&table(&mut s));
    assert!(details.contains("零流量，组成无定义"), "{details}");
    s.click("摩尔组成");
    let rows = table(&mut s);
    let count = |text: &str| {
        rows.nodes
            .iter()
            .filter(|(_, node)| {
                node.role() == egui::accesskit::Role::Label && node.value() == Some(text)
            })
            .count()
    };
    // One warning in the composition total and another in phase details.
    assert_eq!(count("零流量，组成无定义"), 2);
    // The other four streams retain their composition totals.
    assert_eq!(count("100"), 4);
    s.heat(35_000.0);
    s.settle();
    assert!(!labels(&table(&mut s)).contains("零流量，组成无定义"));
}
