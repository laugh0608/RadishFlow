//! Use the topology of the saved model, including both independent feeds.
//! A matching pair of software outputs must also close each balance.
use super::super::{FEED, component_flow, enthalpy_flow};
use radishflow_studio::pr76_workbench::{GraphView, ResultsView};
use rf_types::PortDirection;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn number(other: &Value, expected: f64) {
    let value = other.as_f64().unwrap();
    assert!(
        (value - expected).abs() <= 1e-12 * expected.abs().max(1.),
        "{value} vs {expected}"
    );
}

fn enthalpy(other: &Value, expected: Option<f64>) {
    match expected {
        Some(value) => number(other, value),
        None => assert!(other.is_null()),
    }
}

fn composition(other: &Value, expected: &BTreeMap<String, f64>) {
    assert_eq!(other.as_object().unwrap().len(), expected.len());
    assert_eq!(expected.len(), FEED.len());
    for (id, x) in expected {
        number(&other[id], *x);
    }
    assert!((expected.values().sum::<f64>() - 1.).abs() <= 1e-10);
}

fn streams(results: &ResultsView, flow: &Value) {
    let streams = flow["streams"].as_object().unwrap();
    assert_eq!(streams.len(), results.streams.len());
    for s in &results.streams {
        let other = &streams[&s.id];
        number(&other["temperature_k"], s.temperature_k);
        number(&other["pressure_pa"], s.pressure_pa);
        number(&other["total_molar_flow_mol_s"], s.total_molar_flow_mol_s);
        composition(&other["overall_mole_fractions"], &s.overall_mole_fractions);
        enthalpy(
            &other["overall_molar_enthalpy_j_per_mol"],
            s.overall_molar_enthalpy_j_per_mol,
        );
        let phases = other["phases"].as_array().unwrap();
        let mut by_label: BTreeMap<_, _> = phases
            .iter()
            .map(|p| (p["label"].as_str().unwrap(), p))
            .collect();
        assert_eq!(phases.len(), by_label.len());
        for phase in &s.phases {
            let p = by_label.remove(phase.label.as_str()).unwrap();
            number(&p["phase_fraction"], phase.phase_fraction);
            composition(&p["mole_fractions"], &phase.mole_fractions);
            enthalpy(
                &p["molar_enthalpy_j_per_mol"],
                phase.molar_enthalpy_j_per_mol,
            );
        }
        assert!(by_label.is_empty());
    }
}

pub(super) fn converged(graph: &GraphView, results: &ResultsView, flow: &Value) {
    assert_eq!(flow["status"], "converged");
    assert_eq!((results.steps.len(), results.streams.len()), (6, 7));
    assert_eq!(results.steps.len(), graph.units.len());
    assert_eq!(results.streams.len(), graph.streams.len());
    streams(results, flow);
    let steps = flow["steps"].as_array().unwrap();
    let mut by_unit: BTreeMap<_, _> = steps
        .iter()
        .map(|s| (s["unit_id"].as_str().unwrap(), s))
        .collect();
    assert_eq!(by_unit.len(), steps.len());
    let values = &flow["streams"];
    let mut fresh = BTreeSet::new();
    let mut products: BTreeSet<_> = graph.streams.iter().map(|s| s.id.clone()).collect();
    let mut duty = 0.;
    for step in &results.steps {
        let unit = graph.units.iter().find(|u| u.id == step.unit_id).unwrap();
        let cli = by_unit.remove(unit.id.as_str()).unwrap();
        assert_eq!(cli["index"], step.index);
        assert_eq!(cli["unit_kind"], unit.kind);
        let inputs = &step.consumed_stream_ids;
        let outputs = &step.produced_stream_ids;
        for port in &unit.ports {
            let id = port.stream_id.as_ref().unwrap();
            let bound = match port.direction {
                PortDirection::Inlet => inputs,
                PortDirection::Outlet => outputs,
            };
            assert!(bound.contains(id));
            if unit.kind == "flash_drum" && port.direction == PortDirection::Outlet {
                let phase = values[id]["phases"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["label"] == port.name)
                    .unwrap();
                number(&phase["phase_fraction"], 1.);
            }
        }
        let balance = &cli["energy_balance"];
        if unit.kind == "feed" {
            assert!(balance.is_null() && step.energy_balance.is_none());
            assert_eq!(outputs.len(), 1);
            assert!(inputs.is_empty() && fresh.insert(outputs[0].clone()));
            let feed = graph
                .streams
                .iter()
                .find(|s| s.id == outputs[0])
                .unwrap()
                .feed
                .as_ref()
                .unwrap();
            let other = &values[&outputs[0]];
            number(&other["temperature_k"], feed.temperature_k);
            number(&other["pressure_pa"], feed.pressure_pa);
            number(
                &other["total_molar_flow_mol_s"],
                feed.total_molar_flow_mol_s,
            );
            composition(
                &other["overall_mole_fractions"],
                &feed.overall_mole_fractions,
            );
            continue;
        }
        for id in inputs {
            assert!(products.remove(id));
        }
        let b = step.energy_balance.as_ref().unwrap();
        number(&balance["heat_duty_w"], b.heat_duty_w);
        number(&balance["inlet_enthalpy_flow_w"], b.inlet_enthalpy_flow_w);
        number(&balance["outlet_enthalpy_flow_w"], b.outlet_enthalpy_flow_w);
        number(&balance["residual_w"], b.residual_w);
        number(&balance["scaled_residual"], b.scaled_residual);
        assert!(b.residual_w.abs() <= 1e-6 && b.scaled_residual.abs() <= 1e-10);
        let watts = |ids: &[String]| ids.iter().map(|id| enthalpy_flow(&values[id])).sum::<f64>();
        assert!((watts(inputs) - b.inlet_enthalpy_flow_w).abs() <= 1e-6);
        assert!((watts(outputs) - b.outlet_enthalpy_flow_w).abs() <= 1e-6);
        let heat = unit.heat_duty_w.unwrap_or(0.);
        assert_eq!(heat, b.heat_duty_w);
        assert!((watts(inputs) + heat - watts(outputs)).abs() <= 1e-6);
        duty += heat;
        for (component, _, _) in FEED {
            let amount = |ids: &[String]| {
                ids.iter()
                    .map(|id| component_flow(&values[id], component))
                    .sum::<f64>()
            };
            assert!((amount(inputs) - amount(outputs)).abs() <= 1e-10);
        }
    }
    assert!(by_unit.is_empty());
    assert_eq!((fresh.len(), products.len()), (2, 3));
    let watts =
        |ids: &BTreeSet<String>| ids.iter().map(|id| enthalpy_flow(&values[id])).sum::<f64>();
    assert!((watts(&fresh) + duty - watts(&products)).abs() <= 1e-6);
    for (component, _, _) in FEED {
        let amount = |ids: &BTreeSet<String>| {
            ids.iter()
                .map(|id| component_flow(&values[id], component))
                .sum::<f64>()
        };
        assert!((amount(&fresh) - amount(&products)).abs() <= 1e-10);
    }
}
