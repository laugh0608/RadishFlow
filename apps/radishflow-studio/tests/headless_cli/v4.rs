//! Real executable checks: no GUI/display and every byte/directory entry retained.
use super::*;

#[path = "v4/recycle_supply.rs"]
mod recycle_supply;

const RECYCLE: &[u8] = include_bytes!(
    "../../../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
);
const SERIAL_RECYCLE: &[u8] =
    include_bytes!("../../../../examples/flowsheets/fixed-tp-q7-serial-recycle.rfproj.json");

fn request(f: &Fixture) -> Value {
    let mut request: Value = serde_json::from_str(include_str!(
        "../../../../examples/automation/run-recycle-v4.request.template.json"
    ))
    .unwrap();
    assert_eq!(
        request["expected_project"]["file_sha256"],
        rf_store::sha256_hex(RECYCLE)
    );
    fs::write(f.root.join("recycle.json"), RECYCLE).unwrap();
    fs::write(
        f.root.join("recycle.json.rfstudio-layout.json"),
        b"opaque sidecar sentinel",
    )
    .unwrap();
    request["project"] = json!("recycle.json");
    request["flow_resources"]["cache_root"] = json!("cache");
    request["flow_resources"]["auth_cache_index"] = json!("index.json");
    request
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
    assert_eq!(response["steps"][0]["plan_revision"], 0);
    assert_eq!(response["steps"][0]["result"], *result);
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
    assert_plan_only_recycle(&f, request.clone(), code, response);
    request["steps"].as_array_mut().unwrap().push(json!({"id":"plan","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.acyclic-sm/1"}}}));
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    let original = &response["steps"][0]["result"];
    assert_eq!(original["status"], "current");
    assert_eq!(original["execution_kind"], "partitioned_sm");
    assert_eq!(original["origin"]["execution"], executed);
    assert_eq!(response["queries"][1]["value"]["status"], "stale");
    assert!(response["queries"][1]["value"].get("fields").is_none());
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["document"]["flowsheet"]["units"]["splitter-1"]["parameters"]["outlet_a_split_fraction"] =
        json!(0.99);
    request["steps"].as_array_mut().unwrap().truncate(1);
    let (code, response) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 4, "{response}");
    let result = &response["queries"][1]["value"];
    assert_eq!(response["steps"][0]["result"], *result);
    assert_eq!(response["steps"][0]["diagnostic"], result["diagnostic"]);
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
    assert_plan_only_recycle(&f, request, code, response);
}

fn assert_plan_only_recycle(f: &Fixture, mut request: Value, code: i32, mut expected: Value) {
    assert_eq!(request["queries"][0]["query"]["scope"], "flow_plan");
    request["queries"].as_array_mut().unwrap().truncate(1);
    expected["queries"].as_array_mut().unwrap().truncate(1);
    let (actual_code, mut actual) = f.v3("execute", &request);
    assert_eq!(actual_code, code);

    for response in [&mut expected, &mut actual] {
        for step in response["steps"].as_array_mut().unwrap() {
            clear_recycle_durations(&mut step["result"]);
        }
    }
    assert_eq!(actual, expected);
}

// Only the measured durations may differ between independent processes.
fn clear_recycle_durations(result: &mut Value) {
    let costs = if result["status"] == "failed" {
        &mut result["diagnostic_evidence"]["costs"]
    } else {
        &mut result["costs"]
    };
    for key in [
        "assembly_elapsed_s",
        "initialization_elapsed_s",
        "elapsed_s",
    ] {
        let seconds = costs[key].take().as_f64().unwrap();
        assert!(seconds.is_finite() && seconds >= 0.0, "{key}");
    }
}

#[test]
fn v4_recycle_receipts_keep_each_same_revision_run_without_a_flow_query() {
    let f = Fixture::new();
    let mut request = request(&f);
    for id in ["second", "third", "fourth"] {
        let mut run = request["steps"][0].clone();
        run["id"] = json!(id);
        request["steps"].as_array_mut().unwrap().push(run);
    }
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", response["error"]);
    let steps = response["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    for (index, step) in steps.iter().enumerate() {
        let result = &step["result"];
        assert_eq!(step["terminal"], "succeeded");
        assert_eq!(result["origin"]["revision"], 0);
        assert_eq!(
            result["origin"]["execution"]["step"],
            request["steps"][index]["id"]
        );
        assert_eq!(
            result["fields"][0]["variable"]["source"]["sequence"],
            index + 1
        );
        assert_eq!(result["costs"]["local_unit_calls"], 102);
    }
    assert_eq!(response["queries"][1]["value"], steps[3]["result"]);
    assert_plan_only_recycle(&f, request, code, response);
}

#[test]
fn v4_repeated_queries_follow_the_current_execution_and_keep_the_first_error() {
    let (f, mut request) = flow_example();
    request["schema_version"] = json!(4);
    let solve = find_step(&mut request, "solve");
    solve["action"]["expected_plan_revision"] = json!(0);
    let mut again = solve.clone();
    again["id"] = json!("again");
    request["steps"].as_array_mut().unwrap().push(again.clone());
    request["queries"].as_array_mut().unwrap().extend([
        json!({"id":"invalid","query":{"kind":"results","scope":"project"}}),
        json!({"id":"plan","query":{"kind":"results","scope":"flow_plan"}}),
        json!({"id":"missing","query":{"kind":"record","target":{"stream":{"id":"absent"}}}}),
        json!({"id":"last","query":{"kind":"results","scope":"flow"}}),
    ]);
    let (code, mut response) = f.v3("execute", &request);
    assert_eq!(code, 2);
    let first = find_step(&mut response, "solve")["result"].clone();
    let latest = find_step(&mut response, "again")["result"].clone();
    assert_eq!(first["origin"]["revision"], latest["origin"]["revision"]);
    assert_eq!(first["origin"]["execution"]["step"], "solve");
    assert_eq!(latest["origin"]["execution"]["step"], "again");
    assert_eq!(latest["execution_kind"], "acyclic_sm");
    let replies = response["queries"].as_array().unwrap();
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[0], json!({"id":"flow_results","value":latest}));
    assert_eq!(replies[1]["id"], "heated_stream");
    assert!(replies[1]["value"].is_array());
    assert_eq!(replies[2]["error"]["query_id"], "invalid");
    assert_eq!(response["error"], replies[2]["error"]);
    assert_eq!(replies[3]["value"]["plan_revision"], 0);
    assert_eq!(replies[4]["error"]["code"], "object_missing");
    assert_eq!(replies[5], json!({"id":"last","value":latest}));

    // A rejected step did not start a new execution. Its error precedes query errors.
    again["id"] = json!("conflict");
    again["action"]["expected_plan_revision"] = json!(1);
    request["steps"].as_array_mut().unwrap().push(again);
    let (code, rejected) = f.v3("execute", &request);
    assert_eq!(code, 2);
    assert_eq!(rejected["error"]["step_id"], "conflict");
    assert_eq!(rejected["error"]["code"], "record_conflict");
    assert_eq!(rejected["queries"], response["queries"]);
}

#[test]
fn v4_run_resolves_document_step_after_the_plan_and_before_loading_resources() {
    let (f, mut request) = flow_example();
    request["schema_version"] = json!(4);
    find_step(&mut request, "solve")["action"]["expected_plan_revision"] = json!(0);
    let (code, mut response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    let result = find_step(&mut response, "solve")["result"].clone();
    assert_eq!(result["execution_kind"], "acyclic_sm");
    assert_eq!(result["origin"]["execution"]["step"], "solve");
    assert_eq!(result, response["queries"][0]["value"]);

    // The flash temperature edit is one revision behind the pressure edit.
    // Neither conflict should touch the intentionally missing cache index.
    request["flow_resources"]["auth_cache_index"] = json!("absent.json");
    find_step(&mut request, "solve")["action"]["expected_revision"]["step"] =
        json!("flash_temperature");
    for (revision, owner) in [(1, "plan"), (0, "document")] {
        find_step(&mut request, "solve")["action"]["expected_plan_revision"] = json!(revision);
        let (code, mut response) = f.v3("execute", &request);
        assert_eq!(code, 2, "{response}");
        assert_eq!(response["error"]["code"], "record_conflict");
        assert_eq!(response["error"]["details"]["owner"], owner);
        assert!(find_step(&mut response, "solve").get("result").is_none());
        assert_eq!(response["queries"][0]["value"]["status"], "missing");
    }
}

fn assert_assembly_failure<'a>(failed: &'a Value, expected: &str, units: &[&str]) -> &'a Value {
    assert_eq!(failed["error"]["code"], "run_failed");
    let plan = &failed["queries"][0]["value"];
    assert_eq!(plan["ready"], false);
    assert_eq!(plan["not_ready"]["code"], expected);
    let result = &failed["queries"][1]["value"];
    assert_eq!(result["status"], "failed");
    let diagnostic = &result["diagnostic"];
    assert_eq!(diagnostic["code"], plan["not_ready"]["code"]);
    assert_eq!(diagnostic["unit_ids"], json!(units));
    for field in ["fields", "streams", "blocks"] {
        assert!(result.get(field).is_none(), "{field}");
    }
    let evidence = &result["diagnostic_evidence"];
    assert_eq!(evidence["failure_kind"], "assembly");
    assert_eq!(evidence["stage"]["stage"], "assembly_started");
    assert_eq!(evidence["costs"]["operation_constructions"], 0);
    assert_no_block_evaluated(evidence);
    diagnostic
}

fn assert_no_block_evaluated(evidence: &Value) {
    assert_eq!(evidence["completed_blocks"], json!([]));
    assert_eq!(evidence["active_units"], json!([]));
    assert_eq!(evidence.get("active_recycle"), Some(&Value::Null));
    for key in [
        "local_unit_calls",
        "thermo_calls",
        "flash_calls",
        "iteration_evaluations",
        "verification_evaluations",
    ] {
        assert_eq!(evidence["costs"][key], 0, "{key}");
    }
}

fn assert_restored_recycle(restored: &Value, baseline: &Value) {
    let plan = &restored["queries"][0]["value"];
    assert_eq!(plan["ready"], true);
    assert_eq!(
        plan["configuration"],
        baseline["queries"][0]["value"]["configuration"]
    );
    let result = &restored["queries"][1]["value"];
    assert_eq!(result["status"], "current");
    for key in ["blocks", "streams", "fields", "origin"] {
        assert_eq!(result[key], baseline["queries"][1]["value"][key], "{key}");
    }
}

fn assert_reopens_and_recovers(f: &Fixture, mut request: Value, failed: &Value, baseline: &Value) {
    let original = &baseline["queries"][0]["value"]["configuration"];
    let plan = &failed["queries"][0]["value"];
    assert_eq!(plan["plan_revision"], 0);
    assert_eq!(plan["simulation_dirty"], false);

    let (code, reopened) = f.v3(
        "query",
        &json!({
            "schema_version":4, "project":request["project"], "queries": request["queries"]
        }),
    );
    assert_eq!(code, 0, "{}", reopened["error"]);
    assert_eq!(&reopened["queries"][0]["value"], plan);
    assert_eq!(reopened["queries"][1]["value"]["status"], "missing");

    request["steps"][0]["action"]["expected_plan_revision"] =
        json!({"step":"bind","output":"plan"});
    request["steps"].as_array_mut().unwrap().insert(0, json!({
        "id":"bind","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":original}
    }));
    let (code, restored) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", restored["error"]);
    let plan = &restored["queries"][0]["value"];
    assert_eq!(plan["plan_revision"], 1);
    assert_eq!(plan["simulation_dirty"], true);
    assert_restored_recycle(&restored, baseline);
}

#[test]
fn v4_unbound_cycle_remains_editable_and_requires_an_explicit_tear_to_run() {
    let f = Fixture::new();
    let mut request = request(&f);
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    project["simulation"]["steadyStatePlan"]["tears"] = json!([]);
    let (code, failed) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 4);
    assert_eq!(
        failed["queries"][0]["value"]["configuration"]["tears"],
        json!([])
    );
    let diagnostic = assert_assembly_failure(
        &failed,
        "solver.partitioned.missing_tear",
        &["mixer-2", "splitter-1"],
    );
    assert_eq!(diagnostic["stream_ids"], json!([]));
    assert_eq!(diagnostic["ports"], json!([]));
    assert_reopens_and_recovers(&f, request, &failed, &baseline);
}

#[test]
fn v4_missing_outside_and_mismatched_tears_retain_the_configured_targets_and_allow_repair() {
    let f = Fixture::new();
    let request = request(&f);
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    let outside = "solver.partitioned.outside_tear";
    for (stream, source, sink, expected) in [
        (
            "s-old-return",
            ("splitter-1", "outlet_a"),
            ("mixer-2", "inlet_b"),
            "solver.partitioned.missing_tear_stream",
        ),
        (
            "s-bleed",
            ("splitter-1", "outlet_b"),
            ("heater-1", "inlet"),
            outside,
        ),
        (
            "s-fresh",
            ("mixer-1", "outlet"),
            ("mixer-2", "inlet_a"),
            outside,
        ),
        // The terminal stream has no physical sink. The raw diagnostic retains the requested one.
        (
            "s-product",
            ("heater-1", "outlet"),
            ("mixer-2", "inlet_b"),
            outside,
        ),
        (
            "s-bleed",
            ("splitter-1", "outlet_b"),
            ("mixer-2", "inlet_b"),
            "solver.partitioned.tear_binding",
        ),
    ] {
        let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
        let tear = &mut project["simulation"]["steadyStatePlan"]["tears"][0];
        tear["streamId"] = json!(stream);
        tear["source"] = json!({"unitId": source.0, "port": source.1});
        tear["sink"] = json!({"unitId": sink.0, "port": sink.1});
        let mut request = request.clone();
        let (code, failed) = execute_project(&f, &mut request, &project);
        assert_eq!(code, 4, "{}", failed["error"]);
        let applied = &failed["queries"][0]["value"]["configuration"]["tears"][0];
        assert_eq!(applied["stream"]["id"], stream);
        assert_eq!(
            applied["source"],
            json!({"unit":{"id":source.0},"port":source.1})
        );
        assert_eq!(applied["sink"], json!({"unit":{"id":sink.0},"port":sink.1}));
        let diagnostic = assert_assembly_failure(&failed, expected, &[source.0, sink.0]);
        assert_eq!(diagnostic["stream_ids"], json!([stream]));
        assert_eq!(
            diagnostic["ports"],
            json!([
                {"unit_id":source.0, "port":source.1},
                {"unit_id":sink.0, "port":sink.1}
            ])
        );
        assert_reopens_and_recovers(&f, request, &failed, &baseline);
    }
}

#[test]
fn v4_remaining_cycle_identifies_the_original_block_and_recovers_after_rewiring() {
    let f = Fixture::new();
    let mut request = request(&f);
    let mut project: Value = serde_json::from_slice(SERIAL_RECYCLE).unwrap();
    let document_id = project["document"]["metadata"]["documentId"]
        .as_str()
        .unwrap();
    request["expected_project"]["document_id"] = json!(document_id);
    let (code, baseline) = execute_project(&f, &mut request, &project);
    assert_eq!(code, 0, "{}", baseline["error"]);
    let plan = &baseline["queries"][0]["value"]["configuration"];
    let original = &baseline["queries"][1]["value"];
    assert_eq!(original["streams"].as_array().unwrap().len(), 10);

    // Four connection edits advance the input revision. The first published snapshot
    // of the new session must carry that revision throughout the result.
    let mut origin = original["origin"].clone();
    origin["revision"] = json!(4);
    let snapshot = format!("{document_id}-rev-4-seq-1");
    let mut fields = original["fields"].as_array().unwrap().clone();
    assert_eq!(fields.len(), 90);
    for field in &mut fields {
        let source = &mut field["variable"]["source"];
        source["revision"] = json!(4);
        source["snapshot"] = json!(snapshot);
    }

    // Sending the second splitter's product to the first recycle mixer merges both blocks.
    for (unit, port, stream) in [
        ("mixer-2", "inlet_a", "s-product-2"),
        ("heater-1", "inlet", "s-fresh"),
    ] {
        let ports = project["document"]["flowsheet"]["units"][unit]["ports"]
            .as_array_mut()
            .unwrap();
        let inlet = ports.iter_mut().find(|p| p["name"] == port).unwrap();
        inlet["stream_id"] = json!(stream);
    }
    let tears = project["simulation"]["steadyStatePlan"]["tears"].take();
    let tears = tears.as_array().unwrap();
    assert_eq!(tears.len(), 2);
    for tear in tears {
        project["simulation"]["steadyStatePlan"]["tears"] = json!([tear]);
        let mut request = request.clone();
        let (code, failed) = execute_project(&f, &mut request, &project);
        assert_eq!(code, 4, "{}", failed["error"]);
        let diagnostic = assert_assembly_failure(
            &failed,
            "solver.partitioned.remaining_cycle",
            &["mixer-2", "mixer-3", "splitter-1", "splitter-2"],
        );
        assert_eq!(diagnostic["stream_ids"], json!([tear["streamId"]]));
        assert_eq!(diagnostic["ports"], json!([]));

        request["steps"] = json!([
            {"id":"unplug_fresh","action":{"kind":"disconnect_stream","expected_revision":0,"stream":{"id":"s-fresh"}}},
            {"id":"unplug_product","action":{"kind":"disconnect_stream","expected_revision":1,"stream":{"id":"s-product-2"}}},
            {"id":"fresh","action":{"kind":"connect_exact","expected_revision":2,"stream":{"id":"s-fresh"},
                "source":{"unit":{"id":"mixer-1"},"port":"outlet"},
                "sink":{"unit":{"id":"mixer-2"},"port":"inlet_a"}}},
            {"id":"product","action":{"kind":"connect_exact","expected_revision":3,"stream":{"id":"s-product-2"},
                "source":{"unit":{"id":"splitter-2"},"port":"outlet_b"},
                "sink":{"unit":{"id":"heater-1"},"port":"inlet"}}},
            {"id":"bind","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":plan}},
            {"id":"solve","action":{"kind":"run_flow","expected_revision":4,"expected_plan_revision":{"step":"bind","output":"plan"}}}
        ]);
        let (code, recovered) = f.v3("execute", &request);
        assert_eq!(code, 0, "{}", recovered["error"]);
        let restored = &recovered["queries"][0]["value"];
        assert_eq!(restored["configuration"], *plan);
        assert_eq!(restored["plan_revision"], 1);
        assert_eq!(restored["ready"], true);
        let result = &recovered["queries"][1]["value"];
        assert_eq!(result["status"], "current");
        assert_eq!(result["origin"], origin);
        assert_eq!(result["streams"], original["streams"]);
        assert_eq!(result["blocks"], original["blocks"]);
        assert_eq!(result["fields"].as_array().unwrap(), &fields);
    }
}

#[test]
fn v4_distinct_tears_in_one_block_report_the_second_binding_in_either_order() {
    let f = Fixture::new();
    let request = request(&f);
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    let returning = project["simulation"]["steadyStatePlan"]["tears"][0].clone();
    let mut forward = returning.clone();
    forward["streamId"] = json!("s-circulation");
    forward["source"] = json!({"unitId":"mixer-2","port":"outlet"});
    forward["sink"] = json!({"unitId":"splitter-1","port":"inlet"});
    for (order, units, ports) in [
        (
            [&returning, &forward],
            ["mixer-2", "splitter-1"],
            ["outlet", "inlet"],
        ),
        (
            [&forward, &returning],
            ["splitter-1", "mixer-2"],
            ["outlet_a", "inlet_b"],
        ),
    ] {
        let mut request = request.clone();
        project["simulation"]["steadyStatePlan"]["tears"] = json!(order);
        let (code, failed) = execute_project(&f, &mut request, &project);
        assert_eq!(code, 4, "{}", failed["error"]);
        let tears = &failed["queries"][0]["value"]["configuration"]["tears"];
        assert_eq!(tears.as_array().unwrap().len(), order.len());
        for (i, tear) in order.iter().enumerate() {
            assert_eq!(tears[i]["stream"]["id"], tear["streamId"]);
        }
        let diagnostic =
            assert_assembly_failure(&failed, "solver.partitioned.multiple_tears", &units);
        assert_eq!(diagnostic["stream_ids"], json!([order[1]["streamId"]]));
        assert_eq!(
            diagnostic["ports"],
            json!([
                {"unit_id":units[0],"port":ports[0]},
                {"unit_id":units[1],"port":ports[1]}
            ])
        );
        assert_reopens_and_recovers(&f, request, &failed, &baseline);
    }
}

#[test]
fn v4_forward_tear_reports_the_bound_ports_and_requires_explicit_reversal() {
    let f = Fixture::new();
    let mut request = request(&f);
    request["queries"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"repeat","query":{"kind":"results","scope":"flow"}}));
    // Match the second run's snapshot sequence, including every result field's source.
    let mut solve = request["steps"][0].clone();
    let mut first = solve.clone();
    first["id"] = json!("first");
    request["steps"] = json!([first, solve]);
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", baseline["error"]);
    let original = &baseline["queries"][0]["value"]["configuration"];
    let mut forward = original.clone();
    let tear = &mut forward["tears"][0];
    tear["stream"]["id"] = json!("s-circulation");
    tear["source"] = json!({"unit":{"id":"mixer-2"},"port":"outlet"});
    tear["sink"] = json!({"unit":{"id":"splitter-1"},"port":"inlet"});
    let change = json!({
        "id":"forward","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":forward}
    });
    request["steps"] = json!([first, change]);
    let (code, changed) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", changed["error"]);
    let plan = &changed["queries"][0]["value"];
    assert_eq!(plan["plan_revision"], 1);
    assert_eq!(plan["simulation_dirty"], true);
    assert_eq!(plan["configuration"], forward);
    assert_eq!(plan["ready"], false);
    assert_eq!(
        plan["not_ready"]["code"],
        "solver.partitioned.unsupported_recycle"
    );
    let stale = &changed["queries"][1]["value"];
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["reason"], "plan_changed");
    assert_eq!(changed["queries"][2]["value"], *stale);
    for key in ["blocks", "streams", "fields"] {
        assert!(stale.get(key).is_none(), "{key}");
    }

    solve["action"]["expected_plan_revision"] = json!({"step":"forward","output":"plan"});
    request["steps"] = json!([first, change, solve]);
    let (code, failed) = f.v3("execute", &request);
    assert_eq!(code, 4);
    assert_eq!(&failed["queries"][0]["value"], plan);
    assert_eq!(failed["steps"][0]["result"]["status"], "current");
    let failure = &failed["steps"][2]["result"];
    assert_eq!(failure["origin"]["execution"]["step"], "solve");
    assert_eq!(failed["queries"][1]["value"], *failure);
    assert_eq!(failed["queries"][2]["value"], *failure);
    let diagnostic = assert_assembly_failure(
        &failed,
        "solver.partitioned.unsupported_recycle",
        &["mixer-2", "splitter-1"],
    );
    assert_eq!(diagnostic["stream_ids"], json!(["s-circulation"]));
    assert_eq!(
        diagnostic["ports"],
        json!([
            {"unit_id":"mixer-2","port":"outlet"},
            {"unit_id":"splitter-1","port":"inlet"}
        ])
    );

    let restore = json!({
        "id":"restore","action":{"kind":"configure_flow_plan",
            "expected_plan_revision":{"step":"forward","output":"plan"},"plan":original}
    });
    // Restoring the same configuration cannot revive the old plan generation.
    request["steps"] = json!([first, change, restore]);
    let (code, reverted) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", reverted["error"]);
    assert_eq!(reverted["queries"][0]["value"]["plan_revision"], 2);
    assert_eq!(reverted["queries"][1]["value"], *stale);
    assert_eq!(reverted["queries"][2]["value"], *stale);
    solve["action"]["expected_plan_revision"]["step"] = json!("restore");
    request["steps"] = json!([first, change, restore, solve]);
    let (code, restored) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", restored["error"]);
    let plan = &restored["queries"][0]["value"];
    assert_eq!(plan["plan_revision"], 2);
    assert_eq!(plan["simulation_dirty"], false);
    assert_eq!(
        restored["queries"][1]["value"],
        restored["steps"][3]["result"]
    );
    assert_eq!(
        restored["queries"][2]["value"],
        restored["steps"][3]["result"]
    );
    assert_eq!(
        restored["queries"][1]["value"]["fields"][0]["variable"]["source"]["sequence"],
        2
    );
    assert_restored_recycle(&restored, &baseline);
}

#[test]
fn v4_query_distinguishes_version_probe_errors_from_project_body_errors() {
    let f = Fixture::empty();
    let request = json!({
        "schema_version": 4,
        "project": "broken.rfproj.json",
        "queries": [{"id":"result","query":{"kind":"results","scope":"flow"}}]
    });
    for (contents, context) in [
        (
            r#"{"kind":"radishflow.project-file","#,
            "project JSON (version probe): EOF",
        ),
        (
            r#"{"kind":"radishflow.project-file"}"#,
            "project JSON (version probe): missing field `schemaVersion`",
        ),
        (
            r#"{"kind":"radishflow.project-file","schemaVersion":2}"#,
            "deserialize stored project file body:",
        ),
        (
            r#"{"kind":"radishflow.project-file","schemaVersion":3}"#,
            "project v3 JSON:",
        ),
        (
            r#"{"kind":"radishflow.project-file","schemaVersion":4}"#,
            "project v4 JSON:",
        ),
    ] {
        fs::write(f.root.join("broken.rfproj.json"), contents).unwrap();
        let (code, response) = f.v3("query", &request);
        assert_eq!(code, 2, "{response}");
        assert_eq!(response["error"]["stage"], "project");
        assert_eq!(response["error"]["code"], "invalid_project");
        assert!(
            response["error"]["message"]
                .as_str()
                .unwrap()
                .contains(context),
            "{response}"
        );
        assert!(response["project"].is_null());
        assert_eq!(response["steps"], json!([]));
        assert_eq!(response["queries"], json!([]));
    }
}

#[test]
fn v4_missing_null_or_duplicate_tears_are_invalid_projects() {
    let f = Fixture::new();
    let mut request = request(&f);
    let mut project: Value = serde_json::from_slice(RECYCLE).unwrap();
    let plan = &mut project["simulation"]["steadyStatePlan"];
    let tears = plan.as_object_mut().unwrap().remove("tears").unwrap();
    let tear = &tears[0];
    // Only an explicit empty array represents a plan with no bindings.
    for value in [None, Some(Value::Null), Some(json!([tear, tear]))] {
        if let Some(value) = value {
            project["simulation"]["steadyStatePlan"]["tears"] = value;
        }
        let (code, response) = execute_project(&f, &mut request, &project);
        assert_eq!(code, 2, "{}", response["error"]);
        assert_eq!(response["error"]["stage"], "project");
        assert_eq!(response["error"]["code"], "invalid_project");
        assert_eq!(response["steps"], json!([]));
        assert_eq!(response["queries"], json!([]));
    }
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
fn v4_rejected_tear_values_keep_the_applied_plan_and_its_current_result() {
    let f = Fixture::new();
    let mut request = request(&f);
    let (code, baseline) = f.v3("execute", &request);
    assert_eq!(code, 0);
    let plan = &baseline["queries"][0]["value"];
    let current = &baseline["queries"][1]["value"];
    let run = request["steps"][0].clone();
    let configure = |initial: f64, scale: f64| {
        let mut candidate = plan["configuration"].clone();
        let tear = &mut candidate["tears"][0];
        tear["initialization"] = json!({"kind": "component_flows", "values": [
            {"component_id": "methane", "value_mol_s": initial},
            {"component_id": "ethane", "value_mol_s": 0.0}
        ]});
        tear["residual_scaling"] = json!({"kind": "component_values", "values": [
            {"component_id": "ethane", "value_mol_s": 1.0},
            {"component_id": "methane", "value_mol_s": scale}
        ]});
        json!({"id": "configure", "action": {
            "kind": "configure_flow_plan", "expected_plan_revision": 0, "plan": candidate
        }})
    };
    let rerun = json!({"id": "rerun", "action": {
        "kind": "run_flow", "expected_revision": 0,
        "expected_plan_revision": {"step": "configure", "output": "plan"}
    }});
    for (initial, scale) in [(-10.0, 0.25), (10.0, 0.0), (10.0, -0.25)] {
        request["steps"] = json!([run, configure(initial, scale), rerun]);
        let (code, response) = f.v3("execute", &request);
        assert_eq!(code, 3, "{}", response["error"]);
        assert_eq!(response["steps"].as_array().unwrap().len(), 2);
        assert_eq!(response["error"]["step_id"], "configure");
        assert_eq!(
            response["error"]["details"]["code"],
            "solver.partitioned.invalid_component_value"
        );
        assert_eq!(&response["queries"][0]["value"], plan);
        let result = &response["queries"][1]["value"];
        assert_eq!(result["status"], "current");
        assert_eq!(result["origin"], current["origin"]);
        assert_eq!(result["streams"], current["streams"]);
        assert_eq!(result["blocks"], current["blocks"]);
    }
    request["steps"] = json!([run, configure(10.0, 0.25), rerun]);
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", response["error"]);
    assert_eq!(response["queries"][0]["value"]["plan_revision"], 1);
    let result = &response["queries"][1]["value"];
    assert_eq!(result["origin"]["execution"]["step"], "rerun");
    assert_eq!(result["costs"]["iteration_evaluations"], 51);
    assert_eq!(result["costs"]["verification_evaluations"], 1);
    assert_eq!(
        result["blocks"][3]["recycle"]["component_scales_mol_s"],
        json!({"methane": 0.25, "ethane": 1.0})
    );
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
