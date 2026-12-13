use super::*;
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
