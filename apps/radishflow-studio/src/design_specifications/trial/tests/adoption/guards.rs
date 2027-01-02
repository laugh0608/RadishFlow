use super::*;

#[test]
fn only_the_current_dialog_of_the_current_successful_trial_can_confirm() {
    let b = basis();
    let mut app = case(false);
    let mut t = configured(&app);
    let before = app.workspace.clone();
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    let first = preview(&mut s, &t, &mut app, &b, &id);
    assert!(s.dismiss_preview(&first));
    assert!(!s.dismiss_preview(&first));
    let second = preview(&mut s, &t, &mut app, &b, &id);
    let third = preview(&mut s, &t, &mut app, &b, &id);
    assert_eq!(first.diff(), third.diff());
    for old in [&first, &second] {
        assert!(!s.dismiss_preview(old));
        assert!(matches!(
            s.request_confirmation(&t, host(&app, &b), old, provider(ID)),
            Err(AdoptionError::StalePreview)
        ));
    }
    let new_id = candidate(&mut s, &t, &app, &b);
    assert_ne!(new_id, id);
    let latest = preview(&mut s, &t, &mut app, &b, &new_id);
    assert_eq!(latest.diff().proposed, third.diff().proposed);
    assert!(matches!(
        s.request_preview(&t, host(&app, &b), &id, provider(ID)),
        Err(AdoptionError::WrongRun)
    ));
    assert!(matches!(
        s.request_confirmation(&t, host(&app, &b), &third, provider(ID)),
        Err(AdoptionError::StalePreview)
    ));
    assert!(s.dismiss_preview(&latest));
    t.edit(|v| v.target = CompositionInput::MolPerMol(0.45));
    let report = run_trial(&mut s, &t, host(&app, &b));
    assert!(matches!(report.outcome(), Err(TrialFailure::Equation(_))));
    let failed = report.step().run_id().clone();
    assert!(matches!(
        s.request_preview(&t, host(&app, &b), &failed, provider(ID)),
        Err(AdoptionError::NoCandidate)
    ));
    assert!(
        s.review(&t, host(&app, &b))
            .unwrap()
            .unwrap()
            .outcome()
            .is_err()
    );
    assert_eq!(app.workspace, before);
}

#[test]
fn cancellation_including_dismiss_after_join_keeps_the_slot_until_collection() {
    let b = basis();
    let mut app = case(false);
    let t = configured(&app);
    let mut s = TrialSession::default();
    let before = app.workspace.clone();
    let id = candidate(&mut s, &t, &app, &b);
    let mut first = preview(&mut s, &t, &mut app, &b, &id);
    for confirm in [false, true] {
        if confirm {
            first = preview(&mut s, &t, &mut app, &b, &id);
        }
        let worker = if confirm {
            s.request_confirmation(&t, host(&app, &b), &first, provider(ID))
        } else {
            s.request_preview(&t, host(&app, &b), &id, provider(ID))
        }
        .unwrap();
        let step = worker.step().clone();
        let done = worker.join();
        let h = host(&app, &b);
        assert_ne!(step.run_id(), &id);
        assert!(!s.cancel(&id));
        assert!(matches!(
            s.request_confirmation(&t, h, &first, provider(ID)),
            Err(AdoptionError::Busy)
        ));
        if confirm {
            assert!(s.dismiss_preview(&first));
            assert!(!s.dismiss_preview(&first));
        } else {
            assert!(s.cancel(step.run_id()));
        }
        assert!(s.cancelling());
        assert_eq!(s.pending(), Some(&step));
        assert!(matches!(
            s.request_preview(&t, h, &id, provider(ID)),
            Err(AdoptionError::Busy)
        ));
        let checked = t.preflight(h).into_checked().unwrap();
        assert!(matches!(
            s.start(&t, h, checked),
            Err(Issue {
                reason: Reason::Busy,
                ..
            })
        ));
        assert!(matches!(
            s.collect_adoption(&t, writable(&mut app, &b), done),
            Ok(AdoptionOutcome::Discarded)
        ));
        assert!(s.pending().is_none());
        assert!(matches!(
            s.request_confirmation(&t, host(&app, &b), &first, provider(ID)),
            Err(AdoptionError::StalePreview)
        ));
        assert_eq!(app.workspace, before);
    }
    let fresh = preview(&mut s, &t, &mut app, &b, &id);
    let worker = s
        .request_confirmation(&t, host(&app, &b), &fresh, provider(ID))
        .unwrap();
    assert!(!s.dismiss_preview(&first));
    assert!(matches!(
        s.collect_adoption(&t, writable(&mut app, &b), worker.join()),
        Ok(AdoptionOutcome::Adopted(_))
    ));
}

#[test]
fn detached_success_cannot_settle_another_session_or_cancel_its_check() {
    let b = basis();
    let mut app = case(false);
    let t = configured(&app);
    let before = app.workspace.clone();
    let mut old = TrialSession::default();
    let old_id = candidate(&mut old, &t, &app, &b);
    let dialog = preview(&mut old, &t, &mut app, &b, &old_id);
    let old_done = old
        .request_confirmation(&t, host(&app, &b), &dialog, provider(ID))
        .unwrap()
        .join();
    drop(old);
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    let p = preview(&mut s, &t, &mut app, &b, &id);
    let w = s
        .request_confirmation(&t, host(&app, &b), &p, provider(ID))
        .unwrap();
    assert!(matches!(
        s.collect_adoption(
            &t,
            Host {
                worker_busy: true,
                ..writable(&mut app, &b)
            },
            old_done
        ),
        Ok(AdoptionOutcome::Discarded)
    ));
    assert_eq!(s.pending(), Some(w.step()));
    assert!(!s.cancelling());
    assert!(!s.dismiss_preview(&dialog));
    let done = w.join();
    s.invalidate();
    assert!(s.cancelling());
    assert!(matches!(
        s.collect_adoption(&t, writable(&mut app, &b), done),
        Ok(AdoptionOutcome::Discarded)
    ));
    assert!(s.review(&t, host(&app, &b)).unwrap().is_none());
    assert_eq!(app.workspace, before);
}

#[test]
fn live_trial_must_agree_with_the_entire_preview_before_dispatch() {
    let b = basis();
    let mut app = case(false);
    let t = configured(&app);
    let mut s = TrialSession::default();
    let id = candidate(&mut s, &t, &app, &b);
    let before = app.workspace.clone();
    let p = preview(&mut s, &t, &mut app, &b, &id);
    // Internal fault injection. No public API accepts an edited projection.
    s.report.as_mut().unwrap().checked.trial.alpha = 0.61;
    assert!(matches!(
        s.request_confirmation(&t, host(&app, &b), &p, provider(ID)),
        Err(AdoptionError::StalePreview)
    ));
    assert!(s.pending().is_none());
    assert_eq!(app.workspace, before);
}
