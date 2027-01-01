use super::*;
use crate::document_lifecycle_driver::blank_pr76_app;
use rf_ui::{StreamPortBinding, flow_plan::FlowPlanState};
use std::time::UNIX_EPOCH;

const ACYCLIC: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json"
));

fn blank() -> AppState {
    blank_pr76_app("0123456789abcdef0123456789abcdef", "版本比较", UNIX_EPOCH)
}

fn example() -> AppState {
    let ProjectV4Read::Editable(project) = project_v4::parse_with_support(
        std::str::from_utf8(ACYCLIC).unwrap(),
        FlowPlanSupport::Pr76,
    )
    .unwrap() else {
        panic!("editable PR76 project")
    };
    let StoredFlowPlan::Pr76(plan) = project.steady_state_plan else {
        panic!("expected acyclic PR76")
    };
    let mut app = blank();
    app.workspace.document.flowsheet = project.document.flowsheet;
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: plan.heat_duties_w,
    });
    app
}

fn inputs(app: &AppState) -> ModelInputs {
    ModelInputs::from_app(app, &BTreeSet::new())
}

fn one(before: &ModelInputs, after: &ModelInputs) -> ModelDifference {
    assert_ne!(before, after);
    let mut diff = before.diff(after);
    assert_eq!(diff.len(), 1, "{diff:?}");
    diff.pop().unwrap()
}

#[test]
fn live_and_stored_comparisons_ignore_metadata_and_unconfigured_templates_but_include_the_plan() {
    let saved = ModelInputs::read(ACYCLIC, &BTreeSet::new()).unwrap();
    let mut app = example();
    app.workspace.document.revision += 1;
    let flow = &mut app.workspace.document.flowsheet;
    flow.streams
        .get_mut(&"s-heated".into())
        .unwrap()
        .temperature_k = 404.;
    flow.units
        .get_mut(&"u-flash".into())
        .unwrap()
        .ports
        .reverse();
    assert_eq!(saved, inputs(&app));
    assert!(saved.diff(&inputs(&app)).is_empty());

    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: [("u-heater".into(), 40_000.)].into(),
    });
    let row = one(&saved, &inputs(&app));
    assert_eq!(row.group, "计算计划");
    assert_eq!(row.unit_id.as_deref(), Some("u-heater"));
    assert_eq!(row.before.as_deref(), Some("35000 W"));
    assert_eq!(row.after.as_deref(), Some("40000 W"));
    assert!(ModelInputs::read(b"{}", &BTreeSet::new()).is_err());
}

#[test]
fn equal_pressure_with_different_source_and_distinct_dependency_declarations_are_changes() {
    let mut app = example();
    // The CLI example supplies the package separately. In a modeling case
    // the user declares it in the document before any binding can be restored.
    app.workspace
        .document
        .flowsheet
        .set_property_package_id(Some(files::PACKAGE_ID.into()))
        .unwrap();
    let base = inputs(&app);
    app.workspace
        .document
        .flowsheet
        .units
        .get_mut(&"u-feed".into())
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(5_000_000.);
    let row = one(&base, &inputs(&app));
    assert_eq!(row.before.as_deref(), Some("沿用出口流股"));
    assert_eq!(row.after.as_deref(), Some("5000000 Pa"));
    let prior = base
        .clone()
        .with_package("previous", files::PAYLOAD_FINGERPRINT);
    assert_eq!(one(&base, &prior).after.as_deref(), Some("previous"));
    let changed = base
        .clone()
        .with_package(files::PACKAGE_VERSION, "different");
    assert_eq!(one(&base, &changed).label, "参数指纹");
    let absent = inputs(&blank());
    assert_eq!(absent, absent.clone().with_package("previous", "different"));
}

#[test]
fn detached_recipes_keep_same_value_reviews_zeroes_and_full_precision() {
    let mut app = example();
    let before = inputs(&app);
    app.workspace
        .document
        .flowsheet
        .units
        .get_mut(&"u-feed".into())
        .unwrap()
        .ports[0]
        .stream_id = None;
    let detached = inputs(&app);
    assert!(before.diff(&detached).iter().any(|d| {
        d.group == "流程拓扑"
            && d.unit_id.as_deref() == Some("u-feed")
            && d.after.as_deref() == Some("未连接")
    }));
    let pending = ModelInputs::from_app(&app, &["s-feed".into()].into());
    let row = one(&detached, &pending);
    assert_eq!(row.group, "来源复核");
    assert_eq!(row.stream_id.as_deref(), Some("s-feed"));

    fn stream(app: &mut AppState) -> &mut rf_model::MaterialStreamState {
        app.workspace
            .document
            .flowsheet
            .streams
            .get_mut(&"s-feed".into())
            .unwrap()
    }
    stream(&mut app).temperature_k = 330.0_f64.next_up();
    let row = one(&detached, &inputs(&app));
    assert_ne!(row.before, row.after);
    let values = &mut stream(&mut app).overall_mole_fractions;
    values.remove(&"comp-b".into());
    values.insert("comp-a".into(), 0.4);
    let missing = inputs(&app);
    stream(&mut app)
        .overall_mole_fractions
        .insert("comp-b".into(), 0.);
    let zero = one(&missing, &inputs(&app));
    assert_eq!(zero.before, None);
    assert_eq!(zero.after.as_deref(), Some("0"));
    assert!(zero.label.contains("comp-b"));
}

#[test]
fn sibling_allocations_skip_frozen_ids_without_touching_the_shared_base() {
    let mut base = blank();
    let feed = base
        .create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
        .unwrap()
        .unit_id;
    let outlet = StreamPortBinding {
        unit_id: feed,
        port: "outlet".into(),
    };
    let shared = inputs(&base);
    let add_branch = |app: &mut AppState| {
        let heater = app
            .create_builtin_unit(BuiltinUnitKind::Heater, UNIX_EPOCH)
            .unwrap()
            .unit_id;
        app.commit_acyclic_stream_binding(None, &outlet, None, UNIX_EPOCH)
            .unwrap();
        let stream = app
            .workspace
            .document
            .flowsheet
            .streams
            .keys()
            .next()
            .unwrap()
            .clone();
        (heater, stream)
    };
    let mut first = base.clone();
    let (heater1, stream1) = add_branch(&mut first);
    let mut next = base.clone();
    inputs(&first).reserve(&mut next);
    assert_eq!(inputs(&next), shared);
    assert_eq!(
        next.workspace.command_history.cursor,
        base.workspace.command_history.cursor
    );
    assert!(!next.workspace.object_identities_enabled());
    let (heater2, stream2) = add_branch(&mut next);
    assert_ne!(heater1, heater2);
    assert_ne!(stream1, stream2);

    let mut third = base;
    inputs(&first).reserve(&mut third);
    inputs(&next).reserve(&mut third);
    let (heater3, stream3) = add_branch(&mut third);
    assert!(![heater1, heater2].contains(&heater3));
    assert!(![stream1, stream2].contains(&stream3));
}

#[test]
fn equal_text_ids_keep_typed_targets_when_heater_and_flash_modes_change() {
    let mut app = example();
    let flow = &mut app.workspace.document.flowsheet;
    flow.insert_stream(rf_model::MaterialStreamState::new("u-heater", "独立流股"))
        .unwrap();
    let original = inputs(&app);
    let flow = &mut app.workspace.document.flowsheet;
    flow.streams.get_mut(&"u-heater".into()).unwrap().name = "改名".into();
    flow.units
        .get_mut(&"u-heater".into())
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(340.);
    flow.units
        .get_mut(&"u-flash".into())
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(320.);
    app.workspace.flow_plan = FlowPlanState::from_loaded(FlowPlanConfiguration::Pr76 {
        heat_duties_w: BTreeMap::new(),
    });
    let diff = original.diff(&inputs(&app));
    for (id, before, after) in [
        ("u-heater", "定负荷", "定温"),
        ("u-flash", "绝热定压", "定温定压"),
    ] {
        assert!(diff.iter().any(|row| row.unit_id.as_deref() == Some(id)
            && row.stream_id.is_none()
            && row.before.as_deref() == Some(before)
            && row.after.as_deref() == Some(after)));
    }
    assert!(diff.iter().any(|row| row.unit_id.is_none()
        && row.stream_id.as_deref() == Some("u-heater")
        && row.after.as_deref() == Some("改名")));
    assert!(diff.iter().any(|row| row.group == "计算计划"
        && row.unit_id.as_deref() == Some("u-heater")
        && row.after.is_none()));
}

#[test]
fn working_copy_can_restore_a_deleted_ancestor_but_cannot_claim_a_sibling_creation() {
    let root = inputs(&blank());
    let mut first = blank();
    let id = first
        .create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
        .unwrap()
        .unit_id;
    let created = inputs(&first);
    let mut second = blank();
    second
        .create_builtin_unit(BuiltinUnitKind::Valve, UNIX_EPOCH)
        .unwrap();
    let sibling = inputs(&second);
    let base = [
        (&root, None),
        (&created, Some(0)),
        (&sibling, Some(0)),
        (&root, Some(1)),
    ];
    let with_work =
        |work, parent| ModelInputs::valid_lineage(base.into_iter().chain([(work, Some(parent))]));
    assert!(with_work(&created, 3));
    assert!(with_work(&created, 1));
    assert!(!with_work(&created, 2));
    assert!(!with_work(&created, 0));
    assert!(!with_work(&created, 4));

    first
        .workspace
        .document
        .flowsheet
        .units
        .get_mut(&id)
        .unwrap()
        .kind = "heater".into();
    let changed_kind = inputs(&first);
    assert!(!with_work(&changed_kind, 1));
}

#[test]
fn sibling_stream_reuse_is_rejected_separately_from_an_inherited_unit_with_the_same_id() {
    let root = inputs(&blank());
    let mut app = blank();
    let id = app
        .create_builtin_unit(BuiltinUnitKind::Feed, UNIX_EPOCH)
        .unwrap()
        .unit_id;
    let shared = inputs(&app);
    app.workspace
        .document
        .flowsheet
        .insert_stream(rf_model::MaterialStreamState::new(
            id.as_str(),
            "branch only",
        ))
        .unwrap();
    let branch = inputs(&app);
    let base = [(&root, None), (&shared, Some(0)), (&branch, Some(1))];
    assert!(ModelInputs::valid_lineage(base));
    assert!(ModelInputs::valid_lineage(
        base.into_iter().chain([(&branch, Some(2))])
    ));
    assert!(!ModelInputs::valid_lineage(
        base.into_iter().chain([(&branch, Some(1))])
    ));
    assert!(!ModelInputs::valid_lineage([(&root, Some(0))]));
    assert!(!ModelInputs::valid_lineage([
        (&root, None),
        (&shared, None)
    ]));
}
