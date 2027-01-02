//! Compare the trace with the actual final shapes and accessibility tree, not
//! with repaint counts or with how long a synthetic solve happens to take.
use super::*;
use pr76_auto::sampling::Trace;
use serde_json::Value;
use std::time::{Duration, Instant};

fn visible(output: &egui::FullOutput, expected: &str) -> bool {
    output.shapes.iter().any(|item| {
        if let egui::epaint::Shape::Text(text) = &item.shape {
            let bounds = text.galley.rect.translate(text.pos.to_vec2());
            text.galley.job.text == expected && item.clip_rect.contains_rect(bounds)
        } else {
            false
        }
    })
}

#[test]
fn enter_records_the_final_summary_and_separates_acceptance_from_first_readings() {
    let mut s = Session::new();
    assert!(s.app.pr76_auto.trace.is_none());
    let path = s._dir.path().canonicalize().unwrap().join("samples.jsonl");
    s.app.pr76_auto.trace = Some(Trace::open(&path).unwrap());
    let mut s = calculation::converge(s);
    let revision = s.app.platform_host.document().revision;
    let previous = s.app.pr76_auto.session.state().result_id.unwrap();
    s.select("u-heater");
    s.click("详细设置");
    s.replace("热负荷", "40 kW");
    let mut input = [true, false]
        .map(|pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        })
        .to_vec();
    let size = egui::vec2(1280.0, 800.0);
    let draft = s.output_at(size, vec![]);
    assert!(visible(&draft, "气相 · s-vap  4.878461 mol/s"));
    assert!(visible(&draft, "液相 · s-liq  5.121539 mol/s"));
    assert_eq!(s.app.pr76_auto.accepted_run().0, 1);

    let until = Instant::now() + Duration::from_secs(10);
    let mut frames = Vec::new();
    let mut accepted = None;
    loop {
        assert!(Instant::now() < until, "no new output");
        let out = s.output_at(size, std::mem::take(&mut input));
        let tree = labels(out.platform_output.accesskit_update.as_ref().unwrap());
        let shapes = rendered_text_rects(&out);
        for old in ["4.878461", "5.121539", "35000 W"] {
            assert!(!tree.contains(old) && !shapes.iter().any(|(t, _)| t.contains(old)));
        }
        if let Some(id) = s.app.pr76_auto.session.state().result_id {
            assert_ne!(id, previous);
            accepted.get_or_insert(frames.len());
        }
        let new = tree.contains("5.071318");
        let (v, l) = if new {
            ("5.071318", "4.928682")
        } else {
            ("—", "—")
        };
        for line in [
            format!("气相 · s-vap  {v} mol/s"),
            format!("液相 · s-liq  {l} mol/s"),
        ] {
            assert!(visible(&out, &line) && tree.contains(&line), "{line}");
        }
        frames.push((out.platform_output.num_completed_passes, new));
        if new {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(frames[0].0 > 1);
    assert!(accepted.unwrap() < frames.len() - 1);
    assert_eq!(s.app.platform_host.document().revision, revision);
    assert_eq!(s.app.pr76_auto.accepted_run().0, 2);
    s.heater(None, Some(40_000.0));
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    s.app.pr76_auto.finish_trace();
    let json = fs::read_to_string(path).unwrap();
    assert!(!json.contains("40 kW") && !json.contains("s-vap"));
    let rows: Vec<Value> = json
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let end = rows.last().unwrap();
    assert_eq!(end["event"], "end");
    assert_eq!(end["records"], rows.len() - 1);
    assert_eq!(end["dropped"], 0);
    assert_eq!(end["in_flight"], false);
    let ns = |v: &Value| v.as_u64().unwrap();
    assert!(
        rows[..rows.len() - 1]
            .windows(2)
            .all(|p| ns(&p[0]["ns"]) <= ns(&p[1]["ns"]))
    );
    let inputs: Vec<_> = rows.iter().filter(|r| r["enter"] == true).collect();
    assert_eq!(inputs.len(), 1);
    let batch = ns(&inputs[0]["batch"]);
    assert_eq!(inputs[0]["native_hook"], false);
    let outputs: Vec<_> = rows
        .iter()
        .filter(|r| r["event"] == "output" && ns(&r["batch"]) >= batch)
        .collect();
    assert_eq!(outputs.len(), frames.len());
    for (i, (row, (passes, new))) in outputs.iter().zip(&frames).enumerate() {
        assert_eq!(row["batch"], batch + i as u64);
        assert_eq!(row["pass"], *passes);
        if *new {
            assert_eq!(row["outlets"], "readings");
            assert_eq!(row["run"], 2);
        } else {
            assert_eq!(row["outlets"], "placeholders");
            assert!(row["run"].is_null());
        }
    }
    assert!(rows.iter().any(|r| r["event"] == "output" && r["run"] == 1));
    for event in ["applied", "invalidated"] {
        assert_eq!(
            rows.iter()
                .filter(|r| r["event"] == event && r["batch"] == batch)
                .count(),
            1
        );
    }
    let run: Vec<_> = rows
        .iter()
        .filter(|r| r["run"] == 2 && r["event"] != "output")
        .collect();
    assert_eq!(
        run.iter()
            .map(|r| r["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["dispatch", "joined", "dispatch", "joined", "accepted"]
    );
    assert_eq!(run[0]["batch"], batch);
    assert_eq!(run[4]["batch"], batch + accepted.unwrap() as u64);
    for (pair, phase) in run.chunks_exact(2).zip(["solve", "verify"]) {
        assert_eq!(pair[0]["phase"], phase);
        assert_eq!(pair[1]["phase"], phase);
        assert!(ns(&pair[0]["ns"]) <= ns(&pair[1]["start_ns"]));
        assert!(ns(&pair[1]["start_ns"]) <= ns(&pair[1]["end_ns"]));
        assert!(ns(&pair[1]["end_ns"]) <= ns(&pair[1]["ns"]));
    }
}

#[test]
fn raw_input_hook_preserves_input_and_exit_never_overwrites_a_trace() {
    use eframe::App;
    let s = Session::new();
    let path = s._dir.path().canonicalize().unwrap().join("trace.jsonl");
    assert!(Trace::open(std::path::Path::new("relative.jsonl")).is_err());
    let mut ready = s.app;
    ready.pr76_auto.trace = Some(Trace::open(&path).unwrap());
    let mut shell = RadishFlowStudioApp {
        state: AppState::Ready(ready),
    };
    let mut input = egui::RawInput {
        events: vec![egui::Event::Text("never-record-typed-data".into())],
        ..Default::default()
    };
    let original = input.events.clone();
    shell.raw_input_hook(&s.ctx, &mut input);
    assert_eq!(input.events, original);
    let AppState::Ready(app) = &mut shell.state else {
        unreachable!()
    };
    let _ = s.ctx.run(input, |ctx| app.update(ctx));
    shell.on_exit(None);
    let json = fs::read_to_string(&path).unwrap();
    assert!(!json.contains("never-record-typed-data"));
    let first: Value = serde_json::from_str(json.lines().next().unwrap()).unwrap();
    assert_eq!(first["event"], "input");
    assert_eq!(first["native_hook"], true);
    assert_eq!(first["text"], true);
    assert!(Trace::open(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), json);
}
