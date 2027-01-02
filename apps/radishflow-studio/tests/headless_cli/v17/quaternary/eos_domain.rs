//! Each valid declaration changes the package fingerprint, never the project.
//! Reject mandatory states outside the EOS domain without leaking earlier steps.
use super::*;
use examples::{acyclic_example, read_json};
use rf_store::StoredValidityDomain;
use std::collections::BTreeSet;

struct Boundary {
    unit: &'static str,
    stream: &'static str,
    code: &'static str,
    limits: &'static str,
    reading: &'static str,
}

fn execute(f: &Fixture, fingerprint: &str, expected_code: i32) -> Value {
    let query = read_json(&f.root.join("query-acyclic.json"));
    let mut execute = read_json(&f.root.join("execute-acyclic.json"));
    // Request the plan and package again alongside the result, including on failure.
    execute["queries"] = query["queries"].clone();
    let (code, before) = f.v3("query", &query);
    assert_eq!(code, 0, "{before}");
    assert_eq!(before["status"], "ok");
    assert_eq!(before["steps"], json!([]));
    let plan = &before["queries"][0]["value"]["plan"];
    assert_eq!(plan["heat_duties_w"]["u-heater"], DUTY_W);
    let package = &before["queries"][1]["value"];
    assert_eq!(package["provenance"]["payload_fingerprint"], fingerprint);
    assert_eq!(before["queries"][2]["value"], json!({"status": "not_run"}));
    let (code, reply) = f.v3("execute", &execute);
    assert_eq!(code, expected_code, "{}", reply["error"]);
    assert_eq!(reply["schema_version"], 17);
    assert_eq!(reply["status"], if code == 0 { "ok" } else { "failed" });
    assert_eq!(reply["project"], before["project"]);
    assert_eq!(reply["queries"][0], before["queries"][0]);
    assert_eq!(reply["queries"][1], before["queries"][1]);
    assert_eq!(reply["queries"][2]["id"], "q-flow");
    let flow = &reply["queries"][2]["value"];
    assert_eq!(reply["steps"][0]["result"], *flow);
    assert_eq!(flow["method"], "radishflow.acyclic-pr76/1");
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
    assert_eq!(
        flow["property_package"]["canonical_payload_size_bytes"],
        package["provenance"]["canonical_payload_size_bytes"]
    );
    for key in ["package_id", "version", "equation_variant", "mixing_rule"] {
        assert_eq!(flow["property_package"][key], package[key]);
    }
    reply
}

fn assert_rejection(reply: &Value, expected: &Boundary, ids: &[&str]) {
    let error = &reply["error"];
    assert_eq!(error["stage"], "step");
    assert_eq!(error["code"], "run_failed");
    assert_eq!(error["step_id"], "s-run");
    assert_eq!(reply["steps"][0]["outcome"], "failed");
    assert_eq!(reply["steps"][0]["error"], *error);
    let flow = &reply["queries"][2]["value"];
    assert_eq!(flow["status"], "failed");
    for key in ["streams", "steps", "recycle", "verification"] {
        assert!(flow.get(key).is_none(), "{key} present in {flow}");
    }
    let diagnostic = &flow["diagnostic"];
    assert_eq!(*diagnostic, error["details"]["diagnostic"]);
    assert_eq!(diagnostic["code"], expected.code);
    assert_eq!(diagnostic["message"], error["message"]);
    let message = diagnostic["message"].as_str().unwrap();
    for token in [
        expected.unit,
        expected.stream,
        "EOS",
        expected.limits,
        expected.reading,
    ]
    .into_iter()
    .chain(ids.iter().copied())
    {
        assert!(message.contains(token), "missing {token} in {message}");
    }
}

fn temperatures(flow: &Value) -> BTreeMap<String, f64> {
    flow["streams"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, stream)| (id.clone(), stream["temperature_k"].as_f64().unwrap()))
        .collect()
}

#[test]
fn feed_overrides_the_template_and_a_specified_heater_outlet_uses_inherited_pressure() {
    let f = Fixture::empty();
    // The template is outside either range. The active Feed specification and
    // the inherited heater pressure lie on inclusive endpoints.
    let mut project = acyclic_with_feed(400.0, &FEED);
    let units = &mut project.document.flowsheet.units;
    units
        .get_mut(&UnitId::new("u-feed"))
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(330.0);
    units
        .get_mut(&UnitId::new("u-heater"))
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(355.0);
    let StoredFlowPlan::Pr76(plan) = &mut project.steady_state_plan else {
        panic!("acyclic PR76 plan required");
    };
    assert_eq!(
        plan.heat_duties_w.remove(&UnitId::new("u-heater")),
        Some(DUTY_W)
    );
    let (request, _, _) = query_project(&f, project, "doc-pr76-acyclic");
    let mut package = payload();
    package.binary_interactions[0].validity_domain =
        StoredValidityDomain::undeclared().with_pressure_range_pa(2_000_000.0, 5_000_000.0);
    let mut run = |upper| {
        package.components[0].validity_domain =
            StoredValidityDomain::undeclared().with_temperature_range_k(330.0, upper);
        let (_, _, fingerprint) = write_pr76_package(&f.root, "full", &package);
        let (code, reply) = f.v3("execute", &request);
        assert_eq!(
            reply["queries"][0]["value"]["property_package"]["payload_fingerprint"],
            fingerprint
        );
        (code, reply)
    };
    let (code, failed) = run(354.0);
    assert_eq!(code, 4, "{failed}");
    assert_eq!(failed["error"]["code"], "run_failed");
    let failure = &failed["queries"][0]["value"];
    assert_eq!(failure["status"], "failed");
    assert_eq!(failure["diagnostic"]["code"], "thermo.pr76.invalid_state");
    let message = failure["diagnostic"]["message"].as_str().unwrap();
    for token in [
        "EOS",
        "u-heater",
        "s-heated",
        "355 K",
        "[330, 354] K",
        "comp-c",
    ] {
        assert!(message.contains(token), "{message}");
    }
    assert!(failure.get("steps").is_none() && failure.get("streams").is_none());

    let (code, accepted) = run(355.0);
    assert_eq!(code, 0, "{accepted}");
    assert_eq!(accepted["project"], failed["project"]);
    let flow = &accepted["queries"][0]["value"];
    assert_eq!(flow["status"], "converged");
    assert_eq!(flow["streams"]["s-heated"]["temperature_k"], 355.0);
    let watts = flow["steps"][1]["energy_balance"]["heat_duty_w"]
        .as_f64()
        .unwrap();
    assert_acyclic_balances(flow, watts);
}

#[test]
fn all_four_components_and_six_pairs_limit_the_actual_flow_but_allow_in_domain_ph() {
    let f = acyclic_example();
    let base = payload();
    let (_, _, original) = write_pr76_package(&f.root, "full", &base);
    let baseline = execute(&f, &original, 0);
    let flow = &baseline["queries"][2]["value"];
    assert_eq!(flow["status"], "converged");
    assert_acyclic_balances(flow, DUTY_W);
    let reference = temperatures(flow);
    assert!(reference["s-heated"] > 340.0);
    assert!(reference["s-throttled"] < 340.0);
    let mut fingerprints = BTreeSet::from([original]);
    let domain = StoredValidityDomain::undeclared;
    for (bounds, failure) in [
        (
            domain().with_temperature_range_k(331.0, 360.0),
            Some(Boundary {
                unit: "u-feed",
                stream: "s-feed",
                code: "thermo.pr76.invalid_state",
                limits: "[331, 360] K",
                reading: "330 K",
            }),
        ),
        (
            domain().with_temperature_range_k(325.0, 340.0),
            Some(Boundary {
                unit: "u-heater",
                stream: "s-heated",
                code: "flash.pr76.ph_target_outside_domain",
                limits: "[325, 340] K",
                reading: "J/mol",
            }),
        ),
        (
            domain().with_pressure_range_pa(3_000_000.0, 5_000_000.0),
            Some(Boundary {
                unit: "u-valve",
                stream: "s-throttled",
                code: "thermo.pr76.invalid_state",
                limits: "[3000000, 5000000] Pa",
                reading: "2000000 Pa",
            }),
        ),
        // The feed is on the closed endpoint. The default Cp search extends
        // far beyond these bounds, but every actual state fits inside them.
        (domain().with_temperature_range_k(330.0, 360.0), None),
    ] {
        for index in 0..base.components.len() + base.binary_interactions.len() {
            let mut package = base.clone();
            let ids = if index < base.components.len() {
                package.components[index].validity_domain = bounds.clone();
                vec![base.components[index].id.as_str()]
            } else {
                let pair_index = index - base.components.len();
                package.binary_interactions[pair_index].validity_domain = bounds.clone();
                let pair = &base.binary_interactions[pair_index];
                vec![pair.component_a.as_str(), pair.component_b.as_str()]
            };
            let (_, _, fingerprint) = write_pr76_package(&f.root, "full", &package);
            let reply = execute(&f, &fingerprint, if failure.is_some() { 4 } else { 0 });
            assert!(fingerprints.insert(fingerprint));
            assert_eq!(reply["project"], baseline["project"]);
            if let Some(expected) = &failure {
                assert_rejection(&reply, expected, &ids);
            } else {
                let flow = &reply["queries"][2]["value"];
                assert_eq!(reply["steps"][0]["outcome"], "completed");
                assert_eq!(flow["status"], "converged");
                assert_acyclic_balances(flow, DUTY_W);
                for (stream, t) in temperatures(flow) {
                    assert!((330.0..=360.0).contains(&t), "{stream}: {t} K");
                    assert!((reference[&stream] - t).abs() <= 1e-6, "{stream}: {t} K");
                }
            }
        }
    }
    assert_eq!(fingerprints.len(), 41);
}
