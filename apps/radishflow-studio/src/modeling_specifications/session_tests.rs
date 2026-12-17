use super::*;
use rf_ui::DocumentMetadata;

fn document() -> FlowsheetDocument {
    let project = rf_store::parse_project_file_json(include_str!(
        "../../../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json"
    ))
    .unwrap();
    FlowsheetDocument::new(
        project.document.flowsheet,
        DocumentMetadata::new("session-test", "Example", std::time::UNIX_EPOCH),
    )
}

fn missing_temperature(document: &mut FlowsheetDocument) {
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap()
        .parameters
        .outlet_temperature_k = None;
    document.revision += 1;
}

#[test]
fn unknown_stale_and_failed_reports_never_publish_zero_current_problems() {
    let mut document = document();
    missing_temperature(&mut document);
    let mut session = ModelingCheckSession::new(&document);
    assert_eq!(session.current_count(), None);
    session.refresh(&document);
    assert_eq!(session.current_count(), Some(1));
    let old = session.report().unwrap().clone();
    document.revision += 1;
    session.observe_document(&document);
    assert_eq!(session.phase(), &ModelingCheckPhase::Stale);
    assert_eq!(session.current_count(), None);
    let ticket = session.begin(&document);
    session.finish(&ticket, Err(ModelingCheckFailure::Panicked), &document);
    assert_eq!(session.current_count(), None);
    assert_eq!(session.report(), Some(&old));
    assert_eq!(session.entries().len(), 1);
    session.refresh(&document);
    assert!(
        matches!(session.phase(), ModelingCheckPhase::Failed(_)),
        "a failed check awaits explicit retry"
    );
    session.recheck(&document);
    assert_eq!(session.current_count(), Some(1));
}

#[test]
fn late_revision_generation_and_reopened_session_results_are_rejected() {
    let mut document = document();
    let mut session = ModelingCheckSession::new(&document);
    let first = session.begin(&document);
    let first_report = check_modeling_specifications(&document, first.identity.session);
    let next = session.begin(&document);
    assert!(!session.finish(&first, Ok(first_report.clone()), &document));
    document.revision += 1;
    assert!(!session.finish(&next, Ok(first_report.clone()), &document));
    let reopened = session.begin(&document);
    let reopened_report = check_modeling_specifications(&document, reopened.identity.session);
    session.replace_document(&document);
    assert_ne!(session.identity().session, reopened.identity.session);
    assert!(!session.finish(&reopened, Ok(reopened_report), &document));
    session.refresh(&document);
    assert_eq!(session.current_count(), Some(0));
}

#[test]
fn wrong_report_identity_is_failure_and_preserves_previous_facts() {
    let mut document = document();
    missing_temperature(&mut document);
    let mut session = ModelingCheckSession::new(&document);
    session.refresh(&document);
    let before = session.entries().to_vec();
    let ticket = session.begin(&document);
    let wrong = check_modeling_specifications(&document, ModelingCheckSessionId(999));
    assert!(session.finish(&ticket, Ok(wrong), &document));
    assert_eq!(
        session.phase(),
        &ModelingCheckPhase::Failed(ModelingCheckFailure::RejectedReportIdentity)
    );
    assert_eq!(session.entries(), before);
}

#[test]
fn pressure_fact_identity_ignores_values_names_and_revision() {
    let mut document = document();
    let heater = document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap();
    heater.parameters.outlet_pressure_pa = Some(1e9);
    let mut session = ModelingCheckSession::new(&document);
    session.refresh(&document);
    let key = session
        .entries()
        .iter()
        .find(|e| e.key.rule == SpecificationRule::PressureRelationship)
        .unwrap()
        .key
        .clone();
    let heater = document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap();
    heater.name = "新名称".into();
    heater.parameters.outlet_pressure_pa = Some(2e9);
    document.revision += 1;
    session.refresh(&document);
    assert!(session.entries().iter().any(|e| e.key == key));
    assert!(session.changes().is_empty());
}

#[test]
fn interrupted_scope_stays_unconfirmed_across_rechecks_until_evaluated() {
    let mut document = document();
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap()
        .parameters
        .outlet_pressure_pa = Some(1e9);
    let mut session = ModelingCheckSession::new(&document);
    session.refresh(&document);
    let original_ports = document.flowsheet.units[&UnitId::new("heater-1")]
        .ports
        .clone();
    document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap()
        .ports
        .iter_mut()
        .find(|p| p.name == "inlet")
        .unwrap()
        .stream_id = None;
    document.revision += 1;
    session.refresh(&document);
    for _ in 0..2 {
        assert!(
            session
                .entries()
                .iter()
                .any(|e| e.key.rule == SpecificationRule::PressureRelationship
                    && e.state == SpecificationEntryState::Unconfirmed)
        );
        assert!(
            !session
                .changes()
                .iter()
                .any(|e| e.key.rule == SpecificationRule::PressureRelationship)
        );
        session.recheck(&document);
    }
    let heater = document
        .flowsheet
        .units
        .get_mut(&UnitId::new("heater-1"))
        .unwrap();
    heater.ports = original_ports;
    heater.parameters.outlet_pressure_pa = Some(1.0);
    document.revision += 1;
    session.refresh(&document);
    assert!(
        session
            .changes()
            .iter()
            .any(|e| e.key.rule == SpecificationRule::PressureRelationship
                && e.state == SpecificationEntryState::Resolved)
    );
}

#[test]
fn removed_target_is_not_resolved_or_rebound_to_same_name() {
    let mut document = document();
    missing_temperature(&mut document);
    let mut session = ModelingCheckSession::new(&document);
    session.refresh(&document);
    let original = session.entries()[0].key.clone();
    let mut replacement = document
        .flowsheet
        .units
        .remove(&UnitId::new("heater-1"))
        .unwrap();
    replacement.id = UnitId::new("different-id");
    document.flowsheet.insert_unit(replacement).unwrap();
    document.revision += 1;
    session.refresh(&document);
    assert!(
        session
            .changes()
            .iter()
            .any(|e| e.key == original && e.state == SpecificationEntryState::TargetRemoved)
    );
    assert!(!original.targets[0].exists(&document));
    assert!(
        session.entries().iter().any(|e| e.key != original
            && matches!(e.problem, SpecificationProblem::MissingParameter { .. }))
    );
}

#[test]
fn repeated_refresh_and_localized_presentation_do_not_recheck_or_mutate_document() {
    let mut document = document();
    missing_temperature(&mut document);
    let mut session = ModelingCheckSession::new(&document);
    session.refresh(&document);
    let original_session = session.clone();
    let original_document = document.clone();
    for _ in 0..4 {
        session.refresh(&document);
    }
    assert_eq!(session, original_session);
    assert_eq!(document, original_document);
}

#[test]
fn late_workspace_report_preserves_the_reopened_check_in_progress_and_after_completion() {
    let original = rf_ui::AppState::new(document());
    let reopened = rf_ui::AppState::new(original.workspace.document.clone());
    let mut checks = ModelingCheckSession::new(&original.workspace.document);
    let old = checks.begin_workspace(&original.workspace);
    let previous =
        check_workspace_modeling_specifications(&original.workspace, checks.identity().session);
    checks.replace_document(&reopened.workspace.document);
    let next = checks.begin_workspace(&reopened.workspace);
    let report =
        check_workspace_modeling_specifications(&reopened.workspace, checks.identity().session);
    let pending = checks.clone();
    assert!(!checks.finish_workspace(&old, Ok(previous.clone()), &reopened.workspace));
    assert_eq!(checks, pending);
    assert!(checks.finish_workspace(&next, Ok(report), &reopened.workspace));
    let completed = checks.clone();
    assert!(!checks.finish_workspace(&old, Ok(previous), &reopened.workspace));
    assert_eq!(checks, completed);
    assert!(checks.current_report().is_some());
}

#[test]
fn late_workspace_report_cannot_revoke_a_newer_plan_or_its_pending_check() {
    use rf_ui::flow_plan::FlowPlanConfiguration;
    let mut app = crate::qs1_test_support::recycle_case(0.6);
    let mut checks = ModelingCheckSession::new(&app.workspace.document);
    let old = checks.begin_workspace(&app.workspace);
    let previous =
        check_workspace_modeling_specifications(&app.workspace, checks.identity().session);
    crate::qs1_test_support::select(&mut app, FlowPlanConfiguration::Acyclic);
    checks.refresh_workspace(&app.workspace);
    let newer = checks.clone();
    assert!(!checks.finish_workspace(&old, Ok(previous), &app.workspace));
    assert_eq!(checks, newer);
    let next = checks.begin_workspace(&app.workspace);
    let pending = checks.clone();
    assert!(!checks.finish_workspace(&old, Err(ModelingCheckFailure::Panicked), &app.workspace));
    assert_eq!(checks, pending);
    let report = check_workspace_modeling_specifications(&app.workspace, checks.identity().session);
    assert!(checks.finish_workspace(&next, Ok(report), &app.workspace));
}

#[test]
fn late_workspace_report_from_an_independent_owner_with_the_same_counters_is_ignored() {
    let app = rf_ui::AppState::new(document());
    let other = rf_ui::AppState::new(app.workspace.document.clone());
    let mut checks = ModelingCheckSession::new(&app.workspace.document);
    let mut foreign = ModelingCheckSession::new(&other.workspace.document);
    let ticket = checks.begin_workspace(&app.workspace);
    let old = foreign.begin_workspace(&other.workspace);
    assert_eq!(checks.identity(), foreign.identity());
    let before = checks.clone();
    assert!(!checks.finish_workspace(&old, Err(ModelingCheckFailure::Panicked), &app.workspace));
    assert_eq!(checks, before);
    let report = check_workspace_modeling_specifications(&app.workspace, checks.identity().session);
    assert!(checks.finish_workspace(&ticket, Ok(report), &app.workspace));
}

fn forked_inputs() -> (rf_ui::AppState, rf_ui::AppState) {
    let mut document = document();
    missing_temperature(&mut document);
    let mut left = rf_ui::AppState::new(document);
    let mut right = left.clone();
    let unit_id = UnitId::new("heater-1");
    let mut flow = left.workspace.document.flowsheet.clone();
    flow.units
        .get_mut(&unit_id)
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(345.0);
    left.commit_document_change(
        rf_ui::DocumentCommand::SetUnitParameter {
            unit_id: unit_id.clone(),
            parameter: "outlet_temperature_k".into(),
            value: rf_ui::CommandValue::Number(345.0),
        },
        flow,
        std::time::UNIX_EPOCH,
    )
    .unwrap();
    let mut flow = right.workspace.document.flowsheet.clone();
    flow.units.get_mut(&unit_id).unwrap().name = "Right".into();
    right
        .commit_document_change(
            rf_ui::DocumentCommand::RenameUnit {
                unit_id,
                new_name: "Right".into(),
            },
            flow,
            std::time::UNIX_EPOCH,
        )
        .unwrap();
    assert_eq!(
        left.workspace.document.revision,
        right.workspace.document.revision
    );
    assert_eq!(
        left.workspace.flow_plan.generation(),
        right.workspace.flow_plan.generation()
    );
    (left, right)
}

#[test]
fn workspace_refresh_rechecks_divergent_inputs_but_ignores_solve_revocation() {
    let (left, mut right) = forked_inputs();
    let mut checks = ModelingCheckSession::new(&left.workspace.document);
    checks.refresh_workspace(&left.workspace);
    assert_eq!(checks.current_count(), Some(0));
    checks.refresh_workspace(&right.workspace);
    assert_eq!(checks.current_count(), Some(1));
    let checked = checks.clone();
    right.workspace.revoke_flow_run_acceptance();
    checks.refresh_workspace(&right.workspace);
    assert_eq!(checks, checked);
    checks.refresh_workspace(&left.workspace);
    assert_eq!(checks.current_count(), Some(0));
}

#[test]
fn active_workspace_check_tracks_formal_inputs_even_at_the_same_revision() {
    let (left, mut right) = forked_inputs();
    let mut checks = ModelingCheckSession::new(&left.workspace.document);
    let old = checks.begin_workspace(&left.workspace);
    let report =
        check_workspace_modeling_specifications(&left.workspace, checks.identity().session);
    assert!(!checks.finish_workspace(&old, Ok(report), &right.workspace));
    assert_eq!(checks.phase(), &ModelingCheckPhase::Stale);
    let next = checks.begin_workspace(&right.workspace);
    let report =
        check_workspace_modeling_specifications(&right.workspace, checks.identity().session);
    right.workspace.revoke_flow_run_acceptance();
    assert!(checks.finish_workspace(&next, Ok(report), &right.workspace));
    assert!(checks.current_report().is_some());
}

#[test]
fn formal_report_and_pending_check_follow_plan_generation_without_physical_edit() {
    use rf_ui::flow_plan::*;
    let mut app = crate::qs1_test_support::recycle_case(0.6);
    let mut checks = ModelingCheckSession::new(&app.workspace.document);
    checks.refresh_workspace(&app.workspace);
    assert!(checks.current_report().unwrap().plan_generation.is_some());
    assert!(
        !checks
            .current_report()
            .unwrap()
            .problems
            .iter()
            .any(|p| matches!(p, SpecificationProblem::Topology(_)))
    );
    let ticket = checks.begin_workspace(&app.workspace);
    let report = check_workspace_modeling_specifications(&app.workspace, checks.identity().session);
    let revision = app.workspace.document.revision;
    crate::qs1_test_support::select(&mut app, FlowPlanConfiguration::Acyclic);
    assert_eq!(app.workspace.document.revision, revision);
    assert!(!checks.finish_workspace(&ticket, Ok(report), &app.workspace));
    assert_eq!(checks.phase(), &ModelingCheckPhase::Stale);
    checks.refresh_workspace(&app.workspace);
    assert!(
        checks
            .current_report()
            .unwrap()
            .problems
            .iter()
            .any(|p| matches!(p, SpecificationProblem::Topology(_)))
    );
}
