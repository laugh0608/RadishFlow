use std::collections::BTreeMap;

use rf_model::Flowsheet;
use rf_solver::partitioned::TearSpecification;
use rf_types::{DiagnosticPortTarget, PortDirection, PortKind};
use rf_ui::BuiltinUnitKind;

pub(super) fn is_splitter_return(flow: &Flowsheet, tear: &TearSpecification) -> bool {
    tear.source.port_name == "outlet_a"
        && matches!(tear.sink.port_name.as_str(), "inlet_a" | "inlet_b")
        && flow
            .units
            .get(&tear.source.unit_id)
            .is_some_and(|u| u.kind == BuiltinUnitKind::Splitter.as_str())
        && flow
            .units
            .get(&tear.sink.unit_id)
            .is_some_and(|u| u.kind == BuiltinUnitKind::Mixer.as_str())
}

pub(super) fn candidates(flow: &Flowsheet) -> Vec<TearSpecification> {
    let mut ports_by_stream = BTreeMap::<_, Vec<_>>::new();
    for unit in flow.units.values() {
        for port in &unit.ports {
            if let (PortKind::Material, Some(stream)) = (port.kind, port.stream_id.as_ref()) {
                ports_by_stream
                    .entry(stream)
                    .or_default()
                    .push((unit, port));
            }
        }
    }

    flow.streams
        .keys()
        .filter_map(|stream| {
            let [first, second] = ports_by_stream.get(stream)?.as_slice() else {
                return None;
            };
            let ((source_unit, source_port), (sink_unit, sink_port)) =
                match (first.1.direction, second.1.direction) {
                    (PortDirection::Outlet, PortDirection::Inlet) => (first, second),
                    (PortDirection::Inlet, PortDirection::Outlet) => (second, first),
                    _ => return None,
                };
            Some(TearSpecification {
                stream_id: stream.clone(),
                source: DiagnosticPortTarget::new(source_unit.id.clone(), source_port.name.clone()),
                sink: DiagnosticPortTarget::new(sink_unit.id.clone(), sink_port.name.clone()),
                initial_component_flows_mol_s: None,
                component_scales_mol_s: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rf_model::{MaterialStreamState, UnitNode, UnitPort};
    use rf_types::PortDirection::{Inlet, Outlet};

    #[test]
    fn finds_unique_material_endpoints_in_stream_order_in_an_incomplete_flowsheet() {
        let mut flow = Flowsheet::new("tear candidates");
        for stream in [
            "z-return",
            "a-return",
            "duplicate-source",
            "duplicate-sink",
            "outlets-only",
            "terminal",
            "unconnected",
        ] {
            flow.insert_stream(MaterialStreamState::new(stream, stream))
                .unwrap();
        }
        let material = |name, direction, stream: &str| {
            UnitPort::new(name, direction, PortKind::Material, Some(stream.into()))
        };
        flow.insert_unit(UnitNode::new(
            "a-unit",
            "A",
            "editor fixture",
            vec![
                material("z-out", Outlet, "z-return"),
                material("a-in", Inlet, "a-return"),
                material("source-1", Outlet, "duplicate-source"),
                material("source-2", Outlet, "duplicate-source"),
                material("source", Outlet, "duplicate-sink"),
                material("outlets-only-1", Outlet, "outlets-only"),
                material("terminal-out", Outlet, "terminal"),
                material("missing-out", Outlet, "missing"),
                UnitPort::new("unbound", Inlet, PortKind::Material, None),
            ],
        ))
        .unwrap();
        flow.insert_unit(UnitNode::new(
            "z-unit",
            "Z",
            "editor fixture",
            vec![
                material("z-in", Inlet, "z-return"),
                material("a-out", Outlet, "a-return"),
                material("sink", Inlet, "duplicate-source"),
                material("sink-1", Inlet, "duplicate-sink"),
                material("sink-2", Inlet, "duplicate-sink"),
                material("outlets-only-2", Outlet, "outlets-only"),
                material("missing-in", Inlet, "missing"),
                UnitPort::new("energy", Outlet, PortKind::Energy, Some("a-return".into())),
            ],
        ))
        .unwrap();

        assert_eq!(
            candidates(&flow),
            [
                TearSpecification {
                    stream_id: "a-return".into(),
                    source: DiagnosticPortTarget::new("z-unit", "a-out"),
                    sink: DiagnosticPortTarget::new("a-unit", "a-in"),
                    initial_component_flows_mol_s: None,
                    component_scales_mol_s: None,
                },
                TearSpecification {
                    stream_id: "z-return".into(),
                    source: DiagnosticPortTarget::new("a-unit", "z-out"),
                    sink: DiagnosticPortTarget::new("z-unit", "z-in"),
                    initial_component_flows_mol_s: None,
                    component_scales_mol_s: None,
                },
            ]
        );
    }
}
