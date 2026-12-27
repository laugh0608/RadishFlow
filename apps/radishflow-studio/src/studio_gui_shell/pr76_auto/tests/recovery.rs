//! Exercise the editor save path while a PR76 result is already current.
use super::*;
use rf_store::project_v4::{self, FlowPlanSupport, ProjectV4Read, StoredFlowPlan};

fn with_unsaved_duty() -> (Session, Inputs) {
    let mut s = Session::new(true);
    // Leave both undo and redo populated so either history loss is observable.
    s.heat(40_000.0);
    s.heat(39_000.0);
    s.app.dispatch_ui_command("edit.undo");
    s.settle();
    let inputs = current_inputs(&s.app);
    assert!(inputs.binding().is_some());
    check_current(&mut s, &inputs, true);
    (s, inputs)
}

fn check_current(s: &mut Session, inputs: &Inputs, dirty: bool) {
    s.settle();
    assert!(inputs.matches(&current_inputs(&s.app)));
    assert_eq!(s.app.pr76_auto.starts, 1);
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Auto);
    s.verify(40_000.0);
    let w = &s.app.platform_host.modeling_inputs().workspace;
    assert_eq!(w.project_save_state().simulation_dirty, dirty);
    assert_eq!(w.project_save_state().has_unsaved_changes(), dirty);
    assert!(w.command_history.can_undo() && w.flow_plan.can_undo());
    assert!(w.command_history.can_redo() && w.flow_plan.can_redo());
}

fn check_saved(path: &Path) {
    let ProjectV4Read::Editable(saved) =
        project_v4::read_with_support(path, FlowPlanSupport::Pr76).unwrap()
    else {
        panic!("expected an editable v4 project");
    };
    let StoredFlowPlan::Pr76(plan) = saved.steady_state_plan else {
        panic!("expected a PR76 plan");
    };
    assert_eq!(plan.heat_duties_w[&UnitId::from("u-heater")], 40_000.0);
    assert_eq!(
        saved.document.flowsheet.units[&UnitId::from("u-flash")]
            .parameters
            .outlet_pressure_pa,
        Some(2_000_000.0)
    );
}

fn reopen(s: &mut Session, path: &Path) {
    s.app.open_recent_project(path.to_owned());
    s.settle();
    assert_eq!(s.app.current_project_path(), Some(path));
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Review);
    assert_eq!(s.app.pr76_auto.starts, 0);
    assert!(
        s.app.pr76_auto.session.state().result.is_none()
            && s.app.pr76_auto.session.state().failure.is_none()
    );
    let w = &s.app.platform_host.modeling_inputs().workspace;
    assert!(!w.command_history.can_undo() && !w.flow_plan.can_undo());
    assert!(!w.command_history.can_redo() && !w.flow_plan.can_redo());
    assert!(!s.app.window_save_state().needs_close_confirmation());
}

// Keep the project ID, revision and capabilities intact. A plan-only edit is
// enough to make the editor's last disk snapshot stale.
fn change_duty_on_disk(path: &Path, before: f64) -> Vec<u8> {
    let mut project: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let duty = &mut project["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"];
    assert_eq!(duty.as_f64(), Some(before));
    *duty = serde_json::json!(39_000.0);
    let bytes = serde_json::to_vec(&project).unwrap();
    fs::write(path, &bytes).unwrap();
    assert!(matches!(
        radishflow_studio::read_studio_project_for_editing(path).unwrap(),
        radishflow_studio::StudioProjectOpen::Editable(_)
    ));
    bytes
}

#[test]
fn external_edit_before_save_keeps_the_dirty_session_and_allows_a_new_copy() {
    let (mut s, inputs) = with_unsaved_duty();
    let external = change_duty_on_disk(&s.path, 35_000.0);
    let before = s.app.project_departure_checkpoint();
    for save_as in [false, true] {
        let saved = if save_as {
            s.app.request_save_project_as(s.path.clone(), true)
        } else {
            s.app.save_project()
        };
        assert!(!saved);
        assert_eq!(fs::read(&s.path).unwrap(), external);
        assert!(s.app.pending_format_upgrade.is_none());
        assert!(s.app.project_open.pending_save_as_overwrite.is_none());
        let notice = s.app.project_open.notice.as_ref().unwrap();
        assert_eq!(notice.level, ProjectOpenNoticeLevel::Error);
        assert!(notice.detail.contains("另存为"), "{}", notice.detail);
        assert_eq!(s.app.project_departure_checkpoint(), before);
        check_current(&mut s, &inputs, true);
    }

    let copy = s.path.with_file_name("local-copy.rfproj.json");
    assert!(s.app.request_save_project_as(copy.clone(), true));
    check_saved(&copy);
    check_current(&mut s, &inputs, false);
    assert!(s.app.save_project());
    assert_eq!(fs::read(&s.path).unwrap(), external);
    reopen(&mut s, &copy);
    assert!(s.app.pr76_basis.binding().is_some());
}

#[test]
fn layout_retry_after_external_edit_writes_only_the_sidecar() {
    let (mut s, inputs) = with_unsaved_duty();
    let layout = rf_store::studio_layout_path_for_project(&s.path);
    fs::create_dir(&layout).unwrap();
    s.app.update_canvas_viewport_offset(egui::vec2(-91.0, 42.0));
    assert!(s.app.save_project());
    check_saved(&s.path);
    check_current(&mut s, &inputs, false);
    let external = change_duty_on_disk(&s.path, 40_000.0);
    let before = s.app.project_departure_checkpoint();
    assert!(!s.app.save_project(), "the layout is still unwritable");
    assert_eq!(
        s.app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Warning
    );
    assert_eq!(fs::read(&s.path).unwrap(), external);
    fs::remove_dir(&layout).unwrap();
    assert!(s.app.save_project());
    assert_eq!(
        s.app.project_open.notice.as_ref().unwrap().title,
        "画布布局已保存"
    );
    assert_eq!(
        load_persisted_canvas_viewport(&s.path).unwrap(),
        Some(rf_ui::CanvasPoint::new(-91.0, 42.0))
    );
    assert_eq!(fs::read(&s.path).unwrap(), external);
    assert_eq!(s.app.project_departure_checkpoint(), before);
    check_current(&mut s, &inputs, false);
    // The layout retry must neither accept the external bytes as our baseline
    // nor leave subsequent saves stuck in layout-only mode.
    assert!(!s.app.save_project());
    assert_eq!(fs::read(&s.path).unwrap(), external);
}

#[test]
fn position_only_retry_keeps_drafts_and_the_external_body() {
    let (mut s, inputs) = with_unsaved_duty();
    let layout = rf_store::studio_layout_path_for_project(&s.path);
    fs::write(&layout, b"bad layout").unwrap();
    assert!(s.app.save_project());
    assert!(s.app.layout_retry_pending());
    let external = change_duty_on_disk(&s.path, 40_000.0);
    s.app.dispatch_ui_command("inspector.focus_unit:u-flash");
    s.app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id("unit:u-flash:outlet_pressure_pa"),
        "1e-",
    );
    let draft = s.app.input_checkpoint();
    assert_eq!(s.app.window_save_state().pending_input_count, 1);
    fs::remove_file(&layout).unwrap();
    assert!(s.app.save_project());
    assert!(layout.is_file());
    assert_eq!(s.app.input_checkpoint(), draft);
    assert_eq!(fs::read(&s.path).unwrap(), external);
    check_current(&mut s, &inputs, false);
}

#[test]
fn reopening_the_same_path_forgets_a_failed_layout_retry_and_reads_the_new_baseline() {
    let (mut s, _) = with_unsaved_duty();
    let layout = rf_store::studio_layout_path_for_project(&s.path);
    fs::create_dir(&layout).unwrap();
    assert!(s.app.save_project());
    assert!(s.app.layout_retry_pending());
    fs::remove_dir(&layout).unwrap();
    let path = s.path.clone();
    change_duty_on_disk(&path, 40_000.0);
    reopen(&mut s, &path);
    assert!(!s.app.layout_retry_pending());
    assert!(s.app.save_project());
    assert_eq!(s.app.pr76_auto.starts, 0);
    let mut external = fs::read(&path).unwrap();
    external.push(b'\n');
    fs::write(&path, &external).unwrap();
    assert!(!s.app.save_project());
    assert_eq!(fs::read(&path).unwrap(), external);
}

#[test]
fn new_plan_edit_after_layout_failure_requires_a_full_guarded_save() {
    for changed_on_disk in [false, true] {
        let (mut s, _) = with_unsaved_duty();
        let layout = rf_store::studio_layout_path_for_project(&s.path);
        fs::create_dir(&layout).unwrap();
        assert!(s.app.save_project());
        assert!(s.app.layout_retry_pending());
        let revision = s.app.platform_host.document().revision;
        s.heat(38_000.0);
        s.settle();
        assert_eq!(s.app.platform_host.document().revision, revision);
        assert!(s.app.window_save_state().simulation_dirty);
        fs::remove_dir(&layout).unwrap();
        if changed_on_disk {
            let external = change_duty_on_disk(&s.path, 40_000.0);
            assert!(!s.app.save_project());
            assert_eq!(fs::read(&s.path).unwrap(), external);
            assert!(s.app.window_save_state().simulation_dirty);
            assert!(!layout.exists());
        } else {
            assert!(s.app.save_project());
            assert!(!s.app.window_save_state().has_unsaved_changes());
            assert!(!s.app.layout_retry_pending());
            let path = s.path.clone();
            reopen(&mut s, &path);
            let FlowPlanConfiguration::Pr76 { heat_duties_w } = s
                .app
                .platform_host
                .modeling_inputs()
                .workspace
                .flow_plan
                .current()
            else {
                panic!("expected PR76 plan")
            };
            assert_eq!(heat_duties_w[&UnitId::from("u-heater")], 38_000.0);
        }
    }
}

#[test]
fn failed_save_as_preserves_the_original_and_retry_keeps_the_run_current() {
    let (mut s, inputs) = with_unsaved_duty();
    let original = fs::read(&s.path).unwrap();
    let root = s.root.path().canonicalize().unwrap();
    let parent = root.join("save-as");
    let moved = root.join("moved");
    let target = parent.join("retry.rfproj.json");
    fs::create_dir(&parent).unwrap();
    fs::copy(&s.path, &target).unwrap();
    assert!(!s.app.request_save_project_as(target.clone(), true));
    assert!(s.app.pending_format_upgrade.is_some());

    // Fail inside the prepared write without relying on OS permissions.
    fs::rename(&parent, &moved).unwrap();
    fs::write(&parent, b"occupied").unwrap();
    assert!(!s.app.confirm_format_upgrade());
    let error = s.app.project_open.notice.as_ref().unwrap();
    assert_eq!(error.level, ProjectOpenNoticeLevel::Error);
    assert!(
        error.detail.contains("create project directory"),
        "{}",
        error.detail
    );
    assert_eq!(s.app.current_project_path(), Some(s.path.as_path()));
    assert_eq!(fs::read(&s.path).unwrap(), original);
    assert!(!target.exists());
    check_current(&mut s, &inputs, true);

    assert_eq!(fs::read(&parent).unwrap(), b"occupied");
    fs::rename(&parent, root.join("blocker")).unwrap();
    fs::rename(&moved, &parent).unwrap();
    assert_eq!(fs::read(&target).unwrap(), original);
    assert!(!s.app.confirm_pending_save_as_overwrite());
    assert!(s.app.pending_format_upgrade.is_some());
    assert!(s.app.confirm_format_upgrade());
    assert_eq!(s.app.current_project_path(), Some(target.as_path()));
    check_current(&mut s, &inputs, false);
    check_saved(&target);
    assert_eq!(fs::read(&s.path).unwrap(), original);
    reopen(&mut s, &target);
    assert!(s.app.pr76_basis.binding().is_some());
    s.app.pr76_auto.resume();
    s.settle();
    s.verify(40_000.0);
}

#[test]
fn layout_failure_commits_the_body_and_retries_the_viewport_without_recomputing() {
    let (mut s, inputs) = with_unsaved_duty();
    let layout = rf_store::studio_layout_path_for_project(&s.path);
    fs::create_dir(&layout).unwrap();
    s.app.update_canvas_viewport_offset(egui::vec2(-91.0, 42.0));
    assert!(s.app.save_project());
    let warning = s.app.project_open.notice.as_ref().unwrap();
    assert_eq!(warning.level, ProjectOpenNoticeLevel::Warning);
    assert_eq!(warning.title, "项目已保存，布局保存失败");
    check_saved(&s.path);
    check_current(&mut s, &inputs, false);
    let body = fs::read(&s.path).unwrap();

    fs::remove_dir(&layout).unwrap();
    assert!(s.app.save_project());
    assert_eq!(
        s.app.project_open.notice.as_ref().unwrap().level,
        ProjectOpenNoticeLevel::Info
    );
    assert_eq!(fs::read(&s.path).unwrap(), body);
    assert_eq!(
        load_persisted_canvas_viewport(&s.path).unwrap(),
        Some(rf_ui::CanvasPoint::new(-91.0, 42.0))
    );
    check_current(&mut s, &inputs, false);
    s.app.dispatch_ui_command("edit.undo");
    s.settle();
    assert!(s.app.window_save_state().simulation_dirty);
    s.verify(35_000.0);
    s.app.dispatch_ui_command("edit.redo");
    s.settle();
    assert!(!s.app.window_save_state().has_unsaved_changes());
    s.verify(40_000.0);
    s.app.dispatch_ui_command("edit.redo");
    s.settle();
    assert!(s.app.window_save_state().simulation_dirty);
    s.verify(39_000.0);
}

#[test]
fn saving_a_pressure_draft_keeps_the_applied_result_and_protects_departure() {
    let (mut s, inputs) = with_unsaved_duty();
    let key = "unit:u-flash:outlet_pressure_pa";
    s.app.dispatch_ui_command("inspector.focus_unit:u-flash");
    s.app.dispatch_inspector_field_draft_update(
        radishflow_studio::inspector_draft_update_command_id(key),
        "1e-",
    );
    let draft = s.app.input_checkpoint();
    assert!(s.app.save_project());
    check_saved(&s.path);
    check_current(&mut s, &inputs, false);
    assert_eq!(s.app.window_save_state().pending_input_count, 1);
    assert_eq!(s.app.input_checkpoint(), draft);
    s.app.open_recent_project(s.path.clone());
    assert!(s.app.project_open.pending_confirmation.is_some());
    s.app.cancel_pending_project_open();
    assert_eq!(s.app.input_checkpoint(), draft);
    check_current(&mut s, &inputs, false);

    s.app.dispatch_inspector_field_draft_discard(
        radishflow_studio::inspector_draft_discard_command_id(key),
    );
    assert!(!s.app.window_save_state().needs_close_confirmation());
    check_current(&mut s, &inputs, false);
    let path = s.path.clone();
    reopen(&mut s, &path);
    assert!(s.app.pr76_basis.binding().is_some());
    s.app.pr76_auto.resume();
    s.settle();
    s.verify(40_000.0);
}

#[test]
fn reopening_without_the_payload_needs_confirmation_and_cannot_reuse_results() {
    let (mut s, inputs) = with_unsaved_duty();
    assert!(s.app.save_project());
    check_current(&mut s, &inputs, false);
    let path = s.path.clone();
    let body = fs::read(&path).unwrap();
    let dir = s.root.path().canonicalize().unwrap();
    let payload = dir.join("full-payload.json");
    let moved = dir.join("moved.json");
    fs::rename(&payload, &moved).unwrap();
    reopen(&mut s, &path);
    assert!(s.app.pr76_basis.binding().is_none());
    assert!(s.app.pr76_basis.binding_failure().is_none());
    let issue = s.app.pr76_auto.session.state().issue.as_ref().unwrap();
    assert!(issue.basis && !issue.blocking);
    assert!(
        s.app
            .platform_host
            .snapshot()
            .runtime
            .latest_solve_snapshot
            .is_none()
    );

    fs::rename(moved, payload).unwrap();
    s.settle();
    assert_eq!(s.app.pr76_auto.starts, 0);
    s.app.bind_auto_test_package(&dir);
    s.settle();
    let binding = s.app.pr76_basis.binding().unwrap();
    let old = inputs.binding().unwrap();
    assert_ne!(&binding, old);
    assert_eq!(binding.fingerprint(), old.fingerprint());
    assert_eq!(s.app.pr76_auto.starts, 1);
    s.verify(40_000.0);
    assert_eq!(fs::read(&path).unwrap(), body);
}
