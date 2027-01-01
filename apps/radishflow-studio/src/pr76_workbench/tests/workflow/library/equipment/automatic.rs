//! Exercise authoring through protocol actions. The host can hold a completed
//! worker between dispatch and poll to reproduce stale replies deterministically.
mod design;

use super::*;
use PreflightStatus::{Conflict, Draft, Missing, Ready};
use cancelled::wait_for_worker;

const ALL: [&str; 4] = ["comp-b", "comp-c", "comp-a", "comp-d"];
const RECIPE: &str = "22\t18\t25\t35";

fn outlet(unit: &str) -> TopologyEdit {
    TopologyEdit::Connect {
        source: port(unit, "outlet"),
        sink: None,
    }
}

fn train() -> (Client, String, String, String) {
    let mut c = fresh();
    c.create_blank("预检与运行");
    let feed = c.place(PlacementKind::Feed, -200., 0.);
    let heater = c.place(Heater, 0., 0.);
    let valve = c.place(Valve, 200., 0.);
    c.commit_edit(wire(&feed, &heater));
    c.commit_edit(wire(&heater, &valve));
    c.commit_edit(outlet(&valve));
    c.select_basis(&ALL);
    c.specify(&feed, RECIPE);
    c.replace_equipment(&valve, Pressure, "2 MPa");
    c.submit_unit(&valve);
    assert_eq!(c.view.controls.mode, RunMode::Auto);
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, Missing);
    assert!(check.issues.iter().any(|issue| {
        issue.category == Missing
            && issue.unit_id.as_ref() == Some(&heater)
            && issue.field.as_deref() == Some("mode")
    }));
    c.choose(&heater, Mode::Duty);
    (c, feed, heater, valve)
}

fn change_duty(c: &mut Client, heater: &str, text: &str) {
    let revision = c.model().revision;
    c.replace_equipment(heater, Duty, text);
    c.ok(c.submission_for(heater, ApplyIntent::Apply));
    assert_eq!(c.model().revision, revision);
    assert!(c.view.result.is_none());
}

fn check_duty(c: &Client, heater: &str, watts: f64) -> String {
    assert!(c.view.issue.is_none(), "{:?}", c.view.issue);
    let result = c.view.result.as_ref().unwrap();
    let step = result
        .readings
        .steps
        .iter()
        .find(|s| s.unit_id == heater)
        .unwrap();
    let balance = step.energy_balance.as_ref().unwrap();
    assert_eq!(balance.heat_duty_w, watts);
    assert!(balance.residual_w.abs() <= 1e-6);
    result.result_id.clone()
}

#[test]
fn last_duty_runs_before_first_save_and_only_committed_changes_replace_readings() {
    let (mut c, feed, heater, valve) = train();
    change_duty(&mut c, &heater, "35 kW");
    let controls = &c.view.controls;
    let check = controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, Ready);
    assert!(check.issues.is_empty());
    assert_eq!(controls.mode, RunMode::Auto);
    assert_eq!(controls.phase, Phase::Solving);
    assert!(controls.can_edit && controls.can_pause && !controls.can_resume);
    assert!(!controls.can_select_package && controls.save_id.is_none());
    assert!(controls.history_id.is_none() && controls.topology.as_ref().unwrap().edit_id.is_none());
    assert_eq!(controls.basis.as_ref().unwrap().schema_version, 5);
    let run = controls.run_id.clone().unwrap();
    let p = c.w.project.as_ref().unwrap();
    let save_id = p.save_id.clone();
    let history_id = p.history_id.clone();
    for action in [SelectPackage, SaveCopy { save_id }, Undo { history_id }] {
        assert_eq!(c.reject(action), busy().code);
        assert_eq!(c.view.controls.run_id.as_ref(), Some(&run));
        assert!(c.view.controls.basis.as_ref().unwrap().upgrade_id.is_none());
    }
    c.settle();
    let first = check_duty(&c, &heater, 35_000.);
    let r = &c.view.result.as_ref().unwrap().readings;
    assert_eq!((r.streams.len(), r.steps.len()), (3, 3));
    for unit in [&feed, &heater, &valve] {
        let outlet = c.bound(unit, "outlet").unwrap();
        let step = r.steps.iter().find(|s| s.unit_id == *unit).unwrap();
        assert_eq!(step.produced_stream_ids, [outlet]);
        let stream = r.streams.iter().find(|s| s.id == outlet).unwrap();
        assert_eq!(stream.overall_mole_fractions["comp-d"], 0.35);
        assert!(stream.overall_molar_enthalpy_j_per_mol.is_some());
        assert_eq!(stream.pressure_pa, if unit == &valve { 2e6 } else { 5e6 });
    }
    c.ok(c.movement(&heater, 17., 25.));
    c.ok(c.camera(Some(CanvasViewport {
        x: 55.,
        y: -20.,
        zoom: 1.2,
    })));
    c.ok(PauseAuto);
    assert!(c.view.controls.can_resume);
    c.ok(ResumeAuto);
    c.ok(GetSnapshot);
    assert!(c.w.worker.is_none());
    assert_eq!(first, check_duty(&c, &heater, 35_000.));
    c.set_cell(&feed, FeedTarget::Temperature, "1e-");
    assert_eq!(c.view.controls.preflight.as_ref().unwrap().status, Draft);
    assert_eq!(first, check_duty(&c, &heater, 35_000.));
    change_duty(&mut c, &heater, "40 kW");
    assert_eq!(c.view.controls.pending_drafts, 1);
    c.quiet_model();
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    c.settle();
    let second = check_duty(&c, &heater, 40_000.);
    assert_ne!(first, second);
    c.back();
    c.settle();
    assert_ne!(first, check_duty(&c, &heater, 35_000.));
    c.forward();
    c.settle();
    assert_ne!(second, check_duty(&c, &heater, 40_000.));
    assert!(c.library_view().history.is_none());
    assert!(c.library_view().delivery.is_none());
}

#[test]
fn inherited_pressure_conflict_revokes_readings_without_a_worker_and_requires_resume() {
    let (mut c, feed, heater, valve) = train();
    change_duty(&mut c, &heater, "35 kW");
    c.settle();
    let before = check_duty(&c, &heater, 35_000.);
    assert!(c.applied_unit(&heater).outlet_pressure_pa.is_none());
    c.set_cell(&feed, FeedTarget::Pressure, "1.9");
    c.apply(Feed);
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, Conflict);
    assert!(check.issues.iter().any(|issue| {
        issue.category == Conflict
            && issue.unit_id.as_ref() == Some(&valve)
            && issue.field.as_deref() == Some("pressure")
    }));
    c.quiet_model();
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    c.reject(ResumeAuto);
    c.set_cell(&feed, FeedTarget::Pressure, "5");
    c.apply(Feed);
    c.quiet_model();
    assert!(c.view.controls.can_resume);
    c.ok(ResumeAuto);
    c.settle();
    assert_ne!(before, check_duty(&c, &heater, 35_000.));
}

#[test]
fn late_solve_and_verification_only_release_their_own_slot_after_a_plan_change() {
    for phase in [Phase::Solving, Phase::Verifying] {
        let (mut c, _, heater, _) = train();
        change_duty(&mut c, &heater, "35 kW");
        let run_id = c.view.controls.run_id.clone().unwrap();
        if phase == Phase::Verifying {
            c.finish(Outcome::Accepted);
        }
        wait_for_worker(&c, phase);
        for text in ["40 kW", "30 kW", "35 kW"] {
            change_duty(&mut c, &heater, text);
            assert_eq!(c.view.controls.phase, Phase::Draining);
            assert!(c.view.controls.run_id.is_none());
        }
        c.finish(Outcome::Cancelled);
        assert_ne!(c.view.controls.run_id.as_ref(), Some(&run_id));
        assert_eq!(c.reject(CancelRun { run_id }), stale().code);
        c.settle();
        check_duty(&c, &heater, 35_000.);
    }
}

#[test]
fn cancel_rejects_queued_success_and_failure_then_resumes_the_latest_duty_only() {
    for phase in [Phase::Solving, Phase::Verifying] {
        for cp_error in [false, true] {
            let (mut c, feed, heater, _) = train();
            if cp_error {
                c.set_cell(&feed, FeedTarget::Temperature, "299");
                c.apply(Feed);
            }
            change_duty(&mut c, &heater, "35 kW");
            let run_id = c.view.controls.run_id.clone().unwrap();
            if phase == Phase::Verifying {
                c.finish(Outcome::Accepted);
            }
            wait_for_worker(&c, phase);
            let cancel = CancelRun { run_id };
            c.ok(cancel.clone());
            assert_eq!(c.view.controls.phase, Phase::Draining);
            assert_eq!(c.view.controls.mode, RunMode::Paused);
            assert!(!c.view.controls.can_resume && c.view.controls.run_id.is_none());
            if cp_error {
                c.set_cell(&feed, FeedTarget::Temperature, "330");
                c.apply(Feed);
            }
            change_duty(&mut c, &heater, "40 kW");
            c.reject(ResumeAuto);
            c.finish(Outcome::Cancelled);
            c.quiet_model();
            assert!(c.view.issue.is_none() && c.view.controls.can_resume);
            c.ok(ResumeAuto);
            assert_eq!(c.reject(cancel), stale().code);
            c.settle();
            check_duty(&c, &heater, 40_000.);
        }
    }
}

#[test]
fn a_real_cp_failure_pauses_until_repaired_and_manually_resumed() {
    let (mut c, feed, heater, _) = train();
    c.set_cell(&feed, FeedTarget::Temperature, "299");
    c.apply(Feed);
    change_duty(&mut c, &heater, "35 kW");
    c.settle();
    let issue = c.view.issue.as_ref().unwrap();
    assert_eq!(issue.code, "thermo.pr76.temperature_outside_cp_domain");
    assert_eq!(issue.component_ids, ["comp-d"]);
    assert_eq!(issue.unit_ids, [feed.as_str()]);
    assert_eq!(issue.stream_ids, [c.bound(&feed, "outlet").unwrap()]);
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(c.view.result.is_none() && !c.view.controls.can_resume);
    c.reject(ResumeAuto);
    c.set_cell(&feed, FeedTarget::Temperature, "330");
    c.apply(Feed);
    assert!(c.view.issue.is_none() && c.view.controls.can_resume);
    c.quiet_model();
    c.ok(ResumeAuto);
    c.settle();
    check_duty(&c, &heater, 35_000.);
}

#[test]
fn final_outlet_and_redo_run_multiple_feeds_and_heaters_by_id() {
    let mut c = fresh();
    c.create_blank("并列支路");
    let first = c.place(PlacementKind::Feed, 0., 0.);
    let second = c.place(PlacementKind::Feed, 0., 200.);
    let a = c.place(Heater, 300., 0.);
    let b = c.place(Heater, 300., 200.);
    c.commit_edit(wire(&first, &a));
    c.commit_edit(wire(&second, &b));
    c.commit_edit(outlet(&a));
    c.select_basis(&ALL);
    c.specify(&first, RECIPE);
    c.specify(&second, "20\t25\t20\t35");
    for (unit, text) in [(&a, "35 kW"), (&b, "25 kW")] {
        c.choose(unit, Mode::Duty);
        c.replace_equipment(unit, Duty, text);
        c.submit_unit(unit);
    }
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, Missing);
    assert_eq!(check.issues.len(), 1);
    assert_eq!(check.issues[0].unit_id.as_ref(), Some(&b));
    assert_eq!(check.issues[0].port.as_deref(), Some("outlet"));
    c.ok(c.prepare_edit(outlet(&b)));
    let preview = c
        .view
        .controls
        .topology
        .as_ref()
        .unwrap()
        .preview
        .as_ref()
        .unwrap();
    assert!(c.view.controls.run_id.is_none() && !c.view.controls.can_pause);
    let preview_id = preview.preview_id.clone();
    c.reject(PauseAuto);
    c.ok(ConfirmTopology { preview_id });
    c.settle();
    let original = check_duty(&c, &a, 35_000.);
    assert_eq!(original, check_duty(&c, &b, 25_000.));
    let findings = &c.view.result.as_ref().unwrap().readings;
    assert_eq!(findings.steps.len(), 4);
    for (unit, fraction) in [(&a, 0.22), (&b, 0.20)] {
        let id = c.bound(unit, "outlet").unwrap();
        let product = findings.streams.iter().find(|s| s.id == id).unwrap();
        assert_eq!(product.overall_mole_fractions["comp-a"], fraction);
    }
    c.back();
    c.quiet_model();
    assert_eq!(c.view.controls.preflight.as_ref().unwrap().status, Missing);
    c.forward();
    c.settle();
    assert_ne!(original, check_duty(&c, &a, 35_000.));
    check_duty(&c, &b, 25_000.);
}

#[test]
fn paused_before_completion_stays_paused_across_edits_and_resume_rejects_dirty_drafts() {
    let (mut c, feed, heater, _) = train();
    c.ok(PauseAuto);
    assert!(!c.view.controls.can_resume);
    c.reject(ResumeAuto);
    change_duty(&mut c, &heater, "35 kW");
    c.quiet_model();
    assert!(c.view.controls.can_resume);
    c.set_cell(&feed, FeedTarget::Temperature, "335");
    c.reject(ResumeAuto);
    c.quiet_model();
    c.apply(Feed);
    c.quiet_model();
    c.upgrade();
    c.ok(ResumeAuto);
    c.settle();
    let result = check_duty(&c, &heater, 35_000.);
    c.ok(c.movement(&heater, 12., 16.));
    c.save_managed();
    assert!(c.w.worker.is_none());
    assert_eq!(check_duty(&c, &heater, 35_000.), result);
}

#[test]
fn new_draft_during_verification_keeps_the_result_of_applied_inputs_only() {
    let (mut c, _, heater, _) = train();
    change_duty(&mut c, &heater, "35 kW");
    c.finish(Outcome::Accepted);
    wait_for_worker(&c, Phase::Verifying);
    let run = c.view.controls.run_id.clone();
    c.replace_equipment(&heater, Duty, "40 kW");
    assert_eq!(c.view.controls.phase, Phase::Verifying);
    assert_eq!(c.view.controls.run_id, run);
    c.finish(Outcome::Accepted);
    let previous = check_duty(&c, &heater, 35_000.);
    assert_eq!(c.applied_unit(&heater).heat_duty_w, Some(35_000.));
    let check = c.view.controls.preflight.as_ref().unwrap();
    assert_eq!(check.status, Draft);
    assert_eq!(check.issues[0].unit_id.as_ref(), Some(&heater));
    assert!(!c.w.session.busy() && c.w.worker.is_none());
    c.ok(c.submission_for(&heater, ApplyIntent::Apply));
    c.settle();
    assert_ne!(previous, check_duty(&c, &heater, 40_000.));
}

#[test]
fn reverting_the_last_composition_draft_releases_only_a_deferred_duty() {
    let (mut c, feed, heater, _) = train();
    change_duty(&mut c, &heater, "35 kW");
    c.settle();
    let before = check_duty(&c, &heater, 35_000.);
    let revision = c.model().revision;
    for new_duty in [false, true] {
        let fill = c.paste_choice(&feed, "20\t25\t20\t35", 0);
        c.ok(fill);
        assert_eq!(c.view.controls.pending_drafts, 1);
        assert_eq!(check_duty(&c, &heater, 35_000.), before);
        if new_duty {
            change_duty(&mut c, &heater, "40 kW");
            c.quiet_model();
        }
        c.ok(c.paste_action(&feed, PasteEdit::Revert));
        assert_eq!(c.model().revision, revision);
        assert_eq!(c.view.controls.pending_drafts, 0);
        assert_eq!(c.view.controls.preflight.as_ref().unwrap().status, Ready);
        if !new_duty {
            assert!(c.w.worker.is_none());
            assert_eq!(check_duty(&c, &heater, 35_000.), before);
        }
    }
    c.settle();
    assert_ne!(check_duty(&c, &heater, 40_000.), before);
    let streams = &c.view.result.as_ref().unwrap().readings.streams;
    assert!(
        streams
            .iter()
            .all(|s| s.overall_mole_fractions["comp-a"] == 0.22)
    );
    // Re-entering the applied fractions also clears the final pending edit.
    let fill = c.paste_choice(&feed, "20\t25\t20\t35", 0);
    c.ok(fill);
    change_duty(&mut c, &heater, "42 kW");
    c.quiet_model();
    let restore = c.paste_choice(&feed, RECIPE, 0);
    c.quiet_model();
    c.ok(restore);
    assert_eq!(c.view.controls.pending_drafts, 0);
    assert_eq!(c.model().revision, revision);
    c.settle();
    check_duty(&c, &heater, 42_000.);
}

#[test]
fn closing_drains_a_verified_but_unpublished_job_before_another_case_opens() {
    let (mut c, _, heater, _) = train();
    change_duty(&mut c, &heater, "35 kW");
    c.finish(Outcome::Accepted);
    wait_for_worker(&c, Phase::Verifying);
    let cancel = CancelRun {
        run_id: c.view.controls.run_id.clone().unwrap(),
    };
    let first = c.session.clone();
    c.leave(CloseChoice::Discard);
    assert_eq!(c.view.controls.phase, Phase::Draining);
    assert!(!c.view.controls.can_open && c.view.controls.run_id.is_none());
    c.reject(CreateBlankCase {
        name: "先回收".into(),
    });
    c.finish(Outcome::Cancelled);
    assert!(c.view.graph.is_none() && c.view.result.is_none());
    assert!(c.view.controls.preflight.is_none());
    c.list();
    c.create_blank("另一个工程");
    assert_ne!(first, c.session);
    c.reject(cancel);
    c.quiet_model();
}

#[test]
fn both_phases_require_the_original_package_files_but_a_revoked_error_cannot_unbind() {
    for phase in [Phase::Solving, Phase::Verifying] {
        for cancel in [false, true] {
            let (mut c, _, heater, _) = train();
            let package = c.view.package.clone();
            let p = c.w.project.as_ref().unwrap();
            let payload = p
                .binding
                .as_ref()
                .unwrap()
                .package()
                .files()
                .payload
                .clone();
            let original = payload.with_extension("held");
            let replace = || {
                fs::rename(&payload, &original).unwrap();
                fs::copy(&original, &payload).unwrap();
            };
            if phase == Phase::Solving {
                replace();
            }
            change_duty(&mut c, &heater, "35 kW");
            wait_for_worker(&c, Phase::Solving);
            if phase == Phase::Verifying {
                replace();
                c.finish(Outcome::Accepted);
                wait_for_worker(&c, Phase::Verifying);
            }
            let run_id = c.view.controls.run_id.clone().unwrap();
            let model = c.model().clone();
            if cancel {
                // Restore the original inode before delivering the obsolete error.
                fs::rename(&original, &payload).unwrap();
                c.ok(CancelRun {
                    run_id: run_id.clone(),
                });
                c.finish(Outcome::Cancelled);
                assert_eq!(c.view.package, package);
                assert!(c.view.issue.is_none());
            } else {
                let error = c.finish(Outcome::Rejected).unwrap();
                assert_eq!(error.code, "property_package.resource_unavailable");
                assert_eq!(c.view.issue.as_ref(), Some(&error));
                assert!(c.view.package.bound.is_none());
                assert_eq!(c.view.controls.preflight.as_ref().unwrap().binding, Missing);
                c.reject(ResumeAuto);
                c.select_basis(&ALL);
                assert_eq!(c.view.package, package);
                assert!(c.view.issue.is_none());
            }
            c.quiet_model();
            assert_eq!(c.model(), &model);
            assert!(c.view.controls.can_resume);
            c.ok(ResumeAuto);
            assert_ne!(c.view.controls.run_id.as_ref(), Some(&run_id));
            c.settle();
            check_duty(&c, &heater, 35_000.);
        }
    }
}
