//! Follow the actual vapor port through an ordinary save and two sibling plans.
use super::*;
use radishflow_studio::pr76_workbench::{HeaterStage as Stage, VaporDesignView};

const TARGET: f64 = 5.;
const TOLERANCE: f64 = 1e-8;

fn vapor(c: &Client, stage: Stage) -> &VaporDesignView {
    assert!(c.view.controls.heater_design.is_none());
    let dialog = c.view.controls.vapor_design.as_deref().unwrap();
    assert_eq!(dialog.stage, stage, "{dialog:?}");
    dialog
}

fn action(c: &Client, stage: Stage, step: HeaterStep) -> Command {
    VaporDesign(HeaterOperation::Step {
        action_id: vapor(c, stage).action_id.clone(),
        step,
    })
}

fn flow(readings: &ResultsView, id: &str) -> f64 {
    readings
        .streams
        .iter()
        .find(|s| s.id == id)
        .unwrap()
        .total_molar_flow_mol_s
}

fn adopt(c: &mut Client, heater: &str) -> Adoption {
    let drum = c
        .graph()
        .units
        .iter()
        .find(|u| u.kind == "flash_drum")
        .unwrap();
    let port = |name: &str| {
        drum.ports
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .stream_id
            .clone()
            .unwrap()
    };
    let stream = port("vapor");
    let liquid = port("liquid");
    let inlet = port("inlet");
    let before = c.view.result.clone().unwrap();
    let observed = flow(&before.readings, &stream);
    assert!(observed < TARGET - TOLERANCE);
    assert!(c.view.controls.save_id.is_none());
    let versions = c.library().model_history.clone().unwrap();
    let saved = c.view.controls.saved_sha256.clone();
    c.send(VaporDesign(HeaterOperation::Open {
        unit_id: drum.id.clone(),
        reading: Some(HeaterReading {
            result_id: before.result_id.clone(),
            stream_id: stream.clone(),
        }),
    }));
    let draft = vapor(c, Stage::Draft);
    assert_eq!(draft.heater_id, heater);
    assert_eq!(draft.stream_id, stream);
    assert_eq!(draft.liquid_id, liquid);
    assert_eq!(draft.observed_mol_s, Some(observed));
    assert_eq!(draft.observed_result_id.as_ref(), Some(&before.result_id));
    assert!(draft.fields.target.is_empty());
    c.send(VaporDesign(HeaterOperation::Check {
        action_id: draft.action_id.clone(),
        fields: HeaterFields {
            target: "18 kmol/h".into(),
            lower: "35 kW".into(),
            upper: "40000 W".into(),
        },
    }));
    let spec = vapor(c, Stage::Ready).check.as_ref().unwrap();
    assert_eq!(
        (spec.target_mol_s, spec.lower_w, spec.upper_w),
        (TARGET, 35_000., 40_000.)
    );
    c.send(action(c, Stage::Ready, HeaterStep::Trial));
    c.send(action(c, Stage::Candidate, HeaterStep::Preview));
    let trial = vapor(c, Stage::Preview).trial.as_ref().unwrap();
    let watts = trial.duty_w;
    assert!((watts - 38_160.353_089).abs() < 0.001);
    assert_eq!(
        trial.fingerprint,
        c.view.package.bound.as_ref().unwrap().fingerprint
    );
    assert!(trial.search_residual_mol_s.abs() <= TOLERANCE);
    assert!(trial.evidence.residual_mol_s.abs() <= TOLERANCE);
    let stale = action(c, Stage::Preview, HeaterStep::Adopt);
    let freeze = FreezeModelVersion {
        version_id: versions.version_id.unwrap(),
        name: "未采纳".into(),
        note: String::new(),
        confirm_upgrade: false,
    };
    // A clean baseline has no save grant. Even a forged save must hit the
    // active task guard before the host considers the supplied ID.
    assert!(c.view.controls.save_id.is_none());
    let save = SaveCopy {
        save_id: "unissued".into(),
    };
    for command in [save, freeze] {
        let reply = c.dispatch(command);
        assert_eq!(reply.outcome, Outcome::Rejected);
        assert_eq!(reply.diagnostic.unwrap().code, "studio.workbench.busy");
    }
    c.send(GetSnapshot);
    assert_eq!(
        c.library().model_history.as_ref().unwrap().versions,
        versions.versions
    );
    assert_eq!(c.view.controls.saved_sha256, saved);
    assert_eq!(duty(c, heater), 35_000.);
    assert!(!c.view.controls.dirty);
    assert_eq!(c.view.result.as_ref().unwrap(), &before);

    c.send(stale.clone());
    assert!(c.view.result.is_none() && c.view.controls.dirty);
    assert_eq!(duty(c, heater), watts);
    c.send(action(c, Stage::Adopted, HeaterStep::Forward));
    let review = vapor(c, Stage::Reviewed).forward.as_ref().unwrap();
    let formal = c.view.result.as_ref().unwrap();
    assert_eq!(review.result_id, formal.result_id);
    assert_ne!(review.result_id, before.result_id);
    assert_eq!(review.met, Some(true));
    let readings = formal.readings.clone();
    let gas = flow(&readings, &stream);
    assert_eq!(review.evidence.as_ref().unwrap().actual_mol_s, gas);
    assert!((gas - TARGET).abs() <= TOLERANCE);
    assert!((gas + flow(&readings, &liquid) - flow(&readings, &inlet)).abs() <= 1e-10);
    c.send(action(c, Stage::Reviewed, HeaterStep::Close));
    assert_eq!(c.view.controls.mode, RunMode::Paused);
    no_task(c);
    Adoption {
        watts,
        stream,
        readings,
        stale,
    }
}

#[test]
fn adopted_vapor_survives_save_version_undo_cold_reopen_and_cli_branch_replay() {
    verify_branch(adopt, |adopted, cli, watts| {
        let gas = cli["streams"][&adopted.stream]["total_molar_flow_mol_s"]
            .as_f64()
            .unwrap();
        if watts == adopted.watts {
            assert!((gas - TARGET).abs() <= TOLERANCE);
        } else if watts == 35_000. {
            assert!(gas < TARGET - TOLERANCE);
        } else {
            assert_eq!(watts, 40_000.);
            assert!(gas > TARGET + TOLERANCE);
        }
    });
}
