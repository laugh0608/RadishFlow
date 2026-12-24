//! Compare an accepted Studio snapshot with the CLI v17 wire representation.
use rf_solver::pr76_execution::Pr76FlowExecutionOutcome as Outcome;
use rf_types::PhaseLabel;
use serde_json::{Value, json};

// Apply the same JSON number round trip as the subprocess reply.
pub(super) fn wire(value: Value) -> Value {
    serde_json::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap()
}

pub(super) fn assert_snapshot(flow: &Value, outcome: &Outcome) {
    assert_eq!(flow["status"], "converged");
    let (streams, steps) = match outcome {
        Outcome::Acyclic(s) => {
            assert!(flow.get("recycle").is_none());
            (&s.streams, &s.steps)
        }
        Outcome::Recycle(r) => {
            assert_eq!(flow["recycle"]["iterations"], r.trace.len());
            (&r.streams, &r.final_units)
        }
        Outcome::Cancelled => panic!("cancelled run published"),
    };
    assert_eq!(flow["streams"].as_object().unwrap().len(), streams.len());
    for (id, stream) in streams {
        let actual = &flow["streams"][id.as_str()];
        assert_eq!(actual["name"], stream.name);
        let overall = stream
            .phases
            .iter()
            .find(|p| p.label == PhaseLabel::Overall)
            .unwrap();
        assert_eq!(
            actual["overall_molar_enthalpy_j_per_mol"],
            wire(json!(overall.molar_enthalpy_j_per_mol.unwrap()))
        );
        assert_eq!(actual["temperature_k"], wire(json!(stream.temperature_k)));
        assert_eq!(actual["pressure_pa"], wire(json!(stream.pressure_pa)));
        assert_eq!(
            actual["total_molar_flow_mol_s"],
            wire(json!(stream.total_molar_flow_mol_s))
        );
        assert_eq!(
            actual["overall_mole_fractions"],
            wire(json!(stream.overall_mole_fractions))
        );
        let phases = actual["phases"].as_array().unwrap();
        assert_eq!(phases.len(), stream.phases.len());
        for (phase, expected) in phases.iter().zip(&stream.phases) {
            assert_eq!(
                phase,
                &wire(json!({
                    "label": expected.label.as_str(),
                    "phase_fraction": expected.phase_fraction,
                    "mole_fractions": expected.mole_fractions,
                    "molar_enthalpy_j_per_mol": expected.molar_enthalpy_j_per_mol,
                }))
            );
        }
    }
    let actual = flow["steps"].as_array().unwrap();
    assert_eq!(actual.len(), steps.len());
    for (step, expected) in actual.iter().zip(steps) {
        assert_eq!(step["unit_id"], expected.unit_id.as_str());
        assert_eq!(step["index"], expected.index);
        assert_eq!(step["unit_name"], expected.unit_name);
        assert_eq!(step["unit_kind"], expected.unit_kind);
        assert_eq!(step["summary"], expected.summary);
        let balance = expected.energy_balance.as_ref().map(|b| {
            json!({
                "inlet_enthalpy_flow_w": b.inlet_enthalpy_flow_w,
                "outlet_enthalpy_flow_w": b.outlet_enthalpy_flow_w,
                "heat_duty_w": b.heat_duty_w,
                "residual_w": b.residual_w,
                "scaled_residual": b.scaled_residual,
            })
        });
        assert_eq!(step["energy_balance"], wire(json!(balance)));
    }
}
