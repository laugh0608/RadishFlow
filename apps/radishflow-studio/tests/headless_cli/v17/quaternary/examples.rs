//! Run the checked-in requests in isolation, including invalid package declarations.
use super::*;

fn example_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic")
}

pub(super) fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run_request(f: &Fixture, verb: &str, path: &Path, expected_code: i32) -> Value {
    let before = inventory(&f.root);
    let (code, reply) = f.command(verb, path);
    assert_eq!(inventory(&f.root), before, "{path:?} changed files");
    assert_eq!(code, expected_code, "{path:?}: {reply}");
    reply
}

pub(super) fn acyclic_example() -> Fixture {
    let f = Fixture::empty();
    let source = example_dir();
    for file in [
        "acyclic.rfproj.json",
        "full-manifest.json",
        "full-payload.json",
        "query-acyclic.json",
        "execute-acyclic.json",
    ] {
        fs::copy(source.join(file), f.root.join(file)).unwrap();
    }
    f
}

#[test]
fn synthetic_example_requests_match_the_fixtures_and_close_both_flows() {
    let source = example_dir();
    let f = Fixture::empty();
    // Compare the JSON values first. Each request also binds the exact project bytes below.
    let generated = Fixture::empty();
    let (_, _, fingerprint) = write_pr76_package(&generated.root, "full", &payload());
    save_v4_pr76(
        &generated.root,
        "acyclic.rfproj.json",
        acyclic_with_feed(330.0, &FEED),
    );
    save_v4_pr76(
        &generated.root,
        "recycle.rfproj.json",
        recycle::project(100, StoredPr76TearInitialization::ZeroFlowsAndEnthalpy),
    );
    for file in [
        "full-manifest.json",
        "full-payload.json",
        "acyclic.rfproj.json",
        "recycle.rfproj.json",
    ] {
        let dest = f.root.join(file);
        fs::copy(source.join(file), &dest).unwrap();
        assert_eq!(
            read_json(&dest),
            read_json(&generated.root.join(file)),
            "{file}"
        );
    }

    for case in ["acyclic", "recycle"] {
        let project = format!("{case}.rfproj.json");
        let request = |verb: &str| {
            let file = format!("{verb}-{case}.json");
            let path = f.root.join(&file);
            fs::copy(source.join(file), &path).unwrap();
            let input = read_json(&path);
            assert_eq!(input["schema_version"], 17);
            assert_eq!(input["project"], project);
            assert_eq!(input["property_package_manifest"], "full-manifest.json");
            assert_eq!(input["property_package_payload"], "full-payload.json");
            (path, input)
        };
        let (query_path, _) = request("query");
        let (exec_path, exec) = request("execute");
        let query = run_request(&f, "query", &query_path, 0);
        let identity = &query["project"];
        assert_eq!(identity["read_only"], false);
        assert_eq!(identity["flow_revision"], 1);
        assert_eq!(
            identity["file_sha256"],
            rf_store::sha256_hex(&fs::read(f.root.join(&project)).unwrap())
        );
        for key in ["document_id", "file_sha256"] {
            assert_eq!(exec["expected_project"][key], identity[key]);
        }
        let results = &query["queries"];
        assert_eq!(results[0]["id"], "q-plan");
        assert_eq!(results[1]["id"], "q-pkg");
        assert_eq!(results[2]["id"], "q-flow");
        assert_eq!(
            results[1]["value"]["provenance"]["payload_fingerprint"],
            fingerprint
        );
        assert_eq!(results[2]["value"], json!({"status":"not_run"}));

        let reply = run_request(&f, "execute", &exec_path, 0);
        assert_eq!(reply["project"], *identity);
        let flow = &reply["queries"][0]["value"];
        assert_eq!(reply["queries"][0]["id"], "q-flow");
        assert_eq!(reply["steps"][0]["outcome"], "completed");
        assert_eq!(reply["steps"][0]["result"], *flow);
        assert_eq!(flow["status"], "converged");
        assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
        let package = &results[1]["value"];
        assert_eq!(package["package_id"], "synthetic-quaternary-v17");
        assert_eq!(package["version"], "2026.12.1");
        for key in ["package_id", "version", "implemented_capabilities"] {
            assert_eq!(flow["property_package"][key], package[key]);
        }
        let method = &results[0]["value"]["method"];
        assert_eq!(
            flow["method"],
            format!("{}/{}", method["id"].as_str().unwrap(), method["version"])
        );
        if case == "acyclic" {
            assert_eq!(
                results[0]["value"]["plan"]["heat_duties_w"]["u-heater"],
                DUTY_W
            );
            assert_acyclic_balances(flow, DUTY_W);
        } else {
            recycle::assert_converged(&reply);
        }
        review::assert_same_run(&f, &project, &reply);
    }
}

#[test]
fn studio_review_preserves_the_cli_project_but_legacy_plan_conversion_rejects_pr76() {
    use radishflow_studio::{
        StudioProjectOpen, read_studio_project_for_review, read_studio_project_with_support,
    };

    let f = acyclic_example();
    let path = f.root.join("acyclic.rfproj.json");
    let query = run_request(&f, "query", &f.root.join("query-acyclic.json"), 0);
    let identity = &query["project"];
    assert_eq!(identity["read_only"], false);
    let before = inventory(&f.root);
    let StudioProjectOpen::ReadOnly(review) = read_studio_project_for_review(&path).unwrap() else {
        panic!("legacy Studio unexpectedly opened the PR76 example for editing");
    };
    assert_eq!(review.reason_summary(), "radishflow.pr76-steady-state / 1");
    assert_eq!(
        identity["document_id"],
        review.metadata().document_id.to_string()
    );
    assert_eq!(identity["flow_revision"], review.revision());
    assert_eq!(identity["project_schema_version"], review.schema_version());
    assert_eq!(
        identity["file_sha256"],
        rf_store::sha256_hex(review.original_json().as_bytes())
    );

    // Opt in only in this probe. Passing the storage gate still cannot build a legacy AppState.
    let error = read_studio_project_with_support(&path, FlowPlanSupport::Pr76).unwrap_err();
    assert_eq!(
        error.context().diagnostic_code(),
        Some("studio.flow_plan.pr76_unsupported_in_legacy_ui")
    );
    assert_eq!(inventory(&f.root), before);
}

#[test]
fn changed_heater_duty_requires_a_fresh_project_snapshot_and_closes_the_new_balance() {
    const NEW_DUTY_W: f64 = 40_000.0;
    let f = acyclic_example();
    let project_path = f.root.join("acyclic.rfproj.json");
    let exec_path = f.root.join("execute-acyclic.json");
    let original = run_request(&f, "execute", &exec_path, 0);
    let old_flow = &original["queries"][0]["value"];
    assert_acyclic_balances(old_flow, DUTY_W);

    // Simulate an editor saving revision 2. The CLI remains read-only throughout.
    let mut project = read_json(&project_path);
    project["document"]["revision"] = json!(2);
    project["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"] = json!(NEW_DUTY_W);
    fs::write(&project_path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
    let stale = run_request(&f, "execute", &exec_path, 2);
    assert_eq!(stale["error"]["stage"], "project");
    assert_eq!(stale["error"]["code"], "project_conflict");
    assert_eq!(stale["steps"], json!([]));
    assert_eq!(stale["queries"], json!([]));

    let query = run_request(&f, "query", &f.root.join("query-acyclic.json"), 0);
    let current = &query["project"];
    assert_eq!(stale["project"], *current);
    assert_eq!(current["document_id"], original["project"]["document_id"]);
    assert_eq!(current["flow_revision"], 2);
    assert_ne!(current["file_sha256"], original["project"]["file_sha256"]);
    assert_eq!(
        query["queries"][0]["value"]["plan"]["heat_duties_w"]["u-heater"],
        NEW_DUTY_W
    );
    assert_eq!(query["queries"][2]["value"], json!({"status":"not_run"}));

    let mut request = read_json(&exec_path);
    request["expected_project"]["file_sha256"] = current["file_sha256"].clone();
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["project"], *current);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    assert_eq!(flow["property_package"], old_flow["property_package"]);
    assert_acyclic_balances(flow, NEW_DUTY_W);
    review::assert_same_run(&f, "acyclic.rfproj.json", &reply);
}

#[test]
fn missing_pair_blocks_execution_until_the_package_at_the_same_path_is_repaired() {
    let f = acyclic_example();
    let query_path = f.root.join("query-acyclic.json");
    let exec_path = f.root.join("execute-acyclic.json");
    let success = run_request(&f, "execute", &exec_path, 0);
    let flow = &success["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    let fresh = run_request(&f, "query", &query_path, 0);
    assert_eq!(fresh["queries"][2]["value"], json!({"status":"not_run"}));

    // Bind the manifest to the incomplete payload so validation reaches the pair check.
    let mut package =
        rf_store::read_pr76_property_package_payload(f.root.join("full-payload.json")).unwrap();
    let pair = package.binary_interactions.remove(0);
    let (_, _, fingerprint) = write_pr76_package(&f.root, "full", &package);
    assert_ne!(flow["property_package"]["payload_fingerprint"], fingerprint);
    let rejected = run_request(&f, "query", &query_path, 2);
    let failed = run_request(&f, "execute", &exec_path, 4);
    for (reply, stage) in [(&rejected, "request"), (&failed, "step")] {
        assert_eq!(reply["project"], success["project"]);
        let error = &reply["error"];
        assert_eq!(error["stage"], stage);
        assert_eq!(error["code"], "run_start_failed");
        assert_eq!(error["details"]["failure_kind"], "invalid_data");
        assert_eq!(
            error["details"]["diagnostic_code"],
            "property_package.invalid_data"
        );
        let message = error["message"].as_str().unwrap();
        for id in [&pair.component_a, &pair.component_b] {
            assert!(message.contains(id.as_str()), "{message}");
        }
    }
    assert_eq!(rejected["steps"], json!([]));
    assert_eq!(rejected["queries"], json!([]));
    assert_eq!(failed["error"]["step_id"], "s-run");
    assert_eq!(failed["steps"][0]["outcome"], "failed");
    assert!(failed["steps"][0].get("result").is_none());
    assert_eq!(failed["queries"][0]["id"], "q-flow");
    assert_eq!(failed["queries"][0]["value"], json!({"status":"not_run"}));

    package.binary_interactions.insert(0, pair);
    let (_, _, repaired) = write_pr76_package(&f.root, "full", &package);
    assert_eq!(flow["property_package"]["payload_fingerprint"], repaired);
    let ready = run_request(&f, "query", &query_path, 0);
    assert_eq!(ready["queries"], fresh["queries"]);
    let rerun = run_request(&f, "execute", &exec_path, 0);
    assert_eq!(rerun["project"], success["project"]);
    let restored = &rerun["queries"][0]["value"];
    assert_eq!(restored["status"], "converged");
    assert_eq!(
        restored["property_package"]["payload_fingerprint"],
        repaired
    );
    assert_acyclic_balances(restored, DUTY_W);
}

#[test]
fn partial_enthalpy_data_allows_package_review_but_returns_a_failed_flow_without_streams() {
    let f = acyclic_example();
    let mut package =
        rf_store::read_pr76_property_package_payload(f.root.join("full-payload.json")).unwrap();
    package.components[0].ideal_gas_enthalpy = None;
    let missing_id = package.components[0].id.as_str();
    let (_, _, fingerprint) = write_pr76_package(&f.root, "full", &package);
    let query = run_request(&f, "query", &f.root.join("query-acyclic.json"), 0);
    let descriptor = &query["queries"][1]["value"];
    assert_eq!(descriptor["provenance"]["payload_fingerprint"], fingerprint);
    let components = descriptor["components"].as_array().unwrap();
    let component = components.iter().find(|c| c["id"] == missing_id).unwrap();
    assert_eq!(component["has_ideal_gas_enthalpy"], false);
    let capabilities = descriptor["implemented_capabilities"].as_array().unwrap();
    assert!(capabilities.contains(&json!("composition_dependent_tp_flash")));
    assert!(!capabilities.contains(&json!("pr76_enthalpy_and_ph")));

    let failed = run_request(&f, "execute", &f.root.join("execute-acyclic.json"), 4);
    assert_eq!(failed["project"], query["project"]);
    assert_eq!(failed["error"]["stage"], "step");
    assert_eq!(failed["error"]["code"], "run_start_failed");
    let flow = &failed["queries"][0]["value"];
    assert_eq!(failed["steps"][0]["outcome"], "failed");
    assert_eq!(failed["steps"][0]["result"], *flow);
    assert_eq!(flow["status"], "failed");
    assert_eq!(flow["diagnostic"], failed["error"]["details"]["diagnostic"]);
    assert_eq!(
        flow["diagnostic"]["code"],
        "property_package.pr76.missing_enthalpy_model"
    );
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
    assert!(flow.get("streams").is_none());
}

#[test]
fn reversed_and_zero_width_eos_bounds_fail_package_query_and_run_start() {
    use rf_store::StoredValidityDomain;

    let source = example_dir();
    let f = Fixture::empty();
    let project = "acyclic.rfproj.json";
    fs::copy(source.join(project), f.root.join(project)).unwrap();
    let query = read_json(&source.join("query-acyclic.json"));
    let execute = read_json(&source.join("execute-acyclic.json"));
    for (axis, domain) in [
        (
            "temperature",
            StoredValidityDomain::undeclared().with_temperature_range_k(900.0, 800.0),
        ),
        (
            "pressure",
            StoredValidityDomain::undeclared().with_pressure_range_pa(200_000.0, 100_000.0),
        ),
        (
            "temperature",
            StoredValidityDomain::undeclared().with_temperature_range_k(800.0, 800.0),
        ),
        (
            "pressure",
            StoredValidityDomain::undeclared().with_pressure_range_pa(100_000.0, 100_000.0),
        ),
    ] {
        for binary in [false, true] {
            let mut invalid = payload();
            let affected = if binary {
                invalid.binary_interactions[0].validity_domain = domain.clone();
                let pair = &invalid.binary_interactions[0];
                vec![pair.component_a.as_str(), pair.component_b.as_str()]
            } else {
                invalid.components[0].validity_domain = domain.clone();
                vec![invalid.components[0].id.as_str()]
            };
            // The normal writer rejects reversed bounds. Bind the manifest to the
            // malformed payload so an integrity mismatch cannot explain the failure.
            let bytes = serde_json::to_vec_pretty(&invalid).unwrap();
            let mut manifest = read_json(&source.join("full-manifest.json"));
            manifest["sizeBytes"] = json!(bytes.len());
            manifest["hash"] = json!(format!("sha256:{}", rf_store::sha256_hex(&bytes)));
            fs::write(f.root.join("full-payload.json"), bytes).unwrap();
            fs::write(
                f.root.join("full-manifest.json"),
                serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();

            let (code, rejected) = f.v3("query", &query);
            assert_eq!(code, 2, "{rejected}");
            assert_eq!(rejected["steps"], json!([]));
            assert_eq!(rejected["queries"], json!([]));
            let (code, failed) = f.v3("execute", &execute);
            assert_eq!(code, 4, "{failed}");
            for reply in [&rejected, &failed] {
                assert_eq!(reply["error"]["code"], "run_start_failed");
                assert_eq!(reply["error"]["details"]["failure_kind"], "invalid_data");
                let message = reply["error"]["message"].as_str().unwrap();
                assert!(
                    message.contains(axis) && affected.iter().all(|id| message.contains(id)),
                    "{message}"
                );
            }
            assert_eq!(failed["steps"][0]["outcome"], "failed");
            assert!(failed["steps"][0].get("result").is_none());
            assert_eq!(failed["queries"][0]["value"], json!({"status":"not_run"}));
        }
    }
}
