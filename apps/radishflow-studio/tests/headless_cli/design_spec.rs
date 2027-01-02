//! DS1-F: keep the desktop session and CLI in separate processes. Both use
//! the public samples, never a serialized trial report or a synthetic result.
use super::{Fixture, Value, fs, json};

#[path = "design_spec/studio.rs"]
mod studio;

const SOURCE: &str = "original.rfproj.json";
const SAVED: &str = "正向副本.rfproj.json";

#[derive(Clone, Copy)]
enum Case {
    Modular,
    Composition,
}

impl Case {
    fn source(self) -> &'static [u8] {
        match self {
            Self::Modular => include_bytes!(
                "../../../../examples/flowsheets/fixed-tp-cross-recycle-binary-hydrocarbon.rfproj.json"
            ),
            Self::Composition => include_bytes!(
                "../../../../examples/flowsheets/fixed-tp-product-composition-binary-hydrocarbon.rfproj.json"
            ),
        }
    }

    fn request(self) -> Value {
        let template = match self {
            Self::Modular => include_str!(
                "../../../../examples/automation/run-cross-recycle-v5.request.template.json"
            ),
            Self::Composition => include_str!(
                "../../../../examples/automation/adopt-product-composition-v10.request.template.json"
            ),
        };
        let mut request: Value = serde_json::from_str(template).unwrap();
        request["project"] = json!(SOURCE);
        request["flow_resources"]["cache_root"] = json!("cache");
        request["flow_resources"]["auth_cache_index"] = json!("index.json");
        request
    }
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10,
        "got {actual}, expected {expected}"
    );
}

fn number(v: &Value) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| panic!("expected numeric evidence, got {v}"))
}

fn row<'a>(v: &'a Value, field: &str, key: &str) -> &'a Value {
    let mut matching = v.as_array().unwrap().iter().filter(|r| r[field] == key);
    let only = matching
        .next()
        .unwrap_or_else(|| panic!("missing {field}={key}"));
    assert!(matching.next().is_none(), "duplicate {field}={key}");
    only
}

// Independent closed-form balance for the two public fixtures. The fresh
// feeds are (2, 3) mol/s with methane fractions (0.8, 0.2). No solver calls.
fn solve_alpha(x: f64) -> f64 {
    (3. * x - 0.6) / (1.6 - 2. * x)
}

fn residuals(target: f64, total: f64, methane: f64, dx: f64, dn: f64, scaled: f64) {
    assert!(total > 0.);
    let error = methane - target * total;
    near(dx, methane / total - target);
    near(dn, error);
    near(scaled, error / 5.);
    for r in [dx, dn, scaled, error, methane / total - target] {
        near(r, 0.);
    }
}

fn check_products(result: &Value, alpha: f64, target: f64) -> [(f64, f64); 2] {
    let beta = 0.25;
    // Balance each species across the two interacting splitters. Each tuple
    // contains the product A and product B flows, respectively.
    let outlets = |feed_a: f64, feed_b: f64| {
        let denominator = 1. - alpha * beta;
        [
            (1. - alpha) * (feed_a + beta * feed_b) / denominator,
            (1. - beta) * (feed_b + alpha * feed_a) / denominator,
        ]
    };
    let totals = outlets(2., 3.);
    let methane = outlets(1.6, 0.6);
    let ethane = outlets(0.4, 2.4);
    let products = [0, 1].map(|i| {
        let stream = row(&result["streams"], "id", ["s-pa", "s-pb"][i]);
        let total = number(&stream["total_molar_flow_mol_s"]);
        assert!(total > 0.);
        near(total, totals[i]);
        near(number(&stream["temperature_k"]), 300.);
        near(number(&stream["pressure_pa"]), 650000.);
        let components = &stream["components"];
        assert_eq!(components.as_array().unwrap().len(), 2);
        let [ch4, c2h6] =
            [("methane", methane[i]), ("ethane", ethane[i])].map(|(name, expected)| {
                let c = row(components, "component_id", name);
                let amount = number(&c["flow_mol_s"]);
                near(amount, expected);
                near(number(&c["mole_fraction"]), amount / total);
                amount
            });
        near(ch4 + c2h6, total);
        (total, ch4)
    });
    let [(a, ma), (b, mb)] = products;
    near(a + b, 5.);
    near(ma + mb, 2.2);
    near(mb / b, target);
    near(mb - target * b, 0.);
    products
}

fn check_forward(case: Case, result: &Value, studio: &studio::Evidence) {
    let run = &result["origin"]["execution"];
    let plan = &run["plan"];
    let expected = studio.execution.plan.as_ref().unwrap();
    assert_eq!(result["status"], "current");
    assert_eq!(run["scope"], "request");
    assert_eq!(
        run["solver_implementation"],
        studio.execution.solver_implementation
    );
    assert_eq!(plan["configuration_sha256"], expected.configuration_sha256);
    assert_eq!(plan["method"], expected.method);
    assert_eq!(plan["acceptance_contract_version"], 1);
    let package = studio.execution.package.as_ref().unwrap();
    let actual = &run["package"];
    assert_eq!(actual["id"], package.package_id);
    assert_eq!(actual["version"], package.version);
    assert_eq!(actual["payload_fingerprint"], package.payload_fingerprint);
    assert_eq!(actual["origin"], "cache");
    assert_eq!(
        actual["canonical_payload_size_bytes"],
        package.canonical_payload_size_bytes
    );
    assert_eq!(
        actual["manifest_schema_version"],
        package.manifest_schema_version
    );
    assert_eq!(
        actual["payload_schema_version"],
        package.payload_schema_version
    );
    match case {
        Case::Modular => {
            assert_eq!(result["execution_kind"], "simultaneous_modular");
            assert_eq!(
                plan["core_method"],
                "rf-solver.fixed-tp-affine-modular-lu/1"
            );
            assert_eq!(result["core_method"], plan["core_method"]);
        }
        Case::Composition => {
            assert_eq!(result["execution_kind"], "equation_oriented");
            assert_eq!(plan["core_backend"], "rf-solver.fixed-tp-material-eo-lu/1");
            assert_eq!(result["core_method"], plan["core_backend"]);
            assert_eq!(plan["equation_contract_version"], 1);
            assert_eq!(plan["capability"]["version"], 1);
            let evidence = &result["evidence"];
            assert_eq!(evidence.get("solved_parameter"), Some(&Value::Null));
            assert_eq!(evidence.get("verified_target"), Some(&Value::Null));
            let definition = &evidence["definition"];
            assert!(
                definition["variables"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|v| v["kind"] != "parameter")
            );
            let fixed = definition["fixed_split_fractions"].as_array().unwrap();
            for (unit, value) in [("splitter-1", studio.alpha), ("splitter-2", 0.25)] {
                let split = fixed
                    .iter()
                    .find(|p| p["binding"]["unit_id"] == unit)
                    .unwrap();
                assert_eq!(split["binding"]["field"], "outlet_a_split_fraction");
                near(number(&split["value"]), value);
            }
        }
    }
    let c = &studio.comparison;
    let target = c.target.value_mol_mol;
    let [(a, ma), (b, mb)] = check_products(result, solve_alpha(target), target);
    near(c.balance.product_a_mol_s, a);
    near(c.balance.product_b_mol_s, b);
    near(c.balance.product_a_methane_mol_s, ma);
    near(c.balance.product_b_methane_mol_s, mb);
    near(c.actual_mol_mol, mb / b);
    near(c.balance.total_residual_mol_s, a + b - 5.);
    near(c.balance.methane_residual_mol_s, ma + mb - 2.2);
    residuals(
        target,
        b,
        mb,
        c.residual_mol_mol,
        c.residual_mol_s,
        c.scaled_residual,
    );
}

fn saved_request(f: &Fixture, case: Case, studio: &studio::Evidence) -> Value {
    let bytes = fs::read(f.root.join(SAVED)).unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    let doc = &file["document"];
    assert_eq!(file["schemaVersion"], 4);
    assert_eq!(doc["revision"], studio.revision);
    let parameters = &doc["flowsheet"]["units"]["splitter-1"]["parameters"];
    assert_eq!(number(&parameters["outlet_a_split_fraction"]), studio.alpha);
    let mut request = case.request();
    request["project"] = json!(SAVED);
    request["expected_project"] = json!({
        "document_id":doc["metadata"]["documentId"],
        "file_sha256":rf_store::sha256_hex(&bytes)
    });
    // A new CLI session starts the plan revision at zero. Read the input
    // revision from the actual bytes. Never repeat the in-memory adoption.
    request["steps"] = json!([{"id":"verify","action":{
        "kind":"run_flow","expected_revision":doc["revision"],"expected_plan_revision":0
    }}]);
    request
}

fn verify_saved(f: &Fixture, case: Case, studio: &studio::Evidence) {
    let request = saved_request(f, case, studio);
    let query = json!({"project":SAVED,"schema_version":request["schema_version"],"queries":request["queries"]});
    let (code, opened) = f.v3("query", &query);
    assert_eq!(code, 0, "{opened}");
    assert_eq!(
        row(&opened["queries"], "id", "result")["value"]["status"],
        "missing"
    );
    let plan = &row(&opened["queries"], "id", "plan")["value"];
    assert_eq!(plan["ready"], true);
    assert_eq!(plan["plan_revision"], 0);
    assert_eq!(opened["project"]["flow_revision"], studio.revision);
    assert_eq!(
        opened["project"]["document_id"],
        request["expected_project"]["document_id"]
    );
    assert_eq!(
        opened["project"]["file_sha256"],
        request["expected_project"]["file_sha256"]
    );
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["schema_version"], request["schema_version"]);
    assert_eq!(reply["project"]["project_schema_version"], 4);
    assert_eq!(
        reply["project"]["file_sha256"],
        request["expected_project"]["file_sha256"]
    );
    assert_eq!(reply["steps"].as_array().unwrap().len(), 1);
    let result = &row(&reply["queries"], "id", "result")["value"];
    assert_eq!(
        result["origin"]["document_id"],
        request["expected_project"]["document_id"]
    );
    assert_eq!(result["origin"]["revision"], studio.revision);
    assert_eq!(result["origin"]["execution"]["step"], "verify");
    check_forward(case, result, studio);
    assert_eq!(f.v3("query", &query), (0, opened));
}

fn fixture(case: Case) -> Fixture {
    let f = Fixture::new();
    fs::write(f.root.join(SOURCE), case.source()).unwrap();
    f
}

#[test]
fn v5_original_and_adopted_modular_plans_match_their_own_balances() {
    let case = Case::Modular;
    let f = fixture(case);
    let (code, original) = f.v3("execute", &case.request());
    assert_eq!(code, 0, "{original}");
    let reference = &row(&original["queries"], "id", "result")["value"];
    check_products(reference, 0.6, 13. / 35.);
    let studio = studio::save_forward(&f, case, 0.35);
    assert_ne!(
        number(&row(&reference["streams"], "id", "s-pb")["total_molar_flow_mol_s"]),
        studio.comparison.balance.product_b_mol_s
    );
    verify_saved(&f, case, &studio);
}

#[test]
fn v10_formal_inverse_and_saved_forward_agree_with_desktop_isolated_trial() {
    let case = Case::Composition;
    let f = fixture(case);
    let studio = studio::save_forward(&f, case, 0.35);
    let (code, reply) = f.v3("execute", &case.request());
    assert_eq!(code, 0, "{reply}");
    let solve = &row(&reply["steps"], "id", "solve")["result"];
    assert_eq!(solve["equation_contract_version"], 2);
    assert_eq!(
        solve["core_method"],
        "rf-solver.fixed-tp-material-eo-conditional-lu-bisection/1"
    );
    assert_eq!(
        solve["origin"]["execution"]["package"]["payload_fingerprint"],
        studio
            .execution
            .package
            .as_ref()
            .unwrap()
            .payload_fingerprint
    );
    check_products(solve, solve_alpha(0.35), 0.35);
    assert_eq!(solve["acceptance_contract_version"], 2);
    let evidence = &solve["evidence"];
    let parameter = &evidence["solved_parameter"];
    assert_eq!(parameter["stored_value"], 0.6);
    near(number(&parameter["solved_value"]), studio.alpha);
    let goal = &evidence["verified_target"];
    let x = &goal["composition"];
    assert_eq!(goal["source"]["stream_id"], "s-pb");
    assert_eq!(goal["component_id"], "methane");
    assert_eq!(goal["target_mol_mol"], 0.35);
    residuals(
        0.35,
        number(&x["total_mol_s"]),
        number(&x["component_mol_s"]),
        number(&x["residual_mol_mol"]),
        number(&goal["residual_mol_s"]),
        number(&goal["scaled_residual"]),
    );
    let adopt = row(&reply["steps"], "id", "adopt");
    near(number(&adopt["adopted_value"]), studio.alpha);
    assert_eq!(adopt["persisted"], false);
    let forward = &row(&reply["queries"], "id", "result")["value"];
    assert_eq!(forward["origin"]["execution"]["step"], "rerun");
    check_forward(case, forward, &studio);
    verify_saved(&f, case, &studio);
}

#[test]
fn forty_percent_trial_survives_a_rejected_old_digest_without_using_the_saved_inverse_goal() {
    for case in [Case::Modular, Case::Composition] {
        let f = fixture(case);
        let studio = studio::save_forward(&f, case, 0.4);
        near(studio.alpha, 0.75);
        let mut stale = saved_request(&f, case, &studio);
        stale["expected_project"]["file_sha256"] = json!(rf_store::sha256_hex(case.source()));
        let (code, blocked) = f.v3("execute", &stale);
        assert_eq!(code, 2, "{blocked}");
        assert_eq!(blocked["error"]["code"], "project_conflict");
        assert_eq!(blocked["steps"], json!([]));
        verify_saved(&f, case, &studio);
    }
}

#[test]
fn saved_forward_requires_a_real_package_and_can_retry_after_restoring_the_public_index() {
    // Recreate the guide's local package layout in an empty folder. In
    // particular, do not implicitly share the desktop runtime's cache.
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for case in [Case::Modular, Case::Composition] {
        let f = Fixture::empty();
        fs::write(f.root.join(SOURCE), case.source()).unwrap();
        let studio = studio::save_forward(&f, case, 0.35);
        let request = saved_request(&f, case, &studio);
        let index = f.root.join("index.json");
        let source_index = examples.join("automation/bundled-tp-flash.index.json");
        let mut empty = rf_store::read_auth_cache_index(&source_index).unwrap();
        let record = empty.property_packages.pop().unwrap();
        assert_eq!(record.package_id, "binary-hydrocarbon-lite-v1");
        let directory = f.root.join("cache").join(&record.package_id);
        fs::create_dir_all(&directory).unwrap();
        let packages = examples.join("sample-components/property-packages");
        for filename in ["manifest.json", "payload.rfpkg"] {
            fs::copy(
                packages.join(&record.package_id).join(filename),
                directory.join(filename),
            )
            .unwrap();
        }
        // Files alone are not a binding. Even after a successful Studio
        // run a missing CLI index entry cannot publish the previous results.
        rf_store::write_auth_cache_index(&index, &empty).unwrap();
        let (code, failed) = f.v3("execute", &request);
        assert_eq!(code, 3, "{failed}");
        assert_eq!(
            failed["error"]["details"]["reason"],
            "cached_package_missing"
        );
        let unavailable = &row(&failed["queries"], "id", "result")["value"];
        assert_eq!(unavailable["status"], "missing");
        assert!(unavailable.get("streams").is_none());
        fs::copy(&source_index, &index).unwrap();
        verify_saved(&f, case, &studio);
    }
}

#[test]
fn v10_unbracketed_target_stops_before_adoption_and_retries_from_the_intact_source() {
    let case = Case::Composition;
    let f = fixture(case);
    let mut request = case.request();
    let query = json!({"project":SOURCE,"schema_version":10,"queries":request["queries"]});
    let (code, opened) = f.v3("query", &query);
    assert_eq!(code, 0, "{opened}");
    let mut plan = row(&opened["queries"], "id", "plan")["value"]["configuration"].clone();
    let goal = &mut plan["specifications"][1];
    assert_eq!(goal["kind"], "product_mole_fraction");
    goal["value_mol_mol"] = json!(0.45);
    let steps = request["steps"].as_array_mut().unwrap();
    for step in &mut steps[..3] {
        step["action"]["expected_plan_revision"] = json!(1);
    }
    steps.insert(
        0,
        json!({"id":"target","action":{
            "kind":"configure_flow_plan","expected_plan_revision":0,"plan":plan
        }}),
    );
    let (code, failed) = f.v3("execute", &request);
    assert_eq!(code, 4, "{failed}");
    let result = &row(&failed["queries"], "id", "result")["value"];
    assert_eq!(result["status"], "failed");
    assert_eq!(
        result["diagnostic_evidence"]["failure_kind"],
        "target_not_bracketed"
    );
    assert!(result.get("streams").is_none());
    let ids = failed["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["target", "solve"]);
    assert_eq!(f.v3("query", &query), (0, opened));
    let (code, retried) = f.v3("execute", &case.request());
    assert_eq!(code, 0, "{retried}");
    let result = &row(&retried["queries"], "id", "result")["value"];
    assert_eq!(result["origin"]["execution"]["step"], "rerun");
    check_products(result, solve_alpha(0.35), 0.35);
}
