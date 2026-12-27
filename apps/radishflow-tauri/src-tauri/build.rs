fn main() {
    let app = tauri_build::AppManifest::new().commands(&["attach_workbench", "workbench_command"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(app))
        .expect("build local workbench permissions");
}
