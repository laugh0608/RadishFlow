//! Run the checked-in requests in isolation, including invalid package declarations.
use super::*;

fn example_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation/pr76-v17-synthetic")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run_request(f: &Fixture, verb: &str, path: &Path) -> Value {
    let before = inventory(&f.root);
    let (code, reply) = f.command(verb, path);
    assert_eq!(inventory(&f.root), before, "{path:?} changed files");
    assert_eq!(code, 0, "{path:?}: {reply}");
    reply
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
        let query = run_request(&f, "query", &query_path);
        let identity = &query["project"];
        assert_eq!(identity["read_only"], false);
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

        let reply = run_request(&f, "execute", &exec_path);
        let flow = &reply["queries"][0]["value"];
        assert_eq!(reply["queries"][0]["id"], "q-flow");
        assert_eq!(reply["steps"][0]["outcome"], "completed");
        assert_eq!(reply["steps"][0]["result"], *flow);
        assert_eq!(flow["status"], "converged");
        assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
        let method = &results[0]["value"]["method"];
        assert_eq!(
            flow["method"],
            format!("{}/{}", method["id"].as_str().unwrap(), method["version"])
        );
        if case == "acyclic" {
            assert_acyclic_balances(flow);
        } else {
            recycle::assert_converged(&reply);
        }
    }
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
