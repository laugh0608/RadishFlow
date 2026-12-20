#[path = "v3/material.rs"]
mod material;
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

const DEVICE_PROJECT: &[u8] =
    include_bytes!("../../../../examples/flowsheets/standalone-separator-basis.rfproj.json");
const DEVICE_REQUEST: &str =
    include_str!("../../../../examples/automation/size-adopt-rate-v3.request.json");
const FLOW_REQUEST: &str =
    include_str!("../../../../examples/automation/build-feed-heater-flash-v3.request.json");

fn inventory(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let key = path.strip_prefix(root).unwrap().to_path_buf();
            if path.is_dir() {
                out.insert(key, None);
                visit(root, &path, out);
            } else {
                out.insert(key, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
impl Fixture {
    fn device_v3() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "rf-v3-device-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("device.json"), DEVICE_PROJECT).unwrap();
        fs::write(
            root.join("device.json.rfstudio-layout.json"),
            b"existing sidecar sentinel, must remain unchanged",
        )
        .unwrap();
        Self { root }
    }
    pub(super) fn v3(&self, verb: &str, request: &Value) -> (i32, Value) {
        self.v3_bytes(verb, &serde_json::to_vec_pretty(request).unwrap())
    }
    fn v3_bytes(&self, verb: &str, bytes: &[u8]) -> (i32, Value) {
        let path = self.root.join("v3 request.json");
        fs::write(&path, bytes).unwrap();
        let before = inventory(&self.root);
        let result = self.command(verb, &path);
        assert_eq!(
            inventory(&self.root),
            before,
            "CLI changed file bytes or directory entries"
        );
        result
    }
    fn query_v3(&self, project: &str, queries: Value) -> Value {
        let (code, r) = self.v3(
            "query",
            &json!({"schema_version":3,"project":project,"queries":queries}),
        );
        assert_eq!(code, 0, "{r}");
        r
    }
    fn device_request_v3(&self) -> Value {
        let mut request: Value = serde_json::from_str(DEVICE_REQUEST).unwrap();
        request["project"] = json!("device.json");
        let q = self.query_v3("device.json", json!([]));
        assert_eq!(
            request["expected_project"]["file_sha256"],
            q["project"]["file_sha256"]
        );
        request
    }
}
fn confirmation(r: &Value) -> Value {
    json!({"digest":r["error"]["details"]["confirmation_digest"]})
}
fn find_step<'a>(request: &'a mut Value, id: &str) -> &'a mut Value {
    request["steps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == id)
        .unwrap()
}

#[test]
fn v3_bundled_package_reports_load_rejections_and_replays_after_restoration() {
    let f = Fixture::empty();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let request = "automation/bundled-tp-flash.request.json";
    let index = "automation/bundled-tp-flash.index.json";
    let project = "flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json";
    for relative in [
        request,
        index,
        project,
        "sample-components/property-packages/binary-hydrocarbon-lite-v1/manifest.json",
        "sample-components/property-packages/binary-hydrocarbon-lite-v1/payload.rfpkg",
    ] {
        let dest = f.root.join(relative);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(examples.join(relative), dest).unwrap();
    }
    let execute = || {
        let before = inventory(&f.root);
        let reply = f.command("execute", &f.root.join(request));
        assert_eq!(inventory(&f.root), before);
        reply
    };
    let (code, baseline) = execute();
    assert_eq!(code, 0, "{baseline}");
    let current = &baseline["queries"][0]["value"];
    assert_eq!(current["status"], "current");
    assert_eq!(
        current["origin"]["execution"]["solver_implementation"],
        concat!(
            "rf-solver::SequentialModularSolver@",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert_eq!(
        current["origin"]["execution"]["package"]["id"],
        "binary-hydrocarbon-lite-v1"
    );
    assert!(!current["fields"].as_array().unwrap().is_empty());

    let index = f.root.join(index);
    let original = fs::read(&index).unwrap();
    let mut cache = rf_store::read_auth_cache_index(&index).unwrap();
    let record = cache.property_packages.pop().unwrap();
    write_auth_cache_index(&index, &cache).unwrap();
    let (code, missing) = execute();
    assert_eq!(code, 3, "{missing}");
    assert_eq!(
        missing["error"]["details"]["reason"],
        "cached_package_missing"
    );
    assert_eq!(missing["queries"][0]["value"]["status"], "missing");
    assert!(missing["queries"][0]["value"].get("origin").is_none());
    assert!(missing["queries"][0]["value"].get("fields").is_none());

    let mut expired = record.clone();
    expired.downloaded_at = UNIX_EPOCH;
    expired.expires_at = Some(UNIX_EPOCH);
    let mut remote_only = record;
    remote_only.source = rf_store::StoredPropertyPackageSource::RemoteEvaluationService;
    remote_only.payload_relative_path = None;
    for (record, reason) in [
        (expired, "has expired"),
        (remote_only, "requires remote evaluation"),
    ] {
        cache.property_packages = vec![record];
        write_auth_cache_index(&index, &cache).unwrap();
        let (code, reply) = execute();
        assert_eq!(code, 4, "{reply}");
        let step = &reply["steps"][0];
        let result = &reply["queries"][0]["value"];
        assert_eq!(step["terminal"], "failed");
        assert_eq!(step["reception"], "applied");
        assert_eq!(result["status"], "failed");
        assert!(result.get("fields").is_none());
        assert_eq!(
            result["origin"]["execution"]["solver_implementation"],
            "not-invoked"
        );
        assert!(result["origin"]["execution"]["package"].is_null());
        assert_eq!(step["diagnostic"], result["diagnostic"]);
        let diagnostic = &result["diagnostic"];
        assert_eq!(diagnostic["code"], "workspace.run.property_package_missing");
        assert!(
            diagnostic["message"].as_str().unwrap().contains(reason),
            "{diagnostic}"
        );
    }

    fs::write(index, original).unwrap();
    let query = f.query_v3(
        project,
        json!([{"id":"flow","query":{"kind":"results","scope":"flow"}}]),
    );
    assert_eq!(query["queries"][0]["value"]["status"], "missing");
    let (code, replay) = execute();
    assert_eq!(code, 0, "{replay}");
    assert_eq!(replay["queries"][0]["value"], *current);
}

fn flow_example() -> (Fixture, Value) {
    let f = Fixture::new();
    fs::write(
        f.root.join("basis.json"),
        include_bytes!("../../../../examples/flowsheets/binary-hydrocarbon-basis.rfproj.json"),
    )
    .unwrap();
    fs::write(
        f.root.join("basis.json.rfstudio-layout.json"),
        b"existing flow sidecar",
    )
    .unwrap();
    let mut request: Value = serde_json::from_str(FLOW_REQUEST).unwrap();
    request["project"] = json!("basis.json");
    request["flow_resources"]["auth_cache_index"] = json!("index.json");
    (f, request)
}

#[test]
fn v3_process_public_flow_example_builds_runs_and_preserves_all_input_assets() {
    let (f, request) = flow_example();
    let q = f.query_v3(
        "basis.json",
        json!([{ "id":"actions","query":{"kind":"actions","scope":"flow"}}]),
    );
    assert_eq!(
        q["project"]["file_sha256"],
        request["expected_project"]["file_sha256"]
    );
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 0, "{r}");
    assert_eq!(
        r["steps"].as_array().unwrap().len(),
        request["steps"].as_array().unwrap().len()
    );
    let result = &r["queries"][0]["value"];
    assert_eq!(result["status"], "current");
    assert_eq!(result["origin"]["execution"]["step"], "solve");
    assert_eq!(result["origin"]["execution"]["package"]["origin"], "cache");
    assert_eq!(
        r["steps"].as_array().unwrap().last().unwrap()["result"],
        *result
    );
    let variables = r["queries"][1]["value"].as_array().unwrap();
    for (field, expected, unit) in [
        ("temperature", 330.0, "K"),
        ("pressure", 90000.0, "Pa"),
        ("molar_flow", 5.0, "mol/s"),
    ] {
        let v = variables
            .iter()
            .find(|v| {
                v["variable"]["target"]["section"] == "results"
                    && v["variable"]["target"]["field"] == field
            })
            .unwrap();
        assert_eq!(v["variable"]["value"], expected);
        assert_eq!(v["variable"]["unit"], unit);
    }
    let (_, again) = f.v3("execute", &request);
    assert_eq!(again["queries"][1]["value"], r["queries"][1]["value"]);
    assert_eq!(again["queries"][0]["value"], *result);
    let loaded=f.query_v3("basis.json",json!([{ "id":"objects","query":{"kind":"objects"}},{"id":"results","query":{"kind":"results","scope":"flow"}}]));
    assert_eq!(loaded["queries"][0]["value"], json!([]));
    assert_eq!(loaded["queries"][1]["value"]["status"], "missing");
}

#[test]
fn v3_flow_results_match_per_stream_fields_until_a_later_edit() {
    let (f, mut request) = flow_example();
    // The example already queries heated_stream. Read the other three streams too.
    for step in ["feed_stream", "liquid_stream", "vapor_stream"] {
        request["queries"].as_array_mut().unwrap().push(json!({
            "id":step,
            "query":{"kind":"fields","target":{"stream":{"step":step,"output":"stream"}}}
        }));
    }
    let (code, reply) = f.v3("execute", &request);
    assert_eq!(code, 0, "{reply}");
    let result = &reply["queries"][0]["value"];
    let mut expected = reply["queries"].as_array().unwrap()[1..]
        .iter()
        .flat_map(|reply| reply["value"].as_array().unwrap())
        .filter(|row| row["variable"]["target"]["section"] == "results")
        .collect::<Vec<_>>();
    expected.sort_by_key(|row| {
        row["variable"]["target"]["object"]["stream"]
            .as_str()
            .unwrap()
    });
    assert!(!expected.is_empty());
    assert_eq!(result["fields"], json!(expected));

    let mut edit = find_step(&mut request, "flash_temperature").clone();
    edit["id"] = json!("change_after_solve");
    edit["action"]["expected_revision"]["step"] = json!("flash_pressure");
    edit["action"]["value"] = json!(281.0);
    request["steps"].as_array_mut().unwrap().push(edit);
    let (code, mut changed) = f.v3("execute", &request);
    assert_eq!(code, 0, "{changed}");
    assert_eq!(find_step(&mut changed, "solve")["result"], *result);
    let stale = &changed["queries"][0]["value"];
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["reason"], "input_changed");
    assert_eq!(stale["origin"], result["origin"]);
    assert!(stale.get("fields").is_none());
}

#[test]
fn v3_repeated_results_follow_the_current_run_even_at_the_same_revision() {
    let (f, mut request) = flow_example();
    let mut rerun = find_step(&mut request, "solve").clone();
    rerun["id"] = json!("again");
    request["steps"].as_array_mut().unwrap().push(rerun);
    request["queries"].as_array_mut().unwrap().extend([
        json!({"id":"invalid","query":{"kind":"results","scope":"project"}}),
        json!({"id":"last","query":{"kind":"results","scope":"flow"}}),
    ]);
    let (code, mut response) = f.v3("execute", &request);
    assert_eq!(code, 2);
    assert_eq!(response["error"]["query_id"], "invalid");
    let first = find_step(&mut response, "solve")["result"].clone();
    let latest = find_step(&mut response, "again")["result"].clone();
    assert_eq!(first["origin"]["revision"], latest["origin"]["revision"]);
    assert_eq!(first["origin"]["execution"]["step"], "solve");
    assert_eq!(latest["origin"]["execution"]["step"], "again");
    let replies = response["queries"].as_array().unwrap();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[0], json!({"id":"flow_results","value":latest}));
    assert_eq!(replies[1]["id"], "heated_stream");
    assert!(replies[1]["value"].is_array());
    assert_eq!(replies[2]["error"]["query_id"], "invalid");
    assert_eq!(replies[3], json!({"id":"last","value":latest}));
}

#[test]
fn v3_repeated_results_after_an_edit_preserve_the_first_receipt_and_report_rerun_failure() {
    let (f, mut request) = flow_example();
    let mut edit = find_step(&mut request, "feed_pressure").clone();
    edit["id"] = json!("lower_feed");
    edit["action"]["expected_revision"]["step"] = json!("flash_pressure");
    let mut rerun = find_step(&mut request, "solve").clone();
    rerun["id"] = json!("again");
    rerun["action"]["expected_revision"]["step"] = json!("lower_feed");
    request["steps"]
        .as_array_mut()
        .unwrap()
        .extend([edit, rerun]);
    request["queries"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"last","query":{"kind":"results","scope":"flow"}}));
    // The heater outlet is specified at 90,000 Pa.
    for (pressure, exit, status) in [(110_000., 0, "current"), (85_000., 4, "failed")] {
        find_step(&mut request, "lower_feed")["action"]["value"] = json!(pressure);
        let (code, mut response) = f.v3("execute", &request);
        assert_eq!(code, exit, "{response}");
        let first = find_step(&mut response, "solve")["result"].clone();
        let latest = find_step(&mut response, "again")["result"].clone();
        assert_eq!(first["status"], "current");
        assert!(first["fields"].is_array());
        assert_eq!(latest["status"], status);
        assert_eq!(latest["origin"]["execution"]["step"], "again");
        assert_ne!(first["origin"]["revision"], latest["origin"]["revision"]);
        assert_eq!(response["queries"][0]["value"], latest);
        assert_eq!(response["queries"][2]["value"], latest);
        if exit == 0 {
            assert_ne!(first["fields"], latest["fields"]);
        } else {
            assert!(latest.get("fields").is_none());
            assert_eq!(response["error"]["step_id"], "again");
        }
    }
}

#[test]
fn v3_process_public_device_example_reviews_replays_and_discards_on_exit() {
    let f = Fixture::device_v3();
    let mut request = f.device_request_v3();
    let (code, first) = f.v3("execute", &request);
    assert_eq!(code, 6, "{first}");
    assert_eq!(first["error"]["step_id"], "adopt");
    assert_eq!(first["steps"][6]["terminal"], "succeeded");
    let (_, again) = f.v3("execute", &request);
    assert_eq!(confirmation(&first), confirmation(&again));
    find_step(&mut request, "adopt")["confirmation"] = confirmation(&first);
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["queries"][1]["value"]["status"], "current");
    assert_eq!(r["queries"][2]["value"]["status"], "current");
    assert_eq!(
        r["queries"][2]["value"]["origin"]["execution"]["step"],
        "rate"
    );
    assert_eq!(
        r["queries"][2]["value"]["value"]["capture"]["geometry"]["adoption"]["source_task"]["data"]
            ["tag"],
        "V-101"
    );
    assert!(!f.root.join("cache").exists());
    let q = f.query_v3(
        "device.json",
        json!([{ "id":"objects","query":{"kind":"objects"}}]),
    );
    assert_eq!(q["queries"][0]["value"], json!([]));
    let path = f.root.join("device.json");
    let before = inventory(&f.root);
    let (code, r) = f.command("inspect", &path);
    assert_eq!(code, 2);
    assert_eq!(r["schema_version"], 1);
    assert_eq!(inventory(&f.root), before);
}

#[test]
fn v3_process_changed_evidence_rejects_old_confirmation_and_sequential_reviews_revalidate() {
    let f = Fixture::device_v3();
    let mut request = f.device_request_v3();
    let (_, preview) = f.v3("execute", &request);
    find_step(&mut request, "adopt")["confirmation"] = confirmation(&preview);
    let mut changed = request.clone();
    find_step(&mut changed, "source_input")["action"]["data"]["title"] =
        json!("Changed evidence description");
    let (code, r) = f.v3("execute", &changed);
    assert_eq!(code, 6);
    assert_eq!(r["error"]["code"], "confirmation_mismatch");
    assert_eq!(r["error"]["step_id"], "adopt");
    let mut source = find_step(&mut request, "source_input")["action"]["data"].clone();
    source["reference"] = json!("Post-adoption evidence update");
    request["steps"].as_array_mut().unwrap().push(json!({"id":"evidence","action":{"kind":"update_source","source":{"step":"source","output":"source"},"expected_revision":{"step":"source_input","output":"source"},"data":source}}));
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 6, "{r}");
    assert_eq!(r["error"]["step_id"], "evidence");
    find_step(&mut request, "evidence")["confirmation"] = confirmation(&r);
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["queries"][1]["value"]["status"], "stale");
    assert!(r["queries"][1]["value"].get("value").is_none());
    assert_eq!(r["queries"][2]["value"]["status"], "current");
}

#[test]
fn v3_process_strict_failures_identity_conflicts_and_unknown_capability_keep_disk_frozen() {
    let f = Fixture::device_v3();
    let request = f.device_request_v3();
    let mut conflict = request.clone();
    conflict["expected_project"]["file_sha256"] = json!("not-the-file");
    let (code, r) = f.v3("execute", &conflict);
    assert_eq!(code, 2);
    assert_eq!(r["error"]["code"], "project_conflict");
    assert_eq!(r["steps"], json!([]));
    for text in [
        r#"{"schema_version":3,"project":"device.json","queries":[],"queries":[]}"#,
        r#"{"schema_version":3,"project":"device.json","queries":[{"id":"x","query":{"kind":"objects","extra":true}}]}"#,
        r#"{"schema_version":3,"project":"device.json","queries":null}"#,
        r#"{"schema_version":3,"project":"","queries":[]}"#,
        r#"{"schema_version":3,"project":"absent.json","queries":[]}"#,
        r#"{"schema_version":3,"project":"device.json","queries":[{"id":"bad","query":{"kind":"fields","target":{"equipment":{"id":1e999}}}}]}"#,
    ] {
        let (code, r) = f.v3_bytes("query", text.as_bytes());
        assert_eq!(code, 2, "{r}");
        assert_eq!(r["steps"], json!([]));
    }
    let mut unknown: Value = serde_json::from_str(include_str!(
        "../../../../crates/rf-store/tests/fixtures/project-v3-rating.json"
    ))
    .unwrap();
    unknown["engineering"]["tasks"][0]["method"]["version"] = json!(999);
    fs::write(
        f.root.join("unknown.json"),
        serde_json::to_vec(&unknown).unwrap(),
    )
    .unwrap();
    let q = f.query_v3(
        "unknown.json",
        json!([{ "id":"objects","query":{"kind":"objects"}}]),
    );
    assert_eq!(q["project"]["read_only"], true);
    let mut request = request;
    request["project"] = json!("unknown.json");
    request["expected_project"] = json!({"document_id":q["project"]["document_id"],"file_sha256":q["project"]["file_sha256"]});
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 3);
    assert_eq!(r["error"]["code"], "read_only_project");
    assert_eq!(r["steps"], json!([]));
}

#[test]
fn v3_process_later_failure_retains_edits_and_calculation_failure_has_terminal_receipt() {
    let f = Fixture::device_v3();
    let mut request = f.device_request_v3();
    request["steps"] = json!([
        {"id":"new","action":{"kind":"create_rating_task"}},
        {"id":"bad","action":{"kind":"update_rating_labels","task":{"step":"future","output":"task"},"expected_revision":1,"data":{"tag":"X","name":"Invalid"}}},
        {"id":"future","action":{"kind":"create_rating_task"}}
    ]);
    request["queries"] = json!([{ "id":"objects","query":{"kind":"objects"}}]);
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 2);
    assert_eq!(r["error"]["code"], "unknown_reference");
    assert_eq!(r["steps"].as_array().unwrap().len(), 2);
    assert_eq!(r["queries"][0]["value"].as_array().unwrap().len(), 3);
    request["steps"] = json!([{ "id":"new","action":{"kind":"create_sizing_task"}},{"id":"size","action":{"kind":"size","task":{"step":"new","output":"task"},"expected_revision":{"step":"new","output":"task"}}}]);
    let (code, r) = f.v3("execute", &request);
    assert_eq!(code, 4);
    assert_eq!(r["steps"][1]["terminal"], "failed");
    assert_eq!(r["steps"][1]["result"]["status"], "failed");
}

#[path = "v4.rs"]
mod v4;

#[path = "v5.rs"]
mod v5;

#[path = "v6.rs"]
mod v6;

#[path = "v7.rs"]
mod v7;

#[path = "v8.rs"]
mod v8;

#[path = "v9.rs"]
mod v9;

#[path = "v10.rs"]
mod v10;

#[path = "v11.rs"]
mod v11;
mod v12;
mod v13;
mod v14;
mod v15;
mod v16;
mod v17;
