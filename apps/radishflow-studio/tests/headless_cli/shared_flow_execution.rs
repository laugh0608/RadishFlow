use super::*;
use radishflow_studio::{
    PropertyPackageCacheRoot, WorkspaceExecutionOutcome, WorkspaceRunCommand, WorkspaceRunOwner,
    WorkspaceRunPackageSelection, WorkspaceRunSubmission, WorkspaceRunSummary,
    WorkspaceSolveTrigger,
};
use rf_ffi::RfFfiStatus;
use rf_model::MaterialStreamState;
use rf_ui::{AppState, FlowResultRecord, FlowRunDisposition, RunStatus, latest_snapshot};
use std::ffi::{CStr, c_void};
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

#[path = "shared_flow_execution/dual_feed.rs"]
mod dual_feed;
#[path = "shared_flow_execution/recycle_history.rs"]
mod recycle_history;
#[path = "shared_flow_execution/v4_streams.rs"]
mod v4_streams;

const PACKAGE: &str = test_support::OFFICIAL_BINARY_HYDROCARBON_PACKAGE_ID;
const PROJECT: &str = "工程 example.rfproj.json";

struct NativeEngine(*mut c_void);

impl NativeEngine {
    fn new() -> Self {
        let mut engine = ptr::null_mut();
        assert_eq!(
            unsafe { rf_ffi::engine_create(&mut engine) },
            RfFfiStatus::Ok
        );
        Self(engine.cast())
    }

    fn register_package(&self, manifest: &Path, payload: &Path) -> RfFfiStatus {
        let manifest = manifest.to_str().unwrap();
        let payload = payload.to_str().unwrap();
        unsafe {
            rf_ffi::property_package_load_from_files(
                self.0.cast(),
                manifest.as_ptr(),
                manifest.len(),
                payload.as_ptr(),
                payload.len(),
            )
        }
    }

    fn load(&self, project: &[u8]) {
        assert_eq!(
            unsafe { rf_ffi::flowsheet_load_json(self.0.cast(), project.as_ptr(), project.len()) },
            RfFfiStatus::Ok,
        );
    }

    fn solve(&self, package: &str) -> RfFfiStatus {
        unsafe { rf_ffi::flowsheet_solve(self.0.cast(), package.as_ptr(), package.len()) }
    }

    fn snapshot(&self) -> Value {
        let mut output = ptr::null_mut();
        let status = unsafe { rf_ffi::flowsheet_get_snapshot_json(self.0.cast(), &mut output) };
        assert_eq!(status, RfFfiStatus::Ok);
        unsafe { read_owned_json(output) }
    }

    fn error(&self) -> Value {
        let mut output = ptr::null_mut();
        let status = unsafe { rf_ffi::engine_last_error_json(self.0.cast(), &mut output) };
        assert_eq!(status, RfFfiStatus::Ok);
        unsafe { read_owned_json(output) }
    }
}

impl Drop for NativeEngine {
    fn drop(&mut self) {
        unsafe { rf_ffi::engine_destroy(self.0.cast()) }
    }
}

// The ABI returns an owned NUL-terminated UTF-8 string on success.
unsafe fn read_owned_json(output: *mut std::ffi::c_char) -> Value {
    assert!(!output.is_null());
    let bytes = unsafe { CStr::from_ptr(output) }.to_bytes().to_vec();
    unsafe { rf_ffi::rf_string_free(output) };
    serde_json::from_slice(&bytes).unwrap()
}

fn run_studio(f: &Fixture) -> AppState {
    let mut app = load_project_app_state(&f.root.join(PROJECT)).unwrap();
    let mut owner = WorkspaceRunOwner::new();
    run_studio_worker(f, &mut owner, &mut app);
    assert!(owner.try_close().is_ok());
    app
}

fn submit_studio_worker(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    app: &mut AppState,
) -> WorkspaceRunSubmission {
    let index = rf_store::read_auth_cache_index(f.root.join("index.json")).unwrap();
    owner
        .submit_cached(
            app,
            PropertyPackageCacheRoot::persistent(f.root.join("cache")),
            &index,
            &WorkspaceRunCommand::new(
                WorkspaceSolveTrigger::Manual,
                WorkspaceRunPackageSelection::Explicit(PACKAGE.into()),
            ),
            SystemTime::now(),
        )
        .unwrap()
}

fn run_studio_worker(
    f: &Fixture,
    owner: &mut WorkspaceRunOwner,
    app: &mut AppState,
) -> WorkspaceRunSummary {
    let submission = submit_studio_worker(f, owner, app);
    let WorkspaceRunSubmission::Accepted(id) = submission else {
        panic!("expected an accepted worker, got {submission:?}");
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let completion = loop {
        if let Some(completion) = owner.poll(app, SystemTime::now()) {
            break completion;
        }
        assert!(Instant::now() < deadline, "worker did not finish");
        std::thread::yield_now();
    };
    assert_eq!(completion.run_id, id);
    assert_eq!(completion.disposition, FlowRunDisposition::Applied);
    assert!(matches!(
        completion.outcome,
        WorkspaceExecutionOutcome::Succeeded | WorkspaceExecutionOutcome::Failed,
    ));
    completion
}

fn package_paths(f: &Fixture) -> (PathBuf, PathBuf, String) {
    let index = rf_store::read_auth_cache_index(f.root.join("index.json")).unwrap();
    let record = &index.property_packages[0];
    let root = f.root.join("cache");
    let payload = record.payload_path_under(&root).unwrap();
    let fingerprint = rf_store::property_package_payload_integrity(
        &rf_store::read_property_package_payload(&payload).unwrap(),
    )
    .unwrap()
    .hash;
    (record.manifest_path_under(root), payload, fingerprint)
}

fn write_cached_payload(
    f: &Fixture,
    manifest_path: &Path,
    payload_path: &Path,
    payload: &rf_store::StoredPropertyPackagePayload,
) {
    let integrity = rf_store::property_package_payload_integrity(payload).unwrap();
    rf_store::write_property_package_payload(payload_path, payload).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(manifest_path).unwrap();
    manifest.hash = integrity.hash.clone();
    manifest.size_bytes = integrity.size_bytes;
    rf_store::write_property_package_manifest(manifest_path, &manifest).unwrap();
    let index_path = f.root.join("index.json");
    let mut index = rf_store::read_auth_cache_index(&index_path).unwrap();
    index.property_packages[0].hash = integrity.hash;
    index.property_packages[0].size_bytes = integrity.size_bytes;
    write_auth_cache_index(index_path, &index).unwrap();
}

fn result_target(stream: &MaterialStreamState, field: Value) -> Value {
    json!({"object":{"stream":stream.id},"section":"results","field":field})
}

fn assert_read(row: &Value, target: &Value, value: Option<f64>, unit: &str) {
    assert_eq!(row["target"], *target);
    assert_si_value(row["value"].as_f64(), value);
    assert_eq!(row["unit"], unit);
    if value.is_some() {
        assert_eq!(row["source"]["kind"], "solve_result");
    }
}

fn assert_si_value(actual: Option<f64>, expected: Option<f64>) {
    match (actual, expected) {
        (Some(actual), Some(expected)) => {
            // Parsing the two JSON projections can round by a few ULPs.
            let tolerance = 8.0 * f64::EPSILON * actual.abs().max(expected.abs()).max(1.0);
            assert!(
                (actual - expected).abs() <= tolerance,
                "{actual} != {expected}"
            );
        }
        _ => assert_eq!(actual, expected),
    }
}

#[test]
fn studio_cli_and_c_abi_agree_on_legacy_flow_values() {
    let f = Fixture::new();
    let native = NativeEngine::new();
    let (manifest, payload, fingerprint) = package_paths(&f);
    assert_eq!(
        native.register_package(&manifest, &payload),
        RfFfiStatus::Ok
    );
    let path = f.root.join(PROJECT);
    let mut project = rf_store::read_project_file(&path).unwrap();

    for version in [1, 2] {
        project.schema_version = version;
        if version == 2 {
            project.presentation.display_units = rf_types::units::DisplayUnitSet::engineering();
        }
        rf_store::write_project_file(&path, &project).unwrap();
        let original = fs::read(&path).unwrap();
        native.load(&original);
        assert_eq!(native.solve(PACKAGE), RfFfiStatus::Ok);
        let native_result = native.snapshot();
        assert_eq!(native_result["status"], "converged");
        let streams: Vec<MaterialStreamState> =
            serde_json::from_value(native_result["streams"].clone()).unwrap();
        let app = run_studio(&f);
        let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
            panic!("expected an accepted acyclic result");
        };
        assert_eq!(studio.status, RunStatus::Converged);
        let origin = studio.origin.as_ref().unwrap().execution().unwrap();
        assert_eq!(
            origin.package.as_ref().unwrap().payload_fingerprint,
            fingerprint
        );
        assert_eq!(studio.streams.len(), streams.len());
        assert_eq!(
            native_result["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|step| step["unitId"].as_str().unwrap())
                .collect::<Vec<_>>(),
            studio
                .steps
                .iter()
                .map(|step| step.unit_id.as_str())
                .collect::<Vec<_>>(),
        );
        assert_eq!(
            native_result["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|diagnostic| diagnostic["code"].as_str().unwrap())
                .collect::<Vec<_>>(),
            studio
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code.as_str())
                .collect::<Vec<_>>(),
        );
        let mut reads = Vec::new();
        for stream in &streams {
            let ui = studio
                .streams
                .iter()
                .find(|ui| ui.stream_id == stream.id)
                .unwrap();
            assert_si_value(Some(ui.temperature_k), Some(stream.temperature_k));
            assert_si_value(Some(ui.pressure_pa), Some(stream.pressure_pa));
            assert_si_value(
                Some(ui.total_molar_flow_mol_s),
                Some(stream.total_molar_flow_mol_s),
            );
            reads.extend([
                (
                    result_target(stream, json!("temperature")),
                    Some(stream.temperature_k),
                    "K",
                ),
                (
                    result_target(stream, json!("pressure")),
                    Some(stream.pressure_pa),
                    "Pa",
                ),
                (
                    result_target(stream, json!("molar_flow")),
                    Some(stream.total_molar_flow_mol_s),
                    "mol/s",
                ),
            ]);
            assert_eq!(
                ui.overall_mole_fractions.len(),
                stream.overall_mole_fractions.len()
            );
            for (component, x) in &stream.overall_mole_fractions {
                assert_si_value(
                    Some(
                        ui.overall_mole_fractions
                            .iter()
                            .find(|(id, _)| id == component.as_str())
                            .unwrap()
                            .1,
                    ),
                    Some(*x),
                );
                reads.push((
                    result_target(stream, json!({"mole_fraction":component})),
                    Some(*x),
                    "mol/mol",
                ));
            }
            assert_eq!(ui.phases.len(), stream.phases.len());
            for phase in &stream.phases {
                let label = phase.label.as_str();
                let ui_phase = ui.phases.iter().find(|ui| ui.label == label).unwrap();
                assert_si_value(Some(ui_phase.phase_fraction), Some(phase.phase_fraction));
                assert_si_value(
                    ui_phase.molar_enthalpy_j_per_mol,
                    phase.molar_enthalpy_j_per_mol,
                );
                reads.extend([
                    (
                        result_target(stream, json!({"phase_fraction":phase.label})),
                        Some(phase.phase_fraction),
                        "mol/mol",
                    ),
                    (
                        result_target(stream, json!({"phase_molar_enthalpy":phase.label})),
                        phase.molar_enthalpy_j_per_mol,
                        "J/mol",
                    ),
                ]);
                assert_eq!(ui_phase.composition.len(), phase.mole_fractions.len());
                for (component, x) in &phase.mole_fractions {
                    assert_si_value(
                        Some(
                            ui_phase
                                .composition
                                .iter()
                                .find(|(id, _)| id == component.as_str())
                                .unwrap()
                                .1,
                        ),
                        Some(*x),
                    );
                    reads.push((result_target(stream, json!({"phase_mole_fraction":{"phase":phase.label,"component":component}})), Some(*x), "mol/mol"));
                }
            }
        }

        let mut request = f.request();
        request["package_id"] = json!(PACKAGE);
        request["writes"] = json!([]);
        request["reads"] = json!(
            reads
                .iter()
                .map(|(target, _, _)| target)
                .collect::<Vec<_>>()
        );
        let (code, cli) = f.run(&request);
        assert_eq!(code, 0, "{cli}");
        assert_eq!(cli["status"], "ok");
        assert_eq!(cli["package_id"], PACKAGE);
        let rows = cli["variables"].as_array().unwrap();
        assert_eq!(rows.len(), reads.len());
        for (row, (target, value, unit)) in rows.iter().zip(&reads) {
            assert_read(row, target, *value, unit);
        }
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

const FLASH_MIXER: &[u8] = include_bytes!(
    "../../../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json"
);
const FLASH_MIXER_RUN: &str =
    include_str!("../../../../examples/automation/run-feed-flash-mixer-v4.request.template.json");

fn flash_mixer_request(f: &Fixture, template: &str) -> Value {
    let mut request: Value = serde_json::from_str(template).unwrap();
    assert_eq!(
        request["project"],
        "../flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json"
    );
    assert_eq!(
        request["expected_project"]["file_sha256"],
        rf_store::sha256_hex(FLASH_MIXER)
    );
    fs::write(f.root.join(PROJECT), FLASH_MIXER).unwrap();
    request["project"] = json!(PROJECT);
    request["flow_resources"]["cache_root"] = json!("cache");
    request["flow_resources"]["auth_cache_index"] = json!("index.json");
    request
}

#[test]
fn studio_and_cli_v4_agree_on_recombined_flash_outlets() {
    let f = Fixture::new();
    let request = flash_mixer_request(&f, FLASH_MIXER_RUN);
    let app = run_studio(&f);
    let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
        panic!("expected an accepted acyclic result");
    };
    let (code, response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["schema_version"], 4);
    let plan = &response["queries"][0]["value"];
    assert_eq!(plan["ready"], true);
    assert_eq!(plan["configuration"]["method"], "radishflow.acyclic-sm/1");
    let result = &response["queries"][1]["value"];
    assert_eq!(result, &response["steps"][0]["result"]);
    assert_eq!(result["origin"]["revision"], 2);
    assert_flash_mixer_fields(studio, result, 1, None);
    let (code, reopened) = f.v3(
        "query",
        &json!({
            "schema_version":4, "project":PROJECT, "queries": request["queries"]
        }),
    );
    assert_eq!(code, 0, "{reopened}");
    assert_eq!(reopened["queries"][1]["value"]["status"], "missing");
    assert_eq!(fs::read(f.root.join(PROJECT)).unwrap(), FLASH_MIXER);
}

#[test]
fn cli_v4_reports_mixer_pressure_conflict_and_only_publishes_a_new_solve_after_repair() {
    let f = Fixture::new();
    let mut base = flash_mixer_request(&f, FLASH_MIXER_RUN);
    let pressure = |id: &str, unit: &str, revision: u64, pa: u64| {
        json!({"id":id, "action":{
            "kind":"write", "expected_revision":revision,
            "target":{"object":{"unit":{"id":unit}}, "section":"inputs","field":"outlet_pressure"},
            "value":pa
        }})
    };
    let run = |revision: u64| {
        json!({"id":"rerun","action":{
            "kind":"run_flow","expected_revision":revision,"expected_plan_revision":0
        }})
    };
    base["steps"]
        .as_array_mut()
        .unwrap()
        .push(pressure("lower_flash", "flash-1", 2, 100_000));
    let execute = |extra: Vec<Value>, expected_exit: i32| {
        let mut request = base.clone();
        request["steps"].as_array_mut().unwrap().extend(extra);
        let (code, response) = f.v3("execute", &request);
        assert_eq!(code, expected_exit, "{}", response["error"]);
        assert_eq!(response["steps"][0]["result"]["status"], "current");
        assert_eq!(response["steps"][1]["after_revision"], 3);
        assert_eq!(response["queries"][0]["value"]["ready"], true);
        response
    };
    let assert_stale = |response: &Value| {
        let result = &response["queries"][1]["value"];
        assert_eq!(result["status"], "stale");
        assert_eq!(result["origin"]["revision"], 2);
        assert_eq!(result["reason"], "input_changed");
        assert!(result.get("fields").is_none());
    };
    assert_stale(&execute(vec![], 0));

    // A failed run ends this request. Its later write must not silently repair the model.
    let repair = pressure("repair", "mixer-1", 3, 100_000);
    let failed = execute(vec![run(3), repair.clone()], 4);
    assert_eq!(failed["error"]["code"], "run_failed");
    assert_eq!(failed["steps"].as_array().unwrap().len(), 3);
    let result = &failed["queries"][1]["value"];
    assert_eq!(result, &failed["steps"][2]["result"]);
    assert_eq!(result["status"], "failed");
    assert!(result.get("fields").is_none());
    let diagnostic = &result["diagnostic"];
    assert_eq!(diagnostic["document_revision"], 3);
    assert_eq!(diagnostic["code"], "solver.step.parameter");
    assert_eq!(diagnostic["unit_ids"], json!(["mixer-1"]));
    assert_eq!(
        diagnostic["ports"],
        json!([
            {"unit_id":"mixer-1","port":"outlet"},
            {"unit_id":"mixer-1","port":"inlet_a"},
            {"unit_id":"mixer-1","port":"inlet_b"}
        ])
    );
    let streams = [
        "stream-flash-1-liquid",
        "stream-flash-1-vapor",
        "stream-mixer-1-outlet",
    ];
    assert_eq!(diagnostic["stream_ids"], json!(streams));

    let rejected = execute(vec![pressure("repair", "mixer-1", 3, 100_001)], 3);
    assert_eq!(rejected["error"]["code"], "action_rejected");
    assert_eq!(rejected["error"]["details"]["reason"], "invalid_input");
    assert_stale(&rejected);
    let edited = execute(vec![repair.clone()], 0);
    assert_eq!(edited["steps"][2]["after_revision"], 4);
    assert_stale(&edited);
    let solved = execute(vec![repair, run(4)], 0);
    let result = &solved["queries"][1]["value"];
    assert_eq!(result, &solved["steps"][3]["result"]);
    assert_eq!(result["origin"]["revision"], 4);

    // Keep the original Feed and change only the two units and their outlet templates.
    let reference = Fixture::new();
    let mut project: rf_store::StoredProjectFile = serde_json::from_slice(FLASH_MIXER).unwrap();
    let flow = &mut project.document.flowsheet;
    for id in ["flash-1", "mixer-1"] {
        let unit = flow.units.get_mut(&rf_types::UnitId::new(id)).unwrap();
        unit.parameters.outlet_pressure_pa = Some(100_000.0);
    }
    for id in streams {
        let stream = flow.streams.get_mut(&rf_types::StreamId::new(id)).unwrap();
        stream.pressure_pa = 100_000.0;
    }
    rf_store::write_project_file(reference.root.join(PROJECT), &project).unwrap();
    let app = run_studio(&reference);
    let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
        panic!("expected the repaired Mixer to solve");
    };
    assert_flash_mixer_fields(studio, result, 2, Some("stream-flash-1-liquid"));
}

#[test]
fn cli_v4_flash_pressure_sweep_matches_fresh_studio_runs_without_carrying_old_phases() {
    let f = Fixture::new();
    let mut request = flash_mixer_request(
        &f,
        include_str!(
            "../../../../examples/automation/sweep-feed-flash-mixer-pressure-v4.request.template.json"
        ),
    );
    let (code, mut response) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", response["error"]);
    let steps = response["steps"].as_array().unwrap();
    assert_eq!(
        response["queries"][1]["value"],
        steps.last().unwrap()["result"]
    );
    assert_eq!(fs::read(f.root.join(PROJECT)).unwrap(), FLASH_MIXER);

    // Compare each in-memory CLI solve against a fresh, independently loaded Studio case.
    let reference = Fixture::new();
    let path = reference.root.join(PROJECT);
    for (id, pressure, revision, sequence, zero_outlet) in [
        ("two_phase", 650_000.0, 2, 1, None),
        ("vapor_only", 100_000.0, 5, 2, Some("stream-flash-1-liquid")),
        (
            "liquid_only",
            1_000_000.0,
            8,
            3,
            Some("stream-flash-1-vapor"),
        ),
        ("restored", 650_000.0, 11, 4, None),
    ] {
        let step = steps.iter().find(|s| s["id"] == id).unwrap();
        assert_eq!(step["terminal"], "succeeded");
        let result = &step["result"];
        assert_eq!(result["origin"]["execution"]["step"], id);
        assert_eq!(result["origin"]["revision"], revision);

        let mut project: rf_store::StoredProjectFile = serde_json::from_slice(FLASH_MIXER).unwrap();
        let flow = &mut project.document.flowsheet;
        for unit in flow.units.values_mut() {
            unit.parameters.outlet_pressure_pa = Some(pressure);
        }
        for stream in flow.streams.values_mut() {
            stream.pressure_pa = pressure;
        }
        rf_store::write_project_file(&path, &project).unwrap();
        let app = run_studio(&reference);
        let Some(FlowResultRecord::Acyclic(studio)) = latest_snapshot(&app.workspace) else {
            panic!("expected an acyclic result at {pressure} Pa");
        };
        assert_flash_mixer_fields(studio, result, sequence, zero_outlet);
    }

    // Reading the four receipts needs no extra copy of the restored result.
    assert_eq!(request["queries"][0]["query"]["scope"], "flow_plan");
    request["queries"].as_array_mut().unwrap().truncate(1);
    response["queries"].as_array_mut().unwrap().truncate(1);
    let (code, plan_only) = f.v3("execute", &request);
    assert_eq!(code, 0, "{}", plan_only["error"]);
    assert_eq!(plan_only, response);
}

fn assert_flash_mixer_fields(
    studio: &rf_ui::SolveSnapshot,
    result: &Value,
    sequence: u64,
    zero_outlet: Option<&str>,
) {
    assert_eq!(studio.streams.len(), 4);
    assert_acyclic_fields(studio, result, sequence, zero_outlet);
}

fn assert_acyclic_fields(
    studio: &rf_ui::SolveSnapshot,
    result: &Value,
    sequence: u64,
    zero_outlet: Option<&str>,
) {
    assert_eq!(studio.status, RunStatus::Converged);
    assert_eq!(result["status"], "current");
    assert_eq!(result["execution_kind"], "acyclic_sm");
    // Acyclic v4 exposes fields by target. Compare the actual SI values, independent of row order.
    let rows = result["fields"].as_array().unwrap();
    let mut checked = 0;
    for stream in &studio.streams {
        if Some(stream.stream_id.as_str()) == zero_outlet {
            assert_eq!(stream.total_molar_flow_mol_s, 0.0);
            assert!(stream.phases.is_empty());
        } else {
            assert!(stream.total_molar_flow_mol_s > 0.0);
            assert!(!stream.phases.is_empty());
        }
        let mut check = |field: Value, value: Option<f64>, unit: &str| {
            let target =
                json!({"object":{"stream":stream.stream_id},"section":"results","field":field});
            let row = rows
                .iter()
                .map(|r| &r["variable"])
                .find(|v| v["target"] == target)
                .unwrap_or_else(|| panic!("missing {target}"));
            assert_eq!(row["state"], "valid");
            assert_eq!(row["source"]["revision"], result["origin"]["revision"]);
            assert_eq!(row["source"]["sequence"], sequence);
            assert_read(row, &target, value, unit);
            checked += 1;
        };
        check(json!("temperature"), Some(stream.temperature_k), "K");
        check(json!("pressure"), Some(stream.pressure_pa), "Pa");
        check(
            json!("molar_flow"),
            Some(stream.total_molar_flow_mol_s),
            "mol/s",
        );
        for (component, fraction) in &stream.overall_mole_fractions {
            check(
                json!({"mole_fraction":component}),
                Some(*fraction),
                "mol/mol",
            );
        }
        for phase in &stream.phases {
            check(
                json!({"phase_fraction":phase.label}),
                Some(phase.phase_fraction),
                "mol/mol",
            );
            check(
                json!({"phase_molar_enthalpy":phase.label}),
                phase.molar_enthalpy_j_per_mol,
                "J/mol",
            );
            for (component, fraction) in &phase.composition {
                check(
                    json!({"phase_mole_fraction":{"phase":phase.label,"component":component}}),
                    Some(*fraction),
                    "mol/mol",
                );
            }
        }
    }
    assert_eq!(rows.len(), checked);
}

#[test]
fn studio_cli_and_c_abi_preserve_connection_failure_targets() {
    let f = Fixture::new();
    let native = NativeEngine::new();
    let (manifest, payload, _) = package_paths(&f);
    assert_eq!(
        native.register_package(&manifest, &payload),
        RfFfiStatus::Ok
    );

    for (project, expected_status, expected_code) in [
        (
            include_bytes!("../../../../examples/flowsheets/failures/self-loop-cycle.rfproj.json")
                .as_slice(),
            RfFfiStatus::InvalidInput,
            "solver.topological_ordering.self_loop_cycle",
        ),
        (
            include_bytes!(
                "../../../../examples/flowsheets/failures/unbound-inlet-port.rfproj.json"
            )
            .as_slice(),
            RfFfiStatus::InvalidConnection,
            "solver.connection_validation.unbound_inlet_port",
        ),
    ] {
        fs::write(f.root.join(PROJECT), project).unwrap();
        native.load(project);
        assert_eq!(native.solve(PACKAGE), expected_status);
        let native_error = native.error();
        assert_eq!(native_error["diagnosticCode"], expected_code);

        let app = run_studio(&f);
        let studio = app
            .workspace
            .solve_session
            .latest_diagnostic
            .as_ref()
            .unwrap();
        assert_eq!(studio.primary_code.as_deref(), Some(expected_code));
        assert!(latest_snapshot(&app.workspace).is_none());
        let units = json!(studio.related_unit_ids);
        let streams = json!(studio.related_stream_ids);
        let ports = &studio.related_port_targets;
        assert!(!ports.is_empty());
        assert_eq!(native_error["relatedUnitIds"], units);
        assert_eq!(native_error["relatedStreamIds"], streams);
        assert_eq!(
            native_error["relatedPortTargets"],
            json!(
                ports
                    .iter()
                    .map(|p| json!({"unitId":p.unit_id,"portName":p.port_name}))
                    .collect::<Vec<_>>()
            )
        );

        let mut request = f.request();
        request["document_id"] = json!(app.workspace.document.metadata.document_id.as_str());
        request["package_id"] = json!(PACKAGE);
        request["writes"] = json!([]);
        let (code, cli) = f.run(&request);
        assert_eq!(code, 4, "{cli}");
        assert_eq!(cli["status"], "failed");
        let diagnostic = &cli["diagnostic"];
        assert_eq!(diagnostic["code"], expected_code);
        assert_eq!(diagnostic["unit_ids"], units);
        assert_eq!(diagnostic["stream_ids"], streams);
        assert_eq!(
            diagnostic["ports"],
            json!(
                ports
                    .iter()
                    .map(|p| json!({"unit_id":p.unit_id,"port":p.port_name}))
                    .collect::<Vec<_>>()
            )
        );
        assert_eq!(cli["variables"], json!([]));
    }
}

#[test]
fn studio_cli_and_c_abi_locate_long_cycle_inlets_without_downstream_targets() {
    use rf_model::{UnitNode, UnitPort};
    use rf_types::{DiagnosticPortTarget, PortDirection, PortKind};

    let f = Fixture::new();
    let mut project = rf_store::parse_project_file_json(include_str!(
        "../../../../examples/flowsheets/failures/self-loop-cycle.rfproj.json"
    ))
    .unwrap();
    let flow = &mut project.document.flowsheet;
    let loop_template = flow.streams[&"stream-loop".into()].clone();
    for id in ["stream-heater", "stream-valve", "stream-branch-out"] {
        let mut stream = loop_template.clone();
        stream.id = id.into();
        stream.name = id.into();
        flow.insert_stream(stream).unwrap();
    }
    let flash = flow.units.get_mut(&"flash-1".into()).unwrap();
    flash
        .ports
        .iter_mut()
        .find(|port| port.name == "inlet")
        .unwrap()
        .stream_id = Some("stream-valve".into());
    for (id, kind, inlet, outlet) in [
        ("heater-1", "heater", "stream-loop", "stream-heater"),
        ("valve-1", "valve", "stream-heater", "stream-valve"),
        ("cooler-1", "cooler", "stream-vapor", "stream-branch-out"),
    ] {
        flow.insert_unit(UnitNode::new(
            id,
            id,
            kind,
            vec![
                UnitPort::new(
                    "inlet",
                    PortDirection::Inlet,
                    PortKind::Material,
                    Some(inlet.into()),
                ),
                UnitPort::new(
                    "outlet",
                    PortDirection::Outlet,
                    PortKind::Material,
                    Some(outlet.into()),
                ),
            ],
        ))
        .unwrap();
    }
    let path = f.root.join(PROJECT);
    rf_store::write_project_file(&path, &project).unwrap();
    let project_bytes = fs::read(&path).unwrap();
    let expected_code = "solver.topological_ordering";
    let expected_units = json!(["cooler-1", "flash-1", "heater-1", "valve-1"]);
    let expected_streams = json!(["stream-heater", "stream-loop", "stream-valve"]);
    let expected_ports = [
        DiagnosticPortTarget::new("valve-1", "inlet"),
        DiagnosticPortTarget::new("heater-1", "inlet"),
        DiagnosticPortTarget::new("flash-1", "inlet"),
    ];

    let native = NativeEngine::new();
    let (manifest, payload, _) = package_paths(&f);
    assert_eq!(
        native.register_package(&manifest, &payload),
        RfFfiStatus::Ok
    );
    native.load(&project_bytes);
    assert_eq!(native.solve(PACKAGE), RfFfiStatus::InvalidInput);
    let native_error = native.error();
    assert_eq!(native_error["diagnosticCode"], expected_code);
    assert_eq!(native_error["relatedUnitIds"], expected_units);
    assert_eq!(native_error["relatedStreamIds"], expected_streams);
    assert_eq!(
        native_error["relatedPortTargets"],
        json!(
            expected_ports
                .iter()
                .map(|port| json!({"unitId": port.unit_id, "portName": port.port_name}))
                .collect::<Vec<_>>()
        )
    );

    let studio = run_studio(&f);
    assert!(latest_snapshot(&studio.workspace).is_none());
    let diagnostic = studio.workspace.solve_session.latest_diagnostic.unwrap();
    assert_eq!(diagnostic.primary_code.as_deref(), Some(expected_code));
    assert_eq!(json!(diagnostic.related_unit_ids), expected_units);
    assert_eq!(json!(diagnostic.related_stream_ids), expected_streams);
    assert_eq!(diagnostic.related_port_targets, expected_ports);
    let notice = rf_ui::run_panel_failure_notice(
        diagnostic.primary_message,
        diagnostic.primary_code.as_deref(),
        diagnostic.related_unit_ids.first(),
        diagnostic.related_stream_ids.first(),
        &diagnostic.related_port_targets,
    );
    let action = notice.recovery_action.expect("cycle inspector navigation");
    assert_eq!(
        action.target_unit_id.as_ref(),
        Some(&expected_ports[0].unit_id)
    );
    assert_eq!(action.target_port_name.as_deref(), Some("inlet"));
    assert!(action.mutation.is_none());

    let request = json!({
        "schema_version": 3,
        "project": PROJECT,
        "expected_project": {
            "document_id": project.document.metadata.document_id,
            "file_sha256": rf_store::sha256_hex(&project_bytes),
        },
        "flow_resources": {
            "cache_root": "cache",
            "auth_cache_index": "index.json",
            "package": {"kind": "explicit", "package_id": PACKAGE},
        },
        "steps": [{"id": "solve", "action": {
            "kind": "run_flow", "expected_revision": project.document.revision,
        }}],
        "queries": [{"id": "results", "query": {"kind": "results", "scope": "flow"}}],
    });
    let request_path = f.root.join("cycle diagnostics v3.json");
    fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
    let (code, cli) = f.command("execute", &request_path);
    assert_eq!(code, 4, "{cli}");
    let result = &cli["queries"][0]["value"];
    assert_eq!(result["status"], "failed");
    assert!(result.get("fields").is_none());
    let cli_diagnostic = &result["diagnostic"];
    assert_eq!(cli_diagnostic["code"], expected_code);
    assert_eq!(cli_diagnostic["unit_ids"], expected_units);
    assert_eq!(cli_diagnostic["stream_ids"], expected_streams);
    assert_eq!(
        cli_diagnostic["ports"],
        json!(
            expected_ports
                .iter()
                .map(|port| json!({"unit_id": port.unit_id, "port": port.port_name}))
                .collect::<Vec<_>>()
        )
    );
    assert_eq!(fs::read(path).unwrap(), project_bytes);
}

#[test]
fn studio_cli_and_c_abi_preserve_feed_composition_failure_stream() {
    let f = Fixture::new();
    let mut project = rf_store::parse_project_file_json(include_str!(
        "../../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json"
    ))
    .unwrap();
    let composition = &mut project
        .document
        .flowsheet
        .streams
        .get_mut(&"stream-feed-b".into())
        .unwrap()
        .overall_mole_fractions;
    composition.remove(&"ethane".into());
    composition.insert("methane".into(), 1.0);
    let path = f.root.join(PROJECT);
    rf_store::write_project_file(&path, &project).unwrap();
    let project_bytes = fs::read(&path).unwrap();

    let expected_code = "solver.step.execution";
    let expected_unit_ids = json!(["feed-b"]);
    let expected_stream_ids = json!(["stream-feed-b"]);

    let native = NativeEngine::new();
    let (manifest, payload, _) = package_paths(&f);
    assert_eq!(
        native.register_package(&manifest, &payload),
        RfFfiStatus::Ok
    );
    native.load(&project_bytes);
    assert_eq!(native.solve(PACKAGE), RfFfiStatus::InvalidInput);
    let native_error = native.error();
    assert_eq!(native_error["diagnosticCode"], expected_code);
    assert_eq!(native_error["relatedUnitIds"], expected_unit_ids);
    assert_eq!(native_error["relatedStreamIds"], expected_stream_ids);

    let app = run_studio(&f);
    assert!(latest_snapshot(&app.workspace).is_none());
    let studio = app.workspace.solve_session.latest_diagnostic.unwrap();
    assert_eq!(studio.primary_code.as_deref(), Some(expected_code));
    assert_eq!(json!(studio.related_unit_ids), expected_unit_ids);
    assert_eq!(json!(studio.related_stream_ids), expected_stream_ids);

    let request = json!({
        "schema_version": 3,
        "project": PROJECT,
        "expected_project": {
            "document_id": project.document.metadata.document_id,
            "file_sha256": rf_store::sha256_hex(&project_bytes),
        },
        "flow_resources": {
            "cache_root": "cache",
            "auth_cache_index": "index.json",
            "package": {"kind": "explicit", "package_id": PACKAGE},
        },
        "steps": [{"id": "solve", "action": {
            "kind": "run_flow", "expected_revision": project.document.revision,
        }}],
        "queries": [{"id": "results", "query": {"kind": "results", "scope": "flow"}}],
    });
    let request_path = f.root.join("feed composition v3.json");
    fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
    let (code, cli) = f.command("execute", &request_path);
    assert_eq!(code, 4, "{cli}");
    let result = &cli["queries"][0]["value"];
    assert_eq!(result["status"], "failed");
    assert!(result.get("fields").is_none());
    let diagnostic = &result["diagnostic"];
    assert_eq!(diagnostic["code"], expected_code);
    assert_eq!(diagnostic["unit_ids"], expected_unit_ids);
    assert_eq!(diagnostic["stream_ids"], expected_stream_ids);
    assert_eq!(fs::read(path).unwrap(), project_bytes);
}

// Enable only on targets verified to reproduce the near-dew saturation-pressure rounding.
#[cfg(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "windows",
        target_env = "msvc",
        any(target_arch = "aarch64", target_arch = "x86_64")
    ),
    all(
        target_os = "linux",
        any(target_env = "gnu", target_env = "musl"),
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
))]
#[test]
fn cli_v3_and_c_abi_preserve_uncertain_phase_fraction_diagnostics_and_recover() {
    use rf_store::StoredAntoineCoefficients;

    for (feed_pressure_pa, failed_unit) in [(1_000.0, "feed-1"), (1_100.0, "flash-1")] {
        let f = Fixture::new();
        let project_path = f.root.join(PROJECT);
        let mut project = rf_store::read_project_file(&project_path).unwrap();
        let flow = &mut project.document.flowsheet;
        flow.units.remove(&"heater-1".into()).unwrap();
        flow.streams.remove(&"stream-heated".into()).unwrap();
        let feed = flow.streams.get_mut(&"stream-feed".into()).unwrap();
        feed.temperature_k = 300.0;
        feed.pressure_pa = feed_pressure_pa;
        feed.total_molar_flow_mol_s = 10.0;
        feed.overall_mole_fractions = [("methane".into(), 0.5), ("ethane".into(), 0.5)].into();
        let flash = flow.units.get_mut(&"flash-1".into()).unwrap();
        flash
            .ports
            .iter_mut()
            .find(|port| port.name == "inlet")
            .unwrap()
            .stream_id = Some("stream-feed".into());
        flash.parameters.outlet_temperature_k = Some(300.0);
        flash.parameters.outlet_pressure_pa = Some(1_000.0);
        rf_store::write_project_file(&project_path, &project).unwrap();
        let project_bytes = fs::read(&project_path).unwrap();

        let (manifest, payload_path, _) = package_paths(&f);
        let mut control = rf_store::read_property_package_payload(&payload_path).unwrap();
        let mut uncertain = control.clone();
        for (id, control_a, uncertain_b) in [
            ("methane", 3.7388384414414975, 65.86046756755061),
            ("ethane", 2.640186152773388, 273.80462173553434),
        ] {
            control
                .components
                .iter_mut()
                .find(|component| component.id.as_str() == id)
                .unwrap()
                .antoine = Some(StoredAntoineCoefficients::new(control_a, 1_000.0, 0.0));
            uncertain
                .components
                .iter_mut()
                .find(|component| component.id.as_str() == id)
                .unwrap()
                .antoine = Some(StoredAntoineCoefficients::new(0.625, uncertain_b, 0.0));
        }

        let request = json!({
            "schema_version": 3,
            "project": PROJECT,
            "expected_project": {
                "document_id": project.document.metadata.document_id,
                "file_sha256": rf_store::sha256_hex(&project_bytes),
            },
            "flow_resources": {
                "cache_root": "cache",
                "auth_cache_index": "index.json",
                "package": {"kind": "explicit", "package_id": PACKAGE},
            },
            "steps": [{"id": "solve", "action": {
                "kind": "run_flow", "expected_revision": project.document.revision,
            }}],
            "queries": [{"id": "results", "query": {"kind": "results", "scope": "flow"}}],
        });
        let request_path = f.root.join("phase fraction v3.json");
        fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
        let native = NativeEngine::new();
        native.load(&project_bytes);

        write_cached_payload(&f, &manifest, &payload_path, &control);
        assert_eq!(
            native.register_package(&manifest, &payload_path),
            RfFfiStatus::Ok
        );
        assert_eq!(native.solve(PACKAGE), RfFfiStatus::Ok);
        let accepted = native.snapshot();

        write_cached_payload(&f, &manifest, &payload_path, &uncertain);
        assert_eq!(
            native.register_package(&manifest, &payload_path),
            RfFfiStatus::Ok
        );
        assert_eq!(native.solve(PACKAGE), RfFfiStatus::Flash);
        let error = native.error();
        assert_eq!(error["diagnosticCode"], "flash.phase_fraction_uncertain");
        assert_eq!(error["relatedUnitIds"], json!([failed_unit]));
        assert_eq!(error["relatedStreamIds"], json!(["stream-feed"]));
        assert_eq!(native.snapshot(), accepted);

        let (code, cli) = f.command("execute", &request_path);
        assert_eq!(code, 4, "{cli}");
        assert_eq!(cli["status"], "failed");
        let result = &cli["queries"][0]["value"];
        assert_eq!(result["status"], "failed");
        assert!(result.get("fields").is_none());
        assert_eq!(result["diagnostic"]["code"], error["diagnosticCode"]);
        assert_eq!(result["diagnostic"]["unit_ids"], error["relatedUnitIds"]);
        assert_eq!(
            result["diagnostic"]["stream_ids"],
            error["relatedStreamIds"]
        );

        write_cached_payload(&f, &manifest, &payload_path, &control);
        assert_eq!(
            native.register_package(&manifest, &payload_path),
            RfFfiStatus::Ok
        );
        assert_eq!(native.solve(PACKAGE), RfFfiStatus::Ok);
        assert!(native.error().is_null());
        assert_eq!(native.snapshot(), accepted);
        let (code, cli) = f.command("execute", &request_path);
        assert_eq!(code, 0, "{cli}");
        assert_eq!(cli["queries"][0]["value"]["status"], "current");
        assert_eq!(fs::read(&project_path).unwrap(), project_bytes);
    }
}

#[test]
fn studio_cli_and_c_abi_keep_missing_thermal_data_at_solve_time() {
    let f = Fixture::new();
    let (manifest_path, payload_path, _) = package_paths(&f);
    let mut payload = rf_store::read_property_package_payload(&payload_path).unwrap();
    for component in &mut payload.components {
        component.vapor_heat_capacity_j_per_mol_k = None;
    }
    write_cached_payload(&f, &manifest_path, &payload_path, &payload);

    let native = NativeEngine::new();
    assert_eq!(
        native.register_package(&manifest_path, &payload_path),
        RfFfiStatus::Ok
    );
    native.load(&fs::read(f.root.join(PROJECT)).unwrap());
    assert_eq!(native.solve(PACKAGE), RfFfiStatus::Thermo);
    let native_error = native.error();
    assert_eq!(native_error["diagnosticCode"], "solver.step.execution");
    assert!(
        native_error["message"]
            .as_str()
            .unwrap()
            .contains("heat capacity")
    );

    let app = run_studio(&f);
    assert!(latest_snapshot(&app.workspace).is_none());
    let studio = app
        .workspace
        .solve_session
        .latest_diagnostic
        .as_ref()
        .unwrap();
    assert_eq!(
        studio.primary_code.as_deref(),
        native_error["diagnosticCode"].as_str()
    );
    assert_eq!(
        json!(studio.related_unit_ids),
        native_error["relatedUnitIds"]
    );
    assert_eq!(
        json!(studio.related_stream_ids),
        native_error["relatedStreamIds"]
    );

    let mut request = f.request();
    request["writes"] = json!([]);
    let (code, cli) = f.run(&request);
    assert_eq!(code, 4, "{cli}");
    assert_eq!(cli["error"]["code"], "solve_failed");
    assert_eq!(cli["diagnostic"]["code"], native_error["diagnosticCode"]);
    assert_eq!(
        cli["diagnostic"]["unit_ids"],
        native_error["relatedUnitIds"]
    );
    assert_eq!(
        cli["diagnostic"]["stream_ids"],
        native_error["relatedStreamIds"]
    );
    assert_eq!(cli["variables"], json!([]));
}

#[test]
fn package_selection_and_expiration_keep_host_failure_categories() {
    let f = Fixture::new();
    let (manifest_path, payload_path, _) = package_paths(&f);
    let native = NativeEngine::new();
    native.load(&fs::read(f.root.join(PROJECT)).unwrap());
    let missing = "missing-package";
    assert_eq!(native.solve(missing), RfFfiStatus::MissingEntity);
    assert_eq!(native.error()["code"], "missing_entity");
    let mut request = f.request();
    request["writes"] = json!([]);
    request["package_id"] = json!(missing);
    let (code, cli) = f.run(&request);
    assert_eq!(code, 3, "{cli}");
    assert_eq!(cli["error"]["code"], "cached_package_missing");

    let expires_at = Some(UNIX_EPOCH + Duration::from_secs(1));
    let index_path = f.root.join("index.json");
    let mut index = rf_store::read_auth_cache_index(&index_path).unwrap();
    index.property_packages[0].downloaded_at = UNIX_EPOCH;
    index.property_packages[0].expires_at = expires_at;
    write_auth_cache_index(index_path, &index).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&manifest_path).unwrap();
    manifest.expires_at = expires_at;
    rf_store::write_property_package_manifest(&manifest_path, &manifest).unwrap();
    assert_eq!(
        native.register_package(&manifest_path, &payload_path),
        RfFfiStatus::InvalidInput,
    );
    assert_eq!(native.error()["diagnosticCode"], "property_package.expired");

    let app = run_studio(&f);
    assert!(latest_snapshot(&app.workspace).is_none());
    let diagnostic = app
        .workspace
        .solve_session
        .latest_diagnostic
        .as_ref()
        .unwrap();
    assert_eq!(
        diagnostic.primary_code.as_deref(),
        Some("workspace.run.property_package_missing")
    );
    assert!(
        diagnostic.primary_message.contains("has expired"),
        "{diagnostic:?}"
    );
    let notice = app.workspace.run_panel.notice.as_ref().unwrap();
    assert_eq!(notice.title, "Property package unavailable");
    assert_eq!(notice.message, diagnostic.primary_message);
    request["package_id"] = json!(PACKAGE);
    let (code, cli) = f.run(&request);
    assert_eq!(code, 4, "{cli}");
    assert_eq!(cli["error"]["code"], "solve_failed");
    assert_eq!(
        cli["diagnostic"]["code"],
        "workspace.run.property_package_missing"
    );
    assert_eq!(cli["diagnostic"]["message"], diagnostic.primary_message);
    assert_eq!(cli["variables"], json!([]));
}
