//! Observe actual multi-component PH calls into TP, including any attempt
//! the EOS itself would reject. Only the unit-test build records trials.

use std::cell::RefCell;

use rf_thermo::pr76::{
    ComponentIdealGasEnthalpyModel, EnthalpyReferenceState, GasConstantSpec, IdealGasCpSegment,
    ParameterBasisKind, ParameterProvenance, Pr76ParameterSet, PrBinaryInteractionRecord,
    PrEquationVariant, PrMixingRule, PrPureComponentParameters, ValidityDomain,
};

use super::*;

thread_local! {
    static TRIALS: RefCell<Vec<(f64, f64)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn record_trial(t: f64, p: f64) {
    TRIALS.with_borrow_mut(|points| points.push((t, p)));
}

fn take_trials() -> Vec<(f64, f64)> {
    TRIALS.take()
}

fn synthetic_model() -> Pr76EnthalpyModel {
    let source = ParameterProvenance::new("PH probes", "v1", ParameterBasisKind::SyntheticTest);
    let cp = |id: &str| {
        ComponentIdealGasEnthalpyModel::new(
            id,
            vec![IdealGasCpSegment::constant(300.0..=1000.0, 40.0)],
            EnthalpyReferenceState::zero_at(300.0),
            source.clone(),
        )
        .unwrap()
    };
    let domain = ValidityDomain::undeclared()
        .with_temperature_range_k(330.0..=360.0)
        .with_pressure_range_pa(1e6..=5e6);
    let params = Pr76ParameterSet::new(
        PrEquationVariant::Pr1976,
        PrMixingRule::ClassicVanDerWaals,
        GasConstantSpec::new(8.314_462_618, source.clone()),
        vec![
            PrPureComponentParameters::new("a", "A", 195.0, 4.55e6, 0.015, 0.016, source.clone()),
            PrPureComponentParameters::new("b", "B", 370.0, 4.25e6, 0.155, 0.044, source.clone()),
        ],
        vec![
            PrBinaryInteractionRecord::explicit_zero_assumption("b", "a", "synthetic", "v1")
                .with_validity_domain(domain),
        ],
    )
    .unwrap();
    Pr76EnthalpyModel::new(Pr76Eos::new(params).unwrap(), vec![cp("a"), cp("b")]).unwrap()
}

#[test]
fn ph_trials_stay_in_the_eos_window_before_calling_tp() {
    let model = synthetic_model();
    let z = [0.45, 0.55];
    let p = 5e6;
    let mut options = Pr76PhFlashOptions::default();
    let target = evaluate_pr76_mixture_enthalpy_at_tp(&model, 345.0, p, &z, &options.tp_flash)
        .unwrap()
        .computed_molar_enthalpy_j_per_mol;
    let solved = solve_pr76_ph_flash(&model, p, target, &z, &options).unwrap();
    let trials = take_trials();
    assert_eq!(&trials[..2], &[(330.0, p), (360.0, p)]);
    assert!(trials.len() > 2);
    assert!(
        trials[2..]
            .iter()
            .all(|&(t, pressure)| t > 330.0 && t < 360.0 && pressure == p)
    );
    assert_eq!(trials.last(), Some(&(solved.temperature_k, p)));
    assert!((solved.temperature_k - 345.0).abs() < 1e-6);
    assert!(solved.enthalpy_residual_j_per_mol.abs() <= options.enthalpy_tolerance_j_per_mol);

    options.temperature_bounds_k = Some(335.0..=380.0);
    let err = solve_pr76_ph_flash(&model, p, 1e9, &z, &options).unwrap_err();
    assert_eq!(
        err.context().diagnostic_code(),
        Some("flash.pr76.ph_target_outside_domain")
    );
    assert_eq!(take_trials(), [(335.0, p), (360.0, p)]);

    options.temperature_bounds_k = Some(360.0..=380.0);
    for (pressure, code) in [
        (p, "flash.pr76.ph_search_domain_empty"),
        (p.next_up(), "thermo.pr76.invalid_state"),
    ] {
        let err = solve_pr76_ph_flash(&model, pressure, target, &z, &options).unwrap_err();
        assert_eq!(err.context().diagnostic_code(), Some(code));
        assert!(take_trials().is_empty());
    }
}
