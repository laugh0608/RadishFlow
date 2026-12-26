//! Inspect the card's own cells, independently of the canvas and flash summary.
use super::*;
use calculation::{converge, converged};
use rf_ui::InspectorTarget;
use serde_json::{Value, json};

fn cell(tree: &TreeUpdate, value: &str) -> bool {
    tree.nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Label && n.value() == Some(value))
}

fn assert_card(tree: &TreeUpdate, expected: &[&str]) {
    for value in expected {
        assert!(cell(tree, value), "missing {value} in {}", labels(tree));
    }
}

fn selected(s: &Session) -> InspectorTarget {
    s.app
        .platform_host
        .snapshot()
        .runtime
        .active_inspector_target
        .unwrap()
}

fn open_variant(edit: impl FnOnce(&mut Value)) -> Session {
    let mut s = Session::new();
    let mut project: Value = serde_json::from_slice(&fs::read(&s.path).unwrap()).unwrap();
    edit(&mut project["document"]);
    fs::write(&s.path, serde_json::to_vec(&project).unwrap()).unwrap();
    s.app.open_recent_project(s.path.clone());
    assert!(s.app.pending_input_action.is_none());
    assert_eq!(
        s.app.platform_host.document().metadata.document_id.as_str(),
        project["document"]["metadata"]["documentId"]
    );
    s
}

fn variant(edit: impl FnOnce(&mut Value)) -> Session {
    let mut s = converge(open_variant(edit));
    s.select("u-heater");
    s
}

#[test]
fn card_separates_direct_ports_from_sample_outlets_and_requalifies_every_link() {
    let mut s = converged();
    s.select("u-heater");
    let current = s.frame(vec![]);
    assert_card(
        &current,
        &[
            "设备自身结果",
            "入口 · S-01",
            "330 K · 5000000 Pa · 10 mol/s",
            "出口 · S-02",
            "354.382482 K · 5000000 Pa · 10 mol/s",
            "实际热负荷 · 35000 W",
            "关注结果",
            "样例 · V-101 闪蒸出口 · u-flash",
            "气相 · S-04",
            "4.878461 mol/s",
            "液相 · S-05",
            "5.121539 mol/s",
        ],
    );
    let links = ["定位 s-feed", "定位 s-heated", "定位 s-vap", "定位 s-liq"];
    let old = links.map(|name| {
        let (id, button) = button(&current, name);
        assert!(!button.is_disabled());
        *id
    });
    assert!(!labels(&current).contains("定位 s-throttled"));
    s.click("暂停自动");
    s.replace("热负荷", "40 kW");
    assert_card(
        &s.frame(vec![]),
        &[
            "读数对应已应用工况 · u-heater 35 kW",
            "实际热负荷 · 35000 W",
            "4.878461 mol/s",
            "5.121539 mol/s",
        ],
    );
    s.click("仅应用");
    let paused = s.frame(vec![]);
    assert_card(
        &paused,
        &[
            "已暂停",
            "— K · — Pa · — mol/s",
            "实际热负荷 · — W",
            "— mol/s",
        ],
    );
    for name in links {
        assert!(button(&paused, name).1.is_disabled());
    }
    for value in ["354.382482", "4.878461", "5.121539"] {
        assert!(!labels(&paused).contains(value));
    }
    s.click("恢复自动");
    s.wait_for_run(2);
    let raised = s.frame(vec![]);
    assert_card(
        &raised,
        &[
            "357.577817 K · 5000000 Pa · 10 mol/s",
            "实际热负荷 · 40000 W",
            "5.071318 mol/s",
            "4.928682 mol/s",
        ],
    );
    for (name, id) in links.into_iter().zip(old) {
        assert_ne!(button(&raised, name).0, id);
        s.action(id, Action::Click);
        assert_eq!(selected(&s), InspectorTarget::Unit("u-heater".into()));
    }
    s.click("定位 s-heated");
    assert_eq!(selected(&s), InspectorTarget::Stream("s-heated".into()));
}

#[test]
fn both_outlets_locate_by_id_preserving_drafts_and_the_saved_project() {
    let mut s = variant(|doc| {
        let flow = &mut doc["flowsheet"];
        flow["units"]["u-heater"]["name"] = json!("改名后");
        flow["units"]["u-flash"]["ports"]
            .as_array_mut()
            .unwrap()
            .swap(1, 2);
        flow["streams"]["s-vap"]["name"] = json!("S-05");
        flow["streams"]["s-liq"]["name"] = json!("S-04");
    });
    let original = fs::read(&s.path).unwrap();
    let workspace = &s.app.platform_host.modeling_inputs().workspace;
    let watch = workspace.variable_watch_list.clone();
    assert!(!workspace.object_identities_enabled());
    s.replace("热负荷", "40 kW");
    let before = s.app.project_departure_checkpoint();
    for (id, detail) in [("s-vap", false), ("s-liq", true)] {
        if detail {
            s.click("详细设置");
            let target = button(&s.frame(vec![]), "定位 s-liq").0;
            s.action(target, Action::Focus);
            s.press(egui::Key::Enter);
        } else {
            s.click("定位 s-vap");
        }
        let frame = s.frame(vec![]);
        assert_eq!(s.app.screen, StudioShellScreen::Workbench);
        assert_eq!(
            s.app.right_sidebar_tab,
            StudioShellRightSidebarTab::Inspector
        );
        assert_eq!(selected(&s), InspectorTarget::Stream(id.into()));
        let title = s
            .app
            .platform_host
            .snapshot()
            .window_model()
            .runtime
            .active_inspector_detail
            .unwrap()
            .title;
        let focused = frame
            .nodes
            .iter()
            .find(|(node, _)| *node == frame.focus)
            .unwrap();
        assert_eq!(focused.1.value(), Some(title.as_str()), "{focused:?}");
        let anchor = s
            .app
            .canvas_viewport_navigation
            .active_anchor
            .as_ref()
            .unwrap();
        assert!(
            anchor.anchor_label.starts_with(&format!("{id}:")),
            "{anchor:?}"
        );
        assert!(!labels(&frame).contains("返回流程图"));
        s.click("查看草稿");
        assert_eq!(input(&s.frame(vec![]), "热负荷").1.value(), Some("40 kW"));
    }
    s.wait_for_run(1);
    s.heater(None, Some(35_000.0));
    assert_eq!(s.app.project_departure_checkpoint(), before);
    let workspace = &s.app.platform_host.modeling_inputs().workspace;
    assert_eq!(workspace.variable_watch_list, watch);
    assert!(!workspace.object_identities_enabled());
    assert!(s.app.pending_format_upgrade.is_none());
    assert!(s.app.pending_identity_initialization.is_none());
    assert_eq!(fs::read(&s.path).unwrap(), original);
}

#[test]
fn identical_topology_in_another_document_only_shows_its_own_ports() {
    let mut s = variant(|doc| doc["metadata"]["documentId"] = json!("another-project"));
    s.app.locale = StudioShellLocale::En;
    for (unit, ports) in [
        ("u-heater", &["s-feed", "s-heated"][..]),
        ("u-valve", &["s-heated", "s-throttled"][..]),
        ("u-flash", &["s-throttled", "s-vap", "s-liq"][..]),
        ("u-feed", &["s-feed"][..]),
    ] {
        s.select(unit);
        let tree = s.frame(vec![]);
        assert_card(&tree, &["Unit results"]);
        assert!(!labels(&tree).contains("Watched results"));
        for id in ["s-feed", "s-heated", "s-throttled", "s-vap", "s-liq"] {
            let name = format!("Locate {id}");
            assert_eq!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some(name.as_str()) && !n.is_disabled()),
                ports.contains(&id),
                "{unit} {id} in {}",
                labels(&tree)
            );
        }
    }
    s.wait_for_run(1);
}

#[test]
fn a_replacement_outlet_does_not_inherit_the_example_link_or_value() {
    let mut s = variant(|doc| {
        let flow = &mut doc["flowsheet"];
        let mut stream = flow["streams"]
            .as_object_mut()
            .unwrap()
            .remove("s-vap")
            .unwrap();
        stream["id"] = json!("new-vapor");
        flow["streams"]["new-vapor"] = stream;
        flow["units"]["u-flash"]["ports"][1]["stream_id"] = json!("new-vapor");
    });
    let tree = s.frame(vec![]);
    assert_card(
        &tree,
        &["样例出口流股缺失或已改接", "— mol/s", "5.121539 mol/s"],
    );
    assert!(!cell(&tree, "4.878461 mol/s"));
    assert!(button(&tree, "定位 s-vap").1.is_disabled());
    assert!(!labels(&tree).contains("定位 new-vapor"));
    s.click("定位 s-liq");
    assert_eq!(selected(&s), InspectorTarget::Stream("s-liq".into()));
    s.select("u-flash");
    s.click("定位 new-vapor");
    assert_eq!(selected(&s), InspectorTarget::Stream("new-vapor".into()));
}

#[test]
fn delete_undo_and_reopen_never_revive_an_old_outlet_button() {
    let mut s = converged();
    s.select("u-heater");
    let old = button(&s.frame(vec![]), "定位 s-vap").0;
    s.click("暂停自动");
    s.click("定位 s-vap");
    s.app.dispatch_ui_command("canvas.delete_selected_stream");
    s.select("u-heater");
    let deleted = s.frame(vec![]);
    assert!(button(&deleted, "定位 s-vap").1.is_disabled());
    assert_card(&deleted, &["样例出口流股缺失或已改接"]);
    s.app.dispatch_ui_command("edit.undo");
    s.select("u-heater");
    let restored = s.frame(vec![]);
    assert!(!cell(&restored, "样例出口流股缺失或已改接"));
    assert!(button(&restored, "定位 s-vap").1.is_disabled());
    s.click("恢复自动");
    s.wait_for_run(2);
    let previous = button(&s.frame(vec![]), "定位 s-vap").0;
    assert_ne!(previous, old);
    assert!(s.app.save_project());
    s.app.open_recent_project(s.path.clone());
    s.settle_editor();
    s.select("u-heater");
    assert!(button(&s.frame(vec![]), "定位 s-vap").1.is_disabled());
    s.click("恢复自动");
    s.wait_for_run(1);
    s.action(previous, Action::Click);
    assert_eq!(selected(&s), InspectorTarget::Unit("u-heater".into()));
    s.click("定位 s-vap");
    assert_eq!(selected(&s), InspectorTarget::Stream("s-vap".into()));
}

#[test]
fn other_components_or_declared_package_do_not_opt_into_the_sample() {
    for change in ["components", "package"] {
        let mut s = open_variant(|doc| {
            if change == "components" {
                *doc =
                    serde_json::from_str(&doc.to_string().replace("comp-d", "comp-other")).unwrap();
            } else {
                doc["flowsheet"]["thermo"] = json!({"property_package_id":"other-package"});
            }
        });
        s.select("u-heater");
        let tree = s.frame(vec![]);
        assert_card(&tree, &["设备自身结果", "实际热负荷 · — W"]);
        assert!(!labels(&tree).contains("关注结果"), "{change}");
        assert!(button(&tree, "定位 s-heated").1.is_disabled());
    }
}

#[test]
fn changed_path_blocks_both_example_links_even_with_valid_flash_products() {
    let mut s = variant(|doc| {
        *doc = serde_json::from_str(&doc.to_string().replace("s-throttled", "new-connection"))
            .unwrap();
    });
    let tree = s.frame(vec![]);
    assert_card(&tree, &["样例下游连接已变化", "实际热负荷 · 35000 W"]);
    for id in ["定位 s-vap", "定位 s-liq"] {
        assert!(button(&tree, id).1.is_disabled());
    }
    assert!(!cell(&tree, "4.878461 mol/s"));
    assert!(!cell(&tree, "5.121539 mol/s"));
    s.select("u-flash");
    let flash = s.frame(vec![]);
    assert!(!button(&flash, "定位 s-vap").1.is_disabled());
    assert!(!button(&flash, "定位 s-liq").1.is_disabled());
}

#[test]
fn narrow_cards_keep_each_value_with_its_port_in_both_locales() {
    let mut s = converged();
    let ctx = egui::Context::default();
    for (locale, locate) in [
        (StudioShellLocale::ZhCn, "定位"),
        (StudioShellLocale::En, "Locate"),
    ] {
        s.app.locale = locale;
        let size = egui::vec2(240.0, 640.0);
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    s.app
                        .render_pr76_unit_readings(ui, &UnitId::from("u-heater"));
                });
            },
        );
        let text = rendered_text_rects(&output);
        for (label, rect) in &text {
            assert!(
                rect.left() >= 0.0 && rect.right() <= size.x && rect.bottom() <= size.y,
                "{label} {rect:?}"
            );
        }
        let rect = |label: &str| {
            text.iter()
                .find(|(t, _)| t == label)
                .unwrap_or_else(|| panic!("{label} in {text:?}"))
                .1
        };
        let mut bottom = 0.0;
        for (id, reading) in [
            ("s-feed", "330 K · 5000000 Pa · 10 mol/s"),
            ("s-heated", "354.382482 K · 5000000 Pa · 10 mol/s"),
            ("s-vap", "4.878461 mol/s"),
            ("s-liq", "5.121539 mol/s"),
        ] {
            let link = rect(&format!("{locate} {id}"));
            let value = rect(reading);
            assert!(
                bottom < link.top() && link.bottom() <= value.top(),
                "{text:?}"
            );
            bottom = value.bottom();
        }
    }
}
