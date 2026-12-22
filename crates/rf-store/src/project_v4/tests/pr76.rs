use std::collections::BTreeMap;

use rf_model::{Component, MaterialStreamState, UnitNode, UnitOperationParameters, UnitPort};
use rf_types::{ComponentId, PortDirection, PortKind, StreamId, UnitId};

use super::*;

fn pr76_recycle_project() -> StoredProjectV4 {
    let mut project = fixture();
    let flowsheet = &mut project.document.flowsheet;
    flowsheet.components.clear();
    flowsheet.units.clear();
    flowsheet.streams.clear();
    flowsheet
        .insert_component(Component::new(ComponentId::new("comp-a"), "Light"))
        .unwrap();
    flowsheet
        .insert_component(Component::new(ComponentId::new("comp-b"), "Heavy"))
        .unwrap();

    flowsheet
        .insert_stream(MaterialStreamState::new("s-feed", "Feed"))
        .unwrap();
    flowsheet
        .insert_stream(MaterialStreamState::new("s-mix", "Mix"))
        .unwrap();
    flowsheet
        .insert_stream(MaterialStreamState::new("s-heat", "Heat"))
        .unwrap();
    flowsheet
        .insert_stream(MaterialStreamState::new("s-rec", "Recycle"))
        .unwrap();
    flowsheet
        .insert_stream(MaterialStreamState::new("s-prod", "Product"))
        .unwrap();

    let port = |name: &str, dir: PortDirection, stream: &str| {
        UnitPort::new(name, dir, PortKind::Material, Some(StreamId::new(stream)))
    };

    flowsheet
        .insert_unit(UnitNode::new(
            "u-feed",
            "Feed",
            "feed",
            vec![port("outlet", PortDirection::Outlet, "s-feed")],
        ))
        .unwrap();
    flowsheet
        .insert_unit(UnitNode::new(
            "u-mix",
            "Mixer",
            "mixer",
            vec![
                port("inlet_a", PortDirection::Inlet, "s-feed"),
                port("inlet_b", PortDirection::Inlet, "s-rec"),
                port("outlet", PortDirection::Outlet, "s-mix"),
            ],
        ))
        .unwrap();
    flowsheet
        .insert_unit(UnitNode::new(
            "u-heat",
            "Heater",
            "heater",
            vec![
                port("inlet", PortDirection::Inlet, "s-mix"),
                port("outlet", PortDirection::Outlet, "s-heat"),
            ],
        ))
        .unwrap();
    let mut splitter = UnitNode::new(
        "u-split",
        "Splitter",
        "splitter",
        vec![
            port("inlet", PortDirection::Inlet, "s-heat"),
            port("outlet_a", PortDirection::Outlet, "s-rec"),
            port("outlet_b", PortDirection::Outlet, "s-prod"),
        ],
    );
    splitter.parameters = UnitOperationParameters {
        outlet_a_split_fraction: Some(0.5),
        ..UnitOperationParameters::default()
    };
    flowsheet.insert_unit(splitter).unwrap();

    project.steady_state_plan = StoredFlowPlan::Pr76Recycle(Box::new(StoredPr76RecyclePlan {
        pr76: StoredPr76Plan {
            heat_duties_w: BTreeMap::from([(UnitId::new("u-heat"), 5000.0)]),
        },
        tear: StoredPr76Tear {
            stream_id: StreamId::new("s-rec"),
            source: StoredPortBinding {
                unit_id: UnitId::new("u-split"),
                port: "outlet_a".into(),
            },
            sink: StoredPortBinding {
                unit_id: UnitId::new("u-mix"),
                port: "inlet_b".into(),
            },
            initialization: StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
                component_flows_mol_s: BTreeMap::from([
                    (ComponentId::new("comp-a"), 1.0),
                    (ComponentId::new("comp-b"), 2.0),
                ]),
                enthalpy_flow_w: -5000.0,
                pressure_pa: 2_000_000.0,
            },
        },
        acceleration: StoredPr76Acceleration::default(),
        max_iteration_evaluations: 120,
    }));
    project
}

#[test]
fn pr76_acyclic_and_recycle_round_trip_protect_old_consumers_and_guard_overwrites() {
    let recycle = pr76_recycle_project();
    assert_eq!(
        required_capabilities(&recycle),
        vec![
            RequiredCapability {
                id: FLOW_PLAN_CAPABILITY.into(),
                version: 1,
            },
            RequiredCapability {
                id: PR76_CAPABILITY.into(),
                version: 1,
            },
            RequiredCapability {
                id: SPLITTER_CAPABILITY.into(),
                version: 1,
            },
        ]
    );

    let editable = ProjectV4Read::Editable(Box::new(recycle.clone()));
    let json = to_pretty_json_with_support(&editable, FlowPlanSupport::Pr76)
        .expect("Pr76 writer should serialize");

    // Round-trip under FlowPlanSupport::Pr76.
    assert_eq!(
        parse_with_support(&json, FlowPlanSupport::Pr76).expect("Pr76 reader should parse"),
        editable
    );

    // Every older consumer opens PR76 project strictly as ReadOnly preserving exact bytes.
    for older in [
        FlowPlanSupport::Sequential,
        FlowPlanSupport::Mixed,
        FlowPlanSupport::SinglePhaseRecycle,
        FlowPlanSupport::MixedSerialRecycle,
    ] {
        let read = parse_with_support(&json, older).expect("older reader should open read-only");
        let ProjectV4Read::ReadOnly(ro) = read else {
            panic!("older consumer {older:?} must not edit PR76 project");
        };
        assert_eq!(ro.original_json(), json);
        assert!(to_pretty_json_with_support(&editable, older).is_err());
    }

    // Downgrade overwrite protection preserves PR76 target file on disk.
    let dir = Directory::new();
    let path = dir.0.join("pr76.rfproj.json");
    fs::write(&path, &json).unwrap();
    let mut acyclic_legacy = recycle.clone();
    acyclic_legacy.steady_state_plan = StoredFlowPlan::Acyclic;
    let legacy_editable = ProjectV4Read::Editable(Box::new(acyclic_legacy));
    assert!(
        prepare_write_with_support(
            &path,
            &legacy_editable,
            FileOverwritePolicy::Allow,
            FlowPlanSupport::Pr76,
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), json);

    // Acyclic PR76 plan also round-trips cleanly and emits PR76_CAPABILITY.
    let mut acyclic_pr76 = recycle;
    acyclic_pr76.steady_state_plan = StoredFlowPlan::Pr76(StoredPr76Plan {
        heat_duties_w: BTreeMap::from([(UnitId::new("u-heat"), -2500.0)]),
    });
    let acyclic_editable = ProjectV4Read::Editable(Box::new(acyclic_pr76));
    let acyclic_json =
        to_pretty_json_with_support(&acyclic_editable, FlowPlanSupport::Pr76).unwrap();
    assert_eq!(
        parse_with_support(&acyclic_json, FlowPlanSupport::Pr76).unwrap(),
        acyclic_editable
    );
}

#[test]
fn pr76_rejects_conflicting_heater_specs_mismatched_tear_and_unknown_components() {
    let mut conflicting = pr76_recycle_project();
    conflicting
        .document
        .flowsheet
        .units
        .get_mut(&UnitId::new("u-heat"))
        .unwrap()
        .parameters
        .outlet_temperature_k = Some(350.0);
    assert!(
        to_pretty_json_with_support(
            &ProjectV4Read::Editable(Box::new(conflicting)),
            FlowPlanSupport::Pr76,
        )
        .is_err()
    );

    let mut bad_tear = pr76_recycle_project();
    let StoredFlowPlan::Pr76Recycle(plan) = &mut bad_tear.steady_state_plan else {
        unreachable!()
    };
    plan.tear.sink.port = "inlet_a".into();
    assert!(
        to_pretty_json_with_support(
            &ProjectV4Read::Editable(Box::new(bad_tear)),
            FlowPlanSupport::Pr76,
        )
        .is_err()
    );

    let mut bad_init = pr76_recycle_project();
    let StoredFlowPlan::Pr76Recycle(plan) = &mut bad_init.steady_state_plan else {
        unreachable!()
    };
    plan.tear.initialization = StoredPr76TearInitialization::ComponentFlowsAndEnthalpy {
        component_flows_mol_s: BTreeMap::from([(ComponentId::new("comp-a"), 1.0)]),
        enthalpy_flow_w: 0.0,
        pressure_pa: 2_000_000.0,
    };
    assert!(
        to_pretty_json_with_support(
            &ProjectV4Read::Editable(Box::new(bad_init)),
            FlowPlanSupport::Pr76,
        )
        .is_err()
    );
}
