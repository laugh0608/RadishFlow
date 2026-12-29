use super::*;
use CloseChoice::*;

impl Client {
    pub(super) fn resolve(&mut self, choice: CloseChoice) {
        let close_id = self.view.close.as_ref().unwrap().close_id.clone();
        self.send(
            ResolveClose { close_id, choice },
            if choice == Return {
                Outcome::Cancelled
            } else {
                Outcome::Accepted
            },
        );
    }
}

#[test]
fn late_panic_cannot_interrupt_cancellation_rescheduling_or_exit() {
    for verifying in [false, true] {
        for action in ["active", "cancel", "replace", "close"] {
            let mut c = Client::confirmed();
            let package = c.view.package.bound.clone();
            c.heat("39");
            if verifying {
                c.finish(Outcome::Accepted);
            }
            let run_id = c.view.controls.run_id.clone().unwrap();
            c.w.worker.as_mut().unwrap().panic_before_delivery();
            match action {
                "active" => {
                    let error = c.finish(Outcome::Rejected).unwrap();
                    assert_eq!(error.code, "studio.pr76.worker_failed");
                    assert_eq!(c.view.issue.as_ref().unwrap().code, error.code);
                    assert_eq!(c.view.controls.mode, RunMode::Paused);
                    assert!(c.view.controls.can_resume);
                    assert_eq!(c.view.package.bound, package);
                    continue;
                }
                "cancel" => c.ok(CancelRun { run_id }),
                "replace" => c.heat("40"),
                "close" => {
                    c.close();
                    c.resolve(Discard);
                }
                _ => unreachable!(),
            }
            assert_eq!(c.view.controls.phase, Phase::Draining);
            assert!(c.finish(Outcome::Cancelled).is_none());
            assert!(c.view.result.is_none() && c.view.issue.is_none());
            if action == "close" {
                assert!(c.w.is_closed());
                continue;
            }
            assert_eq!(c.view.package.bound, package);
            if action == "cancel" {
                assert!(c.view.controls.can_resume);
                c.heat("40");
                c.ok(ResumeAuto);
            }
            c.settle();
            c.readings(5.071318);
        }
    }
}

#[test]
fn close_drains_either_worker_stage_and_return_does_not_revive_it() {
    for verify in [false, true] {
        for give_up in [false, true] {
            let mut c = Client::confirmed();
            c.heat("39");
            if verify {
                c.finish(Outcome::Accepted);
            }
            c.close();
            c.resolve(Discard);
            assert!(c.view.close.as_ref().unwrap().waiting);
            assert!(!c.w.is_closed());
            if give_up {
                c.resolve(Return);
            }
            c.finish(Outcome::Cancelled);
            assert!(c.view.result.is_none());
            assert_eq!(c.w.is_closed(), !give_up);
            if give_up {
                assert_eq!(c.view.controls.mode, RunMode::Paused);
                c.ok(ResumeAuto);
                c.settle();
            } else {
                assert_eq!(c.view.controls.phase, Phase::Closed);
                assert!(c.view.graph.is_none() && !c.view.controls.can_open);
            }
        }
    }
}

#[test]
fn abandoning_an_unconfirmed_close_reschedules_the_latest_automatic_input() {
    let mut c = Client::confirmed();
    c.heat("39");
    c.heat("40");
    c.close();
    c.finish(Outcome::Cancelled);
    assert_eq!(c.view.controls.phase, Phase::Idle);
    c.resolve(Return);
    c.settle();
    c.readings(5.071318);
}

#[test]
fn returning_after_approved_exit_permanently_revokes_open_picker_and_confirm() {
    let mut c = Client::open();
    let session = c.session.clone();
    c.ok(OpenSampleCopy);
    c.close();
    c.resolve(Discard);
    c.resolve(Return);
    c.finish(Outcome::Cancelled);
    assert_eq!(c.session, session);
    c.ok(SelectPackage);
    let picker = c.w.take_picker().unwrap();
    c.close();
    c.resolve(Discard);
    c.resolve(Return);
    let r = c.w.finish_picker(picker, Some(c.files())).unwrap();
    c.accept(r, Outcome::Cancelled);
    assert!(c.view.package.candidate.is_none());
    let candidate_id = c.candidate();
    c.ok(ConfirmPackage { candidate_id });
    c.close();
    c.resolve(Discard);
    c.resolve(Return);
    c.finish(Outcome::Cancelled);
    assert!(c.view.package.bound.is_none());
    assert!(c.view.graph.unwrap().property_package_id.is_none());
}

#[test]
fn unissued_picker_is_cancelled_but_outstanding_callback_must_drain() {
    for issued in [true, false] {
        let mut c = Client::open();
        c.ok(SelectPackage);
        let picker = if issued { c.w.take_picker() } else { None };
        c.close();
        c.resolve(Discard);
        if let Some(picker) = picker {
            assert!(!c.w.is_closed());
            let reply = c.w.finish_picker(picker, None).unwrap();
            c.accept(reply, Outcome::Cancelled);
        }
        assert!(c.w.is_closed());
    }
}

#[test]
fn delayed_close_save_crossing_a_reload_is_not_a_reply_to_the_new_page() {
    let mut c = Client::confirmed();
    c.heat("40");
    c.close();
    c.resolve(Save);
    c.reattach();
    c.finish(Outcome::Cancelled);
    assert_eq!(c.view.controls.phase, Phase::Saving);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(r) = c.w.poll() {
            assert_eq!(r.request_id, None);
            c.accept(r, Outcome::Accepted);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(c.w.is_closed());
    let path = c.root.path().join("acyclic.rfproj.json");
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        saved["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"],
        40_000.
    );
}

#[test]
fn close_during_a_write_waits_and_external_changes_never_grant_exit() {
    for change in [false, true] {
        let mut c = Client::confirmed();
        let path = c.root.path().join("acyclic.rfproj.json");
        if change {
            fs::write(&path, "external").unwrap();
        }
        let save_id = c.view.controls.save_id.clone().unwrap();
        c.ok(SaveCopy { save_id });
        c.close();
        c.resolve(Save);
        assert!(!c.w.is_closed());
        if change {
            let failure = c.finish(Outcome::Rejected).unwrap();
            assert_eq!(failure.code, "store.project.save_target_changed");
            assert!(!c.w.is_closed());
            assert!(c.view.controls.dirty);
            assert_eq!(fs::read_to_string(path).unwrap(), "external");
            c.readings(4.878461);
        } else {
            c.finish(Outcome::Accepted);
            assert!(c.w.is_closed());
        }
    }
}

#[test]
fn closing_with_unapplied_text_requires_a_distinct_discard_decision() {
    let mut c = Client::confirmed();
    c.update(Feed, "299");
    let close_id = c.close();
    assert!(!c.view.close.as_ref().unwrap().can_save);
    assert_eq!(
        c.reject(ResolveClose {
            close_id: close_id.clone(),
            choice: Save
        }),
        "studio.workbench.close_drafts"
    );
    assert_eq!(c.draft(Feed).text, "299");
    c.resolve(Return);
    c.close();
    assert_eq!(
        c.reject(ResolveClose {
            close_id,
            choice: Discard
        }),
        "studio.workbench.stale"
    );
    c.resolve(Discard);
    assert!(c.w.is_closed());
}
