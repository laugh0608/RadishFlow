use super::*;
use StudioShellLocale::{En, ZhCn};
use rf_types::units::DisplayUnitSet;
use rf_ui::ProjectPresentationCommand;
use rf_ui::project_query::ProjectFieldValue;
use rf_ui::variable_browser::ValueSource;

#[test]
fn units_and_language_update_search_and_wrapping_without_rebuilding_the_catalog() {
    let mut app = large_browser_app();
    let mut state = VariableBrowserState {
        query: "pressure bAR".into(),
        ..Default::default()
    };
    state.synchronize(&app.workspace, En);
    assert!(state.cache.visible.is_empty());
    let set_units = |app: &mut rf_ui::AppState, units| {
        assert!(
            app.workspace
                .project_presentation
                .apply(ProjectPresentationCommand::Apply(units))
        );
    };
    set_units(&mut app, DisplayUnitSet::engineering());
    state.synchronize(&app.workspace, En);
    let idx = &state.cache;
    let pressure = idx.visible.clone();
    assert_eq!(pressure.len(), 384 + 512 * 2);
    assert!(
        pressure
            .iter()
            .all(|&i| idx.entries[i].label.to_lowercase().contains("pressure"))
    );
    let generation = idx.generation;
    state.synchronize(&app.workspace, ZhCn);
    let idx = &state.cache;
    assert!(idx.generation > generation);
    assert_eq!(idx.visible, pressure);
    assert!(
        pressure
            .iter()
            .all(|&i| idx.entries[i].label.contains("压力"))
    );
    assert_eq!(idx.entries[0].label, "对象详情");

    // The canonical SI symbol and both labels stay searchable in either locale.
    state.query = "压力 pressure Pa".into();
    state.synchronize(&app.workspace, En);
    assert_eq!(state.cache.visible, pressure);
    assert_eq!(state.cache.entries[0].label, "Object details");
    state.query = "pressure bar".into();
    state.synchronize(&app.workspace, En);
    assert_eq!(state.cache.visible, pressure);
    set_units(&mut app, DisplayUnitSet::si());
    state.synchronize(&app.workspace, En);
    assert!(state.cache.visible.is_empty());
    assert_eq!(state.cache.rebuilds, 1);
}

fn assert_index_matches_values(app: &ReadyAppState) {
    let workspace = &app.platform_host.modeling_inputs().workspace;
    let query = ProjectQuery::new(workspace);
    let index = &app.variable_browser.cache;
    let mut entries = index.entries.iter();
    for (i, object) in query.objects().into_iter().enumerate() {
        let record = entries.next().unwrap();
        assert_eq!(record.object_index, i);
        assert_eq!(record.target.object, object.reference);
        assert!(record.target.field.is_none());
        for row in query.fields(&object.reference).unwrap() {
            let entry = entries.next().unwrap();
            assert_eq!(entry.object_index, i);
            assert_eq!(entry.target.object, row.object);
            assert_eq!(entry.target.field.as_ref(), Some(&row.field));
            let ProjectFieldValue::Flow(v) = row.value else {
                panic!("flow fixture")
            };
            let section = match v.source {
                ValueSource::StreamTemplate => RowSection::Template,
                ValueSource::DocumentInput => RowSection::Input,
                ValueSource::NoResult | ValueSource::SolveResult { .. } => RowSection::Result,
            };
            assert_eq!(entry.section, section, "{:?}", entry.target);
        }
    }
    assert!(entries.next().is_none());
}

#[test]
fn index_tracks_qualified_phase_keys_across_initial_run_staleness_and_replacement() {
    let mut app = app();
    app.locale = En;
    app.open_variable_browser();
    app.variable_browser.query = "phase composition".into();
    app.variable_browser.section = SectionFilter::Results;
    synchronize(&mut app);
    assert!(app.variable_browser.cache.visible.is_empty());
    assert_index_matches_values(&app);

    app.dispatch_ui_command("run_panel.run_manual");
    synchronize(&mut app);
    assert_index_matches_values(&app);
    let idx = &app.variable_browser.cache;
    let phases = idx.visible.clone();
    assert!(!phases.is_empty());
    assert!(
        idx.entries
            .iter()
            .any(|e| e.section == RowSection::Template)
    );
    let selected = idx.entries[phases[0]].target.clone();
    let original = read_selection(
        &app.platform_host.modeling_inputs().workspace,
        &selected,
        En,
    )
    .unwrap();
    assert!(original.copy.is_some());

    super::super::super::tests::commit_unit_parameter(
        &mut app,
        "heater-1",
        "unit:heater-1:outlet_temperature_k",
        "340",
    );
    synchronize(&mut app);
    assert_index_matches_values(&app);
    assert_eq!(app.variable_browser.cache.visible, phases);
    let stale = read_selection(
        &app.platform_host.modeling_inputs().workspace,
        &selected,
        En,
    )
    .unwrap();
    assert_eq!(stale.status, "Stale");
    assert!(stale.canonical.is_none() && stale.copy.is_none());

    app.dispatch_ui_command("run_panel.run_manual");
    synchronize(&mut app);
    assert_index_matches_values(&app);
    let replaced = read_selection(
        &app.platform_host.modeling_inputs().workspace,
        &selected,
        En,
    )
    .unwrap();
    assert_ne!(replaced.source, original.source);
    assert!(replaced.copy.is_some());
    let count = app.variable_browser.cache.rebuilds;
    // A new run with unchanged inputs can still change the available phase keys.
    app.dispatch_ui_command("run_panel.run_manual");
    synchronize(&mut app);
    assert_eq!(app.variable_browser.cache.rebuilds, count + 1);
    assert_index_matches_values(&app);
}
