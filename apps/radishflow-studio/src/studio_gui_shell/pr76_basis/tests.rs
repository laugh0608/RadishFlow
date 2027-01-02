use super::*;
use radishflow_studio::PropertyPackageCacheRoot;
use rf_property_package::PackageLoadError;
use std::{
    fs,
    time::{Instant, UNIX_EPOCH},
};

struct Fixture {
    _root: PropertyPackageCacheRoot,
    files: Files,
    project: PathBuf,
    preferences: PathBuf,
}

impl ReadyAppState {
    pub(in crate::studio_gui_shell) fn bind_auto_test_package(&mut self, dir: &Path) {
        self.pr76_basis.inputs.set_paths(
            &dir.join("full-manifest.json"),
            &dir.join("full-payload.json"),
        );
        self.preview_pr76();
        settle(self);
        let package = self.pr76_basis.candidate.as_ref().expect("candidate");
        self.pr76_basis.selected = package
            .descriptor()
            .manifest
            .component_ids
            .iter()
            .cloned()
            .collect();
        self.apply_pr76();
        settle(self);
        assert!(
            self.pr76_basis.active.is_some(),
            "{:?}",
            self.pr76_basis.notice
        );
    }
}

impl Fixture {
    fn new() -> Self {
        let dir = PropertyPackageCacheRoot::temporary("pr76-binding").unwrap();
        let root = dir.path().canonicalize().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        let copy = |name: &str| {
            let path = root.join(name);
            fs::copy(source.join(name), &path).unwrap();
            path
        };
        Self {
            files: Files {
                manifest: copy("full-manifest.json"),
                payload: copy("full-payload.json"),
            },
            project: root.join("配方.rfproj.json"),
            preferences: root.join("preferences.json"),
            _root: dir,
        }
    }
    fn app(&self) -> ReadyAppState {
        ReadyAppState::from_config(
            &super::super::tests::synced_workspace_config(),
            self.preferences.clone(),
        )
        .unwrap()
    }
    fn opened(&self, path: &Path) -> ReadyAppState {
        let mut app = self.app();
        app.open_project(path.to_owned(), "test");
        settle(&mut app);
        assert!(app.is_pr76_authoring());
        app
    }
    fn cache_path(&self) -> PathBuf {
        Cache::new(&self.preferences)
            .record_path(&self.project)
            .unwrap()
    }
    fn apply(&self, app: &mut ReadyAppState) {
        app.bind_auto_test_package(self.files.manifest.parent().unwrap());
    }
    fn saved(&self) -> ReadyAppState {
        let mut app = self.app();
        app.create_pr76_project();
        self.apply(&mut app);
        assert!(app.pr76_basis.saved.is_none());
        assert!(!self.project.exists());
        assert!(!app.request_save_project_as(self.project.clone(), true));
        assert!(app.confirm_format_upgrade());
        app
    }
    fn change_payload(&self, id: Option<&str>) {
        let mut data = rf_store::read_pr76_property_package_payload(&self.files.payload).unwrap();
        let mut manifest = rf_store::read_property_package_manifest(&self.files.manifest).unwrap();
        if let Some(id) = id {
            data.package_id = id.into();
            manifest.package_id = id.into();
        }
        data.components[0].critical_temperature_k += 1.0;
        let integrity = rf_store::pr76_property_package_payload_integrity(&data).unwrap();
        manifest.hash = integrity.hash;
        manifest.size_bytes = integrity.size_bytes;
        rf_store::write_pr76_property_package_payload(&self.files.payload, &data).unwrap();
        rf_store::write_property_package_manifest(&self.files.manifest, &manifest).unwrap();
    }
}

fn settle(app: &mut ReadyAppState) {
    let ctx = egui::Context::default();
    let end = Instant::now() + Duration::from_secs(5);
    while app.pr76_basis.pending.is_some() {
        assert!(Instant::now() < end, "package validation timed out");
        let _ = ctx.run(Default::default(), |ctx| app.poll_pr76_basis(ctx));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        app.platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );
}

#[test]
fn restore_requires_original_path_document_and_exact_bytes() {
    let f = Fixture::new();
    let app = f.saved();
    let record = Cache::new(&f.preferences)
        .load(&f.project)
        .unwrap()
        .unwrap();
    let original = fs::read(&f.project).unwrap();
    assert_eq!(record.project_sha256, rf_store::sha256_hex(&original));
    assert_eq!(record.files, f.files);
    assert_eq!(
        app.pr76_basis.active.unwrap().package().identity(),
        &record.identity
    );
    let copy = f.project.with_file_name("copy.json");
    fs::copy(&f.project, &copy).unwrap();
    assert!(f.opened(&copy).pr76_basis.active.is_none());
    let mut app = f.app();
    app.preferences_path = f.preferences.with_file_name("other-user.json");
    fs::copy(&f.preferences, &app.preferences_path).unwrap();
    app.open_project(f.project.clone(), "copied preferences");
    assert!(app.pr76_basis.pending.is_none());
    assert!(app.pr76_basis.active.is_none());
    assert!(app.pr76_basis.binding_failure().is_none());
    let mut reserialized = original.clone();
    reserialized.push(b' ');
    fs::write(&f.project, reserialized).unwrap();
    let app = f.opened(&f.project);
    assert!(app.pr76_basis.active.is_none());
    assert!(app.pr76_basis.previous.is_none());
    fs::write(&f.project, original).unwrap();
    let mut wrong = record;
    wrong.document_id = "different".into();
    Cache::new(&f.preferences).save(&f.project, &wrong).unwrap();
    assert!(f.opened(&f.project).pr76_basis.active.is_none());
    fs::write(f.cache_path(), b"{bad").unwrap();
    let mut app = f.opened(&f.project);
    assert!(app.pr76_basis.active.is_none());
    assert!(app.pr76_basis.cache_error.is_some());
    assert!(app.pr76_basis.binding_failure().is_none());
    app.forget_pr76();
    assert!(!f.cache_path().exists());
}

#[test]
fn confirmation_reloads_and_replacement_does_not_reuse_an_earlier_approval() {
    let f = Fixture::new();
    f.saved();
    let before = fs::read(f.cache_path()).unwrap();
    f.change_payload(None);
    let mut app = f.opened(&f.project);
    assert!(app.pr76_basis.active.is_none());
    assert!(app.pr76_basis.binding_failure().is_none());
    let first = app
        .pr76_basis
        .candidate
        .as_ref()
        .unwrap()
        .identity()
        .clone();
    assert_ne!(Some(&first), app.pr76_basis.previous.as_ref());
    f.change_payload(None);
    app.apply_pr76();
    settle(&mut app);
    assert!(app.pr76_basis.active.is_none());
    let updated = app
        .pr76_basis
        .candidate
        .as_ref()
        .unwrap()
        .identity()
        .clone();
    assert_ne!(first, updated);
    assert_eq!(before, fs::read(f.cache_path()).unwrap());
    let doc = app.platform_host.document().clone();
    app.apply_pr76();
    settle(&mut app);
    assert_eq!(app.platform_host.document(), &doc);
    assert_eq!(
        f.opened(&f.project)
            .pr76_basis
            .active
            .unwrap()
            .package()
            .identity(),
        &updated
    );
}

#[test]
fn different_id_waits_for_save_and_save_as_preserves_the_original_record() {
    let f = Fixture::new();
    let mut app = f.saved();
    let original = fs::read(f.cache_path()).unwrap();
    let source = fs::read(&f.project).unwrap();
    f.change_payload(Some("other-package"));
    f.apply(&mut app);
    assert_eq!(
        app.platform_host.document().flowsheet.property_package_id(),
        Some("other-package")
    );
    assert_eq!(original, fs::read(f.cache_path()).unwrap());
    assert!(!app.request_save_project_as(f.project.join("invalid-file.json"), true));
    assert_eq!(original, fs::read(f.cache_path()).unwrap());
    let target = f.project.with_file_name("second.json");
    assert!(app.request_save_project_as(target.clone(), true));
    assert_eq!(
        f.opened(&target)
            .pr76_basis
            .active
            .unwrap()
            .package()
            .identity()
            .package_id(),
        "other-package"
    );
    assert_eq!(source, fs::read(&f.project).unwrap());
    assert_eq!(original, fs::read(f.cache_path()).unwrap());
    assert!(f.opened(&f.project).pr76_basis.active.is_none());
}

#[test]
fn failed_local_write_does_not_undo_successful_save_and_can_be_retried() {
    let f = Fixture::new();
    let record = f.cache_path();
    fs::create_dir_all(&record).unwrap();
    let mut app = f.saved();
    assert!(app.pr76_basis.active.is_some());
    assert!(app.pr76_basis.cache_error.is_some());
    assert!(
        !app.platform_host
            .modeling_inputs()
            .workspace
            .project_save_state()
            .has_unsaved_changes()
    );
    assert!(f.opened(&f.project).pr76_basis.active.is_none());
    let contents = fs::read(&f.project).unwrap();
    fs::rename(&record, record.with_extension("blocked")).unwrap();
    app.remember_pr76();
    assert!(app.pr76_basis.cache_error.is_none());
    assert!(f.opened(&f.project).pr76_basis.active.is_some());
    assert_eq!(contents, fs::read(&f.project).unwrap());
}

#[test]
fn moved_files_invalid_origins_and_expired_manifests_cannot_be_confirmed() {
    let f = Fixture::new();
    let mut app = f.app();
    app.create_pr76_project();
    let (m, p) = (
        Path::new("full-manifest.json"),
        Path::new("full-payload.json"),
    );
    app.pr76_basis.inputs.set_paths(m, p);
    app.preview_pr76();
    settle(&mut app);
    assert!(app.pr76_basis.candidate.is_none());
    let mut app = f.saved();
    app.pr76_basis.inputs.set_paths(m, p);
    app.preview_pr76();
    settle(&mut app);
    assert_eq!(app.pr76_basis.candidate.as_ref().unwrap().files(), &f.files);
    let data = f.files.payload.with_extension("moved");
    fs::rename(&f.files.payload, &data).unwrap();
    let mut app = f.opened(&f.project);
    assert!(app.pr76_basis.active.is_none() && app.pr76_basis.candidate.is_none());
    assert!(app.pr76_basis.binding_failure().is_none());
    app.sync_pr76_inputs();
    assert!(
        app.pr76_run_status()
            .contains(tr(app.locale, "查阅中", "Review"))
    );
    app.apply_pr76();
    assert!(app.pr76_basis.pending.is_none());
    fs::rename(&data, &f.files.payload).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&f.files.manifest).unwrap();
    manifest.expires_at = Some(UNIX_EPOCH + Duration::from_secs(10));
    rf_store::write_property_package_manifest(&f.files.manifest, &manifest).unwrap();
    let expired = f.opened(&f.project);
    assert!(expired.pr76_basis.active.is_none());
    assert!(
        expired.pr76_basis.binding_failure().is_some_and(|reason| {
            reason.contains(PackageFailureKind::Expired.diagnostic_code())
        })
    );
    assert!(
        expired
            .pr76_basis
            .notice
            .unwrap()
            .contains("property_package.expired")
    );
    manifest.expires_at = None;
    manifest.source = rf_store::StoredPropertyPackageSource::RemoteDerivedPackage;
    manifest.lease_required = true;
    rf_store::write_property_package_manifest(&f.files.manifest, &manifest).unwrap();
    let remote = f.opened(&f.project);
    assert!(remote.pr76_basis.active.is_none() && remote.pr76_basis.candidate.is_none());
    assert!(remote.pr76_basis.binding_failure().is_some());
    assert!(
        remote
            .pr76_basis
            .notice
            .unwrap()
            .contains("property_package.unsupported_source")
    );
}

#[test]
fn invalid_files_at_saved_paths_pause_the_reopened_editor_even_after_repair() {
    let f = Fixture::new();
    f.saved();
    let record = fs::read(f.cache_path()).unwrap();
    let original = fs::read(&f.files.payload).unwrap();
    let mut payload = rf_store::read_pr76_property_package_payload(&f.files.payload).unwrap();
    payload.components[0].critical_temperature_k += 1.0;
    rf_store::write_pr76_property_package_payload(&f.files.payload, &payload).unwrap();
    let mut app = f.opened(&f.project);
    assert!(app.pr76_basis.binding().is_none());
    assert!(app.pr76_basis.binding_failure().is_some_and(|reason| {
        reason.contains(PackageFailureKind::IntegrityMismatch.diagnostic_code())
    }));
    assert_eq!(record, fs::read(f.cache_path()).unwrap());
    app.sync_pr76_inputs();
    assert!(
        app.pr76_run_status()
            .contains(tr(app.locale, "暂停", "Paused"))
    );
    assert!(!app.pr76_auto.busy());

    fs::write(&f.files.payload, original).unwrap();
    f.apply(&mut app);
    assert!(app.pr76_basis.binding_failure().is_none());
    app.sync_pr76_inputs();
    assert!(
        app.pr76_run_status()
            .contains(tr(app.locale, "暂停", "Paused"))
    );
    assert!(!app.pr76_auto.busy());
}

#[test]
fn pending_approval_cannot_cross_an_edit_or_host_replacement() {
    let f = Fixture::new();
    let mut app = f.saved();
    app.preview_pr76();
    settle(&mut app);
    app.pr76_basis.selected.clear();
    app.apply_pr76();
    app.dispatch_ui_command("canvas.begin_place_unit.feed");
    app.dispatch_canvas_pending_edit_commit(rf_ui::CanvasPoint::new(40.0, 40.0));
    settle(&mut app);
    assert_eq!(app.platform_host.document().flowsheet.components.len(), 4);
    app.apply_pr76();
    assert!(app.pr76_basis.pending.is_some());
    app.create_pr76_project();
    app.confirm_pending_blank_project();
    assert!(app.pr76_basis.pending.is_none());
    assert!(app.pr76_basis.active.is_none());
    assert!(app.platform_host.document().flowsheet.components.is_empty());
}

#[test]
fn unchanged_payload_with_a_changed_manifest_still_needs_confirmation() {
    let f = Fixture::new();
    f.saved();
    let old = fs::read(f.cache_path()).unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&f.files.manifest).unwrap();
    manifest.expires_at = Some(SystemTime::now() + Duration::from_secs(3600));
    rf_store::write_property_package_manifest(&f.files.manifest, &manifest).unwrap();
    let mut app = f.opened(&f.project);
    assert!(app.pr76_basis.active.is_none());
    let candidate = app.pr76_basis.candidate.as_ref().unwrap().identity();
    assert_eq!(
        candidate.fingerprint(),
        app.pr76_basis.previous.as_ref().unwrap().fingerprint()
    );
    assert_eq!(candidate.expires_at(), manifest.expires_at);
    // The clean in-memory revision cannot supersede an externally changed file.
    let mut changed = fs::read(&f.project).unwrap();
    changed.push(b' ');
    fs::write(&f.project, &changed).unwrap();
    app.apply_pr76();
    settle(&mut app);
    assert!(app.pr76_basis.active.is_some());
    assert!(app.pr76_basis.cache_error.is_some());
    assert_eq!(old, fs::read(f.cache_path()).unwrap());
    assert_eq!(changed, fs::read(&f.project).unwrap());
}

#[test]
fn restoration_and_rechecks_do_not_apply_or_replace_a_confirmed_binding() {
    let f = Fixture::new();
    let saved = f.saved();
    assert!(saved.pr76_basis.applied());
    let mut app = f.opened(&f.project);
    let binding = app.pr76_basis.binding().unwrap();
    assert_ne!(saved.pr76_basis.binding().as_ref(), Some(&binding));
    assert_eq!(
        binding.fingerprint(),
        binding.load().unwrap().provenance().payload_fingerprint
    );
    app.check_active_pr76();
    assert!(app.pr76_basis.validating());
    settle(&mut app);
    assert!(!app.pr76_basis.applied());
    assert_eq!(app.pr76_basis.binding().as_ref(), Some(&binding));

    f.apply(&mut app);
    assert!(app.pr76_basis.applied());
    assert_eq!(app.pr76_basis.binding().as_ref(), Some(&binding));
    app.forget_pr76();
    assert!(app.pr76_basis.binding().is_none());
    assert!(app.pr76_basis.binding_failure().is_none());
    f.apply(&mut app);
    let rebound = app.pr76_basis.binding().unwrap();
    assert_eq!(rebound.fingerprint(), binding.fingerprint());
    assert_ne!(rebound, binding);
}

#[test]
fn worker_reload_checks_manifest_and_content_even_without_a_focus_event() {
    let f = Fixture::new();
    let mut app = f.saved();
    let first = app.pr76_basis.binding().unwrap();
    let mut manifest = rf_store::read_property_package_manifest(&f.files.manifest).unwrap();
    manifest.expires_at = Some(SystemTime::now() + Duration::from_secs(3600));
    rf_store::write_property_package_manifest(&f.files.manifest, &manifest).unwrap();
    let reason = load_failure_message(first.load().unwrap_err(), app.locale);
    assert!(reason.contains("property_package.metadata_mismatch"));
    app.pr76_basis.reject_binding(reason.clone());
    assert_eq!(app.pr76_basis.binding_failure(), Some(reason.as_str()));
    assert!(app.pr76_basis.binding().is_none());

    f.apply(&mut app);
    let second = app.pr76_basis.binding().unwrap();
    assert!(app.pr76_basis.binding_failure().is_none());
    assert_eq!(first.fingerprint(), second.fingerprint());
    assert_ne!(first, second);
    f.change_payload(None);
    assert!(
        load_failure_message(second.load().unwrap_err(), app.locale)
            .contains("property_package.metadata_mismatch")
    );
    app.check_active_pr76();
    settle(&mut app);
    assert!(app.pr76_basis.binding().is_none());
    assert!(app.pr76_basis.binding_failure().is_some());
    app.apply_pr76();
    settle(&mut app);
    let third = app.pr76_basis.binding().unwrap();
    assert_ne!(second.fingerprint(), third.fingerprint());
    assert!(app.pr76_basis.binding_failure().is_none());
}

#[test]
fn missing_pair_guidance_requires_a_diagnostic_and_two_component_references() {
    let code = "thermo.pr76.missing_binary_parameter";
    let message = |source| {
        load_failure_message(
            LoadFailure::Package(Box::new(PackageLoadError {
                kind: PackageFailureKind::InvalidData,
                package_id: None,
                source,
            })),
            StudioShellLocale::En,
        )
    };
    let source = rf_types::RfError::thermo("comp-a / comp-c")
        .with_diagnostic_code(code)
        .with_related_component_id("comp-a");
    let incomplete = message(source);
    assert!(incomplete.contains(code) && incomplete.contains("comp-a / comp-c"));
    assert!(!incomplete.contains("Missing binary interaction parameter"));
    let pair = rf_types::RfError::thermo("unstructured text")
        .with_related_component_id("comp-a")
        .with_related_component_id("comp-c");
    assert!(!message(pair.clone()).contains("comp-a / comp-c"));
    let valid = message(pair.with_diagnostic_code(code));
    assert!(valid.contains("Missing binary interaction parameter · comp-a / comp-c"));
    assert!(valid.contains("explicit zero") && valid.contains("unstructured text"));
}

#[test]
fn only_a_failed_check_of_the_confirmed_files_revokes_the_binding() {
    let f = Fixture::new();
    let mut app = f.saved();
    let approved = app.pr76_basis.binding().unwrap();
    let other = Files {
        manifest: f.project.with_file_name("other-manifest.json"),
        payload: f.project.with_file_name("other-payload.json"),
    };
    app.pr76_basis
        .inputs
        .set_paths(&other.manifest, &other.payload);
    app.preview_pr76();
    assert!(!app.pr76_basis.validating());
    settle(&mut app);
    assert!(app.pr76_basis.notice.is_some());
    assert!(app.pr76_basis.binding_failure().is_none());
    assert_eq!(app.pr76_basis.binding(), Some(approved));

    // A separately validated copy can have the same fingerprint but different files.
    fs::copy(&f.files.manifest, &other.manifest).unwrap();
    fs::copy(&f.files.payload, &other.payload).unwrap();
    app.preview_pr76();
    settle(&mut app);
    assert_eq!(app.pr76_basis.candidate.as_ref().unwrap().files(), &other);
    let unchecked = app.pr76_basis.selected.pop_first().unwrap();
    let selected = app.pr76_basis.selected.clone();
    assert!(!selected.is_empty());
    fs::write(&f.files.payload, b"invalid").unwrap();
    app.check_active_pr76();
    settle(&mut app);
    app.sync_pr76_inputs();
    assert!(app.pr76_basis.binding().is_none());
    assert!(app.pr76_basis.binding_failure().is_some());
    assert_eq!(app.pr76_basis.candidate.as_ref().unwrap().files(), &other);
    assert_eq!(app.pr76_basis.selected, selected);
    app.pr76_basis.selected.insert(unchecked);
    app.apply_pr76();
    settle(&mut app);
    app.sync_pr76_inputs();
    assert_eq!(
        app.pr76_basis.active.as_ref().unwrap().package().files(),
        &other
    );
    assert!(app.pr76_basis.binding_failure().is_none());
    assert!(!app.pr76_auto.busy());
}

#[test]
fn property_page_keeps_the_binding_error_until_reconfirmed_without_duplicating_notices() {
    let f = Fixture::new();
    let mut app = f.saved();
    app.screen = StudioShellScreen::Property;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let message = "property_package.metadata_mismatch";
    let count = |app: &mut ReadyAppState| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 1024.0),
                )),
                ..Default::default()
            },
            |ctx| app.update(ctx),
        )
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .iter()
        // A label and its child text run both expose the same string.
        .filter(|(_, n)| n.role() == egui::accesskit::Role::Label && n.value() == Some(message))
        .count()
    };
    app.pr76_basis.reject_binding(message.into());
    assert_eq!(count(&mut app), 1);
    app.pr76_basis.edit_paths();
    assert!(app.pr76_basis.notice.is_none());
    assert_eq!(count(&mut app), 1);
    f.apply(&mut app);
    assert_eq!(count(&mut app), 0);
    assert!(!app.pr76_auto.busy());
}
