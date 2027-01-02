//! Trial failures must not invoke the formal run's unbind or recovery paths.
use super::*;
use crate::design_specifications::heater::trial::{TrialError, TrialPhase as Stage};
use std::ops::ControlFlow::{Break, Continue};

struct FormalState {
    view: Snapshot,
    plan: rf_ui::flow_plan::FlowPlanConfiguration,
    binding: Binding,
}

impl FormalState {
    fn capture(c: &Client) -> Self {
        let p = c.w.project.as_ref().unwrap();
        Self {
            view: c.view.clone(),
            plan: p.app.workspace.flow_plan.current().clone(),
            binding: p.binding.clone().unwrap(),
        }
    }

    fn check(&self, c: &mut Client) {
        c.ok(GetSnapshot);
        assert_eq!(c.view, self.view);
        assert!(c.w.worker.is_none());
        let p = c.w.project.as_ref().unwrap();
        assert_eq!(p.app.workspace.flow_plan.current(), &self.plan);
        assert_eq!(p.binding.as_ref(), Some(&self.binding));
    }
}

fn successful_trial(c: &mut Client, task: &HeaterTask) -> rf_app::FlowRunId {
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let id =
        c.w.run_heater_trial(task, checked, |_, _| Continue(()))
            .unwrap();
    assert!(c.w.heater_candidate(task, &id).is_some());
    id
}

#[test]
fn cancelling_at_any_boundary_or_inside_either_solve_supersedes_the_previous_candidate() {
    let (mut c, _, heater, _) = paused_train();
    c.ok(ResumeAuto);
    c.settle();
    check_duty(&c, &heater, 35_000.);
    let task = manual(&c, &heater).unwrap();
    let formal = FormalState::capture(&c);
    for (stop, inside) in [
        (Stage::Load, false),
        (Stage::Temperature, false),
        (Stage::Temperature, true),
        (Stage::Duty, false),
        (Stage::Duty, true),
        (Stage::Verify, false),
    ] {
        let prior = successful_trial(&mut c, &task);
        let checked = task.preflight(&c.w).into_checked().unwrap();
        let mut cancelled = false;
        let result = c.w.run_heater_trial(&task, checked, |phase, progress| {
            assert!(!cancelled, "unexpected progress after cancellation");
            if phase == stop && progress.is_some() == inside {
                cancelled = true;
                Break(())
            } else {
                Continue(())
            }
        });
        assert!(cancelled);
        assert!(matches!(result, Err(TrialError::Cancelled(phase)) if phase == stop));
        assert!(c.w.heater_candidate(&task, &prior).is_none());
        formal.check(&mut c);
    }
}

#[test]
fn starting_a_trial_requires_both_original_files_in_the_original_directory() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let formal = FormalState::capture(&c);
    let files = formal.binding.package().files();
    let holder = PropertyPackageCacheRoot::temporary("pr76-heater").unwrap();
    let held = holder.path().join("held");
    for file in [&files.manifest, &files.payload] {
        let prior = successful_trial(&mut c, &task);
        let checked = task.preflight(&c.w).into_checked().unwrap();
        fs::rename(file, &held).unwrap();
        if file == &files.payload {
            fs::copy(&held, file).unwrap();
        }
        let result = c.w.run_heater_trial(&task, checked, |_, _| Continue(()));
        fs::rename(&held, file).unwrap();
        assert!(matches!(
            result,
            Err(TrialError::Package {
                phase: Stage::Load,
                ..
            })
        ));
        assert!(c.w.heater_candidate(&task, &prior).is_none());
        formal.check(&mut c);
    }

    // Preserve both file identities, changing only the containing directory.
    let prior = successful_trial(&mut c, &task);
    let checked = task.preflight(&c.w).into_checked().unwrap();
    let dir = files.payload.parent().unwrap();
    fs::rename(dir, &held).unwrap();
    fs::create_dir(dir).unwrap();
    for path in [&files.manifest, &files.payload] {
        fs::rename(held.join(path.file_name().unwrap()), path).unwrap();
    }
    let result = c.w.run_heater_trial(&task, checked, |_, _| Continue(()));
    for path in [&files.manifest, &files.payload] {
        fs::rename(path, held.join(path.file_name().unwrap())).unwrap();
    }
    fs::rename(&held, dir).unwrap();
    assert!(matches!(
        result,
        Err(TrialError::Package {
            phase: Stage::Load,
            ..
        })
    ));
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    formal.check(&mut c);
}

#[test]
fn package_drift_between_solves_or_before_acceptance_cannot_publish_evidence() {
    let (mut c, _, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let formal = FormalState::capture(&c);
    let path = &formal.binding.package().files().payload;
    let original = fs::read(path).unwrap();
    let mut damaged = original.clone();
    damaged[0] ^= 1;
    for stage in [Stage::Duty, Stage::Verify] {
        let prior = successful_trial(&mut c, &task);
        let checked = task.preflight(&c.w).into_checked().unwrap();
        let mut injected = false;
        let result = c.w.run_heater_trial(&task, checked, |phase, progress| {
            if phase == stage && progress.is_none() {
                fs::write(path, &damaged).unwrap();
                injected = true;
            }
            Continue(())
        });
        fs::write(path, &original).unwrap();
        assert!(injected);
        assert!(matches!(result, Err(TrialError::Package { phase, .. }) if phase == stage));
        assert!(c.w.heater_candidate(&task, &prior).is_none());
        formal.check(&mut c);
    }
}

#[test]
fn identical_inputs_do_not_revive_a_candidate_after_task_plan_or_binding_changes() {
    let (mut c, _, heater, _) = paused_train();
    let graph = c.model().clone();
    let mut task = manual(&c, &heater).unwrap();
    let first = successful_trial(&mut c, &task);
    let next = successful_trial(&mut c, &task);
    assert_ne!(first, next);
    assert!(c.w.heater_candidate(&task, &first).is_none());
    assert!(
        c.w.heater_candidate(&manual(&c, &heater).unwrap(), &next)
            .is_none()
    );
    task.edit(|s| s.replace(Target, "358 K"));
    task.edit(|s| s.replace(Target, "357 K"));
    assert!(c.w.heater_candidate(&task, &next).is_none());

    let prior = successful_trial(&mut c, &task);
    let stale = task.preflight(&c.w).into_checked().unwrap();
    change_duty(&mut c, &heater, "40 kW");
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    c.back();
    assert_eq!(c.model(), &graph);
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    let result =
        c.w.run_heater_trial(&task, stale, |_, _| panic!("stale check reached execution"));
    assert!(matches!(result, Err(TrialError::Ineligible(_))));

    let task = manual(&c, &heater).unwrap();
    let prior = successful_trial(&mut c, &task);
    let package = c.view.package.bound.clone().unwrap();
    c.select_basis(&ALL);
    assert_eq!(c.view.package.bound.as_ref(), Some(&package));
    assert_eq!(c.model(), &graph);
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    c.quiet_model();
}

#[test]
fn discarding_a_draft_cannot_resurrect_the_prior_candidate() {
    let (mut c, feed, heater, _) = paused_train();
    let task = manual(&c, &heater).unwrap();
    let prior = successful_trial(&mut c, &task);
    c.set_cell(&feed, FeedTarget::Temperature, "1e-");
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    c.ok(DiscardDraft {
        draft_id: c.draft(Feed).draft_id.clone(),
    });
    assert!(c.w.heater_candidate(&task, &prior).is_none());
    successful_trial(&mut c, &task);
}
