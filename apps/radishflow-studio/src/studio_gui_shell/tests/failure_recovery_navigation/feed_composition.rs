use super::*;
use crate::studio_gui_shell::tests::failure_recovery_lifecycle::{
    assert_latest_stream_fraction, commit_stream_field, run_and_assert_converged,
};
use radishflow_studio::inspector_composition_component_add_command_id;
use radishflow_studio::modeling_specifications::{SpecificationProblem, SpecificationTarget};

const OUTLET: &str = "stream-feed-1-outlet";

fn repaired_feed() -> ReadyAppState {
    let (mut app, path) = failed_fixture("unbound-outlet-port");
    fs::remove_file(path).unwrap();
    app.screen = StudioShellScreen::Workbench;
    app.dispatch_ui_command("run_panel.recover_failure");
    app.refresh_modeling_problems();
    let checks = app.modeling_problems.checks();
    assert_eq!(checks.current_count(), Some(2));
    let missing = checks
        .entries()
        .iter()
        .find(|entry| {
            matches!(
                entry.problem,
                SpecificationProblem::MissingFeedComposition { .. }
            )
        })
        .unwrap();
    let target = missing.problem.targets()[0].clone();
    assert_eq!(target, SpecificationTarget::Composition(OUTLET.into()));
    app.open_modeling_problems();
    assert!(app.locate_specification_target(target));
    app
}

#[test]
fn empty_composition_focuses_the_add_section_before_any_edit() {
    for (width, locale, heading, button) in [
        (400.0, StudioShellLocale::ZhCn, "添加组分", "添加 Methane"),
        (
            1600.0,
            StudioShellLocale::En,
            "Add component",
            "Add Methane",
        ),
    ] {
        let mut app = repaired_feed();
        app.locale = locale;
        let before = app.platform_host.document().clone();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        diagnostic_frame(&mut app, &ctx, width, vec![]);
        let tree = diagnostic_frame(&mut app, &ctx, width, vec![]);
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == tree.focus && node.value() == Some(heading)),
            "expected focus on {heading} at width {width}"
        );
        assert_eq!(app.platform_host.document(), &before);
        let add = diagnostic_button(&tree, button, false);
        activate_diagnostic_button(&mut app, &ctx, width, add);
        let after = diagnostic_frame(&mut app, &ctx, width, vec![]);
        let stream = &app.platform_host.document().flowsheet.streams[&StreamId::new(OUTLET)];
        assert_eq!(stream.overall_mole_fractions.len(), 1);
        assert!(
            !after
                .nodes
                .iter()
                .any(|(id, node)| *id == after.focus && node.value() == Some("1")),
            "adding a component must not consume a delayed navigation request"
        );

        assert!(app.locate_specification_target(SpecificationTarget::Composition(OUTLET.into())));
        diagnostic_frame(&mut app, &ctx, width, vec![]);
        let populated = diagnostic_frame(&mut app, &ctx, width, vec![]);
        assert!(
            populated
                .nodes
                .iter()
                .any(|(id, node)| *id == populated.focus && node.value() == Some("1")),
            "explicit navigation must focus an existing fraction"
        );
    }
}

#[test]
fn empty_composition_without_project_components_focuses_the_prerequisite() {
    let (config, path) = blank_workspace_config();
    let mut project = feed_heater_flash_binary_hydrocarbon_project();
    let sheet = &mut project.document.flowsheet;
    sheet.components.clear();
    for stream in sheet.streams.values_mut() {
        stream.overall_mole_fractions.clear();
    }
    write_project_file(&path, &project).unwrap();
    let mut app = ready_app_state(&config);
    fs::remove_file(path).unwrap();
    app.open_modeling_problems();
    assert!(
        app.locate_specification_target(SpecificationTarget::Composition("stream-feed".into()))
    );
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    diagnostic_frame(&mut app, &ctx, 400.0, vec![]);
    let tree = diagnostic_frame(&mut app, &ctx, 400.0, vec![]);
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == tree.focus
                && node.value() == Some("请先在物性页选择项目组分。"))
    );
    assert_eq!(
        app.platform_host.document().flowsheet,
        project.document.flowsheet
    );
}

#[test]
fn component_add_hints_match_the_first_and_subsequent_committed_fractions() {
    let mut app = repaired_feed();
    for (component, initial) in [("methane", 1.0), ("ethane", 0.0)] {
        let detail = app
            .platform_host
            .snapshot()
            .window_model()
            .runtime
            .active_inspector_detail
            .unwrap();
        let action = detail
            .property_composition_component_actions
            .iter()
            .find(|candidate| candidate.component_id == component)
            .unwrap();
        let (_, en) = StudioShellLocale::En.inspector_component_add(action);
        let (_, zh) = StudioShellLocale::ZhCn.inspector_component_add(action);
        assert!(en.contains("first component has a mole fraction of 1"));
        assert!(en.contains("Each additional component starts at 0"));
        assert!(zh.contains("首个组分的初始摩尔分数为 1，后续新增组分为 0"));
        app.dispatch_inspector_composition_component_add(action.action.command_id.clone());
        let fractions = &app.platform_host.document().flowsheet.streams[&StreamId::new(OUTLET)]
            .overall_mole_fractions;
        assert_eq!(fractions[&rf_types::ComponentId::new(component)], initial);
        assert_eq!(fractions[&rf_types::ComponentId::new("methane")], 1.0);
    }
}

fn methane_feed_with_package() -> ReadyAppState {
    let mut app = repaired_feed();
    commit_stream_field(&mut app, OUTLET, "total_molar_flow_mol_s", "5");
    app.dispatch_inspector_composition_component_add(
        inspector_composition_component_add_command_id(OUTLET, "methane"),
    );
    app.refresh_modeling_problems();
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    app.dispatch_ui_command("project.property_package.select:binary-hydrocarbon-lite-v1");
    app.refresh_modeling_problems();
    let checks = app.modeling_problems.checks();
    assert_eq!(checks.current_count(), Some(1));
    let entry = &checks.entries()[0];
    assert!(matches!(
        entry.problem,
        SpecificationProblem::FeedPackageCompositionMismatch { .. }
    ));
    app.modeling_problems
        .select_problem(Some(entry.key.clone()));
    app.open_modeling_problems();
    app
}

#[test]
fn feed_package_advice_tracks_project_membership_without_editing_the_feed() {
    for (locale, missing, select, add) in [
        (
            StudioShellLocale::ZhCn,
            "进料缺少 ethane",
            "在物性页选择工程组分 ethane",
            "在本股组成中添加缺少的组分",
        ),
        (
            StudioShellLocale::En,
            "Missing from feed: ethane",
            "On the Property page, add ethane to the project components",
            "Add the missing components to this feed",
        ),
    ] {
        let mut app = methane_feed_with_package();
        app.locale = locale;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let original = app.platform_host.document().flowsheet.streams.clone();
        for (command, must_select) in [
            (None, false),
            (Some("project.component.remove:ethane"), true),
            (Some("edit.undo"), false),
            (Some("edit.redo"), true),
        ] {
            if let Some(command) = command {
                app.dispatch_ui_command(command);
            }
            let before = app.platform_host.document().clone();
            let tree = diagnostic_frame(&mut app, &ctx, 1600.0, vec![]);
            let detail = tree
                .nodes
                .iter()
                .filter_map(|(_, n)| n.value())
                .find(|s| s.contains(missing))
                .expect("missing component evidence");
            assert!(detail.contains(add) && detail.contains('0'), "{detail}");
            assert_eq!(detail.contains(select), must_select, "{detail}");
            assert_eq!(app.platform_host.document(), &before);
            assert_eq!(before.flowsheet.streams, original);
        }
    }
}

#[test]
fn feed_package_problem_focus_allows_project_history_and_recheck() {
    let mut app = methane_feed_with_package();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let tree = diagnostic_frame(&mut app, &ctx, 1600.0, vec![]);
    assert!(tree.nodes.iter().any(|(id, n)| {
        *id == tree.focus
            && n.label()
                .is_some_and(|s| s.contains("进料组成与物性包不一致"))
    }));
    let selected = app.platform_host.document().flowsheet.clone();
    let history = |app: &mut ReadyAppState, key| {
        diagnostic_frame(
            app,
            &ctx,
            1600.0,
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        )
    };
    let previous = history(&mut app, egui::Key::Z);
    assert!(
        app.platform_host
            .document()
            .flowsheet
            .property_package_id()
            .is_none()
    );
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    assert!(
        previous
            .nodes
            .iter()
            .any(|(_, n)| n.value().is_some_and(|s| s.contains("问题尚未确认")))
    );
    assert!(
        !previous
            .nodes
            .iter()
            .any(|(_, n)| n.value().is_some_and(|s| s.contains("显式填 0")))
    );
    history(&mut app, egui::Key::Y);
    assert_eq!(app.platform_host.document().flowsheet, selected);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(1));
}

#[test]
fn feed_package_zero_fraction_history_rechecks_without_reusing_results() {
    let mut app = methane_feed_with_package();
    let missing = app.platform_host.document().flowsheet.clone();
    let key = app.modeling_problems.checks().entries()[0].key.clone();
    assert!(app.locate_specification_target(SpecificationTarget::Composition(OUTLET.into())));
    app.dispatch_inspector_composition_component_add(
        inspector_composition_component_add_command_id(OUTLET, "ethane"),
    );
    let complete = app.platform_host.document().flowsheet.clone();
    assert_eq!(complete.components, missing.components);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    run_and_assert_converged(&mut app);
    assert_latest_stream_fraction(&app, OUTLET, "ethane", 0.0);

    app.dispatch_ui_command("edit.undo");
    assert_eq!(app.platform_host.document().flowsheet, missing);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(1));
    assert_eq!(app.modeling_problems.checks().entries()[0].key, key);
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
    app.dispatch_ui_command("run_panel.run_manual");
    let failed = app.platform_host.snapshot().runtime;
    assert_eq!(failed.control_state.run_status, rf_ui::RunStatus::Error);
    assert!(failed.latest_solve_snapshot.is_none());

    app.dispatch_ui_command("edit.redo");
    assert_eq!(app.platform_host.document().flowsheet, complete);
    assert_eq!(app.modeling_problems.checks().current_count(), Some(0));
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
    run_and_assert_converged(&mut app);
    assert_latest_stream_fraction(&app, OUTLET, "methane", 1.0);
    assert_latest_stream_fraction(&app, OUTLET, "ethane", 0.0);
}
