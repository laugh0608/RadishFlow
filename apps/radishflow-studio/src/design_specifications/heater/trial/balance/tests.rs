use super::*;
use crate::{
    StudioProjectOpen, pr76_review::load_local_pr76_package, read_studio_project_for_editing,
};
use rf_solver::pr76_execution::{Pr76FlowExecutionOutcome, Pr76FlowPlan, execute_pr76_flow_plan};
use rf_ui::flow_plan::FlowPlanConfiguration;
use std::path::Path;

struct Pass {
    flow: Flowsheet,
    duties: BTreeMap<UnitId, f64>,
    product: HeaterOutlet,
    snapshot: SolveSnapshot,
}

impl Pass {
    fn new() -> Self {
        Self::with_plan(|_, _| {})
    }

    fn with_plan(configure: impl FnOnce(&mut Flowsheet, &mut BTreeMap<UnitId, f64>)) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/automation/pr76-v17-synthetic");
        let StudioProjectOpen::Editable(app) =
            read_studio_project_for_editing(&root.join("acyclic.rfproj.json")).unwrap()
        else {
            panic!("editable PR76 example required")
        };
        let FlowPlanConfiguration::Pr76 { heat_duties_w } = app.workspace.flow_plan.current()
        else {
            panic!("expected acyclic PR76")
        };
        let package = load_local_pr76_package(
            &root.join("full-manifest.json"),
            &root.join("full-payload.json"),
        )
        .unwrap();
        let mut flow = app.workspace.document.flowsheet.clone();
        let mut duties = heat_duties_w.clone();
        configure(&mut flow, &mut duties);
        let Pr76FlowExecutionOutcome::Acyclic(snapshot) = execute_pr76_flow_plan(
            package.enthalpy_model().unwrap(),
            &flow,
            &Pr76FlowPlan::acyclic(duties.clone()),
        )
        .unwrap() else {
            panic!("expected a solution")
        };
        Self {
            flow,
            duties,
            product: HeaterOutlet {
                unit: "u-heater".into(),
                port: "outlet".into(),
                stream: "s-heated".into(),
            },
            snapshot,
        }
    }

    fn verify(&self) -> Result<PassEvidence, EvidenceError> {
        verify(&self.flow, &self.duties, &self.product, &self.snapshot)
    }

    // Change a complete product record, so the table and step still agree.
    fn edit_vapor(&mut self, edit: impl FnOnce(&mut Stream)) {
        let s = self
            .snapshot
            .streams
            .get_mut(&StreamId::from("s-vap"))
            .unwrap();
        edit(s);
        let output = self
            .snapshot
            .steps
            .iter_mut()
            .flat_map(|step| &mut step.produced_streams)
            .find(|x| x.id == s.id)
            .unwrap();
        *output = s.clone();
    }
}

#[test]
fn the_selected_heater_does_not_exempt_other_devices() {
    use rf_types::PortDirection::{Inlet, Outlet};
    let mut pass = Pass::with_plan(|flow, duties| {
        let port = |name: &str, dir, id: &str| {
            rf_model::UnitPort::new(name, dir, PortKind::Material, Some(id.into()))
        };
        for id in ["a", "b", "mix", "cold"] {
            flow.insert_stream(Stream::new(id, id)).unwrap();
        }
        let mut split = UnitNode::new(
            "s",
            "Split",
            "splitter",
            vec![
                port("inlet", Inlet, "s-heated"),
                port("outlet_a", Outlet, "a"),
                port("outlet_b", Outlet, "b"),
            ],
        );
        split.parameters.outlet_a_split_fraction = Some(0.25);
        flow.insert_unit(split).unwrap();
        flow.insert_unit(UnitNode::new(
            "m",
            "Mix",
            "mixer",
            vec![
                port("inlet_a", Inlet, "a"),
                port("inlet_b", Inlet, "b"),
                port("outlet", Outlet, "mix"),
            ],
        ))
        .unwrap();
        flow.insert_unit(UnitNode::new(
            "c",
            "Cool",
            "cooler",
            vec![port("inlet", Inlet, "mix"), port("outlet", Outlet, "cold")],
        ))
        .unwrap();
        duties.insert("c".into(), -1_000.);
        let valve = flow.units.get_mut(&UnitId::from("u-valve")).unwrap();
        valve
            .ports
            .iter_mut()
            .find(|p| p.direction == Inlet)
            .unwrap()
            .stream_id = Some("cold".into());
    });
    assert_eq!(pass.verify().unwrap().duty_w, 35_000.);
    let split = UnitId::from("s");
    pass.flow
        .units
        .get_mut(&split)
        .unwrap()
        .parameters
        .outlet_a_split_fraction = Some(0.75);
    assert_eq!(pass.verify(), Err(EvidenceError::Step(split)));
}

#[test]
fn checks_the_original_plan_feed_and_producer_instead_of_trusting_only_the_table() {
    let mut pass = Pass::new();
    let good = pass.verify().unwrap();
    assert_eq!(good.duty_w, 35_000.);
    assert!((good.temperature_k - 354.382482).abs() < 1e-6);
    assert!(
        (good.outlet_enthalpy_flow_w - good.inlet_enthalpy_flow_w - good.duty_w).abs() <= ENERGY_W
    );
    pass.duties.insert(pass.product.unit.clone(), 36_000.);
    assert!(matches!(pass.verify(), Err(EvidenceError::Energy { .. })));
    pass.duties.insert(pass.product.unit.clone(), 35_000.);
    let feed = StreamId::from("s-feed");
    pass.flow.streams.get_mut(&feed).unwrap().temperature_k += 1.;
    assert!(matches!(
        pass.verify(),
        Err(EvidenceError::Specification(_))
    ));
    pass.flow.streams.get_mut(&feed).unwrap().temperature_k -= 1.;
    pass.product.stream = "s-feed".into();
    assert_eq!(pass.verify(), Err(EvidenceError::Product));
    pass.product.stream = "s-heated".into();
    let original = pass.snapshot.clone();
    pass.snapshot.steps[1].produced_streams[0].temperature_k += 1.;
    assert!(matches!(pass.verify(), Err(EvidenceError::Step(_))));
    pass.snapshot = original;
    pass.snapshot.steps.swap(1, 2);
    assert!(matches!(pass.verify(), Err(EvidenceError::Step(_))));
}

#[test]
fn an_internally_consistent_table_must_still_close_every_unit_balance() {
    let mut pass = Pass::new();
    let original = pass.snapshot.clone();
    pass.edit_vapor(|s| s.total_molar_flow_mol_s *= 1.01);
    assert!(matches!(
        pass.verify(),
        Err(EvidenceError::Component { .. })
    ));
    pass.snapshot = original.clone();
    pass.edit_vapor(|s| {
        for phase in &mut s.phases {
            *phase.molar_enthalpy_j_per_mol.as_mut().unwrap() += 10.;
        }
    });
    assert!(matches!(pass.verify(), Err(EvidenceError::Energy { .. })));
    pass.snapshot = original.clone();
    pass.edit_vapor(|s| s.phases[0].molar_enthalpy_j_per_mol = None);
    assert!(matches!(pass.verify(), Err(EvidenceError::Stream(_))));
    pass.snapshot = original.clone();
    pass.edit_vapor(|s| s.phases[1].label = PhaseLabel::Liquid);
    assert!(matches!(pass.verify(), Err(EvidenceError::Step(_))));
    pass.snapshot = original;
    pass.snapshot.steps[1]
        .energy_balance
        .as_mut()
        .unwrap()
        .residual_scale_w *= 2.;
    assert!(matches!(pass.verify(), Err(EvidenceError::Energy { .. })));
}
