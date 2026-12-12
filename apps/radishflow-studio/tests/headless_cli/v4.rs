//! Real executable checks: no GUI/display and every byte/directory entry retained.
use super::*;
const RECYCLE: &[u8] = include_bytes!(
    "../../../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
);
fn request(f: &Fixture) -> Value {
    fs::write(f.root.join("recycle.json"), RECYCLE).unwrap();
    fs::write(
        f.root.join("recycle.json.rfstudio-layout.json"),
        b"opaque sidecar sentinel",
    )
    .unwrap();
    json!({"schema_version":4,"project":"recycle.json","expected_project":{"document_id":"example-qs1-fixed-tp-recycle","file_sha256":rf_store::sha256_hex(RECYCLE)},"flow_resources":{"cache_root":"cache","auth_cache_index":"index.json","package":{"kind":"preferred"}},"steps":[{"id":"solve","action":{"kind":"run_flow","expected_revision":0,"expected_plan_revision":0}}],"queries":[{"id":"plan","query":{"kind":"results","scope":"flow_plan"}},{"id":"result","query":{"kind":"results","scope":"flow"}}]})
}

fn execute_project(f: &Fixture, request: &mut Value, project: &Value) -> (i32, Value) {
    let bytes = serde_json::to_vec(project).unwrap();
    fs::write(f.root.join("recycle.json"), &bytes).unwrap();
    request["expected_project"]["file_sha256"] = json!(rf_store::sha256_hex(&bytes));
    f.v3("execute", request)
}

#[test]
fn v4_executable_returns_verified_recycle_and_preserves_all_disk_bytes() {
    let f = Fixture::new();
    let mut request = request(&f);
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["schema_version"], 4);
    assert_eq!(
        response["project"]["in_memory_required_project_schema_version"],
        4
    );
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "current");
    assert_eq!(result["execution_kind"], "partitioned_sm");
    assert_eq!(result["costs"]["local_unit_calls"], 102);
    assert_eq!(result["costs"]["verification_evaluations"], 1);
    assert_eq!(result["origin"]["execution"]["step"], "solve");
    let executed = result["origin"]["execution"].clone();
    assert_eq!(
        executed["solver_implementation"],
        concat!(
            "rf-solver::PartitionedSequentialSolver@",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert_eq!(executed["plan"]["method"], "radishflow.partitioned-sm/1");
    assert_eq!(result["blocks"][3]["recycle"]["iteration_evaluations"], 48);
    request["steps"].as_array_mut().unwrap().push(json!({"id":"plan","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.acyclic-sm/1"}}}));
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["queries"][1]["value"]["status"], "stale");
    assert!(response["queries"][1]["value"].get("fields").is_none());
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["document"]["flowsheet"]["units"]["splitter-1"]["parameters"]["outlet_a_split_fraction"] =
        json!(0.99);
    request["steps"].as_array_mut().unwrap().truncate(1);
    let (code, response) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 4, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(
        result["diagnostic_evidence"]["failure_kind"],
        "iteration_limit"
    );
    assert_eq!(
        result["diagnostic_evidence"]["costs"]["iteration_evaluations"],
        500
    );
    assert_eq!(result["origin"]["execution"], executed);
    assert!(result.get("fields").is_none());
}

#[test]
fn v4_high_recycle_verifies_a_candidate_on_the_last_budgeted_iteration() {
    let f = Fixture::new();
    let mut request = request(&f);
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["document"]["flowsheet"]["units"]["splitter-1"]["parameters"]["outlet_a_split_fraction"] =
        json!(0.95);
    project["simulation"]["steadyStatePlan"]["maxIterationEvaluations"] = json!(468);
    let (code, failed) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 4, "{failed}");
    let result = &failed["queries"][1]["value"];
    assert_eq!(result["status"], "failed");
    for key in ["fields", "streams", "blocks"] {
        assert!(result.get(key).is_none());
    }
    let evidence = &result["diagnostic_evidence"];
    assert_eq!(evidence["failure_kind"], "iteration_limit");
    assert_eq!(evidence["costs"]["iteration_evaluations"], 468);
    assert_eq!(evidence["costs"]["verification_evaluations"], 0);
    assert_eq!(evidence["costs"]["local_unit_calls"], 939);
    assert!(evidence["costs"]["calls_by_unit"].get("heater-1").is_none());
    let prefix = evidence["active_recycle"]["residual_trace"]
        .as_array()
        .unwrap();

    project["simulation"]["steadyStatePlan"]["maxIterationEvaluations"] = json!(469);
    let (code, accepted) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 0, "{accepted}");
    let result = &accepted["queries"][1]["value"];
    assert_eq!(result["status"], "current");
    assert_eq!(result["costs"]["iteration_evaluations"], 469);
    assert_eq!(result["costs"]["verification_evaluations"], 1);
    assert_eq!(result["costs"]["local_unit_calls"], 944);
    assert_eq!(result["costs"]["calls_by_unit"]["heater-1"], 1);
    let trace = result["blocks"][3]["recycle"]["residual_trace"]
        .as_array()
        .unwrap();
    assert_eq!(trace.len(), 470);
    assert_eq!(prefix, &trace[..468]);
    assert_eq!(trace[468]["phase"], "iteration");
    assert_eq!(trace[468]["evaluation"], 469);
    assert_eq!(trace[469]["phase"], "verification");
    assert_eq!(trace[469]["evaluation"], 1);
}

#[test]
fn v4_partitioned_run_distinguishes_an_idle_feed_from_no_fresh_supply() {
    let f = Fixture::new();
    let mut request = request(&f);
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["document"]["flowsheet"]["streams"]["s-fa"]["total_molar_flow_mol_s"] = json!(0.0);
    let (code, response) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 0, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "current");
    let recycle = &result["blocks"][3]["recycle"];
    assert_eq!(
        recycle["component_scales_mol_s"],
        json!({"methane": 3.0, "ethane": 3.0})
    );
    assert!(
        (recycle["returned"]["total_molar_flow_mol_s"]
            .as_f64()
            .unwrap()
            - 4.5)
            .abs()
            < 1e-9
    );

    project["document"]["flowsheet"]["streams"]["s-fb"]["total_molar_flow_mol_s"] = json!(0.0);
    let (code, response) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 4, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "failed");
    assert_eq!(
        result["diagnostic_evidence"]["failure_kind"],
        "initialization"
    );
    assert_eq!(
        result["diagnostic_evidence"]["costs"]["local_unit_calls"],
        0
    );
    assert!(result.get("fields").is_none());
}

#[test]
fn v4_package_recovery_preserves_the_frozen_plan_and_only_reports_actual_execution() {
    let f = Fixture::new();
    let request = request(&f);
    let index_path = f.root.join("index.json");
    let original = fs::read(&index_path).unwrap();
    let mut cache = rf_store::read_auth_cache_index(&index_path).unwrap();
    let mut inconsistent = cache.clone();
    inconsistent.property_packages[0].size_bytes += 1;
    write_auth_cache_index(&index_path, &inconsistent).unwrap();
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 4, "{response}");
    assert_eq!(response["steps"][0]["outcome"], "start_failed");
    assert_eq!(
        response["error"]["details"]["reason"],
        "local_cache_unavailable"
    );
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["origin"].get("execution"), Some(&Value::Null));

    cache.property_packages[0].downloaded_at = UNIX_EPOCH;
    cache.property_packages[0].expires_at = Some(UNIX_EPOCH);
    write_auth_cache_index(&index_path, &cache).unwrap();
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 4, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "failed");
    let plan = result["origin"]["execution"]["plan"].clone();
    assert_eq!(plan["method"], "radishflow.partitioned-sm/1");
    assert_eq!(
        result["origin"]["execution"]["solver_implementation"],
        "not-invoked"
    );
    assert!(result["origin"]["execution"]["package"].is_null());
    assert!(result.get("diagnostic_evidence").is_none());
    assert!(result.get("fields").is_none());

    fs::write(index_path, original).unwrap();
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(result["status"], "current");
    let execution = &result["origin"]["execution"];
    assert_eq!(execution["plan"], plan);
    assert_eq!(
        execution["package"]["id"],
        test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID
    );
    assert_eq!(
        execution["solver_implementation"],
        concat!(
            "rf-solver::PartitionedSequentialSolver@",
            env!("CARGO_PKG_VERSION")
        )
    );
}
#[test]
fn v4_and_historical_protocols_reject_before_resources_and_unknown_v4_stays_readonly() {
    let f = Fixture::new();
    let mut request = request(&f);
    request["steps"][0]["action"]["expected_plan_revision"] = json!(1);
    request["flow_resources"]["auth_cache_index"] = json!("does-not-exist");
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 2, "{response}");
    assert_eq!(response["error"]["code"], "record_conflict");
    assert_eq!(response["error"]["details"]["owner"], "plan");
    request["schema_version"] = json!(3);
    request["steps"][0]["action"]
        .as_object_mut()
        .unwrap()
        .remove("expected_plan_revision");
    request["queries"] = json!([]);
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 2, "{response}");
    assert_eq!(response["error"]["code"], "unsupported_capability");
    assert!(response["steps"].as_array().unwrap().is_empty());
    let (code, _) = f.command("inspect", &f.root.join("recycle.json"));
    assert_eq!(code, 2);
    for text in [
        r#"{"schema_version":4,"project":"missing","queries":[{"id":"q","query":{"kind":"results","scope":"flow_plan","unknown":1}}]}"#,
        r#"{"schema_version":4,"project":"missing","queries":[],"queries":[]}"#,
        r#"{"schema_version":3,"project":"missing","queries":[{"id":"q","query":{"kind":"results","scope":"flow_plan"}}]}"#,
    ] {
        let (code, response) = f.v3_bytes("query", text.as_bytes());
        assert_eq!(code, 2, "{response}");
        assert_eq!(response["error"]["code"], "invalid_request");
        assert!(response["project"].is_null());
    }
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["requiredCapabilities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"unknown-capability","version":1}));
    fs::write(
        f.root.join("recycle.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    let (code,response)=f.v3("query",&json!({"schema_version":4,"project":"recycle.json","queries":[{"id":"p","query":{"kind":"results","scope":"flow_plan"}}]}));
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["project"]["read_only"], true);
    assert!(
        response["queries"][0]["value"]
            .get("configuration")
            .is_none()
    );
}
