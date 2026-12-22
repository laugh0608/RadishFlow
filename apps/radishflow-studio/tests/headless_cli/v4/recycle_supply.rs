//! Fixed-T/P recycle with committed input changes between accepted runs.
use super::*;

const STOP: &str =
    include_str!("../../../../../examples/automation/stop-recycle-feeds-v4.request.json");
const RESTART: &str =
    include_str!("../../../../../examples/automation/restart-recycle-feed-v4.request.json");

#[test]
fn v4_recycle_stops_a_then_b_and_restarts_a() {
    check_supply_changes("s-fa", "s-fb", [0.0, 3.0], [4.0, 0.0]);
}

#[test]
fn v4_recycle_stops_b_then_a_and_restarts_b() {
    check_supply_changes("s-fb", "s-fa", [2.0, 0.0], [0.0, 4.0]);
}

fn check_supply_changes(first: &str, second: &str, single: [f64; 2], restored: [f64; 2]) {
    let f = Fixture::new();
    let mut request = request(&f);
    let mut stop: Value = serde_json::from_str(STOP).unwrap();
    let mut restart: Value = serde_json::from_str(RESTART).unwrap();
    let stop = stop["steps"].as_array_mut().unwrap();
    let restart = restart["steps"].as_array_mut().unwrap();
    assert_eq!(stop[..4], restart[..4]);
    // Use the published targets verbatim for A first, then mirror the same steps.
    if first == "s-fb" {
        stop[1]["action"]["target"]["object"]["stream"]["id"] = json!(first);
        stop[3]["action"]["target"]["object"]["stream"]["id"] = json!(second);
        restart[4]["action"]["target"]["object"]["stream"]["id"] = json!(first);
    }

    // Replay each prefix to observe the state immediately after the write,
    // as well as after the subsequent run. Only the latter publishes values.
    request["steps"] = json!([stop[0]]);
    let both = observe(&f, &request, 0);
    let plan = &both["queries"][0]["value"];
    assert_eq!(plan["ready"], true);
    assert_eq!(plan["plan_revision"], 0);
    assert_eq!(plan["simulation_dirty"], false);
    assert_eq!(
        plan["configuration"]["method"],
        "radishflow.partitioned-sm/1"
    );
    assert_eq!(both["project"]["flow_revision"], 0);
    assert_eq!(both["project"]["project_schema_version"], 4);
    assert_eq!(
        both["project"]["file_sha256"],
        rf_store::sha256_hex(RECYCLE)
    );
    assert_eq!(
        both["project"]["in_memory_required_project_schema_version"],
        4
    );
    assert_success(&both, "both", 0, 1, [2.0, 3.0]);

    request["steps"] = json!(&stop[..2]);
    let first_stop = observe(&f, &request, 0);
    assert_write(&first_stop, &both, first, 1, single);
    request["steps"] = json!(&stop[..3]);
    let one = observe(&f, &request, 0);
    assert_extends(&one, &first_stop);
    assert_success(&one, "single", 1, 2, single);
    request["steps"] = json!(&stop[..4]);
    let no_feeds = observe(&f, &request, 0);
    assert_write(&no_feeds, &one, second, 2, [0.0, 0.0]);

    // A correction after the failing solve must not execute in this request.
    request["steps"] = json!(stop);
    request["steps"]
        .as_array_mut()
        .unwrap()
        .extend_from_slice(&restart[4..]);
    let failed = observe(&f, &request, 4);
    assert_extends(&failed, &no_feeds);
    let evidence = assert_failure(
        &failed,
        "empty",
        2,
        "solver.partitioned.nonpositive_fresh_flow",
    );
    assert_eq!(evidence["failure_kind"], "initialization");
    assert_eq!(evidence["stage"]["stage"], "initializing");
    assert_eq!(evidence["costs"]["operation_constructions"], 6);
    assert_no_block_evaluated(evidence);
    assert_stream_rows(&failed, [0.0, 0.0], RECYCLE);

    // The failed request did not save r2. Its suffix alone cannot resume it.
    request["steps"] = json!(&restart[4..]);
    let conflict = observe(&f, &request, 2);
    assert_eq!(conflict["steps"].as_array().unwrap().len(), 1);
    assert_eq!(conflict["error"]["code"], "record_conflict");
    assert_eq!(conflict["error"]["step_id"], "restart");
    assert_eq!(conflict["error"]["details"]["expected"], 2);
    assert_eq!(conflict["error"]["details"]["actual"], 0);
    assert_eq!(conflict["project"], both["project"]);
    assert_eq!(conflict["queries"][0]["value"], *plan);
    assert_eq!(
        conflict["queries"][1]["value"],
        json!({"status":"missing","reason":"no_result"})
    );
    assert_stream_rows(&conflict, [2.0, 3.0], RECYCLE);

    request["steps"] = json!(&stop[..4]);
    request["steps"]
        .as_array_mut()
        .unwrap()
        .push(restart[4].clone());
    let resumed = observe(&f, &request, 0);
    assert_write(&resumed, &no_feeds, first, 3, restored);
    request["steps"]
        .as_array_mut()
        .unwrap()
        .push(restart[5].clone());
    let recovered = observe(&f, &request, 0);
    assert_extends(&recovered, &resumed);
    assert_success(&recovered, "restored", 3, 3, restored);
    assert_eq!(fs::read(f.root.join("recycle.json")).unwrap(), RECYCLE);
}

#[test]
fn v4_restart_keeps_iteration_evidence_separate_from_the_previous_success() {
    let f = Fixture::new();
    let mut request = request(&f);
    let (code, original) = f.v3("execute", &request);
    assert_eq!(code, 0);
    let restart: Value = serde_json::from_str(RESTART).unwrap();
    request["steps"] = restart["steps"].clone();
    for i in [2, 5] {
        request["steps"][i]["action"]["expected_plan_revision"] =
            json!({"step":"budget", "output":"plan"});
    }
    // One fresh feed at 3 mol/s closes in 47 iterations. At 4 mol/s the
    // same plan needs one more iteration followed by independent verification.
    let run = |budget, exit| {
        let mut input = request.clone();
        let mut plan = original["queries"][0]["value"]["configuration"].clone();
        plan["max_iteration_evaluations"] = json!(budget);
        input["steps"].as_array_mut().unwrap().insert(
            2,
            json!({
                "id":"budget","action":{"kind":"configure_flow_plan",
                "expected_plan_revision":0,"plan":plan}
            }),
        );
        let reply = observe(&f, &input, exit);
        let applied = &reply["queries"][0]["value"];
        assert_eq!(applied["ready"], true);
        assert_eq!(applied["plan_revision"], 1);
        assert_eq!(applied["configuration"], plan);
        assert_eq!(applied, &reply["steps"][2]["plan"]);
        let single = &reply["steps"][3];
        assert_eq!(single["id"], "single");
        assert_eq!(single["plan_revision"], 1);
        assert_eq!(single["terminal"], "succeeded");
        assert_eq!(single["result"]["costs"]["iteration_evaluations"], 47);
        assert_eq!(single["result"]["costs"]["verification_evaluations"], 1);
        assert_supply_balance(&single["result"], [0.0, 3.0]);
        assert_ne!(
            single["result"]["origin"]["execution"]["plan"]["configuration_sha256"],
            reply["steps"][0]["result"]["origin"]["execution"]["plan"]["configuration_sha256"]
        );
        assert_eq!(
            single["result"]["origin"]["execution"]["plan"],
            reply["queries"][1]["value"]["origin"]["execution"]["plan"]
        );
        reply
    };
    let failed = run(47, 4);
    let evidence = assert_failure(&failed, "restored", 3, "solver.partitioned.iteration_limit");
    assert_stream_rows(&failed, [4.0, 0.0], RECYCLE);
    assert_eq!(evidence["failure_kind"], "iteration_limit");
    assert_eq!(evidence["completed_blocks"].as_array().unwrap().len(), 3);
    assert_eq!(evidence["costs"]["iteration_evaluations"], 47);
    assert_eq!(evidence["costs"]["verification_evaluations"], 0);
    assert_eq!(
        evidence["active_recycle"]["component_scales_mol_s"],
        json!({"methane":4.0,"ethane":4.0})
    );
    let prefix = evidence["active_recycle"]["residual_trace"]
        .as_array()
        .unwrap();
    assert_eq!(prefix.len(), 47);
    assert_eq!(evidence["stage"]["residual"], prefix[46]);

    let accepted = run(48, 0);
    assert_success(&accepted, "restored", 3, 3, [4.0, 0.0]);
    let flow = &accepted["queries"][1]["value"];
    assert_ne!(
        flow["origin"]["execution"]["plan"]["configuration_sha256"],
        failed["queries"][1]["value"]["origin"]["execution"]["plan"]["configuration_sha256"]
    );
    let trace = flow["blocks"][3]["recycle"]["residual_trace"]
        .as_array()
        .unwrap();
    assert_eq!(trace.len(), 49);
    assert_eq!(prefix, &trace[..47]);
    assert_eq!(trace[47]["phase"], "iteration");
    assert_eq!(trace[47]["evaluation"], 48);
    assert_eq!(trace[48]["phase"], "verification");
}

#[test]
fn v4_late_recycle_failure_keeps_the_verified_first_loop_in_diagnostics_only() {
    let f = Fixture::new();
    let mut request = request(&f);
    fs::write(f.root.join("recycle.json"), SERIAL_RECYCLE).unwrap();
    request["expected_project"] = json!({
        "document_id":"example-qs1-q7-serial-recycle",
        "file_sha256":rf_store::sha256_hex(SERIAL_RECYCLE)
    });
    let run = |id: &str, revision| {
        json!({"id":id,"action":{
            "kind":"run_flow","expected_revision":revision,"expected_plan_revision":0
        }})
    };
    let split = |id: &str, revision, fraction| {
        json!({"id":id,"action":{
            "kind":"write","expected_revision":revision,"value":fraction,
            "target":{"object":{"unit":{"id":"splitter-2"}},
                      "section":"inputs","field":"outlet_a_split_fraction"}
        }})
    };
    request["steps"] = json!([
        run("first", 0),
        split("raise", 0, 0.99),
        run("late", 1),
        split("repair", 1, 0.25),
        run("verified", 2)
    ]);
    let failed = observe(&f, &request, 4);
    assert_eq!(failed["steps"].as_array().unwrap().len(), 3);
    let first = &failed["steps"][0]["result"];
    assert_current_fields(first, 0, 1, 90);
    let evidence = assert_failure(&failed, "late", 1, "solver.partitioned.iteration_limit");
    assert_eq!(
        evidence["completed_blocks"].as_array().unwrap(),
        &first["blocks"].as_array().unwrap()[..4]
    );
    let verified = &evidence["completed_blocks"][3]["recycle"];
    assert_eq!(verified["tear"]["stream_id"], "s-recycle");
    assert_eq!(verified["iteration_evaluations"], 48);
    assert_eq!(verified["verification_evaluations"], 1);
    let active = &evidence["active_recycle"];
    assert_eq!(active["tear"]["stream_id"], "s-recycle-2");
    assert_eq!(active["iteration_evaluations"], 500);
    assert_eq!(active["verification_evaluations"], 0);
    assert_eq!(active["residual_trace"].as_array().unwrap().len(), 500);
    assert_eq!(evidence["stage"]["block"], 4);
    assert_eq!(evidence["stage"]["residual"], active["residual_trace"][499]);
    assert_eq!(evidence["costs"]["iteration_evaluations"], 548);
    assert_eq!(evidence["costs"]["verification_evaluations"], 1);
    assert!(evidence["costs"]["calls_by_unit"].get("heater-1").is_none());
    assert_stream_rows(&failed, [2.0, 3.0], SERIAL_RECYCLE);

    // Replay from disk. Repair the second split before attempting the next run.
    request["steps"].as_array_mut().unwrap().remove(2);
    let recovered = observe(&f, &request, 0);
    assert_eq!(recovered["steps"][0], failed["steps"][0]);
    assert_eq!(recovered["queries"][0], failed["queries"][0]);
    let result = &assert_run(&recovered, "verified", 2, "succeeded")["result"];
    assert_current_fields(result, 2, 2, 90);
    assert_eq!(result["blocks"], first["blocks"]);
    assert_eq!(result["streams"], first["streams"]);
    assert_eq!(result["costs"]["verification_evaluations"], 2);
    assert_eq!(result["costs"]["calls_by_unit"]["heater-1"], 1);
    assert_stream_rows(&recovered, [2.0, 3.0], SERIAL_RECYCLE);
}

// Visit all streams in the same ID order as the full flow projection.
fn stream_ids(project: &Value) -> Vec<&str> {
    let mut ids: Vec<_> = project["document"]["flowsheet"]["streams"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    ids.sort_unstable();
    ids
}

// Vary only results/flow. Keep the plan and all stream queries, including
// between two reads of the same result. Compare exact timings within a reply.
fn observe(f: &Fixture, request: &Value, code: i32) -> Value {
    let project = serde_json::from_slice(&fs::read(f.root.join("recycle.json")).unwrap()).unwrap();
    let streams = stream_ids(&project);
    let execute = |count: usize| {
        let mut input = request.clone();
        let queries = input["queries"].as_array_mut().unwrap();
        assert_eq!(queries[1]["query"]["scope"], "flow");
        if count == 0 {
            queries.pop();
        }
        if code == 4 {
            // This query error must not mask the earlier execution failure.
            queries.push(json!({"id":"absent","query":{
                "kind":"record","target":{"stream":{"id":"absent"}}
            }}));
        }
        queries.extend(streams.iter().map(|id| {
            json!({
                "id": id, "query": {"kind": "fields", "target": {"stream": {"id": id}}}
            })
        }));
        for i in 1..count {
            queries.push(json!({
                "id": format!("again_{i}"), "query": {"kind": "results", "scope": "flow"}
            }));
        }
        let (exit, mut reply) = f.v3("execute", &input);
        assert_eq!(exit, code, "{}", reply["error"]);
        if code == 4 {
            let index = if count == 0 { 1 } else { 2 };
            let absent = reply["queries"].as_array_mut().unwrap().remove(index);
            assert_eq!(absent["id"], "absent");
            assert_eq!(absent["error"]["code"], "object_missing");
        }
        assert_eq!(
            reply["queries"].as_array().unwrap().len(),
            1 + streams.len() + count
        );
        if count > 0 {
            let replies = reply["queries"].as_array_mut().unwrap();
            assert_eq!(replies[1]["id"], "result");
            for i in (1..count).rev() {
                let repeated = replies.pop().unwrap();
                assert_eq!(repeated["id"], format!("again_{i}"));
                assert_eq!(repeated["value"], replies[1]["value"]);
            }
            let last = reply["steps"].as_array().unwrap().last().unwrap();
            if let Some(result) = last.get("result") {
                assert_eq!(&reply["queries"][1]["value"], result);
                clear_recycle_durations(&mut reply["queries"][1]["value"]);
            }
        }
        for step in reply["steps"].as_array_mut().unwrap() {
            if let Some(result) = step.get_mut("result") {
                clear_recycle_durations(result);
            }
        }
        reply
    };
    let one = execute(1);
    let mut four = execute(4);
    assert_eq!(four, one);
    four["queries"].as_array_mut().unwrap().remove(1);
    assert_eq!(execute(0), four);
    one
}

fn assert_extends(reply: &Value, previous: &Value) {
    assert_eq!(reply["project"], previous["project"]);
    assert_eq!(reply["queries"][0], previous["queries"][0]);
    let (_, earlier) = reply["steps"].as_array().unwrap().split_last().unwrap();
    assert_eq!(earlier, previous["steps"].as_array().unwrap());
}

fn assert_write(reply: &Value, previous: &Value, id: &str, revision: u64, feeds: [f64; 2]) {
    assert_extends(reply, previous);
    let write = reply["steps"].as_array().unwrap().last().unwrap();
    assert_eq!(write["effect"]["target"]["object"]["stream"], id);
    assert_eq!(write["outcome"], "committed");
    assert_eq!(write["before_revision"], revision - 1);
    assert_eq!(write["after_revision"], revision);
    let flow = &reply["queries"][1]["value"];
    assert_eq!(flow["status"], "stale");
    assert_eq!(flow["reason"], "input_changed");
    let origin = &previous["queries"][1]["value"]["origin"];
    assert_eq!(flow["origin"]["revision"], origin["revision"]);
    assert_eq!(
        flow["origin"]["execution"]["step"],
        origin["execution"]["step"]
    );
    for key in [
        "fields",
        "streams",
        "blocks",
        "costs",
        "diagnostic_evidence",
    ] {
        assert!(flow.get(key).is_none(), "{key}");
    }
    assert_stream_rows(reply, feeds, RECYCLE);
}

fn assert_run<'a>(reply: &'a Value, id: &str, revision: u64, terminal: &str) -> &'a Value {
    let steps = reply["steps"].as_array().unwrap();
    let step = steps.last().unwrap();
    assert_eq!(step["id"], id);
    assert_eq!(step["execution"], json!({"scope":"request","step":id}));
    assert_eq!(
        step["plan_revision"],
        reply["queries"][0]["value"]["plan_revision"]
    );
    assert_eq!(step["reception"], "applied");
    assert_eq!(step["terminal"], terminal);
    assert_eq!(step["diagnostic"]["document_revision"], revision);
    let origin = &step["result"]["origin"];
    assert_eq!(origin["document_id"], reply["project"]["document_id"]);
    assert_eq!(origin["revision"], revision);
    let execution = &origin["execution"];
    assert_eq!(execution["step"], id);
    assert_eq!(execution["plan"]["method"], "radishflow.partitioned-sm/1");
    assert_eq!(execution["plan"]["acceptance_contract_version"], 1);
    assert!(execution["plan"]["configuration_sha256"].is_string());
    assert!(execution["package"]["payload_fingerprint"].is_string());
    let first = &steps[0]["result"]["origin"]["execution"];
    if step["plan_revision"] == steps[0]["plan_revision"] {
        assert_eq!(execution["plan"], first["plan"]);
    }
    assert_eq!(execution["package"], first["package"]);
    step
}

fn assert_success(reply: &Value, id: &str, revision: u64, sequence: u64, feeds: [f64; 2]) {
    let step = assert_run(reply, id, revision, "succeeded");
    assert_eq!(reply["status"], "ok");
    assert_eq!(reply.get("error"), Some(&Value::Null));
    let flow = &step["result"];
    // An idle stream has no phase, but its five overall fields remain valid.
    let count = if feeds.contains(&0.0) { 59 } else { 63 };
    assert_current_fields(flow, revision, sequence, count);
    assert_stream_rows(reply, feeds, RECYCLE);
    assert_supply_balance(flow, feeds);
}

fn assert_current_fields(flow: &Value, revision: u64, sequence: u64, count: usize) {
    assert_eq!(flow["status"], "current");
    assert_eq!(flow["execution_kind"], "partitioned_sm");
    assert!(flow.get("diagnostic_evidence").is_none());
    let fields = flow["fields"].as_array().unwrap();
    assert_eq!(fields.len(), count);
    let source = &fields[0]["variable"]["source"];
    assert_eq!(source["revision"], revision);
    assert_eq!(source["sequence"], sequence);
    assert_eq!(source["kind"], "solve_result");
    assert!(source["snapshot"].is_string());
    assert!(
        fields
            .iter()
            .all(|row| row["variable"]["source"] == *source)
    );
}

fn assert_supply_balance(flow: &Value, [a, b]: [f64; 2]) {
    // The splitter returns 60% of circulation. At steady state product equals
    // fresh supply and recycle equals 0.6 / (1 - 0.6) times fresh supply.
    let total = a + b;
    let recycle = &flow["blocks"][3]["recycle"];
    assert_eq!(recycle["verification_evaluations"], 1);
    assert_eq!(
        recycle["component_scales_mol_s"],
        json!({"methane":total,"ethane":total})
    );
    let streams = flow["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 7);
    for (name, factor) in [("s-product", 1.0), ("s-recycle", 1.5)] {
        let stream = streams.iter().find(|s| s["id"] == name).unwrap();
        let expected = total * factor;
        let actual = stream["total_molar_flow_mol_s"].as_f64().unwrap();
        assert!((actual - expected).abs() < 1e-9, "{name}: {actual}");
        if name == "s-recycle" {
            assert_eq!(recycle["returned"], *stream);
        }
        let components = stream["components"].as_array().unwrap();
        for (component, fresh) in [
            ("methane", 0.8 * a + 0.2 * b),
            ("ethane", 0.2 * a + 0.8 * b),
        ] {
            let c = components
                .iter()
                .find(|c| c["component_id"] == component)
                .unwrap();
            let actual = c["flow_mol_s"].as_f64().unwrap();
            assert!(
                (actual - fresh * factor).abs() < 1e-9,
                "{name} {component}: {actual}"
            );
        }
    }
}

fn assert_failure<'a>(reply: &'a Value, id: &str, revision: u64, code: &str) -> &'a Value {
    let step = assert_run(reply, id, revision, "failed");
    assert_eq!(reply["status"], "failed");
    assert_eq!(reply["error"], step["error"]);
    assert_eq!(reply["error"]["code"], "run_failed");
    assert_eq!(reply["error"]["step_id"], id);
    assert_eq!(step["diagnostic_code"], code);
    let flow = &step["result"];
    assert_eq!(flow["status"], "failed");
    assert_eq!(flow["diagnostic"], step["diagnostic"]);
    assert_eq!(flow["diagnostic"]["code"], step["diagnostic_code"]);
    for key in ["fields", "streams", "blocks", "costs", "execution_kind"] {
        assert!(flow.get(key).is_none(), "{key}");
    }
    &flow["diagnostic_evidence"]
}

fn assert_stream_rows(reply: &Value, [a, b]: [f64; 2], project: &[u8]) {
    let flow = &reply["queries"][1]["value"];
    let source = match flow["status"].as_str().unwrap() {
        "current" => Some(flow),
        "stale" => Some(
            reply["steps"]
                .as_array()
                .unwrap()
                .iter()
                .rev()
                .find_map(|s| s.get("result"))
                .expect("stale supply must retain its previous run"),
        ),
        "failed" | "missing" => None,
        other => panic!("unexpected result state {other}"),
    };
    let mut expected = source.map(|result| result["fields"].as_array().unwrap().iter());
    let project = serde_json::from_slice(project).unwrap();
    let streams = stream_ids(&project);
    let queries = reply["queries"].as_array().unwrap();
    assert_eq!(queries.len(), 2 + streams.len());
    for (id, query) in streams.into_iter().zip(&queries[2..]) {
        assert_eq!(query["id"], id);
        let fields = query["value"].as_array().unwrap();
        let input = fields
            .iter()
            .map(|row| &row["variable"])
            .find(|v| v["target"]["section"] == "inputs" && v["target"]["field"] == "molar_flow")
            .unwrap();
        // The producer templates have deliberately unrelated input flows.
        let (value, kind) = match id {
            "s-fa" => (a, "document_input"),
            "s-fb" => (b, "document_input"),
            _ => (
                project["document"]["flowsheet"]["streams"][id]["total_molar_flow_mol_s"]
                    .as_f64()
                    .unwrap(),
                "stream_template",
            ),
        };
        assert_eq!(input["value"], value);
        assert_eq!(input["source"]["kind"], kind);
        let results = fields
            .iter()
            .filter(|row| row["variable"]["target"]["section"] == "results");
        let mut count = 0;
        for row in results {
            count += 1;
            let variable = &row["variable"];
            assert_eq!(variable["target"]["object"]["stream"], id);
            if let Some(rows) = &mut expected {
                let original = rows.next().expect("extra stream result");
                if flow["status"] == "stale" {
                    let mut stale = original.clone();
                    stale["variable"]["state"] = json!("stale");
                    stale["variable"]["value"] = Value::Null;
                    assert_eq!(*row, stale);
                } else {
                    assert_eq!(row, original);
                    if variable["target"]["field"] == "molar_flow" {
                        let stream = flow["streams"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|s| s["id"] == id)
                            .unwrap();
                        assert_eq!(variable["value"], stream["total_molar_flow_mol_s"]);
                        if kind == "document_input" {
                            assert_eq!(variable["value"], value);
                            assert_eq!(
                                stream["phases"].as_array().unwrap().is_empty(),
                                value == 0.0
                            );
                        }
                    }
                }
            } else {
                assert_eq!(variable["state"], "missing");
                assert_eq!(variable.get("value"), Some(&Value::Null));
                assert_eq!(variable["source"], json!({"kind":"no_result"}));
            }
        }
        if expected.is_none() {
            assert_eq!(count, 5, "{id}");
        }
    }
    assert!(expected.is_none_or(|remaining| remaining.len() == 0));
}
