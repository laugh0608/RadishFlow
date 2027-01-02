//! Fresh CLI processes replay only eligible, on-disk authoring snapshots.
//! Fixture::v3 compares the entire temporary tree before and after each call,
//! including the case, layout, history, upgrade backup, input and package.
use super::{FEED, Fixture, Value, fs, json, payload, write_pr76_package};
use radishflow_studio::pr76_workbench::{
    Command::*,
    EquipmentMode,
    EquipmentTarget::{Duty, Pressure},
    FeedTarget, GraphView, ModelVersion,
    PlacementKind::*,
    PreflightStatus, ResultsView, RunMode, TopologyEdit,
};
use std::{collections::BTreeMap, path::PathBuf};
use workbench::{Client, endpoint};

mod compare;
mod heater;
mod workbench;

struct History {
    feed: String,
    heater: String,
    versions: [ModelVersion; 6],
    baseline: ResultsView,
    high: ResultsView,
}

fn train(f: &Fixture) -> (Client, History) {
    let mut c = Client::attach(f);
    c.send(CreateBlankCase {
        name: "独立复算".into(),
    });
    let first = c.place(Feed, 0., 0.);
    let heater = c.place(Heater, 200., 0.);
    let stream = c.wire(&first, "outlet", Some(&heater));
    let partial = c.freeze("续建");
    let partial_graph = c.graph().clone();
    c = c.reopen(f);
    assert_eq!(c.graph(), &partial_graph);
    c.blocked(PreflightStatus::Missing);
    c.bind(vec!["comp-b".into(), "comp-d".into()]);
    let subset = c.freeze("组分子集");
    c.bind(FEED.map(|(id, _, _)| id.into()).into());
    let valve = c.place(Valve, 400., 0.);
    let drum = c.place(FlashDrum, 600., 0.);
    let side_feed = c.place(Feed, 0., 160.);
    let side_heater = c.place(Heater, 200., 160.);
    let next = c.place(Feed, 0., -160.);
    c.wire(&heater, "outlet", Some(&valve));
    c.wire(&valve, "outlet", Some(&drum));
    c.wire(&drum, "liquid", None);
    c.wire(&drum, "vapor", None);
    c.wire(&side_feed, "outlet", Some(&side_heater));
    c.wire(&side_heater, "outlet", None);
    c.feed(&first, ["22", "18", "25", "35"]);
    c.feed(&side_feed, ["20", "25", "20", "35"]);
    c.specify(&valve, Pressure, "2 MPa");
    c.mode(&drum, EquipmentMode::Adiabatic);
    c.specify(&drum, Pressure, "2 MPa");
    for (id, duty) in [(&heater, "35 kW"), (&side_heater, "25 kW")] {
        c.mode(id, EquipmentMode::Duty);
        c.specify(id, Duty, duty);
    }
    c.edit(TopologyEdit::DeleteUnit { unit_id: first });
    c.edit(TopologyEdit::Bind {
        stream_id: stream.clone(),
        source: endpoint(&next, "outlet"),
        sink: Some(endpoint(&heater, "inlet")),
    });
    c.blocked(PreflightStatus::Review);
    let review = c.freeze("换源待复核");
    assert_eq!(review.inputs.review_streams, std::slice::from_ref(&stream));
    let row = &c.view.controls.basis.as_ref().unwrap().reviews[0];
    assert_eq!(row.stream_id, stream);
    c.send(ConfirmFeedReview {
        review_id: row.review_id.clone().unwrap(),
    });
    assert!(c.view.controls.can_resume && c.view.result.is_none());
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    c.send(ResumeAuto);
    let base_result = c.view.result.as_ref().unwrap().readings.clone();
    let baseline = c.freeze("35 kW");
    assert_eq!(review.sha256, baseline.sha256);
    assert!(baseline.inputs.review_streams.is_empty());
    let revision = c.graph().revision;
    c.specify(&heater, Duty, "40 kW");
    let high_result = c.view.result.as_ref().unwrap().readings.clone();
    assert_eq!(revision, c.graph().revision);
    let high = c.freeze("40 kW");
    assert_ne!(high.sha256, baseline.sha256);
    c.feed_cell(&next, FeedTarget::Temperature, "299");
    c.apply(&next);
    assert_eq!(
        c.view.issue.as_ref().unwrap().code,
        "thermo.pr76.temperature_outside_cp_domain"
    );
    let failure = c.freeze("Cp 越界");
    (
        c,
        History {
            feed: next,
            heater,
            versions: [partial, subset, review, baseline, high, failure],
            baseline: base_result,
            high: high_result,
        },
    )
}

fn checked_body(f: &Fixture, c: &Client, v: &ModelVersion) -> (PathBuf, Value) {
    let active = c.library().active.as_ref().unwrap();
    let dir = PathBuf::from("cases").join(format!("case-{}", active.case_id));
    let raw = fs::read(f.root.join(&dir).join("case.json")).unwrap();
    let index: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(index["schemaVersion"], 7);
    assert_eq!(index["caseId"], active.case_id);
    assert_eq!(index["documentId"], c.graph().document_id);
    let row = &index["versions"][v.number as usize - 1];
    assert_eq!(row["snapshotId"], v.snapshot_id);
    assert_eq!(row["number"], v.number);
    assert_eq!(row["parentSnapshotId"], json!(v.parent_snapshot_id));
    assert_eq!(row["sha256"], v.sha256);
    assert_eq!(row["reviewStreams"], json!(v.inputs.review_streams));
    let working = &index["working"];
    assert_eq!(working["baseSnapshotId"], v.snapshot_id);
    assert_eq!(working["sha256"], row["sha256"]);
    assert_eq!(working["reviewStreams"], row["reviewStreams"]);
    assert_eq!(index["requirements"], row["requirements"]);
    let req = &row["requirements"];
    assert_eq!(req["methodId"], v.inputs.method_id);
    assert_eq!(req["methodVersion"], v.inputs.method_version);
    let package = &req["package"];
    if let Some(id) = &v.inputs.package_id {
        let bound = c.view.package.bound.as_ref().unwrap();
        assert_eq!(id, &bound.package_id);
        assert_eq!(package["packageId"], *id);
        assert_eq!(package["packageVersion"], bound.version);
        assert_eq!(package["payloadFingerprint"], bound.fingerprint);
        assert_eq!(package["componentIds"], json!(v.inputs.component_ids));
    } else {
        assert_eq!(req.get("package"), Some(&Value::Null));
        assert!(c.view.package.bound.is_none());
    }
    let path = dir.join(format!("work-{}.rfproj.json", v.sha256));
    let bytes = fs::read(f.root.join(&path)).unwrap();
    assert_eq!(rf_store::sha256_hex(&bytes), v.sha256);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["schemaVersion"], req["schemaVersion"]);
    assert_eq!(body["requiredCapabilities"], req["requiredCapabilities"]);
    assert_eq!(
        body["document"]["metadata"]["documentId"],
        index["documentId"]
    );
    assert_eq!(body["document"]["revision"], c.graph().revision);
    let flow = &body["document"]["flowsheet"];
    assert_eq!(
        flow["thermo"]["property_package_id"],
        json!(v.inputs.package_id)
    );
    assert_eq!(
        flow["units"].as_object().unwrap().len(),
        v.inputs.unit_count
    );
    assert_eq!(
        flow["streams"].as_object().unwrap().len(),
        v.inputs.stream_count
    );
    assert_eq!(
        flow["components"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        v.inputs.component_ids
    );
    for s in &c.graph().streams {
        let saved = &flow["streams"][&s.id];
        assert_eq!(saved["id"], s.id);
        assert_eq!(saved["phases"], json!([]));
        if let Some(input) = &s.feed {
            assert_eq!(
                saved["total_molar_flow_mol_s"],
                input.total_molar_flow_mol_s
            );
            assert_eq!(
                saved["overall_mole_fractions"],
                json!(input.overall_mole_fractions)
            );
        }
    }
    for u in &c.graph().units {
        let saved = &flow["units"][&u.id];
        assert_eq!(saved["kind"], u.kind);
        assert_eq!(
            saved["parameters"]["outlet_pressure_pa"],
            json!(u.outlet_pressure_pa)
        );
        assert_eq!(
            saved["parameters"]["outlet_temperature_k"],
            json!(u.outlet_temperature_k)
        );
        for p in &u.ports {
            let port = saved["ports"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["name"] == p.name)
                .unwrap();
            assert_eq!(port["stream_id"], json!(p.stream_id));
            assert_eq!(port["direction"], p.direction.as_str());
        }
    }
    (path, body)
}

fn plan_matches(plan: &Value, graph: &GraphView, body: &Value, v: &ModelVersion) {
    let ids = |mut ids: Vec<String>| {
        ids.sort();
        json!(ids)
    };
    assert_eq!(
        plan["unit_ids"],
        ids(graph.units.iter().map(|u| u.id.clone()).collect())
    );
    assert_eq!(
        plan["stream_ids"],
        ids(graph.streams.iter().map(|s| s.id.clone()).collect())
    );
    assert_eq!(plan["component_ids"], json!(v.inputs.component_ids));
    assert_eq!(plan["required_capabilities"], body["requiredCapabilities"]);
    let stored = &body["simulation"]["steadyStatePlan"];
    assert_eq!(plan["method"], stored["method"]);
    assert_eq!(plan["method"]["id"], v.inputs.method_id);
    assert_eq!(plan["method"]["version"], v.inputs.method_version);
    let duties: BTreeMap<_, _> = graph
        .units
        .iter()
        .filter_map(|u| u.heat_duty_w.map(|w| (&u.id, w)))
        .collect();
    assert_eq!(plan["plan"]["kind"], "acyclic_pr76");
    assert_eq!(plan["plan"]["heat_duties_w"], stored["pr76"]["heatDutiesW"]);
    assert_eq!(plan["plan"]["heat_duties_w"], json!(duties));
}

// CLI v17 does not read case.json. Eligibility is checked by the host before
// issuing any request, even for a file shared by V3 and V4.
fn replay(f: &Fixture, c: &mut Client, v: &ModelVersion, previous: Option<&ModelVersion>) {
    c.restore(v);
    run_saved(f, c, v, previous, None);
}

fn run_saved(
    f: &Fixture,
    c: &mut Client,
    v: &ModelVersion,
    previous: Option<&ModelVersion>,
    expected_failure: Option<&str>,
) -> Value {
    let (path, body) = checked_body(f, c, v);
    let controls = &c.view.controls;
    assert!(controls.can_resume && !controls.dirty && controls.reviewing_saved);
    assert_eq!(
        controls.preflight.as_ref().unwrap().status,
        PreflightStatus::Ready
    );
    assert!(v.inputs.review_streams.is_empty());
    c.send(ResumeAuto);

    let mut request = json!({
        "schema_version": 17, "project": path,
        "property_package_manifest":"full-manifest.json",
        "property_package_payload":"full-payload.json",
        "queries":[
            {"id":"flow","query":{"kind":"results","scope":"flow"}},
            {"id":"plan","query":{"kind":"plan"}},
            {"id":"pkg","query":{"kind":"property_package"}}
        ]
    });
    let (code, query) = f.v3("query", &request);
    assert_eq!(code, 0, "{query}");
    let identity = &query["project"];
    assert_eq!(identity["document_id"], c.graph().document_id);
    assert_eq!(identity["file_sha256"], v.sha256);
    assert_eq!(identity["flow_revision"], c.graph().revision);
    assert_eq!(identity["read_only"], false);
    assert_eq!(query["queries"][0]["value"], json!({"status":"not_run"}));
    plan_matches(&query["queries"][1]["value"], c.graph(), &body, v);
    let pkg = &query["queries"][2]["value"];
    let source = &pkg["provenance"];
    assert_eq!(pkg["package_id"], json!(v.inputs.package_id));
    assert_eq!(pkg["version"], json!(v.inputs.package_version));
    assert_eq!(
        source["payload_fingerprint"],
        json!(v.inputs.payload_fingerprint)
    );
    assert_eq!(source["payload_schema_version"], 2);

    request["queries"].as_array_mut().unwrap().truncate(1);
    request["steps"] = json!([{"id":"solve","action":{"kind":"run_pr76_flow"}}]);
    request["expected_project"] = json!({
        "document_id":identity["document_id"], "file_sha256":identity["file_sha256"]
    });
    if let Some(previous) = previous {
        let mut stale = request.clone();
        stale["expected_project"]["file_sha256"] = json!(previous.sha256);
        let (code, rejected) = f.v3("execute", &stale);
        assert_eq!(code, 2, "{rejected}");
        assert_eq!(rejected["error"]["stage"], "project");
        assert_eq!(rejected["error"]["code"], "project_conflict");
        assert_eq!(rejected["steps"], json!([]));
        assert_eq!(rejected["queries"], json!([]));
    }
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(reply["project"], *identity);
    let flow = &reply["queries"][0]["value"];
    assert_eq!(reply["steps"][0]["result"], *flow);
    assert_eq!(flow["method"], "radishflow.acyclic-pr76/1");
    let used = &flow["property_package"];
    for key in [
        "package_id",
        "version",
        "implemented_capabilities",
        "equation_variant",
        "mixing_rule",
    ] {
        assert_eq!(used[key], pkg[key]);
    }
    for key in [
        "payload_fingerprint",
        "thermo_implementation",
        "flash_implementation",
    ] {
        assert!(source[key].is_string());
        assert_eq!(used[key], source[key]);
    }
    if let Some(expected_code) = expected_failure {
        assert_eq!(code, 4, "{reply}");
        assert_eq!(reply["error"]["stage"], "step");
        assert_eq!(reply["error"]["code"], "run_failed");
        assert_eq!(flow["status"], "failed");
        let issue = c.view.issue.as_ref().unwrap();
        assert_eq!(issue.code, expected_code);
        assert_eq!(flow["diagnostic"]["code"], issue.code);
        assert!(flow.get("streams").is_none() && c.view.result.is_none());
        assert_eq!(c.view.controls.mode, RunMode::Paused);
    } else {
        assert_eq!(code, 0, "{reply}");
        assert!(c.view.issue.is_none());
        compare::converged(c.graph(), &c.view.result.as_ref().unwrap().readings, flow);
    }
    flow.clone()
}

#[test]
fn authoring_snapshots_replay_with_per_version_eligibility_and_actual_ids() {
    let f = Fixture::empty();
    write_pr76_package(&f.root, "full", &payload());
    let (
        c,
        History {
            feed,
            heater,
            versions,
            baseline: original,
            high: increased,
        },
    ) = train(&f);
    let [partial, subset, review, baseline, high, failure] = &versions;
    let mut c = c.reopen(&f);
    assert_eq!(
        c.library().model_history.as_ref().unwrap().versions[1..],
        versions
    );
    for (version, status) in [
        (partial, PreflightStatus::Missing),
        (subset, PreflightStatus::Unsupported),
        (review, PreflightStatus::Review),
    ] {
        c.restore(version);
        checked_body(&f, &c, version);
        c.blocked(status);
    }
    replay(&f, &mut c, baseline, None);
    assert_eq!(c.view.result.as_ref().unwrap().readings, original);
    assert_eq!(
        c.graph()
            .units
            .iter()
            .find(|u| u.id == heater)
            .unwrap()
            .heat_duty_w,
        Some(35_000.)
    );
    let revision = c.graph().revision;
    replay(&f, &mut c, high, Some(baseline));
    assert_eq!(c.view.result.as_ref().unwrap().readings, increased);
    assert_eq!(
        c.graph()
            .units
            .iter()
            .find(|u| u.id == heater)
            .unwrap()
            .heat_duty_w,
        Some(40_000.)
    );
    assert_eq!(c.graph().revision, revision);
    c.restore(failure);
    run_saved(
        &f,
        &mut c,
        failure,
        Some(high),
        Some("thermo.pr76.temperature_outside_cp_domain"),
    );
    assert_eq!(c.view.issue.as_ref().unwrap().unit_ids, [feed]);
}
