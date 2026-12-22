//! End-to-end headless CLI v17 integration tests for PR76 steady-state (acyclic and
//! single-tear recycle) v4 projects against local PR76 v2 property package files.
//!
//! All numeric values below are synthetic test fixtures (`StoredParameterBasisKind::SyntheticTest`).

use std::collections::BTreeMap;
use std::time::UNIX_EPOCH;

use rf_model::{
    Component, Flowsheet, MaterialStreamState, UnitNode, UnitOperationParameters, UnitPort,
};
use rf_store::project_v4::{
    self as store_v4, FlowPlanSupport, ProjectV4Read, StoredFlowPlan, StoredPortBinding,
    StoredPr76Acceleration, StoredPr76Plan, StoredPr76RecyclePlan, StoredPr76Tear,
    StoredPr76TearInitialization, StoredProjectV4,
};
use rf_store::{
    FileOverwritePolicy, StoredComponentIdealGasEnthalpy, StoredDocumentMetadata,
    StoredEnthalpyReferenceState, StoredGasConstantSpec, StoredIdealGasCpSegment,
    StoredParameterBasisKind, StoredParameterProvenance, StoredPr76BinaryInteraction,
    StoredPr76Component, StoredPr76PropertyPackagePayload, StoredProjectDocument,
    StoredPropertyPackageManifest, StoredPropertyPackageSource,
    pr76_property_package_payload_integrity, write_pr76_property_package_payload,
    write_property_package_manifest,
};
use rf_types::units::DisplayUnitSet;
use rf_types::{ComponentId, PortDirection, PortKind, StreamId, UnitId};

use super::*;

mod quaternary;

fn synthetic_provenance(source: &str) -> StoredParameterProvenance {
    StoredParameterProvenance::new(
        source,
        "synthetic-v2",
        StoredParameterBasisKind::SyntheticTest,
    )
}

fn synthetic_pr76_payload(include_cp: bool) -> StoredPr76PropertyPackagePayload {
    let gas_constant =
        StoredGasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r"));
    let mut comp_a = StoredPr76Component::new(
        "comp-a",
        "Synthetic Light",
        195.0,
        4_550_000.0,
        0.015,
        0.016,
        synthetic_provenance("synthetic-pure"),
    );
    let mut comp_b = StoredPr76Component::new(
        "comp-b",
        "Synthetic Heavy",
        380.0,
        4_200_000.0,
        0.160,
        0.044,
        synthetic_provenance("synthetic-pure"),
    );
    if include_cp {
        comp_a = comp_a.with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
            vec![StoredIdealGasCpSegment::polynomial(
                150.0,
                800.0,
                [28.0, 0.03, 0.0, 0.0, 0.0],
            )],
            StoredEnthalpyReferenceState::zero_at(300.0),
            synthetic_provenance("synthetic-cp-poly"),
        ));
        comp_b = comp_b.with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
            vec![StoredIdealGasCpSegment::nasa9_dimensionless(
                150.0,
                800.0,
                [1.0e4, -20.0, 5.2, 0.012, -1.5e-6, 0.0, 0.0],
            )],
            StoredEnthalpyReferenceState::zero_at(300.0),
            synthetic_provenance("synthetic-cp-nasa9"),
        ));
    }
    StoredPr76PropertyPackagePayload::new(
        "synthetic-pr76-cli-v17",
        "2026.12.1",
        gas_constant,
        vec![comp_a, comp_b],
        vec![StoredPr76BinaryInteraction::explicit_zero_assumption(
            "comp-a",
            "comp-b",
            "synthetic explicit zero baseline",
            "synthetic-v2",
        )],
    )
    .with_applicability_notices(vec![
        "Synthetic CLI v17 contract test fixture only.".to_string(),
    ])
}

fn write_pr76_package(
    root: &Path,
    prefix: &str,
    payload: &StoredPr76PropertyPackagePayload,
) -> (String, String, String) {
    let integrity = pr76_property_package_payload_integrity(payload).unwrap();
    let mut manifest = StoredPropertyPackageManifest::new(
        &payload.package_id,
        &payload.version,
        StoredPropertyPackageSource::LocalBundled,
        payload.component_ids(),
    );
    manifest.hash = integrity.hash.clone();
    manifest.size_bytes = integrity.size_bytes;

    let manifest_name = format!("{prefix}-manifest.json");
    let payload_name = format!("{prefix}-payload.json");
    write_property_package_manifest(root.join(&manifest_name), &manifest).unwrap();
    write_pr76_property_package_payload(root.join(&payload_name), payload).unwrap();
    (manifest_name, payload_name, integrity.hash)
}

fn port(name: &str, direction: PortDirection, stream: &str) -> UnitPort {
    UnitPort::new(
        name,
        direction,
        PortKind::Material,
        Some(StreamId::new(stream)),
    )
}

fn save_v4_pr76(root: &Path, filename: &str, project: StoredProjectV4) -> String {
    let path = root.join(filename);
    let editable = ProjectV4Read::Editable(Box::new(project));
    let prepared = store_v4::prepare_write_with_support(
        &path,
        &editable,
        FileOverwritePolicy::Forbid,
        FlowPlanSupport::Pr76,
    )
    .unwrap();
    store_v4::write_prepared(&prepared, false).unwrap();
    rf_store::sha256_hex(&fs::read(&path).unwrap())
}

fn acyclic_pr76_project() -> StoredProjectV4 {
    acyclic_with_feed(
        290.0,
        &[("comp-a", "Light", 0.45), ("comp-b", "Heavy", 0.55)],
    )
}

fn insert_feed(
    flowsheet: &mut Flowsheet,
    name: &str,
    temperature_k: f64,
    pressure_pa: f64,
    components: &[(&str, &str, f64)],
) {
    let mut composition = BTreeMap::new();
    for &(id, name, fraction) in components {
        flowsheet
            .insert_component(Component::new(ComponentId::new(id), name))
            .unwrap();
        composition.insert(ComponentId::new(id), fraction);
    }

    let feed = MaterialStreamState::from_tpzf(
        "s-feed",
        name,
        temperature_k,
        pressure_pa,
        10.0,
        composition,
    );
    flowsheet.insert_stream(feed).unwrap();
}

fn acyclic_with_feed(temperature_k: f64, components: &[(&str, &str, f64)]) -> StoredProjectV4 {
    let mut flowsheet = Flowsheet::new("PR76 Acyclic CLI");
    insert_feed(
        &mut flowsheet,
        "Feed",
        temperature_k,
        5_000_000.0,
        components,
    );
    for (id, name) in [
        ("s-heated", "Heated"),
        ("s-throttled", "Throttled"),
        ("s-vap", "Vapor"),
        ("s-liq", "Liquid"),
    ] {
        flowsheet
            .insert_stream(MaterialStreamState::new(id, name))
            .unwrap();
    }

    flowsheet
        .insert_unit(UnitNode::new(
            "u-feed",
            "Feed",
            "feed",
            vec![port("outlet", PortDirection::Outlet, "s-feed")],
        ))
        .unwrap();
    flowsheet
        .insert_unit(UnitNode::new(
            "u-heater",
            "Heater",
            "heater",
            vec![
                port("inlet", PortDirection::Inlet, "s-feed"),
                port("outlet", PortDirection::Outlet, "s-heated"),
            ],
        ))
        .unwrap();
    let mut valve = UnitNode::new(
        "u-valve",
        "JT Valve",
        "valve",
        vec![
            port("inlet", PortDirection::Inlet, "s-heated"),
            port("outlet", PortDirection::Outlet, "s-throttled"),
        ],
    );
    valve.parameters = UnitOperationParameters {
        outlet_pressure_pa: Some(2_000_000.0),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(valve).unwrap();
    let mut flash = UnitNode::new(
        "u-flash",
        "Adiabatic Flash",
        "flash_drum",
        vec![
            port("inlet", PortDirection::Inlet, "s-throttled"),
            port("vapor", PortDirection::Outlet, "s-vap"),
            port("liquid", PortDirection::Outlet, "s-liq"),
        ],
    );
    flash.parameters = UnitOperationParameters {
        outlet_pressure_pa: Some(2_000_000.0),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(flash).unwrap();

    StoredProjectV4 {
        document: StoredProjectDocument {
            metadata: StoredDocumentMetadata::new("doc-pr76-acyclic", "PR76 Acyclic", UNIX_EPOCH),
            revision: 1,
            flowsheet,
        },
        display_units: DisplayUnitSet::si(),
        engineering: None,
        steady_state_plan: StoredFlowPlan::Pr76(StoredPr76Plan {
            heat_duties_w: BTreeMap::from([(UnitId::new("u-heater"), 35_000.0)]),
        }),
        object_identities: None,
        variable_watch_list: None,
    }
}

fn recycle_pr76_project() -> StoredProjectV4 {
    recycle_with_feed(
        330.0,
        &[("comp-a", "Light", 0.50), ("comp-b", "Heavy", 0.50)],
    )
}

fn recycle_with_feed(temperature_k: f64, components: &[(&str, &str, f64)]) -> StoredProjectV4 {
    let mut flowsheet = Flowsheet::new("PR76 Recycle CLI");
    insert_feed(
        &mut flowsheet,
        "Fresh Feed",
        temperature_k,
        3_500_000.0,
        components,
    );
    for (id, name) in [
        ("s-mix", "Mixed"),
        ("s-cooled", "Cooled"),
        ("s-vap", "Flash Vapor"),
        ("s-liq", "Flash Liquid"),
        ("s-rec", "Vapor Recycle"),
        ("s-purge", "Vapor Purge"),
        ("s-prod", "Throttled Liquid"),
    ] {
        flowsheet
            .insert_stream(MaterialStreamState::new(id, name))
            .unwrap();
    }

    flowsheet
        .insert_unit(UnitNode::new(
            "u-feed",
            "Feed",
            "feed",
            vec![port("outlet", PortDirection::Outlet, "s-feed")],
        ))
        .unwrap();
    flowsheet
        .insert_unit(UnitNode::new(
            "u-mix",
            "Mixer",
            "mixer",
            vec![
                port("inlet_a", PortDirection::Inlet, "s-feed"),
                port("inlet_b", PortDirection::Inlet, "s-rec"),
                port("outlet", PortDirection::Outlet, "s-mix"),
            ],
        ))
        .unwrap();
    flowsheet
        .insert_unit(UnitNode::new(
            "u-cooler",
            "Cooler",
            "cooler",
            vec![
                port("inlet", PortDirection::Inlet, "s-mix"),
                port("outlet", PortDirection::Outlet, "s-cooled"),
            ],
        ))
        .unwrap();
    let mut flash = UnitNode::new(
        "u-flash",
        "Flash",
        "flash_drum",
        vec![
            port("inlet", PortDirection::Inlet, "s-cooled"),
            port("vapor", PortDirection::Outlet, "s-vap"),
            port("liquid", PortDirection::Outlet, "s-liq"),
        ],
    );
    flash.parameters = UnitOperationParameters {
        outlet_pressure_pa: Some(3_500_000.0),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(flash).unwrap();
    let mut splitter = UnitNode::new(
        "u-split",
        "Recycle Splitter",
        "splitter",
        vec![
            port("inlet", PortDirection::Inlet, "s-vap"),
            port("outlet_a", PortDirection::Outlet, "s-rec"),
            port("outlet_b", PortDirection::Outlet, "s-purge"),
        ],
    );
    splitter.parameters = UnitOperationParameters {
        outlet_a_split_fraction: Some(0.60),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(splitter).unwrap();
    let mut valve = UnitNode::new(
        "u-valve",
        "Downstream Valve",
        "valve",
        vec![
            port("inlet", PortDirection::Inlet, "s-liq"),
            port("outlet", PortDirection::Outlet, "s-prod"),
        ],
    );
    valve.parameters = UnitOperationParameters {
        outlet_pressure_pa: Some(1_500_000.0),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(valve).unwrap();

    StoredProjectV4 {
        document: StoredProjectDocument {
            metadata: StoredDocumentMetadata::new("doc-pr76-recycle", "PR76 Recycle", UNIX_EPOCH),
            revision: 1,
            flowsheet,
        },
        display_units: DisplayUnitSet::si(),
        engineering: None,
        steady_state_plan: StoredFlowPlan::Pr76Recycle(Box::new(StoredPr76RecyclePlan {
            pr76: StoredPr76Plan {
                heat_duties_w: BTreeMap::from([(UnitId::new("u-cooler"), -20_000.0)]),
            },
            tear: StoredPr76Tear {
                stream_id: StreamId::new("s-rec"),
                source: StoredPortBinding {
                    unit_id: UnitId::new("u-split"),
                    port: "outlet_a".into(),
                },
                sink: StoredPortBinding {
                    unit_id: UnitId::new("u-mix"),
                    port: "inlet_b".into(),
                },
                initialization: StoredPr76TearInitialization::ZeroFlowsAndEnthalpy,
            },
            acceleration: StoredPr76Acceleration::default(),
            max_iteration_evaluations: 100,
        })),
        object_identities: None,
        variable_watch_list: None,
    }
}

#[test]
fn cli_v17_queries_and_executes_acyclic_pr76_project_read_only_and_v16_sees_read_only() {
    let f = Fixture::empty();
    let project_sha = save_v4_pr76(&f.root, "acyclic.rfproj.json", acyclic_pr76_project());
    let (manifest_name, payload_name, expected_fingerprint) =
        write_pr76_package(&f.root, "full", &synthetic_pr76_payload(true));

    // 1. CLI v17 query inspects plan + property package without disk writes.
    let query_path = f.root.join("query-v17.json");
    fs::write(
        &query_path,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "acyclic.rfproj.json",
            "property_package_manifest": manifest_name,
            "property_package_payload": payload_name,
            "queries": [
                {"id": "q-plan", "query": {"kind": "plan"}},
                {"id": "q-pkg", "query": {"kind": "property_package"}},
                {"id": "q-res", "query": {"kind": "results", "scope": "flow"}}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let before = inventory(&f.root);
    let (code, reply) = f.command("query", &query_path);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(inventory(&f.root), before);
    assert_eq!(reply["schema_version"], 17);
    assert_eq!(reply["project"]["read_only"], false);
    assert_eq!(
        reply["queries"][0]["value"]["method"]["id"],
        "radishflow.acyclic-pr76"
    );
    assert_eq!(
        reply["queries"][1]["value"]["provenance"]["payload_fingerprint"],
        expected_fingerprint
    );
    assert_eq!(
        reply["queries"][1]["value"]["implemented_capabilities"],
        json!([
            "pr76_eos",
            "composition_dependent_tp_flash",
            "pr76_saturation",
            "pr76_enthalpy_and_ph"
        ])
    );
    assert_eq!(reply["queries"][2]["value"]["status"], "not_run");

    // 2. CLI v17 execute solves acyclic PR76 flowsheet with energy closure and zero disk writes.
    let exec_path = f.root.join("exec-v17.json");
    fs::write(
        &exec_path,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "acyclic.rfproj.json",
            "expected_project": {
                "document_id": "doc-pr76-acyclic",
                "file_sha256": project_sha
            },
            "property_package_manifest": manifest_name,
            "property_package_payload": payload_name,
            "steps": [{"id": "s-run", "action": {"kind": "run_pr76_flow"}}],
            "queries": [{"id": "q-flow", "query": {"kind": "results", "scope": "flow"}}]
        }))
        .unwrap(),
    )
    .unwrap();
    let before_exec = inventory(&f.root);
    let (code, reply) = f.command("execute", &exec_path);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(inventory(&f.root), before_exec);

    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    assert_eq!(flow["method"], "radishflow.acyclic-pr76/1");
    assert_eq!(
        flow["property_package"]["payload_fingerprint"],
        expected_fingerprint
    );
    let t_heated = flow["streams"]["s-heated"]["temperature_k"]
        .as_f64()
        .unwrap();
    let t_throttled = flow["streams"]["s-throttled"]["temperature_k"]
        .as_f64()
        .unwrap();
    assert!(
        t_throttled < t_heated,
        "expected Joule-Thomson cooling across valve: {t_heated} K -> {t_throttled} K"
    );
    let f_vap = flow["streams"]["s-vap"]["total_molar_flow_mol_s"]
        .as_f64()
        .unwrap();
    let f_liq = flow["streams"]["s-liq"]["total_molar_flow_mol_s"]
        .as_f64()
        .unwrap();
    assert!(((f_vap + f_liq) - 10.0).abs() < 1e-9);
    for step in flow["steps"].as_array().unwrap() {
        if step["unit_kind"] == "feed" {
            assert!(step["energy_balance"].is_null());
        } else {
            let residual = step["energy_balance"]["residual_w"].as_f64().unwrap();
            assert!(residual.abs() <= 1e-6, "unit residual too large: {step}");
        }
    }

    // 3. Older CLI v16 opens the PR76 v4 project strictly as read_only (unsupported_capability).
    let v16_query_path = f.root.join("query-v16.json");
    fs::write(
        &v16_query_path,
        serde_json::to_vec(&json!({
            "schema_version": 16,
            "project": "acyclic.rfproj.json",
            "queries": []
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, v16_reply) = f.command("query", &v16_query_path);
    assert_eq!(code, 0, "{v16_reply}");
    assert_eq!(v16_reply["project"]["read_only"], true);
    assert_eq!(
        v16_reply["project"]["read_only_reason"],
        "unsupported_capability"
    );
}

#[test]
fn cli_v17_execute_requires_the_queried_document_and_file_bytes() {
    const ACYCLIC: &str = "acyclic.rfproj.json";
    const RECYCLE: &str = "recycle.rfproj.json";
    let f = Fixture::empty();
    save_v4_pr76(&f.root, ACYCLIC, acyclic_pr76_project());
    save_v4_pr76(&f.root, RECYCLE, recycle_pr76_project());
    let (manifest, payload, _) = write_pr76_package(&f.root, "full", &synthetic_pr76_payload(true));

    // Fixture::v3 compares all directory entries and file bytes around each CLI process.
    let query_and_run = |project: &str| {
        let mut request = json!({
            "schema_version": 17,
            "project": project,
            "property_package_manifest": manifest,
            "property_package_payload": payload,
            "queries": [{"id": "q-flow", "query": {"kind": "results", "scope": "flow"}}]
        });
        let (code, query) = f.v3("query", &request);
        assert_eq!(code, 0, "{query}");
        assert_eq!(query["project"]["read_only"], false);
        assert_eq!(query["project"]["flow_revision"], 1);
        assert_eq!(
            query["project"]["file_sha256"],
            rf_store::sha256_hex(&fs::read(f.root.join(project)).unwrap())
        );
        assert_eq!(query["queries"][0]["value"]["status"], "not_run");
        request["expected_project"] = json!({
            "document_id": query["project"]["document_id"],
            "file_sha256": query["project"]["file_sha256"]
        });
        request["steps"] = json!([{"id": "s-run", "action": {"kind": "run_pr76_flow"}}]);
        let (code, reply) = f.v3("execute", &request);
        assert_eq!(code, 0, "{reply}");
        assert_eq!(reply["project"], query["project"]);
        assert_eq!(reply["steps"][0]["result"]["status"], "converged");
        assert_eq!(reply["queries"][0]["value"], reply["steps"][0]["result"]);
        request
    };
    let original = query_and_run(ACYCLIC);
    let reject = |request: &Value, error: &str, current_id: &str| {
        let (code, reply) = f.v3("execute", request);
        assert_eq!(code, 2, "{reply}");
        assert_eq!(reply["error"]["stage"], "project");
        assert_eq!(reply["error"]["code"], error);
        assert_eq!(reply["project"]["document_id"], current_id);
        assert_eq!(reply["project"]["flow_revision"], 1);
        let path = f.root.join(request["project"].as_str().unwrap());
        let current_sha = rf_store::sha256_hex(&fs::read(path).unwrap());
        assert_ne!(request["expected_project"]["file_sha256"], current_sha);
        assert_eq!(reply["project"]["file_sha256"], current_sha);
        assert_eq!(reply["steps"], json!([]));
        assert_eq!(reply["queries"], json!([]));
    };

    // Both identity and bytes differ. The document mismatch takes precedence.
    let mut redirected = original.clone();
    redirected["project"] = json!(RECYCLE);
    reject(&redirected, "different_document", "doc-pr76-recycle");
    query_and_run(RECYCLE);

    // Changing only the title preserves both the document ID and flow revision.
    let mut renamed = acyclic_pr76_project();
    renamed.document.metadata.title.push_str(" (renamed)");
    let bytes = store_v4::to_pretty_json_with_support(
        &ProjectV4Read::Editable(Box::new(renamed)),
        FlowPlanSupport::Pr76,
    )
    .unwrap();
    fs::write(f.root.join(ACYCLIC), bytes).unwrap();
    reject(&original, "project_conflict", "doc-pr76-acyclic");
    query_and_run(ACYCLIC);
}

#[test]
fn cli_v17_executes_pr76_single_tear_recycle_and_rejects_tp_only_or_tampered_packages() {
    let f = Fixture::empty();
    let project_sha = save_v4_pr76(&f.root, "recycle.rfproj.json", recycle_pr76_project());
    let (full_manifest, full_payload, _) =
        write_pr76_package(&f.root, "full", &synthetic_pr76_payload(true));
    let (tp_manifest, tp_payload, _) =
        write_pr76_package(&f.root, "tp-only", &synthetic_pr76_payload(false));

    // 1. PR76 single-tear recycle executes end-to-end with global mass/energy closure.
    let exec_path = f.root.join("exec-recycle.json");
    fs::write(
        &exec_path,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "recycle.rfproj.json",
            "expected_project": {
                "document_id": "doc-pr76-recycle",
                "file_sha256": project_sha
            },
            "property_package_manifest": full_manifest,
            "property_package_payload": full_payload,
            "steps": [{"id": "s-rec", "action": {"kind": "run_pr76_flow"}}],
            "queries": [{"id": "q-rec", "query": {"kind": "results", "scope": "flow"}}]
        }))
        .unwrap(),
    )
    .unwrap();
    let before = inventory(&f.root);
    let (code, reply) = f.command("execute", &exec_path);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(inventory(&f.root), before);

    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    assert_eq!(flow["method"], "radishflow.pr76-single-tear-recycle/1");
    assert_eq!(flow["recycle"]["tear_stream_id"], "s-rec");
    assert!(
        flow["recycle"]["overall_energy_balance"]["residual_w"]
            .as_f64()
            .unwrap()
            .abs()
            <= 1e-6
    );
    assert!(
        flow["recycle"]["verification"]["max_component_residual_mol_s"]
            .as_f64()
            .unwrap()
            <= 1e-10
    );

    // 2. TP-only PR76 package (no ideal-gas Cp) fails cleanly without fabricating Cp.
    let tp_exec_path = f.root.join("exec-tp-only.json");
    fs::write(
        &tp_exec_path,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "recycle.rfproj.json",
            "expected_project": {
                "document_id": "doc-pr76-recycle",
                "file_sha256": project_sha
            },
            "property_package_manifest": tp_manifest,
            "property_package_payload": tp_payload,
            "steps": [{"id": "s-tp", "action": {"kind": "run_pr76_flow"}}],
            "queries": [{"id": "q-tp", "query": {"kind": "results", "scope": "flow"}}]
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, reply) = f.command("execute", &tp_exec_path);
    assert_eq!(code, 4, "{reply}");
    assert_eq!(reply["error"]["code"], "run_start_failed");
    assert_eq!(
        reply["error"]["details"]["diagnostic"]["code"],
        "property_package.pr76.missing_enthalpy_model"
    );

    // 3. Tampered payload file is rejected with integrity_mismatch.
    let tampered_text = fs::read_to_string(f.root.join(&full_payload))
        .unwrap()
        .replacen("0.015", "0.016", 1);
    fs::write(f.root.join("tampered-payload.json"), tampered_text).unwrap();
    let tamper_exec = f.root.join("exec-tampered.json");
    fs::write(
        &tamper_exec,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "recycle.rfproj.json",
            "expected_project": {
                "document_id": "doc-pr76-recycle",
                "file_sha256": project_sha
            },
            "property_package_manifest": full_manifest,
            "property_package_payload": "tampered-payload.json",
            "steps": [{"id": "s-bad", "action": {"kind": "run_pr76_flow"}}],
            "queries": []
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, reply) = f.command("execute", &tamper_exec);
    assert_eq!(code, 4, "{reply}");
    assert_eq!(reply["error"]["code"], "run_start_failed");
    assert_eq!(
        reply["error"]["details"]["failure_kind"],
        "integrity_mismatch"
    );

    // 4. Stale expected_project sha256 is rejected with project_conflict.
    let conflict_exec = f.root.join("exec-conflict.json");
    fs::write(
        &conflict_exec,
        serde_json::to_vec(&json!({
            "schema_version": 17,
            "project": "recycle.rfproj.json",
            "expected_project": {
                "document_id": "doc-pr76-recycle",
                "file_sha256": "0".repeat(64)
            },
            "property_package_manifest": full_manifest,
            "property_package_payload": full_payload,
            "steps": [{"id": "s-c", "action": {"kind": "run_pr76_flow"}}],
            "queries": []
        }))
        .unwrap(),
    )
    .unwrap();
    let (code, reply) = f.command("execute", &conflict_exec);
    assert_eq!(code, 2, "{reply}");
    assert_eq!(reply["error"]["code"], "project_conflict");
}
