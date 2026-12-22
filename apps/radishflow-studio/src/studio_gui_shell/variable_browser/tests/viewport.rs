use super::*;

fn row_labels(output: &egui::FullOutput) -> Vec<&str> {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .filter(|label| label.contains(" / Result / "))
        .collect()
}

fn has_text(output: &egui::FullOutput, expected: &str) -> bool {
    text_rects(output).iter().any(|(text, _)| text == expected)
}

#[test]
fn visible_phase_values_and_detail_follow_the_filtered_stream() {
    let mut app = app();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("run_panel.run_manual");
    app.open_variable_browser();
    synchronize(&mut app);
    let selected = flow_selection(
        &app,
        ObjectId::Stream("stream-feed".into()),
        VariableSection::Results,
        VariableField::PhaseMoleFraction {
            phase: "overall".into(),
            component: "ethane".into(),
        },
    );
    let before = app.platform_host.modeling_inputs().workspace.clone();
    let state = &mut app.variable_browser;
    state.scope = Some(selected.object.clone());
    state.section = SectionFilter::Results;
    state.query = "phase".into();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&mut app, &ctx, 1280., vec![]);
    let list = frame(&mut app, &ctx, 1280., vec![]);
    app.variable_browser.selected = Some(selected);
    let output = frame(&mut app, &ctx, 1280., vec![]);
    let labels = row_labels(&list);
    assert_eq!(labels.len(), 3);
    assert!(labels[0].contains("Phase fraction · overall: 1 mol/mol"));
    assert!(labels[1].contains("ethane: 0.65 mol/mol"));
    assert!(labels[2].contains("methane: 0.35 mol/mol"));
    assert_eq!(row_labels(&output), labels);
    assert!(has_text(&output, "Canonical / SI: 0.65 mol/mol"));

    // Change selection during the same pass, after the old row was painted.
    let methane = output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some(labels[2]))
        .unwrap()
        .0;
    let click = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        target: methane,
        action: egui::accesskit::Action::Click,
        data: None,
    });
    let changed = frame(&mut app, &ctx, 1280., vec![click]);
    assert!(has_text(&changed, "Canonical / SI: 0.35 mol/mol"));

    // Filtering can hide the selected row. The detail still belongs to methane.
    app.variable_browser.query = "phase fraction".into();
    let filtered = frame(&mut app, &ctx, 1280., vec![]);
    assert_eq!(row_labels(&filtered), &labels[..1]);
    assert!(has_text(&filtered, "Canonical / SI: 0.35 mol/mol"));
    let narrow = frame(&mut app, &ctx, 400., vec![]);
    assert!(row_labels(&narrow).is_empty());
    assert!(has_text(&narrow, "Canonical / SI: 0.35 mol/mol"));
    assert_eq!(app.platform_host.modeling_inputs().workspace, before);
}

#[test]
fn scrolling_across_objects_keeps_each_visible_value_and_the_selected_detail() {
    let mut app = app();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("run_panel.run_manual");
    app.open_variable_browser();
    synchronize(&mut app);
    let selected = flow_selection(
        &app,
        ObjectId::Stream("stream-feed".into()),
        VariableSection::Results,
        VariableField::Temperature,
    );
    let value = app.browser_copy_value(&selected).unwrap();
    app.variable_browser.selected = Some(selected);
    app.variable_browser.section = SectionFilter::Results;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&mut app, &ctx, 1280., vec![]);
    let first = frame(&mut app, &ctx, 1280., vec![]);
    let start = row_labels(&first);
    assert!(
        start
            .iter()
            .any(|row| row.contains(&format!("Feed / Result / Temperature: {value}")))
    );
    let pointer = text_rects(&first)
        .into_iter()
        .find(|(s, _)| s == "Temperature")
        .unwrap()
        .1
        .center();
    frame(
        &mut app,
        &ctx,
        1280.,
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -2400.),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..24 {
        frame(&mut app, &ctx, 1280., vec![]);
    }
    let last = frame(&mut app, &ctx, 1280., vec![]);
    let end = row_labels(&last);
    assert!(!end.is_empty() && end.iter().all(|row| !row.starts_with("Feed / ")));
    assert!(has_text(&last, &format!("Canonical / SI: {value}")));
}

#[test]
fn partial_objects_and_records_match_single_reads_for_flows_and_equipment() {
    let mut flow = app();
    flow.dispatch_ui_command("run_panel.run_manual");
    for workspace in [
        &flow.platform_host.modeling_inputs().workspace,
        &engineering_app().workspace,
    ] {
        let mut state = VariableBrowserState::default();
        state.synchronize(workspace, StudioShellLocale::En);
        let index = &state.cache;
        assert!(!index.visible.is_empty());
        for first in (0..index.visible.len()).step_by(7) {
            let range = first..(first + 7).min(index.visible.len());
            let reads = index.read_visible(workspace, range.clone(), StudioShellLocale::En);
            let singles: Vec<_> = index.visible[range]
                .iter()
                .map(|&i| {
                    let target = &index.entries[i].target;
                    target
                        .field
                        .as_ref()
                        .map(|_| read_selection(workspace, target, StudioShellLocale::En))
                })
                .collect();
            assert_eq!(reads, singles);
        }
    }
}

#[test]
fn visible_results_recheck_units_stale_values_and_replacement_snapshot() {
    let mut app = app();
    app.locale = StudioShellLocale::En;
    app.dispatch_ui_command("run_panel.run_manual");
    app.open_variable_browser();
    synchronize(&mut app);
    let selected = flow_selection(
        &app,
        ObjectId::Stream("stream-heated".into()),
        VariableSection::Results,
        VariableField::Temperature,
    );
    app.variable_browser.scope = Some(selected.object.clone());
    app.variable_browser.selected = Some(selected.clone());
    app.variable_browser.section = SectionFilter::Results;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let render = |app: &mut ReadyAppState| {
        let output = frame(app, &ctx, 1280., vec![]);
        let read = read_selection(
            &app.platform_host.modeling_inputs().workspace,
            &selected,
            app.locale,
        )
        .unwrap();
        let expected = format!("Temperature: {}, {}", read.value, read.status);
        assert!(
            row_labels(&output)
                .iter()
                .any(|row| row.contains(&expected)),
            "{expected}"
        );
        assert!(has_text(&output, &read.source));
        let canonical = text_rects(&output)
            .into_iter()
            .find_map(|(s, _)| s.strip_prefix("Canonical / SI: ").map(str::to_owned));
        assert_eq!(canonical, read.canonical);
        read
    };
    let original = render(&mut app);
    assert_eq!(original.value, "345 K");
    app.apply_presentation_command(rf_ui::ProjectPresentationCommand::Apply(
        rf_types::units::DisplayUnitSet::engineering(),
    ))
    .unwrap();
    let converted = render(&mut app);
    assert_ne!(converted.value, original.value);
    assert_eq!(converted.canonical, original.canonical);
    super::super::super::tests::commit_unit_parameter(
        &mut app,
        "heater-1",
        "unit:heater-1:outlet_temperature_k",
        "340",
    );
    let stale = render(&mut app);
    assert_eq!(stale.status, "Stale");
    assert_eq!(stale.source, original.source);
    assert!(stale.canonical.is_none() && app.browser_copy_value(&selected).is_err());
    app.dispatch_ui_command("run_panel.run_manual");
    let replaced = render(&mut app);
    assert_eq!(replaced.status, "Current");
    assert_ne!(replaced.source, original.source);
    assert_eq!(replaced.canonical.as_deref(), Some("340 K"));
}
