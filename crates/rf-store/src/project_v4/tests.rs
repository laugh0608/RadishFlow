use super::*;
use crate::{FileOverwritePolicy, project_file_to_pretty_json};
use rf_model::UnitNode;
use serde_json::{Value, json};
use std::fs;
mod pr76;
mod simultaneous;
mod single_phase;

fn fixture() -> StoredProjectV4 {
    let mut file = crate::parse_project_file_json(include_str!(
        "../../tests/fixtures/project-v2-engineering.json"
    ))
    .unwrap();
    file.document
        .flowsheet
        .insert_unit(UnitNode::new("unit", "Feed", "feed", vec![]))
        .unwrap();
    file.document
        .flowsheet
        .insert_stream(rf_model::MaterialStreamState::new("stream", "Stream"))
        .unwrap();
    StoredProjectV4 {
        document: file.document,
        display_units: file.presentation.display_units,
        engineering: None,
        steady_state_plan: StoredFlowPlan::Acyclic,
        object_identities: None,
        variable_watch_list: None,
    }
}
fn recycle() -> StoredFlowPlan {
    StoredFlowPlan::Partitioned(StoredRecyclePlan {
        fixed_boundary: StoredFixedBoundary {
            temperature_k: 300.0,
            pressure_pa: 650_000.0,
        },
        max_iteration_evaluations: 500,
        tears: vec![StoredTear {
            stream_id: "return".into(),
            source: StoredPortBinding {
                unit_id: "splitter".into(),
                port: "outlet_a".into(),
            },
            sink: StoredPortBinding {
                unit_id: "mixer".into(),
                port: "inlet_b".into(),
            },
            initialization: StoredTearInitialization::ZeroComponentFlows,
            residual_scaling: StoredResidualScaling::EvaluatedFreshTotal,
        }],
    })
}
fn json_project(project: StoredProjectV4) -> String {
    to_pretty_json(&ProjectV4Read::Editable(Box::new(project))).unwrap()
}
#[test]
fn v4_keeps_fifteen_choices_and_rejects_power_on_disk() {
    use rf_types::units::{MeasurementUnit, QuantityKind};

    let text = json_project(fixture());
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value["presentation"]["displayUnits"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
    let mut data = parse(&text).unwrap();
    let ProjectV4Read::Editable(project) = &mut data else {
        unreachable!()
    };
    assert_eq!(
        project.display_units.unit_for(QuantityKind::Power),
        MeasurementUnit::Watt
    );
    project
        .display_units
        .set_unit(QuantityKind::Power, MeasurementUnit::Kilowatt)
        .unwrap();
    let dir = Directory::new();
    let path = dir.0.join("project.json");
    fs::write(&path, &text).unwrap();
    let error = prepare_write(&path, &data, FileOverwritePolicy::Allow).unwrap_err();
    assert!(error.message().contains("power"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    for mutation in 0..5 {
        let mut invalid = value.clone();
        let entries = invalid["presentation"]["displayUnits"]
            .as_array_mut()
            .unwrap();
        match mutation {
            0 => {
                entries.pop();
            }
            1 => entries.push(entries[0].clone()),
            2 => entries.push(json!({"quantityId":"power", "unitId":"watt"})),
            3 => entries[0]["unitId"] = json!("kilowatt"),
            _ => entries[0]["unitId"] = json!("unknown_unit"),
        }
        let error = parse(&invalid.to_string()).unwrap_err();
        assert!(
            error.message().contains("presentation.displayUnits"),
            "{error}"
        );
    }
}

#[test]
fn known_projects_roundtrip_formal_inputs_and_plan_without_results() {
    for engineering in [None, Some(StoredEngineeringInputs::default())] {
        let mut project = fixture();
        project.engineering = engineering;
        project.steady_state_plan = recycle();
        let mut splitter = UnitNode::new("splitter", "S", "splitter", vec![]);
        splitter.parameters.outlet_a_split_fraction = Some(0.6);
        project.document.flowsheet.insert_unit(splitter).unwrap();
        let text = json_project(project.clone());
        assert_eq!(
            parse(&text).unwrap(),
            ProjectV4Read::Editable(Box::new(project))
        );
        assert!(text.contains("outlet_a_split_fraction"));
        assert!(!text.contains("result"));
        assert!(crate::parse_project_file_json(&text).is_err());
        assert!(crate::project_v3::parse(&text).is_err());
    }
}
#[test]
fn explicit_vectors_and_empty_incomplete_plan_roundtrip() {
    let mut project = fixture();
    let StoredFlowPlan::Partitioned(mut plan) = recycle() else {
        unreachable!()
    };
    plan.tears[0].initialization = StoredTearInitialization::ComponentFlows {
        values_mol_s: vec![StoredComponentValue {
            component_id: "methane".into(),
            value: 10.0,
        }],
    };
    plan.tears[0].residual_scaling = StoredResidualScaling::ComponentValues {
        values_mol_s: vec![StoredComponentValue {
            component_id: "methane".into(),
            value: 5.0,
        }],
    };
    for tears in [plan.tears.clone(), vec![]] {
        plan.tears = tears;
        project.steady_state_plan = StoredFlowPlan::Partitioned(plan.clone());
        assert_eq!(
            parse(&json_project(project.clone())).unwrap(),
            ProjectV4Read::Editable(Box::new(project.clone()))
        );
    }
}
#[test]
fn blank_and_repeated_tear_stream_ids_are_distinct_format_errors() {
    let mut plan = serde_json::to_value(recycle()).unwrap();
    let mut second = plan["tears"][0].clone();
    second["sink"]["port"] = json!("inlet_a");
    assert_ne!(second["sink"], plan["tears"][0]["sink"]);
    plan["tears"].as_array_mut().unwrap().push(second);
    let error = serde_json::from_value::<StoredFlowPlan>(plan.clone()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("tears[1].streamId: duplicate stream identity \"return\"")
    );

    plan["tears"][1]["streamId"] = json!("  ");
    let error = serde_json::from_value::<StoredFlowPlan>(plan).unwrap_err();
    assert!(error.to_string().contains("blank stream identity"));
}

#[test]
fn unknown_capabilities_and_methods_are_opaque_readonly_and_never_written() {
    let text = json_project(fixture());
    for mode in 0..5 {
        let mut value: Value = serde_json::from_str(&text).unwrap();
        match mode {
            0 => {
                value["requiredCapabilities"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"id":"future.model","version":2}));
                value["simulation"] = json!({"opaque":[{"future":"payload"}]});
            }
            1 => value["simulation"]["steadyStatePlan"]["method"]["version"] = json!(2),
            2 => {
                value["simulation"]["steadyStatePlan"] = serde_json::to_value(recycle()).unwrap();
                value["simulation"]["steadyStatePlan"]["acceptanceContractVersion"] = json!(2);
            }
            4 => {
                value["requiredCapabilities"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"id":"future.display","version":1}));
                value["futureSection"] = json!({"opaque":["retain everything"]});
                value["presentation"] = json!({"futureDisplayField":true});
            }
            _ => {
                value["engineering"] = json!({"basisEntries":[],"sources":[],"tasks":[{"id":"future-task","kind":"future","method":{"id":"future.method","version":1},"arbitrary":["do not decode"]}]})
            }
        }
        let raw = value.to_string();
        let read = parse(&raw).unwrap();
        let ProjectV4Read::ReadOnly(project) = &read else {
            panic!("unknown capability must be readonly")
        };
        assert_eq!(project.original_json(), raw);
        assert!(!project.reasons().is_empty());
        assert!(to_pretty_json(&read).is_err());
    }
}
#[test]
fn known_envelopes_reject_unknown_fields_duplicate_keys_and_capability_lies() {
    let text = json_project(fixture());
    for mode in 0..10 {
        let mut value: Value = serde_json::from_str(&text).unwrap();
        match mode {
            0 => value["simulation"]["steadyStatePlan"]["unknown"] = json!(1),
            1 => value["simulation"]["steadyStatePlan"]["tears"] = json!([]),
            2 => value["simulation"] = Value::Null,
            3 => value["engineering"] = Value::Null,
            4 => value["requiredCapabilities"] = json!([]),
            5 => value["requiredCapabilities"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":FLOW_PLAN_CAPABILITY,"version":1})),
            6 => value["schemaVersion"] = json!(5),
            7 => {
                value["document"]["flowsheet"]["units"]
                    .as_object_mut()
                    .unwrap()
                    .values_mut()
                    .next()
                    .unwrap()["parameters"] = json!({"future_ratio":0.6})
            }
            9 => value["futureSection"] = json!({"unknown":true}),
            _ => value["simulation"]["steadyStatePlan"]["acceptanceContractVersion"] = Value::Null,
        }
        assert!(parse(&value.to_string()).is_err(), "case {mode}");
    }
    let duplicate = text.replacen(
        "\"schemaVersion\": 4",
        "\"schemaVersion\": 4, \"schemaVersion\": 4",
        1,
    );
    assert!(parse(&duplicate).is_err());
}
#[test]
fn legacy_writers_keep_splitter_guard_and_v4_does_not_accept_ratio_on_another_kind() {
    let mut project = fixture();
    let unit = project
        .document
        .flowsheet
        .units
        .values_mut()
        .next()
        .unwrap();
    unit.parameters.outlet_a_split_fraction = Some(0.6);
    assert!(to_pretty_json(&ProjectV4Read::Editable(Box::new(project.clone()))).is_err());
    let file = crate::StoredProjectFile {
        kind: STORED_PROJECT_FILE_KIND.into(),
        schema_version: 2,
        document: project.document,
        presentation: Default::default(),
    };
    assert!(project_file_to_pretty_json(&file).is_err());
    assert!(serde_json::to_string(&file).is_err());
    let mut project = fixture();
    project
        .document
        .flowsheet
        .streams
        .values_mut()
        .next()
        .unwrap()
        .phases
        .push(rf_model::PhaseState {
            label: rf_types::PhaseLabel::Overall,
            phase_fraction: 1.0,
            mole_fractions: Default::default(),
            molar_enthalpy_j_per_mol: Some(f64::NAN),
        });
    assert!(to_pretty_json(&ProjectV4Read::Editable(Box::new(project))).is_err());
}
struct Directory(std::path::PathBuf);
impl Directory {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "rf-project-v4-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn prepared_save_binds_target_and_preserves_old_bytes_on_cancel_or_change() {
    let dir = Directory::new();
    let path = dir.0.join("project.json");
    let legacy = include_str!("../../tests/fixtures/project-v2-engineering.json");
    fs::write(&path, legacy).unwrap();
    let project = ProjectV4Read::Editable(Box::new(fixture()));
    let prepared = prepare_write(&path, &project, FileOverwritePolicy::Allow).unwrap();
    assert!(prepared.requires_upgrade());
    assert!(write_prepared(&prepared, false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
    fs::write(&path, format!("{legacy}\n")).unwrap();
    assert_eq!(
        write_prepared(&prepared, true)
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("store.project.save_target_changed")
    );
    let fresh = prepare_write(&path, &project, FileOverwritePolicy::Allow).unwrap();
    write_prepared(&fresh, true).unwrap();
    assert_eq!(read(&path).unwrap(), project);
    assert!(prepare_write(&path, &project, FileOverwritePolicy::Forbid).is_err());
}
#[test]
fn unsupported_targets_and_new_target_races_are_protected() {
    let dir = Directory::new();
    let path = dir.0.join("project.json");
    let project = ProjectV4Read::Editable(Box::new(fixture()));
    let prepared = prepare_write(&path, &project, FileOverwritePolicy::Forbid).unwrap();
    fs::write(&path, "unrelated bytes").unwrap();
    assert_eq!(
        write_prepared(&prepared, true)
            .unwrap_err()
            .context()
            .diagnostic_code(),
        Some("store.project.save_target_changed")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "unrelated bytes");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let error = write_prepared(&prepared, true).unwrap_err();
    assert!(error.to_string().contains("inspect project save target"));
    assert!(error.context().diagnostic_code().is_none());
    fs::remove_dir(&path).unwrap();
    let mut value: Value = serde_json::from_str(&json_project(fixture())).unwrap();
    value["simulation"]["steadyStatePlan"]["method"]["version"] = json!(99);
    let raw = value.to_string();
    fs::write(&path, &raw).unwrap();
    assert!(prepare_write(&path, &project, FileOverwritePolicy::Allow).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
}

#[test]
fn v4_roundtrip_preserves_all_v3_rating_adoption_and_display_inputs() {
    for raw in [
        include_str!("../../tests/fixtures/project-v3-rating.json"),
        include_str!("../../tests/fixtures/project-v3-rating-adoption.json"),
    ] {
        let crate::project_v3::ProjectV3Read::Editable(old) =
            crate::project_v3::parse(raw).unwrap()
        else {
            panic!()
        };
        let project = ProjectV4Read::Editable(Box::new(StoredProjectV4 {
            document: old.document,
            display_units: old.display_units,
            engineering: old.engineering,
            steady_state_plan: recycle(),
            object_identities: None,
            variable_watch_list: None,
        }));
        let json = to_pretty_json(&project).unwrap();
        assert_eq!(parse(&json).unwrap(), project);
        let mut invalid: Value = serde_json::from_str(&json).unwrap();
        invalid["engineering"]["basisEntries"][0]["quantityId"] = json!("power");
        let error = parse(&invalid.to_string()).unwrap_err();
        assert!(
            error
                .message()
                .contains("quantityId: unknown quantity power"),
            "{error}"
        );
    }
}

mod equation_oriented;

mod mixed;
mod mixed_recycle;
mod mixed_serial_recycle;

#[test]
fn watch_list_roundtrips_opaque_references_and_protects_saved_targets() {
    let mut project = fixture();
    project.document.flowsheet.units.clear();
    project.document.flowsheet.streams.clear();
    project.object_identities = Some(FlowObjectIdentities::default());
    let entries = vec![
        "rfvar:2/unknown syntax".to_owned(),
        " unresolved text ".to_owned(),
    ];
    project.variable_watch_list = Some(entries.clone());
    let original = json_project(project.clone());
    assert_eq!(
        parse(&original).unwrap(),
        ProjectV4Read::Editable(Box::new(project.clone()))
    );

    let mut invalid: Value = serde_json::from_str(&original).unwrap();
    for bad in [
        Value::Null,
        json!([2]),
        json!([" "]),
        json!(["same", "same"]),
    ] {
        invalid["variableWatchList"] = bad;
        assert!(parse(&invalid.to_string()).is_err());
    }
    let mut invalid: Value = serde_json::from_str(&original).unwrap();
    invalid.as_object_mut().unwrap().remove("variableWatchList");
    assert!(parse(&invalid.to_string()).is_err());
    invalid["variableWatchList"] = json!(entries);
    invalid["requiredCapabilities"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(parse(&invalid.to_string()).is_err());
    let mut missing_identity = project.clone();
    missing_identity.object_identities = None;
    assert!(to_pretty_json(&ProjectV4Read::Editable(Box::new(missing_identity))).is_err());

    let dir = Directory::new();
    let target = dir.0.join("watched.json");
    fs::write(&target, &original).unwrap();
    project.variable_watch_list = None;
    assert!(
        prepare_write(
            &target,
            &ProjectV4Read::Editable(Box::new(project.clone())),
            FileOverwritePolicy::Allow
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), original);
    project.variable_watch_list = Some(vec![]);
    let current = ProjectV4Read::Editable(Box::new(project));
    let prepared = prepare_write(&target, &current, FileOverwritePolicy::Allow).unwrap();
    assert!(prepared.replaces_target_variable_watch_list());
    assert!(!prepared.requires_upgrade());
    write_prepared(&prepared, false).unwrap();
    assert_eq!(read(target).unwrap(), current);
}

#[test]
fn object_identities_roundtrip_and_protect_other_consumers_and_writers() {
    let mut project = fixture();
    project.object_identities = Some(FlowObjectIdentities {
        units: [(
            "unit".into(),
            "b91c614d-4a7a-4d0e-82ba-09c82da255ba".parse().unwrap(),
        )]
        .into(),
        streams: [(
            "stream".into(),
            "3a66ed8a-4f0b-4b12-90c7-8fb945d24602".parse().unwrap(),
        )]
        .into(),
    });
    let text = json_project(project.clone());
    assert_eq!(
        parse(&text).unwrap(),
        ProjectV4Read::Editable(Box::new(project))
    );
    let ProjectV4Read::ReadOnly(old) = parse_for_consumer(
        &text,
        FlowPlanSupport::Mixed,
        ObjectIdentitySupport::Unavailable,
    )
    .unwrap() else {
        panic!("old consumer must see a read-only project")
    };
    assert_eq!(old.original_json(), text);
    assert!(to_pretty_json(&ProjectV4Read::ReadOnly(old)).is_err());

    let directory = Directory::new();
    let path = directory.0.join("object-identities.rfproj.json");
    fs::write(&path, &text).unwrap();
    let without_ids = ProjectV4Read::Editable(Box::new(fixture()));
    assert!(prepare_write(&path, &without_ids, FileOverwritePolicy::Allow).is_err());
    let legacy = crate::parse_project_file_json(include_str!(
        "../../tests/fixtures/project-v2-engineering.json"
    ))
    .unwrap();
    assert!(crate::write_project_file(&path, &legacy).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    fs::remove_file(path).unwrap();

    let base: Value = serde_json::from_str(&text).unwrap();
    for edit in [
        "null",
        "missing",
        "undeclared",
        "orphan",
        "duplicate",
        "bad-uuid",
        "unknown-field",
    ] {
        let mut bad = base.clone();
        match edit {
            "null" => bad["objectIdentities"] = Value::Null,
            "missing" => {
                bad.as_object_mut().unwrap().remove("objectIdentities");
            }
            "undeclared" => {
                bad["requiredCapabilities"].as_array_mut().unwrap().pop();
            }
            "orphan" => bad["objectIdentities"]["units"][0]["objectId"] = json!("other"),
            "duplicate" => {
                bad["objectIdentities"]["streams"][0]["creationId"] =
                    base["objectIdentities"]["units"][0]["creationId"].clone()
            }
            "bad-uuid" => {
                bad["objectIdentities"]["units"][0]["creationId"] =
                    json!("B91C614D-4A7A-4D0E-82BA-09C82DA255BA")
            }
            "unknown-field" => bad["objectIdentities"]["units"][0]["extra"] = json!(true),
            _ => unreachable!(),
        }
        assert!(parse(&bad.to_string()).is_err(), "accepted {edit}");
    }
    let mut future = base;
    future["requiredCapabilities"][1]["version"] = json!(2);
    future["objectIdentities"] = json!({"opaque": true});
    assert!(matches!(
        parse(&future.to_string()).unwrap(),
        ProjectV4Read::ReadOnly(_)
    ));
}
