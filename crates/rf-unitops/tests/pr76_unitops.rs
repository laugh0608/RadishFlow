//! Unit-level PR76 steady-state operation tests covering all six built-in unit kinds.
//!
//! All numeric values below are synthetic test fixtures (`ParameterBasisKind::SyntheticTest`).

use std::collections::BTreeMap;

use rf_flash::pr76::Pr76PhFlashOptions;
use rf_model::{Composition, MaterialStreamState};
use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76EnthalpyModel, Pr76Eos, Pr76ParameterSet,
    PrBinaryInteractionRecord, PrEquationVariant, PrMixingRule, PrPureComponentParameters,
    ValidityDomain,
};
use rf_types::{ComponentId, PhaseLabel, StreamId};
use rf_unitops::catalog::{instantiate_pr76, instantiate_pr76_with_heat_duty};
use rf_unitops::pr76::{materialize_pr76_stream, pr76_enthalpy_flow_w};
use rf_unitops::{
    FLASH_DRUM_INLET_PORT, FLASH_DRUM_LIQUID_PORT, FLASH_DRUM_VAPOR_PORT, HEATER_COOLER_INLET_PORT,
    HEATER_COOLER_OUTLET_PORT, MIXER_INLET_A_PORT, MIXER_INLET_B_PORT, MIXER_OUTLET_PORT,
    SPLITTER_INLET_PORT, SPLITTER_OUTLET_A_PORT, SPLITTER_OUTLET_B_PORT, UnitOperationInputs,
    UnitOperationServices, build_feed_node, build_flash_drum_node, build_heater_node,
    build_mixer_node, build_splitter_node, build_valve_node,
};

fn synthetic_provenance(source: &str) -> ParameterProvenance {
    ParameterProvenance::new(source, "synthetic-v1", ParameterBasisKind::SyntheticTest)
}

fn synthetic_binary_model() -> Pr76EnthalpyModel {
    binary_model_with_limits(ValidityDomain::undeclared())
}

fn binary_model_with_limits(domain: ValidityDomain) -> Pr76EnthalpyModel {
    let eos = Pr76Eos::new(
        Pr76ParameterSet::new(
            PrEquationVariant::Pr1976,
            PrMixingRule::ClassicVanDerWaals,
            GasConstantSpec::new(8.314_462_618, synthetic_provenance("synthetic-r")),
            vec![
                PrPureComponentParameters::new(
                    "comp-light",
                    "Synthetic Light",
                    195.0,
                    4_550_000.0,
                    0.015,
                    0.016,
                    synthetic_provenance("synthetic-pure"),
                ),
                PrPureComponentParameters::new(
                    "comp-heavy",
                    "Synthetic Heavy",
                    370.0,
                    4_250_000.0,
                    0.155,
                    0.044,
                    synthetic_provenance("synthetic-pure"),
                ),
            ],
            vec![
                PrBinaryInteractionRecord::cited(
                    "comp-light",
                    "comp-heavy",
                    0.014,
                    synthetic_provenance("synthetic-kij"),
                )
                .with_validity_domain(domain),
            ],
        )
        .expect("valid set"),
    )
    .expect("valid EOS");

    let cp_light = ComponentIdealGasEnthalpyModel::new(
        "comp-light",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [28.0, 0.03, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid light Cp");
    let cp_heavy = ComponentIdealGasEnthalpyModel::new(
        "comp-heavy",
        vec![IdealGasCpSegment::polynomial(
            150.0..=600.0,
            [42.0, 0.10, 0.0, 0.0, 0.0],
        )],
        EnthalpyReferenceState::zero_at(298.15),
        synthetic_provenance("synthetic-cp"),
    )
    .expect("valid heavy Cp");

    Pr76EnthalpyModel::new(eos, vec![cp_light, cp_heavy]).expect("valid enthalpy model")
}

fn comp(light: f64, heavy: f64) -> Composition {
    BTreeMap::from([
        (ComponentId::new("comp-light"), light),
        (ComponentId::new("comp-heavy"), heavy),
    ])
}

#[test]
fn pr76_ph_zero_flow_keeps_the_placeholder_temperature_but_checks_the_specified_pressure() {
    use rf_unitops::pr76::materialize_pr76_stream_at_ph;
    let model = binary_model_with_limits(
        ValidityDomain::undeclared()
            .with_temperature_range_k(300.0..=350.0)
            .with_pressure_range_pa(1e6..=4e6),
    );
    let opts = Pr76PhFlashOptions::default();
    let zero = |pressure| {
        materialize_pr76_stream_at_ph(
            &model,
            "s-empty".into(),
            "Empty".into(),
            pressure,
            0.,
            0.,
            comp(0.25, 0.75),
            240.,
            &opts,
        )
    };
    let empty = zero(1e6).unwrap();
    assert!(empty.phases.is_empty());
    assert_eq!(empty.temperature_k, 240.);
    assert_eq!(pr76_enthalpy_flow_w(&empty).unwrap(), 0.);
    let err = zero(1e6_f64.next_down()).expect_err("pressure still constrains a PH placeholder");
    assert_eq!(
        err.context().diagnostic_code(),
        Some("thermo.pr76.invalid_state")
    );
    assert_eq!(
        err.context().related_stream_ids(),
        &[StreamId::new("s-empty")]
    );

    let downstream =
        MaterialStreamState::from_tpzf("s-out", "Out", 300., 1e6, 0., comp(0.25, 0.75));
    let streams = BTreeMap::from([
        (empty.id.clone(), empty.clone()),
        (downstream.id.clone(), downstream),
    ]);
    let inputs = UnitOperationInputs::new().with_material_stream("inlet", empty);
    let mut valve = build_valve_node("u-valve", "Valve", "s-empty", "s-out");
    valve.parameters.outlet_pressure_pa = Some(950_000.);
    let err = instantiate_pr76(&valve, &streams, &model, &opts)
        .unwrap()
        .run(&UnitOperationServices::default(), &inputs)
        .unwrap_err();
    assert_eq!(
        err.context().related_stream_ids(),
        &[StreamId::new("s-out")]
    );
    assert!(err.message().contains("950000 Pa"));
}

#[test]
fn pr76_splitter_checks_an_independently_materialized_inlet_without_reflashing() {
    let model = binary_model_with_limits(
        ValidityDomain::undeclared()
            .with_temperature_range_k(300.0..=350.0)
            .with_pressure_range_pa(1e6..=4e6),
    );
    let opts = Pr76PhFlashOptions::default();
    let streams = ["s-feed", "s-a", "s-b"]
        .into_iter()
        .map(|id| {
            (
                StreamId::new(id),
                MaterialStreamState::from_tpzf(id, id, 310., 2e6, 1.0, comp(0.5, 0.5)),
            )
        })
        .collect();
    let mut node = build_splitter_node("split", "Splitter", "s-feed", "s-a", "s-b");
    node.parameters.outlet_a_split_fraction = Some(0.4);
    let splitter = instantiate_pr76(&node, &streams, &model, &opts).unwrap();
    for (temperature, pressure) in [(295., 2e6), (310., 900_000.)] {
        let input = MaterialStreamState::from_tpzf(
            "s-feed",
            "Feed",
            temperature,
            pressure,
            1.0,
            comp(0.5, 0.5),
        );
        let stream =
            materialize_pr76_stream(&synthetic_binary_model(), input, &opts.tp_flash).unwrap();
        let err = splitter
            .run(
                &UnitOperationServices::default(),
                &UnitOperationInputs::new().with_material_stream(SPLITTER_INLET_PORT, stream),
            )
            .unwrap_err();
        assert_eq!(
            err.context().diagnostic_code(),
            Some("thermo.pr76.invalid_state")
        );
        assert_eq!(
            err.context().related_stream_ids(),
            &[StreamId::new("s-feed")]
        );
        assert_eq!(err.context().related_component_ids().len(), 2);
    }
}

#[test]
fn pr76_feed_and_adiabatic_mixer_close_material_and_energy_balances() {
    let model = synthetic_binary_model();
    let opts = Pr76PhFlashOptions::default();

    let feed_a_template =
        MaterialStreamState::from_tpzf("s-a", "Feed A", 230.0, 5_000_000.0, 4.0, comp(0.20, 0.80));
    let feed_b_template =
        MaterialStreamState::from_tpzf("s-b", "Feed B", 340.0, 4_000_000.0, 6.0, comp(0.50, 0.50));
    let mix_out_template =
        MaterialStreamState::from_tpzf("s-mix", "Mixed", 300.0, 3_500_000.0, 0.0, comp(0.5, 0.5));

    let streams = BTreeMap::from([
        (StreamId::new("s-a"), feed_a_template),
        (StreamId::new("s-b"), feed_b_template),
        (StreamId::new("s-mix"), mix_out_template),
    ]);

    let feed_a_node = build_feed_node("u-fa", "Feed A", "s-a");
    let feed_b_node = build_feed_node("u-fb", "Feed B", "s-b");
    let mut mixer_node = build_mixer_node("u-mix", "Mixer", "s-a", "s-b", "s-mix");
    mixer_node.parameters.outlet_pressure_pa = Some(3_500_000.0);

    let services = UnitOperationServices::default();
    let out_a = instantiate_pr76(&feed_a_node, &streams, &model, &opts)
        .expect("feed a")
        .run(&services, &UnitOperationInputs::new())
        .expect("run feed a");
    let out_b = instantiate_pr76(&feed_b_node, &streams, &model, &opts)
        .expect("feed b")
        .run(&services, &UnitOperationInputs::new())
        .expect("run feed b");

    let stream_a = out_a.stream("outlet").expect("feed a outlet");
    let stream_b = out_b.stream("outlet").expect("feed b outlet");
    assert!(stream_a.bubble_dew_window.is_none());

    let mixer_inputs = UnitOperationInputs::new()
        .with_material_stream(MIXER_INLET_A_PORT, stream_a.clone())
        .with_material_stream(MIXER_INLET_B_PORT, stream_b.clone());
    let mix_out = instantiate_pr76(&mixer_node, &streams, &model, &opts)
        .expect("mixer")
        .run(&services, &mixer_inputs)
        .expect("run mixer");

    let mixed = mix_out.stream(MIXER_OUTLET_PORT).expect("mixer outlet");
    assert!((mixed.total_molar_flow_mol_s - 10.0).abs() < 1e-12);
    assert!((mixed.overall_mole_fractions[&ComponentId::new("comp-light")] - 0.38).abs() < 1e-12);
    let balance = mix_out.energy_balance().expect("mixer energy balance");
    assert_eq!(balance.heat_duty_w, 0.0);
    assert!(balance.residual_w.abs() <= 1e-6);
}

#[test]
fn pr76_heater_supports_temperature_or_duty_and_rejects_conflicting_specs() {
    let model = synthetic_binary_model();
    let opts = Pr76PhFlashOptions::default();
    let inlet = materialize_pr76_stream(
        &model,
        MaterialStreamState::from_tpzf("s-in", "Inlet", 220.0, 2_000_000.0, 5.0, comp(0.25, 0.75)),
        &opts.tp_flash,
    )
    .expect("inlet");
    let out_template = MaterialStreamState::from_tpzf(
        "s-out",
        "Outlet",
        300.0,
        2_000_000.0,
        0.0,
        comp(0.25, 0.75),
    );
    let streams = BTreeMap::from([
        (StreamId::new("s-in"), inlet.clone()),
        (StreamId::new("s-out"), out_template),
    ]);

    let mut heater_t = build_heater_node("u-h", "Heater", "s-in", "s-out");
    heater_t.parameters.outlet_temperature_k = Some(360.0);
    heater_t.parameters.outlet_pressure_pa = Some(2_000_000.0);

    let services = UnitOperationServices::default();
    let inputs = UnitOperationInputs::new().with_material_stream(HEATER_COOLER_INLET_PORT, inlet);
    let out_by_t = instantiate_pr76(&heater_t, &streams, &model, &opts)
        .expect("heater by T")
        .run(&services, &inputs)
        .expect("run heater by T");
    let duty_from_t = out_by_t.energy_balance().expect("balance").heat_duty_w;
    assert!(duty_from_t > 0.0);

    // Same unit specified by heat duty must recover the exact outlet temperature.
    let mut heater_q = build_heater_node("u-h", "Heater", "s-in", "s-out");
    heater_q.parameters.outlet_pressure_pa = Some(2_000_000.0);
    let out_by_q =
        instantiate_pr76_with_heat_duty(&heater_q, &streams, &model, Some(duty_from_t), &opts)
            .expect("heater by Q")
            .run(&services, &inputs)
            .expect("run heater by Q");
    let outlet_q = out_by_q
        .stream(HEATER_COOLER_OUTLET_PORT)
        .expect("heater outlet");
    assert!((outlet_q.temperature_k - 360.0).abs() < 1e-4);

    // Conflicting specs (both T and Q) must be rejected.
    let conflict_err =
        instantiate_pr76_with_heat_duty(&heater_t, &streams, &model, Some(1000.0), &opts)
            .err()
            .expect("conflicting specs must fail");
    assert_eq!(
        conflict_err.context().diagnostic_code(),
        Some("solver.pr76.conflicting_heat_specifications")
    );
}

#[test]
fn pr76_valve_throttles_isenthalpically_and_flash_drum_and_splitter_conserve_mass_and_energy() {
    let model = synthetic_binary_model();
    let opts = Pr76PhFlashOptions::default();
    let services = UnitOperationServices::default();

    let feed = materialize_pr76_stream(
        &model,
        MaterialStreamState::from_tpzf(
            "s-in",
            "High-P Liquid",
            280.0,
            6_000_000.0,
            8.0,
            comp(0.25, 0.75),
        ),
        &opts.tp_flash,
    )
    .expect("feed");
    let streams = BTreeMap::from([
        (StreamId::new("s-in"), feed.clone()),
        (
            StreamId::new("s-vout"),
            MaterialStreamState::from_tpzf(
                "s-vout",
                "Valve Out",
                280.0,
                1_000_000.0,
                0.0,
                comp(0.25, 0.75),
            ),
        ),
        (
            StreamId::new("s-liq"),
            MaterialStreamState::from_tpzf(
                "s-liq",
                "Liquid",
                280.0,
                1_000_000.0,
                0.0,
                comp(0.25, 0.75),
            ),
        ),
        (
            StreamId::new("s-vap"),
            MaterialStreamState::from_tpzf(
                "s-vap",
                "Vapor",
                280.0,
                1_000_000.0,
                0.0,
                comp(0.25, 0.75),
            ),
        ),
        (
            StreamId::new("s-va"),
            MaterialStreamState::from_tpzf(
                "s-va",
                "Vap A",
                280.0,
                1_000_000.0,
                0.0,
                comp(0.25, 0.75),
            ),
        ),
        (
            StreamId::new("s-vb"),
            MaterialStreamState::from_tpzf(
                "s-vb",
                "Vap B",
                280.0,
                1_000_000.0,
                0.0,
                comp(0.25, 0.75),
            ),
        ),
    ]);

    let mut valve_node = build_valve_node("u-v", "Valve", "s-in", "s-vout");
    valve_node.parameters.outlet_pressure_pa = Some(1_000_000.0);
    let valve_out = instantiate_pr76(&valve_node, &streams, &model, &opts)
        .expect("valve")
        .run(
            &services,
            &UnitOperationInputs::new().with_material_stream("inlet", feed.clone()),
        )
        .expect("run valve");
    let throttled = valve_out.stream("outlet").expect("valve outlet");
    assert!(throttled.temperature_k < feed.temperature_k);
    assert_eq!(
        valve_out
            .energy_balance()
            .expect("valve balance")
            .heat_duty_w,
        0.0
    );

    // Adiabatic flash drum at the same pressure separates the two-phase throttled stream.
    let mut flash_node = build_flash_drum_node("u-fl", "Flash", "s-vout", "s-liq", "s-vap");
    flash_node.parameters.outlet_pressure_pa = Some(1_000_000.0);
    let flash_out = instantiate_pr76(&flash_node, &streams, &model, &opts)
        .expect("flash drum")
        .run(
            &services,
            &UnitOperationInputs::new()
                .with_material_stream(FLASH_DRUM_INLET_PORT, throttled.clone()),
        )
        .expect("run flash drum");
    let liq = flash_out
        .stream(FLASH_DRUM_LIQUID_PORT)
        .expect("flash liquid");
    let vap = flash_out
        .stream(FLASH_DRUM_VAPOR_PORT)
        .expect("flash vapor");
    assert!(liq.total_molar_flow_mol_s > 0.0 && vap.total_molar_flow_mol_s > 0.0);
    assert!(
        vap.overall_mole_fractions[&ComponentId::new("comp-light")]
            > liq.overall_mole_fractions[&ComponentId::new("comp-light")]
    );
    assert!(liq.phases.iter().any(|p| p.label == PhaseLabel::Liquid));
    assert!(vap.phases.iter().any(|p| p.label == PhaseLabel::Vapor));
    assert_eq!(
        flash_out
            .energy_balance()
            .expect("flash balance")
            .heat_duty_w,
        0.0
    );

    // Splitter divides vapor stream 30/70 with exact energy balance.
    let mut splitter_node = build_splitter_node("u-sp", "Splitter", "s-vap", "s-va", "s-vb");
    splitter_node.parameters.outlet_a_split_fraction = Some(0.3);
    let split_out = instantiate_pr76(&splitter_node, &streams, &model, &opts)
        .expect("splitter")
        .run(
            &services,
            &UnitOperationInputs::new().with_material_stream(SPLITTER_INLET_PORT, vap.clone()),
        )
        .expect("run splitter");
    let va = split_out.stream(SPLITTER_OUTLET_A_PORT).expect("split a");
    let vb = split_out.stream(SPLITTER_OUTLET_B_PORT).expect("split b");
    assert!((va.total_molar_flow_mol_s - 0.3 * vap.total_molar_flow_mol_s).abs() < 1e-12);
    assert!((vb.total_molar_flow_mol_s - 0.7 * vap.total_molar_flow_mol_s).abs() < 1e-12);
    let h_in = pr76_enthalpy_flow_w(vap).expect("vap h");
    let h_out = pr76_enthalpy_flow_w(va).expect("va h") + pr76_enthalpy_flow_w(vb).expect("vb h");
    assert!((h_out - h_in).abs() < 1e-6);
}
