//! Cross-version CLI checks exercise the public one-shot dispatcher and disk boundary.
use super::*;
use std::io;

pub(super) fn request(f: &Fixture, project: &Value, steps: Value) -> Value {
    let path = f.write("project.json", project);
    json!({"schema_version":4,"project":"project.json","expected_project":{"document_id":project["document"]["metadata"]["documentId"],"file_sha256":rf_store::sha256_hex(&fs::read(path).unwrap())},"steps":steps,"queries":[]})
}
fn recycle_project(f: &Fixture, alpha: f64) -> Value {
    let mut app = crate::qs1_test_support::recycle_case(alpha);
    crate::dispatch_document_lifecycle(
        &mut app,
        crate::StudioDocumentLifecycleCommand::SaveUpgraded {
            path: f.0.join("built.json"),
        },
    )
    .unwrap();
    serde_json::from_slice(&fs::read(f.0.join("built.json")).unwrap()).unwrap()
}
pub(super) fn resources(f: &Fixture) -> Value {
    let mut index = rf_store::StoredAuthCacheIndex::new(
        "https://example.invalid",
        "v4-test",
        rf_store::StoredCredentialReference::new("test", "v4-test"),
    );
    crate::test_support::write_official_binary_hydrocarbon_cached_package(
        &f.0.join("cache"),
        &mut index,
        crate::test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID,
        std::time::SystemTime::now(),
        None,
    );
    rf_store::write_auth_cache_index(f.0.join("index.json"), &index).unwrap();
    json!({"cache_root":"cache","auth_cache_index":"index.json","package":{"kind":"preferred"}})
}

fn acyclic_request(f: &Fixture, steps: Value) -> Value {
    let project = serde_json::from_str(include_str!(
        "../../../../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json"
    ))
    .unwrap();
    let mut r = request(f, &project, steps);
    r["flow_resources"] = resources(f);
    r
}

#[derive(Default)]
struct OutputProbe {
    bytes: Vec<u8>,
    largest_write: usize,
    fail_at: Option<usize>,
    failures: usize,
    fail_flush: bool,
    flushes: usize,
}

impl Write for OutputProbe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.largest_write = self.largest_write.max(bytes.len());
        let remaining = self.fail_at.unwrap_or(usize::MAX) - self.bytes.len();
        if remaining == 0 {
            self.failures += 1;
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"));
        }
        // Short writes may even split a UTF-8 code point.
        let count = bytes.len().min(remaining).min(997);
        self.bytes.extend_from_slice(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.fail_flush {
            return Err(io::Error::other("flush unavailable"));
        }
        Ok(())
    }
}

#[test]
fn v4_execute_buffers_one_json_response_and_never_retries_after_output_failure() {
    let f = Fixture::new();
    let mut r = acyclic_request(
        &f,
        json!([{
            "id":"solve","action":{"kind":"run_flow","expected_revision":0,"expected_plan_revision":0}
        }]),
    );
    r["queries"] = json!([
        {"id":"首个错误","query":{"kind":"results","scope":"project"}},
        {"id":"查询一","query":{"kind":"results","scope":"flow"}},
        {"id":"查询二","query":{"kind":"results","scope":"flow"}},
        {"id":"查询三","query":{"kind":"results","scope":"flow"}},
        {"id":"查询四","query":{"kind":"results","scope":"flow"}}
    ]);
    let path = f.write("execute.json", &r);
    let mut response = Response::default();
    execute::file(&path, &mut response).unwrap();
    let mut expected = serde_json::to_vec_pretty(&response).unwrap();
    expected.push(b'\n');
    const BUFFER: usize = 64 * 1024;
    assert!(expected.len() > 2 * BUFFER);
    let args = [path.into_os_string()];
    let mut out = OutputProbe::default();
    let mut err = Vec::new();
    assert_eq!(execute_args(&args, &mut out, &mut err), 2);
    assert!(err.is_empty());
    assert!(out.bytes == expected);
    assert_eq!(out.flushes, 1);
    assert!(out.largest_write <= BUFFER);

    for fail_at in [Some(0), Some(BUFFER + 1), Some(expected.len() - 1), None] {
        let mut out = OutputProbe {
            fail_at,
            fail_flush: fail_at.is_none(),
            ..Default::default()
        };
        err.clear();
        assert_eq!(execute_args(&args, &mut out, &mut err), 5);
        assert!(out.bytes == expected[..fail_at.unwrap_or(expected.len())]);
        assert_eq!(out.failures, usize::from(fail_at.is_some()));
        assert_eq!(out.flushes, usize::from(fail_at.is_none()));
        let reason = if fail_at.is_some() {
            "pipe closed"
        } else {
            "flush unavailable"
        };
        assert_eq!(
            std::str::from_utf8(&err).unwrap(),
            format!("headless output failed: {reason}\n")
        );
    }
}

#[test]
fn v4_acyclic_queries_stop_sharing_after_an_input_edit_or_failed_run() {
    let f = Fixture::new();
    let mut r = acyclic_request(&f, json!([]));
    r["queries"] = json!([{"id":"flow","query":{"kind":"results","scope":"flow"}}]);
    let solve = json!({"id":"solve","action":{
        "kind":"run_flow","expected_revision":0,"expected_plan_revision":0
    }});
    let lower = json!({"id":"lower","action":{
        "kind":"write","expected_revision":0,"value":85000.0,
        "target":{"object":{"unit":{"id":"feed-1"}},"section":"inputs","field":"outlet_pressure"}
    }});
    let rerun = json!({"id":"again","action":{
        "kind":"run_flow","expected_revision":1,"expected_plan_revision":0
    }});
    for (steps, status) in [
        (json!([solve]), "current"),
        (json!([solve, lower]), "stale"),
        (json!([solve, lower, rerun]), "failed"),
    ] {
        r["steps"] = steps;
        let mut response = Response::default();
        execute::file(&f.write("execute.json", &r), &mut response).unwrap();
        let shared = matches!(response.queries[0].value, Some(QueryValue::StepResult(_)));
        assert_eq!(shared, status == "current");
        let wire = serde_json::to_value(&response).unwrap();
        assert_eq!(wire["steps"][0]["result"]["status"], "current");
        let result = &wire["queries"][0]["value"];
        assert_eq!(result["status"], status);
        assert_eq!(result["fields"].is_array(), shared);
        if status == "failed" {
            assert_eq!(wire["error"]["step_id"], "again");
            assert_eq!(result, &wire["steps"][2]["result"]);
        }
    }
}

#[test]
fn v4_bundled_recycle_queries_keep_failure_separate_from_successful_runs() {
    let examples =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/automation");
    for (file, last_id, status) in [
        ("stop-recycle-feeds-v4.request.json", "empty", "failed"),
        (
            "restart-recycle-feed-v4.request.json",
            "restored",
            "current",
        ),
    ] {
        let mut response = Response::default();
        execute::file(&examples.join(file), &mut response).unwrap();
        assert!(
            matches!(response.queries[1].value, Some(QueryValue::StepResult(_))),
            "{file}"
        );
        let wire = serde_json::to_value(&response).unwrap();
        let steps = wire["steps"].as_array().unwrap();
        assert_eq!(steps[0]["result"]["status"], "current");
        assert_eq!(steps[2]["result"]["status"], "current");
        let last = steps.last().unwrap();
        assert_eq!(last["id"], last_id);
        let flow = &wire["queries"][1]["value"];
        assert_eq!(flow, &last["result"]);
        assert_eq!(flow["status"], status);
        assert_eq!(flow["origin"]["execution"]["step"], last_id);
        assert_eq!(flow["fields"].is_array(), status == "current");
        assert_eq!(flow["diagnostic_evidence"].is_object(), status == "failed");
    }
}

#[test]
fn only_v4_shares_current_receipts_in_the_planned_dispatcher() {
    check_partitioned_receipts(0.6, Status::Ok);
}

#[test]
fn only_v4_shares_the_failed_partitioned_run_in_the_planned_dispatcher() {
    check_partitioned_receipts(0.99, Status::Failed);
}

fn repeated_partitioned_request(f: &Fixture, alpha: f64) -> Value {
    let project = recycle_project(f, alpha);
    let mut r = request(
        f,
        &project,
        json!([{"id":"solve","action":{
            "kind":"run_flow","expected_revision":project["document"]["revision"],"expected_plan_revision":0
        }}]),
    );
    r["flow_resources"] = resources(f);
    r["queries"] = json!([
        {"id":"a","query":{"kind":"results","scope":"flow"}},
        {"id":"plan","query":{"kind":"results","scope":"flow_plan"}},
        {"id":"b","query":{"kind":"results","scope":"flow"}}
    ]);
    r
}

fn check_partitioned_receipts(alpha: f64, expected: Status) {
    let f = Fixture::new();
    let mut r = repeated_partitioned_request(&f, alpha);
    for version in [4, 5, 6, 7, 10, 11, 12, 16] {
        r["schema_version"] = json!(version);
        let mut response = Response::default();
        execute::file(&f.write("execute.json", &r), &mut response).unwrap();
        assert_eq!(
            response.status, expected,
            "v{version}: {:?}",
            response.error
        );
        assert!(matches!(
            response.queries[1].value,
            Some(QueryValue::Owned(_))
        ));
        for index in [0, 2] {
            assert_eq!(
                matches!(
                    response.queries[index].value,
                    Some(QueryValue::StepResult(_))
                ),
                version == 4,
                "v{version}"
            );
        }
        let wire = serde_json::to_value(&response).unwrap();
        let result = &wire["steps"][0]["result"];
        if expected == Status::Ok {
            assert!(response.error.is_none());
            assert_eq!(result["execution_kind"], "partitioned_sm");
        } else {
            assert_eq!(wire["error"]["step_id"], "solve");
            assert_eq!(result["status"], "failed");
            assert_eq!(
                result["diagnostic_evidence"]["failure_kind"],
                "iteration_limit"
            );
            assert!(result.get("fields").is_none());
        }
        assert_eq!(wire["queries"][0]["value"], *result);
        assert_eq!(wire["queries"][2]["value"], *result);
    }
}

#[test]
fn v4_skips_receipt_reuse_when_the_partitioned_solver_never_ran() {
    let f = Fixture::new();
    let request = repeated_partitioned_request(&f, 0.6);
    let mut index = rf_store::read_auth_cache_index(f.0.join("index.json")).unwrap();
    let package = &mut index.property_packages[0];
    package.downloaded_at = std::time::UNIX_EPOCH;
    package.expires_at = Some(std::time::UNIX_EPOCH);
    rf_store::write_auth_cache_index(f.0.join("expired.json"), &index).unwrap();

    for (key, path, error, status) in [
        (
            "auth_cache_index",
            "absent.json",
            "run_start_failed",
            "missing",
        ),
        ("cache_root", "absent", "run_start_failed", "failed"),
        ("auth_cache_index", "expired.json", "run_failed", "failed"),
    ] {
        let mut r = request.clone();
        r["flow_resources"][key] = json!(path);
        let mut response = Response::default();
        execute::file(&f.write("execute.json", &r), &mut response).unwrap();
        assert_eq!(response.status, Status::Failed);
        let wire = serde_json::to_value(&response).unwrap();
        assert_eq!(wire["error"]["code"], error, "{path}");
        let flow = &wire["steps"][0]["result"];
        assert_eq!(flow["status"], status);
        assert!(flow.get("diagnostic_evidence").is_none());
        assert!(flow.get("fields").is_none());
        let execution = &flow["origin"]["execution"];
        if error == "run_failed" {
            // An execution and a matching run_failed alone do not prove solver evidence.
            assert_eq!(execution["step"], "solve");
            assert_eq!(execution["solver_implementation"], "not-invoked");
        } else {
            assert!(execution.is_null());
        }
        for index in [0, 2] {
            assert!(matches!(
                response.queries[index].value,
                Some(QueryValue::Owned(_))
            ));
            assert_eq!(wire["queries"][index]["value"], *flow);
        }
    }
}

#[test]
fn v4_real_recycle_keeps_file_identity_and_returns_typed_verified_blocks() {
    let f = Fixture::new();
    let project = recycle_project(&f, 0.6);
    let revision = project["document"]["revision"].as_u64().unwrap();
    let mut r = request(
        &f,
        &project,
        json!([{"id":"solve","action":{"kind":"run_flow","expected_revision":revision,"expected_plan_revision":0}}]),
    );
    r["flow_resources"] = resources(&f);
    r["queries"] = json!([{"id":"plan","query":{"kind":"results","scope":"flow_plan"}},{"id":"result","query":{"kind":"results","scope":"flow"}}]);
    let before = fs::read(f.0.join("project.json")).unwrap();
    let cache_before = fs::read(f.0.join("index.json")).unwrap();
    let (code, result) = f.execute(&r);
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["schema_version"], 4);
    assert_eq!(result["project"]["project_schema_version"], 4);
    let flow = &result["queries"][1]["value"];
    assert_eq!(flow["status"], "current");
    assert_eq!(flow["execution_kind"], "partitioned_sm");
    assert_eq!(flow["blocks"].as_array().unwrap().len(), 5);
    assert_eq!(flow["costs"]["local_unit_calls"], 102);
    let recycle = flow["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["kind"] == "recycle")
        .unwrap();
    assert_eq!(recycle["recycle"]["iteration_evaluations"], 48);
    assert_eq!(recycle["recycle"]["verification_evaluations"], 1);
    assert_eq!(
        flow["origin"]["execution"]["plan"]["method"],
        "radishflow.partitioned-sm/1"
    );
    assert!(
        flow["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row.to_string().contains("s-recycle"))
    );
    assert_eq!(fs::read(f.0.join("project.json")).unwrap(), before);
    assert_eq!(fs::read(f.0.join("index.json")).unwrap(), cache_before);
    r["steps"].as_array_mut().unwrap().push(json!({"id":"change","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.acyclic-sm/1"}}}));
    let (code, result) = f.execute(&r);
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["queries"][1]["value"]["status"], "stale");
    assert!(result["queries"][1]["value"].get("fields").is_none());
    // The historical protocol refuses this project before the missing cache is touched.
    r["schema_version"] = json!(3);
    r["steps"] = json!([]);
    r.as_object_mut().unwrap().remove("flow_resources");
    r["queries"] = json!([]);
    let (_, result) = f.execute(&r);
    assert_eq!(result["error"]["code"], "unsupported_capability");
    assert!(result["steps"].as_array().unwrap().is_empty());
}
#[test]
fn v4_plan_receipts_conflicts_and_in_memory_version_are_separate_from_file_version() {
    let f = Fixture::new();
    let project = empty_project();
    let mut r = request(
        &f,
        &project,
        json!([
            {"id":"plan","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.partitioned-sm/1","acceptance_contract_version":1,"temperature_k":300,"pressure_pa":650000,"max_iteration_evaluations":500,"tears":[]}}},
            {"id":"split","action":{"kind":"create_unit","expected_revision":0,"unit_kind":"splitter"}},
            {"id":"alpha","action":{"kind":"write","expected_revision":{"step":"split","output":"document"},"target":{"object":{"unit":{"step":"split","output":"unit"}},"section":"inputs","field":"outlet_a_split_fraction"},"value":0.6}},
            {"id":"same","action":{"kind":"configure_flow_plan","expected_plan_revision":{"step":"plan","output":"plan"},"plan":{"method":"radishflow.acyclic-sm/1"}}},
            {"id":"conflict","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.acyclic-sm/1"}}}
        ]),
    );
    r["queries"] = json!([{"id":"plan","query":{"kind":"results","scope":"flow_plan"}}]);
    let (code, result) = f.execute(&r);
    assert_eq!(code, 2, "{result}");
    assert_eq!(result["error"]["step_id"], "conflict");
    assert_eq!(result["project"]["project_schema_version"], 1);
    assert_eq!(
        result["project"]["in_memory_required_project_schema_version"],
        4
    );
    assert_eq!(result["steps"][2]["outcome"], "committed");
    assert_eq!(result["queries"][0]["value"]["plan_revision"], 2);
}
#[test]
fn v4_confirmation_is_versioned_repeatable_and_includes_plan_actions() {
    let f = Fixture::new();
    let mut r = request(
        &f,
        &empty_project(),
        json!([
            {"id":"source","action":{"kind":"create_source"}},
            {"id":"delete","action":{"kind":"delete_equipment_record","target":{"source":{"step":"source","output":"source"}},"expected_revision":{"step":"source","output":"source"}}}
        ]),
    );
    let (code, result) = f.execute(&r);
    assert_eq!(code, 6, "{result}");
    let digest = result["error"]["details"]["confirmation_digest"].clone();
    assert!(
        digest
            .as_str()
            .unwrap()
            .starts_with("headless-v4-confirm-v1:")
    );
    let (_, again) = f.execute(&r);
    assert_eq!(again["error"]["details"]["confirmation_digest"], digest);
    r["steps"][1]["confirmation"] = json!({"digest":digest});
    let (code, result) = f.execute(&r);
    assert_eq!(code, 0, "{result}");
    r["steps"].as_array_mut().unwrap().insert(1,json!({"id":"plan","action":{"kind":"configure_flow_plan","expected_plan_revision":0,"plan":{"method":"radishflow.acyclic-sm/1"}}}));
    let (code, result) = f.execute(&r);
    assert_eq!(code, 6, "{result}");
    assert_eq!(result["error"]["code"], "confirmation_mismatch");
}
#[test]
fn v4_failed_run_has_only_diagnostic_evidence_and_unknown_capabilities_are_readonly() {
    let f = Fixture::new();
    let mut p = recycle_project(&f, 0.99);
    let mut r = request(
        &f,
        &p,
        json!([{"id":"solve","action":{"kind":"run_flow","expected_revision":p["document"]["revision"],"expected_plan_revision":0}}]),
    );
    r["flow_resources"] = resources(&f);
    r["queries"] = json!([{"id":"r","query":{"kind":"results","scope":"flow"}}]);
    let (code, result) = f.execute(&r);
    assert_eq!(code, 4, "{result}");
    let result = &result["queries"][0]["value"];
    assert_eq!(result["status"], "failed");
    assert!(result.get("fields").is_none());
    assert_eq!(
        result["diagnostic_evidence"]["failure_kind"],
        "iteration_limit"
    );
    assert_eq!(
        result["diagnostic_evidence"]["costs"]["iteration_evaluations"],
        500
    );
    p["requiredCapabilities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"future","version":1}));
    f.write("project.json", &p);
    let (code,result)=f.query(json!({"schema_version":4,"project":"project.json","queries":[{"id":"p","query":{"kind":"results","scope":"flow_plan"}}]}));
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["project"]["read_only"], true);
    assert_eq!(result["queries"][0]["value"]["read_only"], true);
    assert!(result["queries"][0]["value"].get("configuration").is_none());
}
