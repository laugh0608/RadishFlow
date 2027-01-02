//! Step 07. Let a real worker finish, then cancel before the host polls it.
//! In particular, the solver has not observed a stop flag in these cases.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Success,
    CpFailure,
    InvalidPayload,
    MissingFile,
}

const CASES: [Pending; 4] = [
    Pending::Success,
    Pending::CpFailure,
    Pending::InvalidPayload,
    Pending::MissingFile,
];

pub(super) fn wait_for_worker(c: &Client, phase: Phase) {
    assert_eq!(c.view.controls.phase, phase);
    assert!(c.view.result.is_none() && c.view.issue.is_none());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.w.worker.as_ref().unwrap().finished() {
        assert!(Instant::now() < deadline, "waiting for {phase:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn queue(c: &mut Client, phase: Phase, pending: Pending) -> String {
    let path = c.files().payload;
    let moved = path.with_extension("held");
    let original = fs::read(&path).unwrap();
    let damage = || match pending {
        Pending::InvalidPayload => fs::write(&path, b"{}").unwrap(),
        Pending::MissingFile => fs::rename(&path, &moved).unwrap(),
        _ => {}
    };
    if phase == Phase::Solving {
        damage();
    }
    if pending == Pending::CpFailure {
        c.ok(PauseAuto);
        c.update(Feed, "299");
        c.apply(Feed);
        c.heat("39");
        c.ok(ResumeAuto);
    } else {
        c.heat("39");
    }
    let run = c.view.controls.run_id.clone().unwrap();
    wait_for_worker(c, Phase::Solving);
    if phase == Phase::Verifying {
        // The solve's package read must succeed before damaging the verification input.
        damage();
        assert!(c.finish(Outcome::Accepted).is_none());
        assert_eq!(c.view.controls.run_id.as_ref(), Some(&run));
        wait_for_worker(c, Phase::Verifying);
    }
    // Restore this copy's contents and inode before either cancelling or collecting.
    match pending {
        Pending::InvalidPayload => fs::write(&path, original).unwrap(),
        Pending::MissingFile => fs::rename(&moved, &path).unwrap(),
        _ => {}
    }
    run
}

fn assert_paused(c: &Client, phase: Phase, package: &PackageView) {
    let controls = &c.view.controls;
    assert_eq!(controls.phase, phase);
    assert_eq!(controls.mode, RunMode::Paused);
    assert!(controls.run_id.is_none() && !controls.can_pause && controls.can_edit);
    assert_eq!(controls.can_resume, phase == Phase::Idle);
    assert_eq!(&c.view.package, package);
    assert!(c.view.result.is_none() && c.view.issue.is_none());
}

fn cancel_queued(phase: Phase, pending: Pending) {
    let mut c = Client::confirmed();
    let initial = c.readings(4.878461);
    let package = c.view.package.clone();
    let run_id = queue(&mut c, phase, pending);
    let cancel = CancelRun {
        run_id: run_id.clone(),
    };
    c.ok(cancel.clone());
    assert_paused(&c, Phase::Draining, &package);
    assert_eq!(c.reject(cancel.clone()), "studio.workbench.stale");
    if pending == Pending::CpFailure {
        c.update(Feed, "330");
        c.apply(Feed);
    }
    for (kw, watts) in [("30", 30_000.), ("40", 40_000.)] {
        c.heat(kw);
        let units = &c.view.graph.as_ref().unwrap().units;
        let heater = units.iter().find(|u| u.id == "u-heater").unwrap();
        assert_eq!(heater.heat_duty_w, Some(watts));
        assert_eq!(c.reject(ResumeAuto), "studio.workbench.busy");
        assert_paused(&c, Phase::Draining, &package);
    }
    let graph = c.view.graph.clone();
    assert!(c.finish(Outcome::Cancelled).is_none());
    c.ok(GetSnapshot);
    assert_eq!(c.view.graph, graph);
    assert_paused(&c, Phase::Idle, &package);
    assert!(c.w.poll().is_none());

    c.ok(ResumeAuto);
    let latest = c.view.controls.run_id.clone().unwrap();
    assert_ne!(latest, run_id);
    for stage in [Phase::Solving, Phase::Verifying] {
        assert_eq!(c.reject(cancel.clone()), "studio.workbench.stale");
        assert_eq!(c.view.controls.phase, stage);
        assert_eq!(c.view.controls.run_id.as_ref(), Some(&latest));
        assert!(c.view.result.is_none() && c.view.issue.is_none());
        assert!(c.finish(Outcome::Accepted).is_none());
    }
    assert_eq!(c.view.controls.phase, Phase::Idle);
    assert_eq!(c.view.controls.mode, RunMode::Auto);
    assert!(c.view.controls.run_id.is_none() && c.view.issue.is_none());
    assert_eq!(c.view.package, package);
    assert_ne!(c.readings(5.071318), initial);
    let steps = &c.view.result.as_ref().unwrap().readings.steps;
    let heater = steps.iter().find(|s| s.unit_id == "u-heater").unwrap();
    assert_eq!(heater.energy_balance.as_ref().unwrap().heat_duty_w, 40_000.);
    assert!(c.w.poll().is_none());
}

#[test]
fn cancelled_solve_cannot_publish_or_start_verification() {
    for pending in CASES {
        cancel_queued(Phase::Solving, pending);
    }
}

#[test]
fn cancelled_verification_cannot_publish_or_unbind() {
    for pending in CASES {
        cancel_queued(Phase::Verifying, pending);
    }
}

#[test]
fn queued_errors_without_cancellation_still_reach_the_view() {
    for phase in [Phase::Solving, Phase::Verifying] {
        for (pending, code) in [
            (Pending::InvalidPayload, "property_package.invalid_data"),
            (
                Pending::MissingFile,
                "property_package.resource_unavailable",
            ),
        ] {
            let mut c = Client::confirmed();
            queue(&mut c, phase, pending);
            assert_eq!(c.finish(Outcome::Rejected).unwrap().code, code);
            assert_eq!(c.view.issue.as_ref().unwrap().code, code);
            assert!(c.view.package.bound.is_none() && c.view.result.is_none());
            assert!(!c.view.controls.can_resume);
        }
    }
    let mut c = Client::confirmed();
    queue(&mut c, Phase::Verifying, Pending::CpFailure);
    assert!(c.finish(Outcome::Accepted).is_none());
    assert_eq!(
        c.view.issue.unwrap().code,
        "thermo.pr76.temperature_outside_cp_domain"
    );
    assert!(c.view.package.bound.is_some() && c.view.result.is_none());
}
