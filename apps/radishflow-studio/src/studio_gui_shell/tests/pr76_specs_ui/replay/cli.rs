//! Bind each execution to the bytes just queried, never to the example request.
use super::*;
use std::process::Command;

fn request(path: &Path, verb: &str, body: &Value, expected: i32) -> Value {
    fs::write(path, serde_json::to_vec(body).unwrap()).unwrap();
    let mut stdout = vec![];
    let mut stderr = vec![];
    let code = radishflow_studio::headless::run_cli(
        &[verb.into(), path.as_os_str().to_owned()],
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(
        code,
        expected,
        "{verb}: {}",
        String::from_utf8_lossy(&stdout)
    );
    assert!(stderr.is_empty(), "{}", String::from_utf8_lossy(&stderr));
    // Cargo supplies CARGO_BIN_EXE only to integration tests. The binary's
    // own unit tests can also verify a freshly built executable explicitly.
    if let Some(exe) = std::env::var_os("RADISHFLOW_PR76_CLI") {
        assert!(Path::new(&exe).is_absolute());
        let child = Command::new(exe)
            .args(["--headless", verb])
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(expected));
        assert!(
            child.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(child.stdout, stdout, "subprocess differed for {verb}");
    }
    serde_json::from_slice(&stdout).unwrap()
}

fn expected_project(id: &Value) -> Value {
    json!({"document_id": id["document_id"],"file_sha256": id["file_sha256"]})
}

pub(super) enum Expected<'a> {
    Completed,
    SolveFailure(&'a rf_types::RfError),
}

pub(super) fn replay(s: &Session, stale: Option<&Value>, expected: Expected<'_>) -> Value {
    let dir = s.path.parent().unwrap();
    let path = dir.join("request.json");
    let files = [
        s.path.clone(),
        studio_layout_path_for_project(&s.path),
        dir.join("full-manifest.json"),
        dir.join("full-payload.json"),
        dir.join("preferences.json"),
    ];
    let bytes = || {
        files
            .each_ref()
            .map(|p| fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
    };
    let before = bytes();
    let mut body = json!({
        "schema_version":17, "project": s.path.file_name().unwrap().to_str().unwrap(),
        "property_package_manifest":"full-manifest.json",
        "property_package_payload":"full-payload.json",
        "queries":[
            {"id":"result","query":{"kind":"results","scope":"flow"}},
            {"id":"plan","query":{"kind":"plan"}},
            {"id":"pkg","query":{"kind":"property_package"}}
        ]
    });
    let query = request(&path, "query", &body, 0);
    assert_eq!(bytes(), before);
    let doc = s.app.platform_host.document();
    let id = &query["project"];
    assert_eq!(id["project_schema_version"], 4);
    assert_eq!(id["document_id"], doc.metadata.document_id.to_string());
    assert_eq!(id["file_sha256"], rf_store::sha256_hex(&before[0]));
    assert_eq!(id["flow_revision"], doc.revision);
    assert_eq!(id["read_only"], false);
    assert_eq!(query["queries"][0]["value"], json!({"status":"not_run"}));
    let plan = &query["queries"][1]["value"];
    let sheet = &doc.flowsheet;
    assert_eq!(
        plan["method"],
        json!({"id":"radishflow.acyclic-pr76","version":1})
    );
    assert_eq!(plan["plan"]["kind"], "acyclic_pr76");
    let FlowPlanConfiguration::Pr76 { heat_duties_w } = s
        .app
        .platform_host
        .modeling_inputs()
        .workspace
        .flow_plan
        .current()
    else {
        panic!("wrong method")
    };
    assert_eq!(plan["plan"]["heat_duties_w"], json!(heat_duties_w));
    assert_eq!(
        plan["component_ids"],
        json!(sheet.components.keys().collect::<Vec<_>>())
    );
    assert_eq!(
        plan["unit_ids"],
        json!(sheet.units.keys().collect::<Vec<_>>())
    );
    assert_eq!(
        plan["stream_ids"],
        json!(sheet.streams.keys().collect::<Vec<_>>())
    );
    let package = &query["queries"][2]["value"];
    let binding = s.app.pr76_basis.binding().unwrap();
    assert_eq!(package["package_id"], sheet.property_package_id().unwrap());
    assert_eq!(
        package["provenance"]["payload_fingerprint"],
        binding.fingerprint()
    );

    body["steps"] = json!([{"id":"run","action":{"kind":"run_pr76_flow"}}]);
    body["queries"].as_array_mut().unwrap().truncate(1);
    if let Some(old) = stale {
        assert_eq!(old["document_id"], id["document_id"]);
        assert_ne!(old["file_sha256"], id["file_sha256"]);
        body["expected_project"] = expected_project(old);
        let rejected = request(&path, "execute", &body, 2);
        assert_eq!(rejected["project"], *id);
        assert_eq!(rejected["error"]["code"], "project_conflict");
        assert_eq!(rejected["steps"], json!([]));
        assert_eq!(rejected["queries"], json!([]));
        assert_eq!(bytes(), before);
    }
    body["expected_project"] = expected_project(id);
    let exit = match expected {
        Expected::Completed => 0,
        Expected::SolveFailure(_) => 4,
    };
    let reply = request(&path, "execute", &body, exit);
    assert_eq!(bytes(), before);
    assert_eq!(reply["project"], *id);
    assert_eq!(reply["steps"].as_array().unwrap().len(), 1);
    assert_eq!(reply["queries"].as_array().unwrap().len(), 1);
    let flow = &reply["queries"][0]["value"];
    let step = &reply["steps"][0];
    match expected {
        Expected::Completed => {
            assert_eq!(step["outcome"], "completed");
            assert_eq!(flow["status"], "converged");
        }
        Expected::SolveFailure(error) => {
            assert_eq!(step["outcome"], "failed");
            assert_eq!(step["error"], reply["error"]);
            assert_eq!(reply["error"]["code"], "run_failed");
            assert_eq!(flow["status"], "failed");
            assert_eq!(flow["diagnostic"], reply["error"]["details"]["diagnostic"]);
            assert_eq!(
                flow["diagnostic"]["code"],
                error.context().diagnostic_code().unwrap()
            );
            assert_eq!(flow["diagnostic"]["message"], error.message());
            assert!(flow.get("streams").is_none());
            assert!(flow.get("steps").is_none());
        }
    }
    assert_eq!(step["result"], *flow);
    assert_eq!(flow["method"], "radishflow.acyclic-pr76/1");
    for key in ["package_id", "version", "implemented_capabilities"] {
        assert_eq!(flow["property_package"][key], package[key]);
    }
    assert_eq!(
        flow["property_package"]["payload_fingerprint"],
        binding.fingerprint()
    );
    reply
}
