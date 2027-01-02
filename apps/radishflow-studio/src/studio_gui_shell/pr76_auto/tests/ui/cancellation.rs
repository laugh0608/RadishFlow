//! Deliver commands and worker replies in a specified order, without timing a solve.
use super::*;
use egui::accesskit::{NodeId, Role};

fn cancel_button(tree: &TreeUpdate) -> NodeId {
    tree.nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Button && n.label() == Some("取消") && !n.is_disabled())
        .unwrap_or_else(|| panic!("missing cancel in {}", labels(tree)))
        .0
}

fn activate(target: NodeId) -> egui::Event {
    egui::Event::AccessKitActionRequest(ActionRequest {
        target,
        action: Action::Click,
        data: None,
    })
}

fn running_button(s: &mut Session) -> NodeId {
    // A newly focused window can start a file recheck on the first pass.
    s.frame(vec![]);
    let until = Instant::now() + Duration::from_secs(10);
    while s.app.pr76_basis.validating() {
        s.frame(vec![]);
        assert!(Instant::now() < until);
    }
    cancel_button(&s.frame(vec![]))
}

#[test]
fn cancel_during_the_solve_drains_before_resuming_only_the_latest_plan() {
    cancel_mid_solve(&mut Session::new(true));
}

#[test]
fn sampled_mid_solve_revocation_precedes_worker_completion_and_skips_verify() {
    let mut s = sampling::traced();
    cancel_mid_solve(&mut s);
    let rows = sampling::records(&mut s);
    let cancelled: Vec<_> = rows.iter().filter(|row| row["run"] == 2).collect();
    assert_eq!(
        cancelled
            .iter()
            .map(|r| r["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "dispatch",
            "cancel_requested",
            "revoked",
            "joined",
            "rejected"
        ]
    );
    assert_eq!(cancelled[3]["phase"], "solve");
    assert!(cancelled[3]["start_ns"].as_u64().unwrap() <= cancelled[2]["ns"].as_u64().unwrap());
    assert!(cancelled[2]["ns"].as_u64().unwrap() <= cancelled[3]["end_ns"].as_u64().unwrap());
}

fn cancel_mid_solve(s: &mut Session) {
    use radishflow_studio::WorkspaceSolveProgress;
    use std::sync::mpsc;
    s.settle();
    s.verify(35_000.);
    let binding = s.app.pr76_basis.binding().unwrap();
    let revision = s.app.platform_host.document().revision;
    s.heat(39_000.);
    let (arrived, progress) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    // Block the real solver between two units. No timing assumption about
    // how long a four-unit flowsheet takes or when the OS schedules it.
    s.app.finish_pr76_frame_with_progress(&s.ctx, move |event| {
        if let WorkspaceSolveProgress::Solving(p) = event
            && p.stage == rf_solver::SolveStage::UnitCompleted
        {
            let first = p.completed_units == 1;
            arrived.send(p).unwrap();
            if first {
                wait.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        }
    });
    let first = progress.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(first.total_units, Some(4));
    assert_eq!(first.current_unit, Some("u-feed".into()));
    let worker = s.app.pr76_auto.task.as_ref().unwrap();
    let flag = worker.attempt.clone();
    assert!(!worker.verifying && !worker.handle.is_finished());
    assert_eq!(
        s.app.pr76_auto.session.pending(),
        Some(worker.attempt.run_id())
    );
    readings::check_empty(s, "正在计算");
    s.click("取消");
    assert!(s.app.pr76_auto.session.pending().is_none());
    assert!(flag.is_cancelled());
    readings::check_empty(s, "正在取消");
    for duty in [30_000., 40_000.] {
        s.heat(duty);
        let waiting = s.frame(vec![]);
        assert!(
            waiting
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("取消中…") && n.is_disabled())
        );
        assert!(
            !waiting
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("恢复自动"))
        );
        assert_eq!(s.app.pr76_auto.starts, 2);
    }
    release.send(()).unwrap();
    s.settle();
    assert_eq!(progress.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    assert!(!s.app.background_busy());
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Paused);
    assert_eq!(s.app.platform_host.document().revision, revision);
    assert_eq!(s.app.pr76_basis.binding(), Some(binding));
    readings::check_empty(s, "已暂停");
    s.click("恢复自动");
    s.settle();
    s.verify(40_000.);
    assert_eq!(s.app.pr76_auto.starts, 3);
    let text = labels(&s.frame(vec![]));
    for value in ["357.577817", "5.071318", "4.928682"] {
        assert!(text.contains(value), "{text}");
    }
}

#[test]
fn delayed_cancel_click_cannot_stop_a_replacement_run() {
    let mut s = Session::new(true);
    s.heat(39_000.);
    let (release, old_flag) = s.hold_reply(false);
    let stale = running_button(&mut s);
    s.heat(40_000.);
    s.frame(vec![]);
    assert!(old_flag.is_cancelled());
    release.send(()).unwrap();
    s.queued();
    let (release, current_flag) = s.hold_reply(false);
    assert_eq!(s.app.pr76_auto.starts, 2);
    let current = cancel_button(&s.frame(vec![]));
    s.frame(vec![activate(stale)]);
    release.send(()).unwrap();
    s.settle();
    assert!(
        !current_flag.is_cancelled(),
        "stale {stale:?} current {current:?}"
    );
    assert_ne!(stale, current);
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Auto);
    assert_eq!(s.app.pr76_auto.starts, 2);
    s.verify(40_000.);
}

#[test]
fn same_path_reopen_rejects_verified_success_and_failure_but_cancelled_open_keeps_the_run() {
    for (reopen, invalid) in [(true, false), (true, true), (false, false)] {
        let mut s = Session::new(true);
        s.heat(40_000.);
        if invalid {
            s.feed(299.);
        }
        let (release, flag) = s.hold_reply(true);
        s.app.open_recent_project(s.path.clone());
        assert!(s.app.project_open.pending_confirmation.is_some());
        assert!(!flag.is_cancelled());
        s.click(if reopen {
            "仍然打开"
        } else {
            "取消打开"
        });
        assert_eq!(flag.is_cancelled(), reopen);
        release.send(()).unwrap();
        s.settle();
        assert!(s.app.pr76_auto.session.state().failure.is_none());
        if reopen {
            assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Review);
            assert_eq!(s.app.pr76_auto.accepted_run(), (0, None));
            assert!(s.app.pr76_basis.binding().is_none());
            s.app
                .bind_auto_test_package(&s.root.path().canonicalize().unwrap());
            s.settle();
            s.verify(35_000.);
        } else {
            s.verify(40_000.);
        }
        assert_eq!(s.app.pr76_auto.starts, 1);
    }
}

#[test]
fn cancel_outranks_late_solver_and_package_failures() {
    for broken_package in [false, true] {
        let mut s = Session::new(true);
        let confirmed = s.app.pr76_basis.binding().unwrap();
        if !broken_package {
            s.feed(299.);
        }
        let (release, _) = s.hold_reply(false);
        let cancel = running_button(&mut s);
        let path = s.root.path().join("full-payload.json");
        let bytes = fs::read(&path).unwrap();
        if broken_package {
            fs::write(&path, b"{}").unwrap();
        }
        release.send(()).unwrap();
        s.queued();
        s.tick();
        assert!(s.app.pr76_auto.task.as_ref().unwrap().verifying);
        s.queued();
        if broken_package {
            fs::write(&path, bytes).unwrap();
        }
        let verifying = s.frame(vec![activate(cancel)]);
        assert_eq!(cancel_button(&verifying), cancel);
        s.settle();
        let auto = &s.app.pr76_auto;
        assert_eq!(auto.session.state().mode, Mode::Paused);
        assert!(auto.session.state().result.is_none() && auto.session.state().failure.is_none());
        assert_eq!(auto.starts, 1);
        assert!(s.app.pr76_basis.binding_failure().is_none());
        assert_eq!(s.app.pr76_basis.binding(), Some(confirmed));
        if !broken_package {
            s.feed(330.);
        }
        s.click("恢复自动");
        s.settle();
        s.verify(35_000.);
        assert_eq!(s.app.pr76_auto.starts, 2);
    }
}

#[test]
fn review_waits_for_a_cancelled_editor_and_does_not_resume_it() {
    let mut s = Session::new(true);
    let (release, flag) = s.hold_reply(true);
    let _ = s.ctx.run(
        egui::RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| s.app.poll_pr76_basis(ctx),
    );
    let initial = s.frame(vec![]);
    let cancel = cancel_button(&initial);
    assert!(labels(&initial).contains("正在校验物性包"));
    let until = Instant::now() + Duration::from_secs(10);
    while s.app.pr76_basis.validating() {
        s.app.poll_pr76_basis(&s.ctx);
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
    let next = s.frame(vec![activate(cancel)]);
    assert!(!labels(&next).contains("正在校验物性包"));
    assert_eq!(cancel, cancel_button(&next));
    assert!(flag.is_cancelled());
    s.app.open_pr76_review(s.path.clone(), "review");
    assert!(s.app.has_pr76_review());
    for (name, value) in [
        ("清单", "full-manifest.json"),
        ("数据", "full-payload.json"),
    ] {
        let tree = s.frame(vec![]);
        let target = tree
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == Role::TextInput
                    && tree.nodes.iter().any(|(id, label)| {
                        n.labelled_by().contains(id)
                            && [label.label(), label.value()].contains(&Some(name))
                    })
            })
            .unwrap()
            .0;
        s.frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            target,
            action: Action::Focus,
            data: None,
        })]);
        s.frame(vec![egui::Event::Text(value.into())]);
    }
    let waiting = s.frame(vec![egui::Event::Key {
        key: egui::Key::F5,
        physical_key: Some(egui::Key::F5),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(labels(&waiting).contains("等待后台任务结束"));
    assert!(s.app.pr76_run.is_none() && s.app.pr76_auto.busy());
    release.send(()).unwrap();
    s.queued();
    s.frame(vec![]);
    assert!(!s.app.background_busy());
    s.click("运行 PR76 (F5)");
    assert!(s.app.pr76_run.is_some());
    let until = Instant::now() + Duration::from_secs(10);
    while s.app.pr76_run.is_some() {
        s.frame(vec![]);
        assert!(Instant::now() < until);
    }
    assert!(labels(&s.frame(vec![])).contains("4.878461"));
    s.click("返回工作区");
    readings::check_empty(&mut s, "已暂停");
    assert_eq!(s.app.pr76_auto.accepted_run(), (1, None));
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Paused);
    s.click("恢复自动");
    s.settle();
    s.verify(35_000.);
    assert_eq!(s.app.pr76_auto.starts, 2);
}
