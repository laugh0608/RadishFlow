//! End-to-end tests for `rf_solver::pr76_recycle::Pr76RecycleSolver`.
//!
//! All thermodynamic parameters below are synthetic test fixtures
//! (`ParameterBasisKind::SyntheticTest`) verifying recycle topology decomposition,
//! Wegstein vs direct-substitution equivalence, global mass & energy conservation,
//! cancellation, and structured failure diagnostics.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use rf_model::{Component, Composition, Flowsheet, MaterialStreamState};
use rf_solver::partitioned::{PartitionedProgress, PartitionedSolverControl, PartitionedStage};
use rf_solver::pr76_recycle::{
    Pr76RecycleAcceleration, Pr76RecycleOptions, Pr76RecycleSolver, Pr76TearBinding, Pr76TearState,
};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPureComponentParameters,
    ValidityDomain,
};
use rf_types::{ComponentId, DiagnosticPortTarget, StreamId, UnitId};
use rf_unitops::pr76::pr76_enthalpy_flow_w;
use rf_unitops::{
    FLASH_DRUM_LIQUID_PORT, FLASH_DRUM_VAPOR_PORT, MIXER_INLET_B_PORT, SPLITTER_OUTLET_A_PORT,
    build_feed_node, build_flash_drum_node, build_heater_node, build_mixer_node,
    build_splitter_node, build_valve_node,
};

struct NoCancelControl;

impl PartitionedSolverControl for NoCancelControl {
    fn checkpoint(&mut self, _progress: PartitionedProgress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

struct CancelAtIterationControl {
    cancel_at_eval: usize,
}

impl PartitionedSolverControl for CancelAtIterationControl {
    fn checkpoint(&mut self, progress: PartitionedProgress) -> ControlFlow<()> {
        if progress.stage == PartitionedStage::IterationStarted
            && progress.evaluation == Some(self.cancel_at_eval)
        {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

fn synthetic_provenance(source: &str) -> ParameterProvenance {
    ParameterProvenance::new(source, "synthetic-v1", ParameterBasisKind::SyntheticTest)
}

fn synthetic_ternary_model() -> Pr76EnthalpyModel {
    model_with_limits(ValidityDomain::undeclared())
}

fn model_with_limits(domain: ValidityDomain) -> Pr76EnthalpyModel {
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            GasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r")),
            vec![
                PrPureComponentParameters::new(
                    "comp-1",
                    "Light",
                    195.0,
                    4_550_000.0,
                    0.015,
                    0.016,
                    synthetic_provenance("synthetic-pure"),
                ),
                PrPureComponentParameters::new(
                    "comp-2",
                    "Mid",
                    310.0,
                    4_800_000.0,
                    0.105,
                    0.030,
                    synthetic_provenance("synthetic-pure"),
                ),
                PrPureComponentParameters::new(
                    "comp-3",
                    "Heavy",
                    420.0,
                    3_800_000.0,
                    0.200,
                    0.058,
                    synthetic_provenance("synthetic-pure"),
                ),
            ],
            vec![
                PrBinaryInteractionRecord::cited(
                    "comp-1",
                    "comp-2",
                    0.006,
                    synthetic_provenance("synthetic-kij"),
                ),
                PrBinaryInteractionRecord::cited(
                    "comp-1",
                    "comp-3",
                    0.018,
                    synthetic_provenance("synthetic-kij"),
                ),
                PrBinaryInteractionRecord::explicit_zero_assumption(
                    "comp-2",
                    "comp-3",
                    "synthetic baseline",
                    "synthetic-v1",
                )
                .with_validity_domain(domain),
            ],
        )
        .expect("valid ternary set"),
    )
    .expect("valid ternary EOS");

    let cp_1 = ComponentIdealGasEnthalpyModel::new(
        "comp-1",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [28.0, 0.03, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp1");
    let cp_2 = ComponentIdealGasEnthalpyModel::new(
        "comp-2",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [35.0, 0.07, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp2");
    let cp_3 = ComponentIdealGasEnthalpyModel::new(
        "comp-3",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [48.0, 0.12, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid cp3");

    Pr76EnthalpyModel::new(eos, vec![cp_1, cp_2, cp_3]).expect("valid ternary enthalpy model")
}

fn comp_map(c1: f64, c2: f64, c3: f64) -> Composition {
    BTreeMap::from([
        (ComponentId::from("comp-1"), c1),
        (ComponentId::from("comp-2"), c2),
        (ComponentId::from("comp-3"), c3),
    ])
}

fn register_ternary_components(flowsheet: &mut Flowsheet) {
    for (id, name) in [("comp-1", "Light"), ("comp-2", "Mid"), ("comp-3", "Heavy")] {
        flowsheet
            .components
            .insert(ComponentId::from(id), Component::new(id, name));
    }
}

fn build_flash_vapor_recycle_flowsheet(
    recycle_fraction: f64,
    fresh_flow_mol_s: f64,
) -> (Flowsheet, Pr76TearBinding) {
    let mut fs = Flowsheet::new("PR76 Flash Vapor Recycle");
    register_ternary_components(&mut fs);

    let s_feed = StreamId::from("s-feed");
    let s_recycle = StreamId::from("s-recycle");
    let s_mixed = StreamId::from("s-mixed");
    let s_cooled = StreamId::from("s-cooled");
    let s_liq = StreamId::from("s-liq");
    let s_vap = StreamId::from("s-vap");
    let s_purge = StreamId::from("s-purge");
    let s_liq_throttled = StreamId::from("s-liq-throttled");

    let init_z = comp_map(0.25, 0.40, 0.35);
    fs.streams.insert(
        s_feed.clone(),
        MaterialStreamState::from_tpzf(
            s_feed.clone(),
            "Fresh Feed",
            335.0,
            2_600_000.0,
            fresh_flow_mol_s,
            init_z.clone(),
        ),
    );
    for (id, name, p) in [
        (&s_recycle, "Vapor Recycle", 2_000_000.0),
        (&s_mixed, "Mixer Outlet", 2_000_000.0),
        (&s_cooled, "Cooler Outlet", 2_000_000.0),
        (&s_liq, "Flash Liquid", 2_000_000.0),
        (&s_vap, "Flash Vapor", 2_000_000.0),
        (&s_purge, "Vapor Purge", 2_000_000.0),
        (&s_liq_throttled, "Throttled Liquid Product", 600_000.0),
    ] {
        fs.streams.insert(
            id.clone(),
            MaterialStreamState::from_tpzf(id.clone(), name, 300.0, p, 0.0, init_z.clone()),
        );
    }

    // Upstream: Feed
    let u_feed = build_feed_node("u-feed", "Fresh Feed", s_feed.clone());
    // Cycle: Mixer -> Cooler (duty) -> Adiabatic Flash Drum -> Vapor Splitter
    let mut u_mixer = build_mixer_node(
        "u-mixer",
        "Recycle Mixer",
        s_feed,
        s_recycle.clone(),
        s_mixed.clone(),
    );
    u_mixer.parameters.outlet_pressure_pa = Some(2_000_000.0);

    let mut u_cooler = build_heater_node("u-cooler", "Loop Cooler", s_mixed, s_cooled.clone());
    u_cooler.parameters.outlet_temperature_k = None;
    u_cooler.parameters.outlet_pressure_pa = Some(2_000_000.0);

    let mut u_flash = build_flash_drum_node(
        "u-flash",
        "Adiabatic Flash",
        s_cooled,
        s_liq.clone(),
        s_vap.clone(),
    );
    // Adiabatic flash at 2.0 MPa: no outlet_temperature_k specified!
    u_flash.parameters.outlet_temperature_k = None;
    u_flash.parameters.outlet_pressure_pa = Some(2_000_000.0);

    let mut u_split = build_splitter_node(
        "u-split",
        "Vapor Recycle Splitter",
        s_vap,
        s_recycle.clone(),
        s_purge,
    );
    u_split.parameters.outlet_a_split_fraction = Some(recycle_fraction);

    // Downstream (post-cycle): JT Valve on flash liquid product
    let mut u_valve = build_valve_node("u-valve", "Product JT Valve", s_liq, s_liq_throttled);
    u_valve.parameters.outlet_pressure_pa = Some(600_000.0);

    for node in [u_feed, u_mixer, u_cooler, u_flash, u_split, u_valve] {
        fs.units.insert(node.id.clone(), node);
    }

    let tear = Pr76TearBinding {
        stream_id: s_recycle,
        source: DiagnosticPortTarget {
            unit_id: UnitId::from("u-split"),
            port_name: SPLITTER_OUTLET_A_PORT.to_string(),
        },
        sink: DiagnosticPortTarget {
            unit_id: UnitId::from("u-mixer"),
            port_name: MIXER_INLET_B_PORT.to_string(),
        },
    };
    (fs, tear)
}

#[test]
fn pr76_two_phase_flash_vapor_recycle_closes_mass_energy_and_matches_direct_substitution() {
    let model = synthetic_ternary_model();
    let (fs, tear) = build_flash_vapor_recycle_flowsheet(0.65, 10.0);

    let mut weg_opts = Pr76RecycleOptions::new(tear.clone());
    weg_opts
        .heat_duties_w
        .insert(UnitId::from("u-cooler"), -25_000.0);
    weg_opts.acceleration = Pr76RecycleAcceleration::default();

    let mut ss_opts = weg_opts.clone();
    ss_opts.acceleration = Pr76RecycleAcceleration::DirectSubstitution;

    let solver = Pr76RecycleSolver;
    let weg = solver
        .solve_controlled(&model, &fs, &weg_opts, &mut NoCancelControl)
        .expect("Wegstein PR76 flash vapor recycle must converge");
    let ss = solver
        .solve_controlled(&model, &fs, &ss_opts, &mut NoCancelControl)
        .expect("DirectSubstitution PR76 flash vapor recycle must converge");

    // Wegstein should apply acceleration and converge faster than pure direct substitution.
    assert!(weg.acceleration_steps_applied > 0);
    assert!(
        weg.trace.len() < ss.trace.len(),
        "expected Wegstein ({} evals) to converge faster than direct substitution ({} evals)",
        weg.trace.len(),
        ss.trace.len()
    );

    // Both converged solutions must agree across all streams.
    for (id, weg_stream) in &weg.streams {
        let ss_stream = &ss.streams[id];
        assert!(
            (weg_stream.total_molar_flow_mol_s - ss_stream.total_molar_flow_mol_s).abs() < 1e-8,
            "stream `{id}` total flow mismatch: weg={}, ss={}",
            weg_stream.total_molar_flow_mol_s,
            ss_stream.total_molar_flow_mol_s
        );
        assert!(
            (weg_stream.temperature_k - ss_stream.temperature_k).abs() < 1e-7,
            "stream `{id}` temperature mismatch: weg={}, ss={}",
            weg_stream.temperature_k,
            ss_stream.temperature_k
        );
        for (comp, &w_x) in &weg_stream.overall_mole_fractions {
            let s_x = ss_stream.overall_mole_fractions[comp];
            assert!(
                (w_x - s_x).abs() < 1e-8,
                "stream `{id}` comp `{comp}` mismatch: weg={w_x}, ss={s_x}"
            );
        }
    }

    // Physical checks: genuine two-phase flash split with vapor enrichment & downstream JT cooling.
    let feed = &weg.streams[&StreamId::from("s-feed")];
    let flash_liq = &weg.streams[&StreamId::from("s-liq")];
    let flash_vap = &weg.streams[&StreamId::from("s-vap")];
    let purge = &weg.streams[&StreamId::from("s-purge")];
    let tear_stream = &weg.streams[&StreamId::from("s-recycle")];
    let product_liq = &weg.streams[&StreamId::from("s-liq-throttled")];

    assert!(flash_liq.total_molar_flow_mol_s > 0.5);
    assert!(flash_vap.total_molar_flow_mol_s > 0.5);
    assert!(purge.total_molar_flow_mol_s > 0.1);
    assert!(tear_stream.total_molar_flow_mol_s > 0.5);
    assert!(
        flash_vap.overall_mole_fractions[&ComponentId::from("comp-1")]
            > feed.overall_mole_fractions[&ComponentId::from("comp-1")]
    );
    assert!(
        flash_liq.overall_mole_fractions[&ComponentId::from("comp-3")]
            > feed.overall_mole_fractions[&ComponentId::from("comp-3")]
    );
    assert!(
        product_liq.temperature_k < flash_liq.temperature_k,
        "downstream JT valve must cool liquid product: out={} K vs in={} K",
        product_liq.temperature_k,
        flash_liq.temperature_k
    );

    // Independent global component & energy balance verification.
    for comp in ["comp-1", "comp-2", "comp-3"] {
        let cid = ComponentId::from(comp);
        let f_in = feed.total_molar_flow_mol_s * feed.overall_mole_fractions[&cid];
        let f_out = product_liq.total_molar_flow_mol_s * product_liq.overall_mole_fractions[&cid]
            + purge.total_molar_flow_mol_s * purge.overall_mole_fractions[&cid];
        assert!(
            (f_out - f_in).abs() < 1e-10,
            "global component `{comp}` imbalance: in={f_in}, out={f_out}"
        );
    }

    let h_in = pr76_enthalpy_flow_w(feed).expect("feed enthalpy");
    let h_out = pr76_enthalpy_flow_w(product_liq).expect("product liq enthalpy")
        + pr76_enthalpy_flow_w(purge).expect("purge enthalpy");
    let global_e_res = (h_out - h_in) - (-25_000.0);
    assert!(
        global_e_res.abs() <= 1e-6,
        "global energy imbalance {global_e_res:e} W exceeded 1e-6 W"
    );
    assert!(weg.overall_energy_balance.residual_w.abs() <= 1e-6);
    assert!(weg.verification.residual.enthalpy_flow_residual_w.abs() <= 1e-6);
    assert!(weg.verification.residual.pressure_residual_pa.abs() <= 1e-9);

    // Every unit executed in final_units must close its own energy balance.
    assert_eq!(weg.final_units.len(), 6);
    for step in &weg.final_units {
        if let Some(balance) = step.energy_balance {
            assert!(
                balance.residual_w.abs() <= 1e-6,
                "unit `{}` energy residual {:e} W exceeded 1e-6 W",
                step.unit_id,
                balance.residual_w
            );
        }
    }
    let _ = (FLASH_DRUM_LIQUID_PORT, FLASH_DRUM_VAPOR_PORT);
}

fn isobaric_duty_recycle() -> (Flowsheet, Pr76TearBinding) {
    let mut fs = Flowsheet::new("PR76 Isobaric Duty Recycle");
    register_ternary_components(&mut fs);

    let s_feed = StreamId::from("s-feed");
    let s_tear = StreamId::from("s-tear");
    let s_mix = StreamId::from("s-mix");
    let s_heated = StreamId::from("s-heated");
    let s_prod = StreamId::from("s-prod");
    let z = comp_map(0.20, 0.45, 0.35);

    fs.streams.insert(
        s_feed.clone(),
        MaterialStreamState::from_tpzf(s_feed.clone(), "Feed", 285.0, 1_800_000.0, 6.0, z.clone()),
    );
    for (id, name) in [
        (&s_tear, "Recycle"),
        (&s_mix, "Mix"),
        (&s_heated, "Heated"),
        (&s_prod, "Product"),
    ] {
        fs.streams.insert(
            id.clone(),
            MaterialStreamState::from_tpzf(id.clone(), name, 285.0, 1_800_000.0, 0.0, z.clone()),
        );
    }

    let u_feed = build_feed_node("u-feed", "Feed", s_feed.clone());
    let u_mixer = build_mixer_node("u-mixer", "Mixer", s_feed, s_tear.clone(), s_mix.clone());
    let mut u_heater = build_heater_node("u-heater", "Heater", s_mix, s_heated.clone());
    u_heater.parameters.outlet_temperature_k = None;
    u_heater.parameters.outlet_pressure_pa = Some(1_800_000.0);
    let mut u_split = build_splitter_node(
        "u-split",
        "Splitter",
        s_heated,
        s_tear.clone(),
        s_prod.clone(),
    );
    u_split.parameters.outlet_a_split_fraction = Some(0.70);
    for node in [u_feed, u_mixer, u_heater, u_split] {
        fs.units.insert(node.id.clone(), node);
    }

    let tear = Pr76TearBinding {
        stream_id: s_tear.clone(),
        source: DiagnosticPortTarget {
            unit_id: UnitId::from("u-split"),
            port_name: SPLITTER_OUTLET_A_PORT.to_string(),
        },
        sink: DiagnosticPortTarget {
            unit_id: UnitId::from("u-mixer"),
            port_name: MIXER_INLET_B_PORT.to_string(),
        },
    };

    (fs, tear)
}

#[test]
fn pr76_isobaric_duty_recycle_matches_analytical_multiplier_from_zero_and_nonzero_initial_guesses()
{
    let model = synthetic_ternary_model();
    let (fs, tear) = isobaric_duty_recycle();
    let s_tear = tear.stream_id.clone();
    let s_prod = StreamId::from("s-prod");
    let duty_w = 24_000.0;
    let mut opts_zero = Pr76RecycleOptions::new(tear);
    opts_zero
        .heat_duties_w
        .insert(UnitId::from("u-heater"), duty_w);

    let mut opts_nonzero = opts_zero.clone();
    opts_nonzero.initial_state = Some(Pr76TearState {
        component_flows_mol_s: BTreeMap::from([
            (ComponentId::from("comp-1"), 2.0),
            (ComponentId::from("comp-2"), 4.5),
            (ComponentId::from("comp-3"), 3.5),
        ]),
        enthalpy_flow_w: -50_000.0,
        pressure_pa: 1_800_000.0,
    });

    let solver = Pr76RecycleSolver;
    let from_zero = solver
        .solve_controlled(&model, &fs, &opts_zero, &mut NoCancelControl)
        .expect("zero-guess isobaric PR76 recycle must converge");
    let from_nonzero = solver
        .solve_controlled(&model, &fs, &opts_nonzero, &mut NoCancelControl)
        .expect("nonzero-guess isobaric PR76 recycle must converge");

    // Exact steady-state recycle flow = (0.7 / 0.3) * 6.0 = 14.0 mol/s; product = 6.0 mol/s.
    let tear_z = &from_zero.streams[&s_tear];
    let prod_z = &from_zero.streams[&s_prod];
    let prod_nz = &from_nonzero.streams[&s_prod];

    assert!((tear_z.total_molar_flow_mol_s - 14.0).abs() < 1e-8);
    assert!((prod_z.total_molar_flow_mol_s - 6.0).abs() < 1e-9);
    assert!((prod_z.temperature_k - prod_nz.temperature_k).abs() < 1e-7);

    let h_feed = pr76_enthalpy_flow_w(&from_zero.streams[&StreamId::from("s-feed")]).unwrap();
    let h_prod = pr76_enthalpy_flow_w(prod_z).unwrap();
    assert!(((h_prod - h_feed) - duty_w).abs() <= 1e-6);
    assert!(from_zero.overall_energy_balance.residual_w.abs() <= 1e-6);
}

#[test]
fn pr76_recycle_rejects_an_out_of_domain_initial_tear_even_at_zero_flow() {
    let model = model_with_limits(ValidityDomain::undeclared().with_pressure_range_pa(1e6..=3e6));
    let (fs, tear) = isobaric_duty_recycle();
    let mut opts = Pr76RecycleOptions::new(tear.clone());
    opts.heat_duties_w.insert("u-heater".into(), 24_000.);
    for total in [0., 4.] {
        opts.initial_state = Some(Pr76TearState {
            component_flows_mol_s: comp_map(total, 0., 0.),
            enthalpy_flow_w: 0.,
            pressure_pa: 900_000.,
        });
        let err = Pr76RecycleSolver
            .solve_controlled(&model, &fs, &opts, &mut NoCancelControl)
            .expect_err("the required initial pressure cannot fall back");
        assert_eq!(err.stage.stage, PartitionedStage::Initializing);
        assert!(err.trace.is_empty() && err.last_evaluation.is_none());
        assert_eq!(
            err.error.context().diagnostic_code(),
            Some("thermo.pr76.invalid_state")
        );
        assert_eq!(
            err.error.context().related_stream_ids(),
            std::slice::from_ref(&tear.stream_id)
        );
        assert_eq!(
            err.error.context().related_component_ids(),
            &[ComponentId::from("comp-2"), ComponentId::from("comp-3")]
        );
        assert!(err.error.message().contains("initial tear `s-tear`"));
        assert!(!err.error.message().contains("Wegstein"));
    }
}

#[test]
fn pr76_downstream_pressure_failure_in_verification_rejects_the_entire_recycle() {
    use rf_solver::partitioned::EvaluationPhase;
    let model = model_with_limits(ValidityDomain::undeclared().with_pressure_range_pa(1e6..=3e6));
    let (fs, tear) = build_flash_vapor_recycle_flowsheet(0.65, 10.);
    let mut opts = Pr76RecycleOptions::new(tear);
    opts.heat_duties_w.insert("u-cooler".into(), -25_000.);
    let err = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &opts, &mut NoCancelControl)
        .expect_err("600 kPa final product cannot be published");
    assert_eq!(err.stage.phase, Some(EvaluationPhase::Verification));
    assert_eq!(err.stage.unit, Some(UnitId::from("u-valve")));
    assert_eq!(
        err.error.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );
    assert_eq!(
        err.error.context().related_stream_ids(),
        &[StreamId::from("s-liq-throttled")]
    );
    assert_eq!(
        err.error.context().related_unit_ids(),
        &[UnitId::from("u-valve")]
    );
    for part in ["verification", "s-liq-throttled", "600000 Pa", "u-valve"] {
        assert!(err.error.message().contains(part), "{err:?}");
    }
}

#[test]
fn pr76_wegstein_candidate_may_overshoot_an_eos_limit_but_the_final_state_may_not() {
    let model =
        model_with_limits(ValidityDomain::undeclared().with_temperature_range_k(280.0..=320.1));
    let (mut fs, tear) = isobaric_duty_recycle();
    fs.streams
        .get_mut(&StreamId::from("s-feed"))
        .unwrap()
        .temperature_k = 320.;
    fs.units
        .get_mut(&UnitId::from("u-split"))
        .unwrap()
        .parameters
        .outlet_a_split_fraction = Some(0.5);
    let mut opts = Pr76RecycleOptions::new(tear);
    opts.heat_duties_w.insert("u-heater".into(), 0.);
    // With equal feed and recycle flows, each direct substitution halves
    // the enthalpy deficit. q=-1.5 extrapolates beyond the 320 K fixed point.
    let mut start = fs.streams[&StreamId::from("s-feed")].clone();
    start.temperature_k = 300.;
    let start = rf_unitops::pr76::materialize_pr76_stream(&model, start, &opts.ph_options.tp_flash)
        .unwrap();
    opts.initial_state = Some(Pr76TearState {
        component_flows_mol_s: comp_map(1.2, 2.7, 2.1),
        pressure_pa: 1_800_000.,
        enthalpy_flow_w: pr76_enthalpy_flow_w(&start).unwrap(),
    });
    opts.acceleration = Pr76RecycleAcceleration::BoundedWegstein {
        q_min: -1.5,
        q_max: -1.5,
    };
    let result = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &opts, &mut NoCancelControl)
        .expect("rejected optional extrapolation must fall back");
    let step = result
        .final_units
        .iter()
        .find(|s| s.unit_id.as_str() == "u-split")
        .unwrap();
    for text in [
        "Wegstein",
        "direct substitution",
        "s-tear",
        "iteration 2",
        "flash.pr76.ph_target_outside_domain",
        "comp-2",
        "comp-3",
    ] {
        assert!(step.summary.contains(text), "{}", step.summary);
    }
    assert!(result.acceleration_steps_applied > 0);
    assert!(
        result
            .streams
            .values()
            .all(|s| (s.temperature_k - 320.).abs() <= 1e-6)
    );
    assert!(result.overall_energy_balance.residual_w.abs() <= 1e-6);

    let mut direct = opts.clone();
    direct.acceleration = Pr76RecycleAcceleration::DirectSubstitution;
    let reference = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &direct, &mut NoCancelControl)
        .unwrap();
    assert!(
        reference
            .final_units
            .iter()
            .all(|step| !step.summary.contains("Wegstein"))
    );
    for (id, stream) in &result.streams {
        let other = &reference.streams[id];
        assert_eq!(stream.pressure_pa, other.pressure_pa);
        assert!((stream.temperature_k - other.temperature_k).abs() <= 1e-6);
        assert!((stream.total_molar_flow_mol_s - other.total_molar_flow_mol_s).abs() <= 1e-10);
        assert!(
            (pr76_enthalpy_flow_w(stream).unwrap() - pr76_enthalpy_flow_w(other).unwrap()).abs()
                <= 1e-6
        );
    }

    opts.max_iteration_evaluations = 3;
    let failure = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &opts, &mut NoCancelControl)
        .expect_err("a later failure must preserve the primary diagnostic and fallback evidence");
    assert_eq!(
        failure.error.context().diagnostic_code(),
        Some("solver.pr76_recycle.iteration_limit")
    );
    assert!(
        failure
            .error
            .message()
            .contains("flash.pr76.ph_target_outside_domain")
    );
}

#[test]
fn pr76_recycle_observes_cancellation_and_reports_structured_failures() {
    let model = synthetic_ternary_model();
    let (fs, tear) = build_flash_vapor_recycle_flowsheet(0.85, 10.0);

    // 1) Cancellation at iteration 2.
    let mut opts = Pr76RecycleOptions::new(tear.clone());
    opts.heat_duties_w
        .insert(UnitId::from("u-cooler"), -20_000.0);
    opts.acceleration = Pr76RecycleAcceleration::DirectSubstitution;

    let mut cancel_ctrl = CancelAtIterationControl { cancel_at_eval: 2 };
    let cancelled = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &opts, &mut cancel_ctrl)
        .expect_err("solve must stop when control cancels at iteration 2");
    assert!(cancelled.is_cancelled());
    assert_eq!(cancelled.stage.evaluation, Some(2));
    assert_eq!(cancelled.trace.len(), 1);

    // 2) Budget exhaustion with direct substitution at high recycle fraction.
    let mut tight_budget = opts.clone();
    tight_budget.max_iteration_evaluations = 2;
    let exhausted = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &tight_budget, &mut NoCancelControl)
        .expect_err("2 direct-substitution iterations at 85% recycle must exhaust budget");
    assert_eq!(
        exhausted.error.context().diagnostic_code(),
        Some("solver.pr76_recycle.iteration_limit")
    );
    assert_eq!(exhausted.trace.len(), 2);
    assert!(exhausted.last_evaluation.is_some());

    // 3) Invalid tear binding pointing to an acyclic stream (fresh feed).
    let bad_tear = Pr76TearBinding {
        stream_id: StreamId::from("s-feed"),
        source: DiagnosticPortTarget {
            unit_id: UnitId::from("u-feed"),
            port_name: "outlet".to_string(),
        },
        sink: DiagnosticPortTarget {
            unit_id: UnitId::from("u-mixer"),
            port_name: "inlet_a".to_string(),
        },
    };
    let mut bad_tear_opts = Pr76RecycleOptions::new(bad_tear);
    bad_tear_opts
        .heat_duties_w
        .insert(UnitId::from("u-cooler"), -20_000.0);
    let bad_err = Pr76RecycleSolver
        .solve_controlled(&model, &fs, &bad_tear_opts, &mut NoCancelControl)
        .expect_err("acyclic feed stream cannot serve as a recycle tear");
    assert!(matches!(
        bad_err.error.context().diagnostic_code(),
        Some("solver.pr76_recycle.invalid_tear") | Some("solver.pr76_recycle.unsupported_topology")
    ));

    // 4) Zero fresh feed flow rejection.
    let (zero_fs, zero_tear) = build_flash_vapor_recycle_flowsheet(0.65, 0.0);
    let mut zero_opts = Pr76RecycleOptions::new(zero_tear);
    zero_opts
        .heat_duties_w
        .insert(UnitId::from("u-cooler"), -20_000.0);
    let zero_err = Pr76RecycleSolver
        .solve_controlled(&model, &zero_fs, &zero_opts, &mut NoCancelControl)
        .expect_err("zero fresh feed flow must fail");
    assert_eq!(
        zero_err.error.context().diagnostic_code(),
        Some("solver.pr76_recycle.nonpositive_fresh_flow")
    );
}
