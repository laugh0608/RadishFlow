use super::*;
use rf_model::Flowsheet;
use rf_types::{ComponentId, UnitId};
use rf_ui::{
    FlowRunDiscardReason, FlowRunDisposition, pr76_edit::Specification, pr76_feed::FeedInput,
};
use std::time::UNIX_EPOCH;

fn fixture() -> (Directory, PathBuf, AppState) {
    let dir = Directory::new();
    let path = dir.0.join("edits.rfproj.json");
    fs::write(
        &path,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"
        )),
    )
    .unwrap();
    let app = reopen(&path);
    (dir, path, app)
}

fn reopen(path: &Path) -> AppState {
    let StudioProjectOpen::Editable(app) = read_studio_project_for_editing(path).unwrap() else {
        panic!("PR76 editor expected")
    };
    assert!(app.workspace.command_history.is_empty());
    assert!(!app.workspace.flow_plan.can_undo());
    assert!(!app.workspace.flow_plan.can_redo());
    assert!(!app.workspace.project_save_state().has_unsaved_changes());
    *app
}

fn duty(watts: f64) -> Specification {
    Specification::Heater {
        outlet_temperature_k: None,
        heat_duty_w: Some(watts),
        outlet_pressure_pa: None,
    }
}

fn feed(app: &AppState) -> FeedInput {
    FeedInput::read(&app.workspace.document.flowsheet, &"u-feed".into()).unwrap()
}

fn apply(app: &mut AppState, unit: &str, spec: Specification) -> RfResult<bool> {
    let expected = app.workspace.project_departure_checkpoint();
    app.apply_pr76_specification(&expected, &UnitId::from(unit), spec, UNIX_EPOCH)
}

type Inputs = (Flowsheet, FlowPlanConfiguration);
fn inputs(app: &AppState) -> Inputs {
    let flow = &app.workspace.document.flowsheet;
    let plan = app.workspace.flow_plan.current();
    plan.validate_pr76_heat_duties(flow).unwrap();
    (flow.clone(), plan.clone())
}

fn check_heater(app: &AppState, temperature: Option<f64>, duty: Option<f64>) {
    let heater = UnitId::from("u-heater");
    let unit = app.workspace.document.flowsheet.unit(&heater).unwrap();
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = app.workspace.flow_plan.current() else {
        panic!("PR76 expected")
    };
    assert_eq!(unit.parameters.outlet_temperature_k, temperature);
    assert_eq!(heat_duties_w.get(&heater).copied(), duty);
}

fn replay(app: &mut AppState, undo: bool, expected: &Inputs) {
    let before = inputs(app);
    let version = app.flow_run_qualification();
    let generation = app.workspace.flow_plan.generation().clone();
    let result = if undo {
        app.undo_document_command(UNIX_EPOCH)
    } else {
        app.redo_document_command(UNIX_EPOCH)
    };
    assert!(result.unwrap().is_some());
    assert_eq!(&inputs(app), expected);
    assert_eq!(
        version.same_input(&app.flow_run_qualification()),
        before.0 == expected.0
    );
    assert_eq!(
        &generation == app.workspace.flow_plan.generation(),
        before.1 == expected.1
    );
    assert_eq!(
        app.workspace.document.revision,
        version.revision() + u64::from(before.0 != expected.0)
    );
}

#[test]
fn one_undo_per_apply_across_plan_feed_mode_switch_and_deletion() {
    let (_dir, path, mut app) = fixture();
    let initial = inputs(&app);
    check_heater(&app, None, Some(35_000.0));
    let original_document = app.workspace.document.clone();
    let original_input = app.flow_run_qualification();
    let original_plan = app.workspace.flow_plan.generation().clone();
    assert!(apply(&mut app, "u-heater", duty(40_000.0)).unwrap());
    let new_duty = inputs(&app);
    assert_eq!(app.workspace.document, original_document);
    assert!(original_input.same_input(&app.flow_run_qualification()));
    assert_ne!(&original_plan, app.workspace.flow_plan.generation());
    let dirty = app.workspace.project_save_state();
    assert!(dirty.simulation_dirty && !dirty.document_dirty);
    check_heater(&app, None, Some(40_000.0));

    let mut spec = feed(&app);
    spec.temperature_k = 335.0;
    spec.pressure_pa = 4_900_000.0;
    spec.molar_flow_mol_s = 12.0;
    spec.fractions.insert(ComponentId::from("comp-a"), 0.18);
    spec.fractions.insert(ComponentId::from("comp-b"), 0.22);
    let plan = app.workspace.flow_plan.clone();
    assert!(apply(&mut app, "u-feed", Specification::Feed(spec.clone())).unwrap());
    let new_feed = inputs(&app);
    assert_eq!(feed(&app), spec);
    assert_eq!(
        app.workspace.document.revision,
        original_document.revision + 1
    );
    assert_eq!(app.workspace.flow_plan, plan);

    assert!(
        apply(
            &mut app,
            "u-heater",
            Specification::Heater {
                outlet_temperature_k: Some(370.0),
                heat_duty_w: None,
                outlet_pressure_pa: Some(4_800_000.0)
            }
        )
        .unwrap()
    );
    check_heater(&app, Some(370.0), None);
    let fixed = inputs(&app);
    assert_eq!(
        fixed.0.units[&UnitId::from("u-heater")]
            .parameters
            .outlet_pressure_pa,
        Some(4_800_000.0)
    );
    assert!(apply(&mut app, "u-heater", duty(0.0)).unwrap());
    let zero = inputs(&app);
    check_heater(&app, None, Some(0.0));
    // UnitInputField mirrors explicit values to the stream template. Only the
    // unit parameters and plan specify the PR76 heater, not that template.
    let heater = UnitId::from("u-heater");
    let mut expected = new_feed.0.clone();
    let outlet = expected
        .streams
        .get_mut(&rf_types::StreamId::from("s-heated"))
        .unwrap();
    outlet.temperature_k = 370.0;
    outlet.pressure_pa = 4_800_000.0;
    assert_eq!(zero.0, expected);

    dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).unwrap();
    assert!(!app.workspace.project_save_state().has_unsaved_changes());
    let mut loaded = reopen(&path);
    assert_eq!(inputs(&loaded), zero);
    assert!(loaded.undo_document_command(UNIX_EPOCH).unwrap().is_none());

    let before = app.clone();
    assert!(app.delete_unit(&heater, UNIX_EPOCH).is_err());
    assert_eq!(app, before);
    app.delete_unit_with_plan(&heater, UNIX_EPOCH).unwrap();
    let deleted = inputs(&app);
    assert!(!deleted.0.units.contains_key(&heater));
    assert!(
        matches!(&deleted.1, FlowPlanConfiguration::Pr76{ heat_duties_w } if heat_duties_w.is_empty())
    );
    for step in [&zero, &fixed, &new_feed, &new_duty, &initial] {
        replay(&mut app, true, step);
    }
    assert!(app.undo_document_command(UNIX_EPOCH).unwrap().is_none());
    for step in [&new_duty, &new_feed, &fixed, &zero, &deleted] {
        replay(&mut app, false, step);
    }
    assert!(app.redo_document_command(UNIX_EPOCH).unwrap().is_none());
    dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).unwrap();
    assert_eq!(inputs(&reopen(&path)), deleted);
}

#[test]
fn unconfigured_heater_is_saveable_and_legacy_plan_undo_cannot_skip_the_cursor() {
    let (_dir, path, mut app) = fixture();
    let initial = inputs(&app);
    let unset = Specification::Heater {
        outlet_temperature_k: None,
        heat_duty_w: None,
        outlet_pressure_pa: None,
    };
    assert!(apply(&mut app, "u-heater", unset).unwrap());
    check_heater(&app, None, None);
    let incomplete = inputs(&app);
    assert_eq!(initial.0, incomplete.0);
    let before = app.clone();
    let context = FlowPlanEditContext::capture(&app.workspace);
    assert!(
        app.workspace
            .apply_flow_plan(&context, FlowPlanCommand::Undo)
            .is_err()
    );
    assert_eq!(app, before);
    dispatch_document_lifecycle(&mut app, StudioDocumentLifecycleCommand::Save).unwrap();
    assert_eq!(inputs(&reopen(&path)), incomplete);
    replay(&mut app, true, &initial);
    assert!(app.workspace.project_save_state().simulation_dirty);
    replay(&mut app, false, &incomplete);
    assert!(!app.workspace.project_save_state().has_unsaved_changes());
}

#[test]
fn no_op_keeps_redo_but_a_new_document_or_plan_edit_replaces_the_branch() {
    let (_dir, _, mut app) = fixture();
    let original = inputs(&app);
    assert!(apply(&mut app, "u-heater", duty(40_000.0)).unwrap());
    replay(&mut app, true, &original);
    let before = app.clone();
    assert!(!apply(&mut app, "u-heater", duty(35_000.0)).unwrap());
    let unchanged = Specification::Feed(feed(&app));
    assert!(!apply(&mut app, "u-feed", unchanged).unwrap());
    assert_eq!(app, before);
    let mut changed = feed(&app);
    changed.molar_flow_mol_s = 9.5;
    assert!(apply(&mut app, "u-feed", Specification::Feed(changed)).unwrap());
    assert!(!app.workspace.flow_plan.can_redo());
    assert!(!app.workspace.command_history.can_redo());
    assert!(app.redo_document_command(UNIX_EPOCH).unwrap().is_none());
    replay(&mut app, true, &original);
    assert!(apply(&mut app, "u-heater", duty(41_000.0)).unwrap());
    assert!(!app.workspace.command_history.can_redo());
    assert!(!app.workspace.flow_plan.can_redo());
    assert!(app.redo_document_command(UNIX_EPOCH).unwrap().is_none());
    replay(&mut app, true, &original);
    assert!(app.undo_document_command(UNIX_EPOCH).unwrap().is_none());
}

#[test]
fn plan_only_change_invalidates_pending_save_and_old_tickets_even_after_undo() {
    let (_dir, path, mut app) = fixture();
    let original = inputs(&app);
    let bytes = fs::read(&path).unwrap();
    let edit = app.workspace.project_departure_checkpoint();
    let deletion = app.workspace.input_edit_checkpoint();
    let save = prepare_studio_flow_plan_save(&app, &path).unwrap().unwrap();
    let mut receipt = app.prepare_flow_run().into_receipt();
    assert!(apply(&mut app, "u-heater", duty(42_000.0)).unwrap());
    replay(&mut app, true, &original);
    let before = app.clone();
    assert!(
        app.apply_pr76_specification(&edit, &"u-heater".into(), duty(38_000.0), UNIX_EPOCH)
            .is_err()
    );
    assert!(!deletion.matches(&app.workspace));
    assert!(
        app.apply_with_confirmed_input_discard(
            &deletion,
            &rf_ui::InputDiscardScope::All,
            |candidate| candidate.delete_unit_with_plan(&"u-heater".into(), UNIX_EPOCH)
        )
        .is_err()
    );
    assert!(save.commit(&mut app, true).is_err());
    assert_eq!(app, before);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::PlanChanged)
    );
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Discarded(FlowRunDiscardReason::AlreadySettled)
    );
}

#[test]
fn broken_document_or_plan_history_cannot_publish_half_a_replay() {
    let (_dir, _, mut app) = fixture();
    let heater = UnitId::from("u-heater");
    app.delete_unit_with_plan(&heater, UNIX_EPOCH).unwrap();
    let mut missing_snapshot = app.clone();
    missing_snapshot
        .workspace
        .command_history
        .entries
        .last_mut()
        .unwrap()
        .before = None;
    let mut missing_plan = app.clone();
    missing_plan.workspace.flow_plan =
        FlowPlanState::from_loaded(app.workspace.flow_plan.current().clone());
    for mut broken in [missing_snapshot, missing_plan] {
        let before = broken.clone();
        assert!(broken.undo_document_command(UNIX_EPOCH).is_err());
        assert_eq!(broken, before);
    }
    app.undo_document_command(UNIX_EPOCH).unwrap().unwrap();
    check_heater(&app, None, Some(35_000.0));
    let mut broken = app.clone();
    broken
        .workspace
        .command_history
        .entries
        .last_mut()
        .unwrap()
        .after = None;
    let before = broken.clone();
    assert!(broken.redo_document_command(UNIX_EPOCH).is_err());
    assert_eq!(broken, before);

    // A regular canvas edit must truncate the abandoned deletion on both sides.
    app.create_builtin_unit(rf_ui::BuiltinUnitKind::Valve, UNIX_EPOCH)
        .unwrap();
    assert!(!app.workspace.command_history.can_redo());
    assert!(!app.workspace.flow_plan.can_redo());
    assert!(app.redo_document_command(UNIX_EPOCH).unwrap().is_none());
    check_heater(&app, None, Some(35_000.0));
}

#[test]
fn rejected_specifications_preserve_workspace_history_and_run_qualification() {
    let (_dir, path, mut app) = fixture();
    let foreign = reopen(&path).workspace.project_departure_checkpoint();
    let mut receipt = app.prepare_flow_run().into_receipt();
    let before = app.clone();
    assert!(
        app.apply_pr76_specification(&foreign, &"u-heater".into(), duty(1.0), UNIX_EPOCH)
            .is_err()
    );
    let mut bad_feed = feed(&app);
    bad_feed.temperature_k = 349.0;
    bad_feed.fractions.remove(&ComponentId::from("comp-b"));
    for (id, spec) in [
        (
            "u-heater",
            Specification::Heater {
                outlet_temperature_k: Some(300.0),
                heat_duty_w: Some(5_000.0),
                outlet_pressure_pa: None,
            },
        ),
        (
            "u-heater",
            Specification::Heater {
                outlet_temperature_k: Some(300.0),
                heat_duty_w: None,
                outlet_pressure_pa: Some(0.0),
            },
        ),
        ("u-heater", duty(f64::NAN)),
        ("u-valve", duty(500.0)),
        ("u-feed", Specification::Feed(bad_feed)),
    ] {
        assert!(apply(&mut app, id, spec).is_err());
        assert_eq!(app, before);
    }
    assert_eq!(
        app.accept_flow_run(&mut receipt),
        FlowRunDisposition::Applied
    );
}
