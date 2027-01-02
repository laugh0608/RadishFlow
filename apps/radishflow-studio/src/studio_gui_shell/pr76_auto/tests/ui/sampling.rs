use super::*;
use crate::studio_gui_shell::pr76_auto::sampling::Trace;
use serde_json::Value;

pub(super) fn traced() -> Session {
    let mut s = Session::new(true);
    let path = s.root.path().canonicalize().unwrap().join("sample.jsonl");
    s.app.pr76_auto.trace = Some(Trace::open(&path).unwrap());
    s
}

pub(super) fn records(s: &mut Session) -> Vec<Value> {
    s.app.pr76_auto.finish_trace();
    let json = fs::read_to_string(s.root.path().join("sample.jsonl")).unwrap();
    let mut rows: Vec<Value> = json
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let end = rows.pop().unwrap();
    assert_eq!(end["dropped"], 0);
    assert_eq!(end["in_flight"], false);
    rows
}

#[test]
fn cancellation_drains_both_phases_without_a_late_publication() {
    for verify in [false, true] {
        let mut s = traced();
        s.heat(39_000.);
        let (release, attempt) = s.hold_reply(verify);
        s.frame(vec![]);
        s.click("取消");
        assert!(attempt.is_cancelled());
        for duty in [30_000., 40_000.] {
            s.heat(duty);
            let text = labels(&s.frame(vec![]));
            assert!(text.contains("取消中") && !text.contains("恢复自动"));
            assert_eq!(s.app.pr76_auto.starts, 1);
        }
        release.send(()).unwrap();
        s.settle();
        assert!(s.app.pr76_auto.session.state().result_id.is_none());
        assert!(labels(&s.frame(vec![])).contains("恢复自动"));
        s.click("恢复自动");
        s.settle();
        s.verify(40_000.);
        assert_eq!(s.app.pr76_auto.starts, 2);

        let rows = records(&mut s);
        let at = |event: &str| rows.iter().position(|r| r["event"] == event).unwrap();
        let request = at("cancel_requested");
        let revoked = at("revoked");
        let rejected = at("rejected");
        let resumed = at("resumed");
        assert!(request < revoked && revoked < rejected && rejected < resumed);
        assert!(
            rows[revoked..rejected]
                .iter()
                .any(|r| r["primary"]["cancelling"] == true)
        );
        assert!(
            !rows[..rejected]
                .iter()
                .any(|r| r["primary"]["resume_enabled"] == true)
        );
        assert!(
            rows[rejected..resumed]
                .iter()
                .any(|r| r["primary"]["resume_enabled"] == true)
        );
        let late = &rows[rejected - 1];
        assert_eq!(late["event"], "joined");
        assert_eq!(late["run"], 1);
        assert_eq!(late["phase"], if verify { "verify" } else { "solve" });
        let starts: Vec<_> = rows
            .iter()
            .filter(|r| r["event"] == "dispatch" && r["phase"] == "solve")
            .map(|r| r["run"].as_u64().unwrap())
            .collect();
        assert_eq!(starts, [1, 2]);
        let results: Vec<_> = rows.iter().filter(|r| r["event"] == "accepted").collect();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["run"], 2);
    }
}

#[test]
fn solver_failure_and_replaced_document_are_not_accepted_results() {
    let mut s = traced();
    s.feed(299.);
    s.settle();
    assert!(s.app.pr76_auto.solve_failure().is_some());
    s.feed(330.);
    s.tick();
    s.app.pr76_auto.resume();
    let (release, flag) = s.hold_reply(true);
    s.app.open_recent_project(s.path.clone());
    s.click("仍然打开");
    assert!(flag.is_cancelled());
    release.send(()).unwrap();
    s.settle();
    assert_eq!(s.app.pr76_auto.session.state().mode, Mode::Review);
    s.app
        .bind_auto_test_package(&s.root.path().canonicalize().unwrap());
    s.settle();
    s.verify(35_000.);
    let rows = records(&mut s);
    let outcomes: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            let event = r["event"].as_str().unwrap();
            matches!(event, "accepted" | "failed" | "rejected")
                .then(|| (r["run"].as_u64().unwrap(), event))
        })
        .collect();
    assert_eq!(outcomes, [(1, "failed"), (2, "rejected"), (3, "accepted")]);
}

#[test]
fn late_discard_and_clipped_labels_leave_no_false_reading_or_withdrawal() {
    let mut s = traced();
    s.settle();
    s.verify(35_000.);
    let out = s.ctx.run(egui::RawInput::default(), |ctx| {
        let first = ctx.output(|o| o.num_completed_passes) == 0;
        let before = s.app.begin_pr76_pass(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            if !first {
                ui.set_clip_rect(egui::Rect::NOTHING);
            }
            s.app.render_pr76_run_summary(ui);
        });
        s.app.finish_pr76_pass(ctx, before);
        if first {
            ctx.request_discard("late layout change");
        }
    });
    assert_eq!(out.platform_output.num_completed_passes, 2);
    let rows = records(&mut s);
    let outputs: Vec<_> = rows.iter().filter(|r| r["event"] == "output").collect();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0]["pass"], 2);
    assert_eq!(outputs[0]["outlets"], "unobserved");
    assert!(outputs[0]["primary"].is_null());
    assert!(outputs[0]["run"].is_null());
}
