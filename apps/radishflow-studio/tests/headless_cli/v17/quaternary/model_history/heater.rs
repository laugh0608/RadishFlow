//! DS1-L and DS1-P. Only the adopted plan crosses the case and CLI boundaries.
use super::*;
use radishflow_studio::pr76_workbench::{
    Command, HeaterDesignView, HeaterFields, HeaterOperation, HeaterReading, HeaterStage,
    HeaterStep, Outcome,
};

mod vapor;

const TARGET_K: f64 = 357.0;

fn dialog(c: &Client, stage: HeaterStage) -> &HeaterDesignView {
    let d = c.view.controls.heater_design.as_deref().unwrap();
    assert_eq!(d.stage, stage, "{:?}", d.message);
    d
}

fn step(c: &Client, stage: HeaterStage, step: HeaterStep) -> Command {
    HeaterDesign(HeaterOperation::Step {
        action_id: dialog(c, stage).action_id.clone(),
        step,
    })
}

fn outlet_temperature(result: &ResultsView, stream: &str) -> f64 {
    let row = result.streams.iter().find(|s| s.id == stream).unwrap();
    assert!(row.total_molar_flow_mol_s > 0.);
    row.temperature_k
}

fn duty(c: &Client, id: &str) -> f64 {
    c.graph()
        .units
        .iter()
        .find(|u| u.id == id)
        .unwrap()
        .heat_duty_w
        .unwrap()
}

struct Adoption {
    watts: f64,
    stream: String,
    readings: ResultsView,
    stale: Command,
}

fn adopt(c: &mut Client, heater: &str) -> Adoption {
    use HeaterStage as Stage;
    let result = c.view.result.as_ref().unwrap();
    let former = result.result_id.clone();
    let producer = result
        .readings
        .steps
        .iter()
        .find(|s| s.unit_id == heater)
        .unwrap();
    let [stream] = producer.produced_stream_ids.as_slice() else {
        panic!("expected one heater outlet")
    };
    let stream = stream.clone();
    let before = outlet_temperature(&result.readings, &stream);
    c.send(HeaterDesign(HeaterOperation::Open {
        unit_id: heater.into(),
        reading: Some(HeaterReading {
            result_id: former.clone(),
            stream_id: stream.clone(),
        }),
    }));
    let draft = dialog(c, Stage::Draft);
    assert_eq!(draft.observed_k, Some(before));
    assert!(draft.fields.target.is_empty());
    c.send(HeaterDesign(HeaterOperation::Check {
        action_id: draft.action_id.clone(),
        fields: HeaterFields {
            target: format!("{TARGET_K} K"),
            lower: "0 W".into(),
            upper: "50 kW".into(),
        },
    }));
    c.send(step(c, Stage::Ready, HeaterStep::Trial));
    c.send(step(c, Stage::Candidate, HeaterStep::Preview));
    let preview = dialog(c, Stage::Preview);
    let candidate = preview.trial.as_ref().unwrap();
    let watts = candidate.duty_w;
    assert!(watts > 35_000. && watts < 40_000. && watts.fract() != 0.);
    assert_eq!(
        candidate.fingerprint,
        c.view.package.bound.as_ref().unwrap().fingerprint
    );
    assert_eq!(duty(c, heater), 35_000.);
    assert_eq!(c.view.result.as_ref().unwrap().result_id, former);
    let stale = step(c, Stage::Preview, HeaterStep::Adopt);
    c.send(stale.clone());
    assert!(c.view.result.is_none() && c.view.controls.dirty);
    assert_eq!(duty(c, heater), watts);
    c.send(step(c, Stage::Adopted, HeaterStep::Forward));
    let review = dialog(c, Stage::Reviewed).forward.as_ref().unwrap();
    let formal = c.view.result.as_ref().unwrap();
    assert_eq!(review.result_id, formal.result_id);
    assert_ne!(review.result_id, former);
    assert_eq!(review.met, Some(true));
    let readings = formal.readings.clone();
    assert!((outlet_temperature(&readings, &stream) - TARGET_K).abs() <= 1e-4);
    c.send(step(c, Stage::Reviewed, HeaterStep::Close));
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    Adoption {
        watts,
        stream,
        readings,
        stale,
    }
}

fn undo_and_save(c: &mut Client, heater: &str, baseline: &ModelVersion, watts: f64) -> String {
    c.send(Undo {
        history_id: c.view.controls.history_id.clone().unwrap(),
    });
    assert_eq!(duty(c, heater), 35_000.);
    assert!(c.view.result.is_none());
    no_task(c);
    let history = c.library().model_history.as_ref().unwrap();
    assert_eq!(history.current_match, Some(baseline.number));
    assert!(history.current_equals_saved);
    c.send(Redo {
        redo_id: c
            .view
            .controls
            .topology
            .as_ref()
            .unwrap()
            .redo_id
            .clone()
            .unwrap(),
    });
    assert_eq!(duty(c, heater), watts);
    assert!(c.view.controls.dirty && c.view.result.is_none());
    c.send(SaveCopy {
        save_id: c.view.controls.save_id.clone().unwrap(),
    });
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    assert!(!c.view.controls.dirty && c.view.result.is_none());
    let history = c.library().model_history.as_ref().unwrap();
    assert!(history.current_equals_saved && history.saved_match.is_none());
    assert_eq!(history.base_snapshot_id, baseline.snapshot_id);
    let sha = c.view.controls.saved_sha256.clone().unwrap();
    assert_ne!(sha, baseline.sha256);
    sha
}

#[test]
fn adopted_heater_survives_save_version_undo_cold_reopen_and_cli_branch_replay() {
    verify_branch(adopt, |adopted, cli, watts| {
        if watts == adopted.watts {
            let actual = cli["streams"][&adopted.stream]["temperature_k"]
                .as_f64()
                .unwrap();
            assert!((actual - TARGET_K).abs() <= 1e-4);
        }
    });
}

fn no_task(c: &Client) {
    assert!(c.view.controls.heater_design.is_none());
    assert!(c.view.controls.vapor_design.is_none());
}

fn verify_branch(adopt: fn(&mut Client, &str) -> Adoption, check: fn(&Adoption, &Value, f64)) {
    let f = Fixture::empty();
    write_pr76_package(&f.root, "full", &payload());
    let (
        mut c,
        History {
            heater,
            versions,
            baseline: original,
            high: increased,
            ..
        },
    ) = train(&f);
    let [_, _, _, baseline, high, _] = &versions;
    c.restore(baseline);
    let (base_path, mut expected_body) = checked_body(&f, &c, baseline);
    c.send(ResumeAuto);
    assert_eq!(c.view.result.as_ref().unwrap().readings, original);
    let adopted = adopt(&mut c, &heater);
    let sha = undo_and_save(&mut c, &heater, baseline, adopted.watts);

    let path = base_path.with_file_name(format!("work-{sha}.rfproj.json"));
    let bytes = fs::read(f.root.join(&path)).unwrap();
    assert_eq!(rf_store::sha256_hex(&bytes), sha);
    let q = &mut expected_body["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"];
    assert_eq!(q[&heater], 35_000.);
    q[&heater] = json!(adopted.watts);
    let saved_body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved_body, expected_body, "only one plan value may change");

    // A regular save must stand on its own, before a new version exists.
    let mut c = c.reopen(&f);
    let saved = c.library().model_history.as_ref().unwrap();
    assert_eq!(saved.base_snapshot_id, baseline.snapshot_id);
    assert!(saved.current_equals_saved && saved.saved_match.is_none());
    assert_eq!(saved.versions[1..], versions);
    assert_eq!(duty(&c, &heater), adopted.watts);
    no_task(&c);
    assert!(!c.view.controls.can_resume);
    assert_eq!(c.dispatch(adopted.stale.clone()).outcome, Outcome::Rejected);
    c.bind(baseline.inputs.component_ids.clone());
    assert!(c.view.controls.can_resume && c.view.result.is_none());
    c.send(ResumeAuto);
    assert_eq!(c.view.result.as_ref().unwrap().readings, adopted.readings);
    let branch = c.freeze("反算分支");
    assert_eq!(branch.sha256, sha);
    assert_eq!(branch.inputs, baseline.inputs);
    assert_eq!(
        branch.parent_snapshot_id.as_ref(),
        Some(&baseline.snapshot_id)
    );
    assert_eq!(branch.parent_snapshot_id, high.parent_snapshot_id);
    assert_ne!(branch.sha256, high.sha256);
    let (frozen_path, body) = checked_body(&f, &c, &branch);
    assert_eq!(frozen_path, path);
    assert_eq!(body, expected_body);
    assert_eq!(fs::read(f.root.join(&path)).unwrap(), bytes);

    let mut c = c.reopen(&f);
    assert_eq!(
        c.library().model_history.as_ref().unwrap().versions[1..=6],
        versions
    );
    no_task(&c);
    assert!(!c.view.controls.can_resume);
    assert_eq!(c.dispatch(ResumeAuto).outcome, Outcome::Rejected);
    c.bind(branch.inputs.component_ids.clone());
    assert_eq!(c.dispatch(adopted.stale.clone()).outcome, Outcome::Rejected);
    c.send(GetSnapshot);
    assert!(c.view.result.is_none());
    no_task(&c);
    assert_eq!(duty(&c, &heater), adopted.watts);
    let cli = run_saved(&f, &mut c, &branch, Some(baseline), None);
    check(&adopted, &cli, adopted.watts);
    assert_eq!(c.view.result.as_ref().unwrap().readings, adopted.readings);

    c.send(CompareModelVersions {
        left_id: baseline.snapshot_id.clone(),
        right_id: branch.snapshot_id.clone(),
    });
    let history = c.library().model_history.as_ref().unwrap();
    let [change] = history.comparison.as_ref().unwrap().rows.as_slice() else {
        panic!("expected one changed field")
    };
    assert_eq!(change.group, "计算计划");
    assert_eq!(change.unit_id.as_ref(), Some(&heater));
    assert_ne!(change.before, change.after);
    for (version, previous, watts, expected) in [
        (high, &branch, 40_000., &increased),
        (baseline, high, 35_000., &original),
        (&branch, baseline, adopted.watts, &adopted.readings),
    ] {
        c.restore(version);
        no_task(&c);
        assert_eq!(duty(&c, &heater), watts);
        let cli = run_saved(&f, &mut c, version, Some(previous), None);
        check(&adopted, &cli, watts);
        assert_eq!(&c.view.result.as_ref().unwrap().readings, expected);
    }
    assert_eq!(c.dispatch(adopted.stale).outcome, Outcome::Rejected);
    c.send(GetSnapshot);
    assert_eq!(c.view.result.as_ref().unwrap().readings, adopted.readings);
    no_task(&c);
    assert!(!c.view.controls.dirty);
    assert_eq!(fs::read(f.root.join(path)).unwrap(), bytes);
}
