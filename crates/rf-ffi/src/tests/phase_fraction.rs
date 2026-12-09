use std::path::{Path, PathBuf};
use std::ptr;

use rf_store::{
    StoredAntoineCoefficients, parse_project_file_json, project_file_to_pretty_json,
    read_property_package_payload, write_property_package_payload,
};

use super::{
    Engine, RfFfiStatus, call_flowsheet_snapshot_json, call_last_error_json, engine_create,
    engine_destroy, flowsheet_get_snapshot_json, flowsheet_load_json, flowsheet_solve,
    property_package_load_from_files, sample_runtime_project_json, snapshot_stream,
    unique_temp_path, write_runtime_package_files,
};

const PACKAGE_ID: &str = "ffi-tp-phase-fraction";
const FLASH_PRESSURE_PA: f64 = 1_000.0;
const TEMPERATURE_K: f64 = 300.0;

fn write_package(root: &Path, k_values: [f64; 2]) -> (PathBuf, PathBuf) {
    std::fs::create_dir_all(root).unwrap();
    let (manifest, payload_path) = write_runtime_package_files(root, PACKAGE_ID);
    let mut payload = read_property_package_payload(&payload_path).unwrap();
    for (component, k) in payload.components.iter_mut().zip(k_values) {
        component.antoine = Some(StoredAntoineCoefficients::new(
            k.ln() + 1_000.0 / TEMPERATURE_K,
            1_000.0,
            0.0,
        ));
    }
    write_property_package_payload(&payload_path, &payload).unwrap();
    (manifest, payload_path)
}

fn load_package(engine: *mut Engine, paths: &(PathBuf, PathBuf)) {
    let (manifest, payload) = (paths.0.to_str().unwrap(), paths.1.to_str().unwrap());
    assert_eq!(
        property_package_load_from_files(
            engine,
            manifest.as_ptr(),
            manifest.len(),
            payload.as_ptr(),
            payload.len(),
        ),
        RfFfiStatus::Ok
    );
}

fn feed_flash_project(feed_pressure_pa: f64) -> String {
    let mut project = parse_project_file_json(&sample_runtime_project_json()).unwrap();
    let flowsheet = &mut project.document.flowsheet;
    flowsheet.units.remove(&"heater-1".into()).unwrap();
    flowsheet.streams.remove(&"stream-heated".into()).unwrap();
    let feed = flowsheet.streams.get_mut(&"stream-feed".into()).unwrap();
    feed.pressure_pa = feed_pressure_pa;
    feed.overall_mole_fractions
        .insert("component-a".into(), 0.625);
    feed.overall_mole_fractions
        .insert("component-b".into(), 0.375);
    let flash = flowsheet.units.get_mut(&"flash-1".into()).unwrap();
    flash
        .ports
        .iter_mut()
        .find(|port| port.name == "inlet")
        .unwrap()
        .stream_id = Some("stream-feed".into());
    flash.parameters.outlet_temperature_k = Some(TEMPERATURE_K);
    flash.parameters.outlet_pressure_pa = Some(FLASH_PRESSURE_PA);
    project_file_to_pretty_json(&project).unwrap()
}

#[test]
fn indeterminate_phase_fraction_preserves_actual_failure_objects_and_accepted_snapshot() {
    let root = unique_temp_path("tp-phase-fraction");
    let normal = write_package(&root.join("normal"), [1.5, 0.5]);
    let indeterminate = write_package(&root.join("indeterminate"), [1.0, 1.0]);

    for (feed_pressure_pa, failed_unit) in [(FLASH_PRESSURE_PA, "feed-1"), (1_500.0, "flash-1")] {
        let mut engine = ptr::null_mut::<Engine>();
        assert_eq!(engine_create(&mut engine), RfFfiStatus::Ok);
        let project = feed_flash_project(feed_pressure_pa);
        assert_eq!(
            flowsheet_load_json(engine, project.as_ptr(), project.len()),
            RfFfiStatus::Ok
        );

        load_package(engine, &normal);
        assert_eq!(
            flowsheet_solve(engine, PACKAGE_ID.as_ptr(), PACKAGE_ID.len()),
            RfFfiStatus::Ok
        );
        let accepted = call_flowsheet_snapshot_json(engine);
        assert!(
            snapshot_stream(&accepted, "stream-vapor")["total_molar_flow_mol_s"]
                .as_f64()
                .unwrap()
                > 0.0
        );

        load_package(engine, &indeterminate);
        assert_eq!(
            flowsheet_solve(engine, PACKAGE_ID.as_ptr(), PACKAGE_ID.len()),
            RfFfiStatus::Flash
        );
        let error = call_last_error_json(engine);
        assert_eq!(error["ffiStatus"], "flash");
        assert_eq!(
            error["diagnosticCode"],
            "flash.phase_fraction_indeterminate"
        );
        assert_eq!(error["relatedUnitIds"], serde_json::json!([failed_unit]));
        assert_eq!(
            error["relatedStreamIds"],
            serde_json::json!(["stream-feed"])
        );
        assert_eq!(call_flowsheet_snapshot_json(engine), accepted);

        assert_eq!(
            flowsheet_load_json(engine, project.as_ptr(), project.len()),
            RfFfiStatus::Ok
        );
        assert_eq!(
            flowsheet_solve(engine, PACKAGE_ID.as_ptr(), PACKAGE_ID.len()),
            RfFfiStatus::Flash
        );
        let mut output = ptr::null_mut();
        assert_eq!(
            flowsheet_get_snapshot_json(engine, &mut output),
            RfFfiStatus::InvalidEngineState
        );
        assert!(output.is_null());

        load_package(engine, &normal);
        assert_eq!(
            flowsheet_solve(engine, PACKAGE_ID.as_ptr(), PACKAGE_ID.len()),
            RfFfiStatus::Ok
        );
        assert!(call_last_error_json(engine).is_null());
        assert_eq!(call_flowsheet_snapshot_json(engine), accepted);
        engine_destroy(engine);
    }

    std::fs::remove_dir_all(root).unwrap();
}
