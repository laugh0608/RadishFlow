//! Synthetic four-component disk-to-process regression. No product parameters.
use super::*;

mod eos_domain;
mod examples;
#[cfg(unix)]
mod model_history;
mod recycle;
mod review;

const FEED: [(&str, &str, f64); 4] = [
    ("comp-a", "Light", 0.22),
    ("comp-b", "Medium", 0.18),
    ("comp-c", "Heavy", 0.25),
    ("comp-d", "Heaviest", 0.35),
];
const DUTY_W: f64 = 35_000.0;

fn payload() -> StoredPr76PropertyPackagePayload {
    // The package order deliberately differs from the project's sorted component IDs.
    // Only D excludes the 299 K feed used in the negative case.
    let components: Vec<_> = [
        (2, 390.0, 4_300_000.0, 0.16, 0.045, 7.0),
        (0, 195.0, 4_550_000.0, 0.015, 0.016, 3.0),
        (3, 470.0, 3_800_000.0, 0.21, 0.059, 9.0),
        (1, 300.0, 4_600_000.0, 0.09, 0.031, 5.0),
    ]
    .into_iter()
    .map(|(i, tc, pc, omega, mass, cp)| {
        let (id, name, _) = FEED[i];
        StoredPr76Component::new(
            id,
            name,
            tc,
            pc,
            omega,
            mass,
            synthetic_provenance("synthetic-pure"),
        )
        .with_ideal_gas_enthalpy(StoredComponentIdealGasEnthalpy::new(
            vec![StoredIdealGasCpSegment::nasa9_dimensionless(
                if id == "comp-d" { 300.0 } else { 250.0 },
                1000.0,
                [20_000.0, 0.0, cp, 0.003, 0.0, 0.0, 0.0],
            )],
            StoredEnthalpyReferenceState::zero_at(300.0),
            synthetic_provenance("synthetic-cp"),
        ))
    })
    .collect();
    let mut pairs = Vec::new();
    for (i, a) in components.iter().enumerate() {
        for b in &components[i + 1..] {
            pairs.push(StoredPr76BinaryInteraction::explicit_zero_assumption(
                a.id.clone(),
                b.id.clone(),
                "synthetic explicit zero baseline",
                "synthetic-v2",
            ));
        }
    }
    assert_eq!(pairs.len(), 6);
    StoredPr76PropertyPackagePayload::new(
        "synthetic-quaternary-v17",
        "2026.12.1",
        StoredGasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r")),
        components,
        pairs,
    )
}

fn query_then_prepare(f: &Fixture, temperature_k: f64) -> (Value, String) {
    let (request, fingerprint, plan) = query_project(
        f,
        acyclic_with_feed(temperature_k, &FEED),
        "doc-pr76-acyclic",
    );
    assert_eq!(plan["kind"], "acyclic_pr76");
    assert_eq!(plan["heat_duties_w"]["u-heater"], DUTY_W);
    (request, fingerprint)
}

// Fixture::v3 checks directory entries and bytes before and after every process.
fn query_project(f: &Fixture, input: StoredProjectV4, document_id: &str) -> (Value, String, Value) {
    let project = "quaternary.rfproj.json";
    let sha = save_v4_pr76(&f.root, project, input);
    let (manifest, data, fingerprint) = write_pr76_package(&f.root, "full", &payload());
    let mut request = json!({
        "schema_version": 17, "project": project,
        "property_package_manifest": manifest, "property_package_payload": data,
        "queries": [
            {"id": "flow", "query": {"kind": "results", "scope": "flow"}},
            {"id": "plan", "query": {"kind": "plan"}},
            {"id": "pkg", "query": {"kind": "property_package"}}
        ]
    });
    let (code, query) = f.v3("query", &request);
    assert_eq!(code, 0, "{query}");
    let identity = &query["project"];
    assert_eq!(identity["read_only"], false);
    assert_eq!(identity["document_id"], document_id);
    assert_eq!(identity["file_sha256"], sha);
    assert_eq!(query["queries"][0]["value"], json!({"status":"not_run"}));
    let plan = &query["queries"][1]["value"];
    assert_eq!(plan["component_ids"], json!(FEED.map(|(id, _, _)| id)));
    let package = &query["queries"][2]["value"];
    assert_eq!(package["provenance"]["payload_fingerprint"], fingerprint);
    assert_eq!(package["provenance"]["payload_schema_version"], 2);
    let components = package["components"].as_array().unwrap();
    assert_eq!(components.len(), 4);
    for (id, _, _) in FEED {
        let c = components.iter().find(|c| c["id"] == id).unwrap();
        let low = if id == "comp-d" { 300.0 } else { 250.0 };
        assert_eq!(c["ideal_gas_temperature_domain_k"], json!([low, 1000.0]));
    }
    request["expected_project"] = json!({
        "document_id": identity["document_id"], "file_sha256": identity["file_sha256"]
    });
    request["steps"] = json!([{"id": "run", "action": {"kind":"run_pr76_flow"}}]);
    request["queries"].as_array_mut().unwrap().truncate(1);
    (request, fingerprint, plan["plan"].clone())
}

#[test]
fn cli_v17_quaternary_flow_closes_component_and_energy_balances() {
    let f = Fixture::empty();
    let (request, fingerprint) = query_then_prepare(&f, 330.0);
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 0, "{reply}");
    let flow = &reply["queries"][0]["value"];
    assert_eq!(reply["steps"][0]["outcome"], "completed");
    assert_eq!(reply["steps"][0]["result"], *flow);
    assert_eq!(flow["status"], "converged");
    assert_eq!(flow["method"], "radishflow.acyclic-pr76/1");
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
    assert_acyclic_balances(flow, DUTY_W);
}

fn assert_acyclic_balances(flow: &Value, duty_w: f64) {
    let streams = &flow["streams"];
    let steps = flow["steps"].as_array().unwrap();
    assert_eq!(streams.as_object().unwrap().len(), 5);
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0]["unit_id"], "u-feed");
    assert_eq!(steps[0].get("energy_balance"), Some(&Value::Null));
    assert_eq!(streams["s-feed"]["temperature_k"], 330.0);
    assert!(streams["s-heated"]["temperature_k"].as_f64().unwrap() > 330.0);
    assert_flash_streams(streams, |id| match id {
        "s-feed" | "s-heated" => 5_000_000.0,
        _ => 2_000_000.0,
    });
    assert_material_balances(streams);
    assert_energy_balances(streams, &steps[1..], duty_w);
}

fn molar_flow(stream: &Value) -> f64 {
    stream["total_molar_flow_mol_s"].as_f64().unwrap()
}

fn enthalpy_flow(stream: &Value) -> f64 {
    molar_flow(stream) * stream["overall_molar_enthalpy_j_per_mol"].as_f64().unwrap()
}

fn component_flow(stream: &Value, id: &str) -> f64 {
    molar_flow(stream) * stream["overall_mole_fractions"][id].as_f64().unwrap()
}

fn assert_flash_streams(streams: &Value, pressure: impl Fn(&str) -> f64) {
    let fraction = |s: &str, id: &str| streams[s]["overall_mole_fractions"][id].as_f64().unwrap();
    for (s, stream) in streams.as_object().unwrap() {
        let t = stream["temperature_k"].as_f64().unwrap();
        assert!((300.0..=1000.0).contains(&t), "{s}: {t} K");
        assert_eq!(stream["pressure_pa"], pressure(s), "{s}");
        assert!(molar_flow(stream) > 0.0, "{s}");
        assert_eq!(
            stream["overall_mole_fractions"].as_object().unwrap().len(),
            FEED.len()
        );
        let mut sum = 0.0;
        for (id, _, _) in FEED {
            let x = fraction(s, id);
            assert!(x > 0.0 && x < 1.0, "{s}: {id} = {x}");
            sum += x;
        }
        assert!((sum - 1.0).abs() <= 1e-10, "{s}: sum = {sum}");
    }
    for (s, label) in [("s-vap", "vapor"), ("s-liq", "liquid")] {
        let phases = streams[s]["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 2);
        let phase = phases.iter().find(|p| p["label"] == label).unwrap();
        assert_eq!(phase["phase_fraction"], 1.0);
        assert_eq!(
            phase["mole_fractions"],
            streams[s]["overall_mole_fractions"]
        );
        assert_eq!(
            phase["molar_enthalpy_j_per_mol"],
            streams[s]["overall_molar_enthalpy_j_per_mol"]
        );
    }
    assert!(fraction("s-vap", "comp-a") > fraction("s-liq", "comp-a"));
    assert!(fraction("s-liq", "comp-d") > fraction("s-vap", "comp-d"));
}

fn assert_material_balances(streams: &Value) {
    let rate = |s: &str| molar_flow(&streams[s]);
    assert!((rate("s-vap") + rate("s-liq") - 10.0).abs() <= 1e-10);
    for (id, _, z) in FEED {
        let amount = |s: &str| component_flow(&streams[s], id);
        for s in ["s-feed", "s-heated", "s-throttled"] {
            assert!((amount(s) - 10.0 * z).abs() <= 1e-10, "{s}: {id}");
        }
        let products = amount("s-vap") + amount("s-liq");
        assert!((products - amount("s-throttled")).abs() <= 1e-10, "{id}");
        assert!((products - 10.0 * z).abs() <= 1e-10, "{id}");
    }
}

// Recompute from the streams and the specified duty, independently of reported residuals.
fn assert_energy_balances(streams: &Value, steps: &[Value], duty_w: f64) {
    let watts = |s: &str| enthalpy_flow(&streams[s]);
    let products_w = watts("s-vap") + watts("s-liq");
    assert!((products_w - watts("s-feed") - duty_w).abs() <= 1e-6);
    for (step, (unit, inlet, outlet, duty)) in steps.iter().zip([
        ("u-heater", watts("s-feed"), watts("s-heated"), duty_w),
        ("u-valve", watts("s-heated"), watts("s-throttled"), 0.0),
        ("u-flash", watts("s-throttled"), products_w, 0.0),
    ]) {
        assert_eq!(step["unit_id"], unit);
        assert_energy_balance(unit, &step["energy_balance"], inlet, outlet, duty);
    }
}

fn assert_energy_balance(unit: &str, balance: &Value, inlet: f64, outlet: f64, duty: f64) {
    assert_eq!(balance["heat_duty_w"], duty, "{unit}");
    assert!(
        (balance["inlet_enthalpy_flow_w"].as_f64().unwrap() - inlet).abs() <= 1e-6,
        "{unit}"
    );
    assert!(
        (balance["outlet_enthalpy_flow_w"].as_f64().unwrap() - outlet).abs() <= 1e-6,
        "{unit}"
    );
    let residual = outlet - inlet - duty;
    assert!(residual.abs() <= 1e-6, "{unit}: {residual} W");
    assert!(
        balance["residual_w"].as_f64().unwrap().abs() <= 1e-6,
        "{unit}"
    );
    assert!(
        balance["scaled_residual"].as_f64().unwrap().abs() <= 1e-10,
        "{unit}"
    );
}

#[test]
fn cli_v17_quaternary_rejects_missing_pair_and_same_size_tampering_before_solving() {
    let f = Fixture::empty();
    let (mut request, fingerprint) = query_then_prepare(&f, 330.0);
    let rejected = |request: &Value, kind: &str| {
        let (code, reply) = f.v3("execute", request);
        assert_eq!(code, 4, "{reply}");
        assert_eq!(reply["error"]["code"], "run_start_failed");
        assert_eq!(reply["error"]["details"]["failure_kind"], kind);
        assert_eq!(reply["steps"][0]["outcome"], "failed");
        assert!(reply["steps"][0].get("result").is_none());
        assert_eq!(reply["queries"][0]["value"], json!({"status":"not_run"}));
        reply
    };
    // Change one valid parameter while keeping the original manifest and byte count.
    let mut altered = payload();
    altered.components[0].critical_temperature_k += 1.0;
    let (_, data, altered_hash) = write_pr76_package(&f.root, "altered", &altered);
    assert_ne!(altered_hash, fingerprint);
    let original = f
        .root
        .join(request["property_package_payload"].as_str().unwrap());
    assert_eq!(
        fs::metadata(original).unwrap().len(),
        fs::metadata(f.root.join(&data)).unwrap().len()
    );
    request["property_package_payload"] = json!(data);
    rejected(&request, "integrity_mismatch");

    // Recompute each manifest so the missing pair reaches parameter validation.
    for index in 0..6 {
        let mut incomplete = payload();
        let pair = incomplete.binary_interactions.remove(index);
        let (manifest, data, _) =
            write_pr76_package(&f.root, &format!("missing-{index}"), &incomplete);
        request["property_package_manifest"] = json!(manifest);
        request["property_package_payload"] = json!(data);
        let reply = rejected(&request, "invalid_data");
        let message = reply["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(pair.component_a.as_str())
                && message.contains(pair.component_b.as_str()),
            "{message}"
        );
    }
}

#[test]
fn cli_v17_quaternary_reports_cp_domain_failure_without_stream_results() {
    let f = Fixture::empty();
    let (request, fingerprint) = query_then_prepare(&f, 299.0);
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 4, "{reply}");
    assert_eq!(reply["error"]["code"], "run_failed");
    let flow = &reply["queries"][0]["value"];
    assert_eq!(reply["steps"][0]["outcome"], "failed");
    assert_eq!(reply["steps"][0]["result"], *flow);
    assert_eq!(flow["status"], "failed");
    assert_eq!(flow["property_package"]["payload_fingerprint"], fingerprint);
    assert_eq!(flow["diagnostic"], reply["error"]["details"]["diagnostic"]);
    assert_eq!(
        flow["diagnostic"]["code"],
        "thermo.pr76.temperature_outside_cp_domain"
    );
    assert!(
        flow["diagnostic"]["message"]
            .as_str()
            .unwrap()
            .contains("comp-d")
    );
    assert!(flow.get("streams").is_none());
}
