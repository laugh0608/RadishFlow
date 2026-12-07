use super::build_provider;
use crate::{FlashStatus, PlaceholderTpFlashSolver, TpFlashInput, TpFlashSolver};
use rf_thermo::{
    BubbleDewPressureInput, BubbleDewPressures, BubbleDewTemperatureInput, BubbleDewTemperatures,
    PhaseThermoState, PlaceholderThermoProvider, ThermoProvider, ThermoState, ThermoSystem,
};
use rf_types::{ErrorCode, PhaseLabel, RfResult, StreamId};

struct FixedRatios {
    k: [f64; 2],
    thermo: PlaceholderThermoProvider,
}

impl FixedRatios {
    fn new(k: [f64; 2]) -> Self {
        Self {
            k,
            thermo: build_provider([1.5, 0.5], 1_000.0),
        }
    }
}

impl ThermoProvider for FixedRatios {
    fn system(&self) -> &ThermoSystem {
        self.thermo.system()
    }

    fn estimate_k_values(&self, _: &ThermoState) -> RfResult<Vec<f64>> {
        Ok(self.k.to_vec())
    }

    fn estimate_bubble_dew_pressures(
        &self,
        input: &BubbleDewPressureInput,
    ) -> RfResult<BubbleDewPressures> {
        self.thermo.estimate_bubble_dew_pressures(input)
    }

    fn estimate_bubble_dew_temperatures(
        &self,
        input: &BubbleDewTemperatureInput,
    ) -> RfResult<BubbleDewTemperatures> {
        self.thermo.estimate_bubble_dew_temperatures(input)
    }

    fn phase_molar_enthalpy(&self, state: &PhaseThermoState) -> RfResult<f64> {
        self.thermo.phase_molar_enthalpy(state)
    }
}

#[test]
fn rejects_indeterminate_phase_fraction_for_present_components() {
    for (k, composition, total_flow) in [
        ([1.0, 1.0], vec![0.25, 0.75], 10.0),
        ([1.0, 2.0], vec![1.0, 0.0], 10.0),
        ([0.5, 1.0], vec![0.0, 1.0], 10.0),
        ([1.0, 1.0], vec![0.25, 0.75], 0.0),
    ] {
        let thermo = build_provider(k, 1_000.0);
        let input = TpFlashInput::new("feed", "Feed", 300.0, 1_000.0, total_flow, composition);
        let error = PlaceholderTpFlashSolver
            .flash(&thermo, &input)
            .expect_err("TP cannot determine a phase fraction for the present components");
        assert_eq!(error.code(), ErrorCode::Flash);
        assert_eq!(
            error.context().diagnostic_code(),
            Some("flash.phase_fraction_indeterminate")
        );
        assert_eq!(
            error.context().related_stream_ids(),
            &[StreamId::new("feed")]
        );
    }
}

#[test]
fn preserves_determinate_phase_fraction_near_unity() {
    let delta = 2.0_f64.powi(-40);
    let thermo = FixedRatios::new([1.0 + delta, 1.0 - delta]);
    let input = TpFlashInput::new(
        "feed",
        "Feed",
        300.0,
        1_000.0,
        10.0,
        vec![0.5 + 3.0 * delta / 16.0, 0.5 - 3.0 * delta / 16.0],
    );
    let result = PlaceholderTpFlashSolver.flash(&thermo, &input).unwrap();
    assert_eq!(result.status, FlashStatus::Converged);
    assert!((result.vapor_fraction.unwrap() - 0.375).abs() <= 5e-13);
}

#[test]
fn retains_liquid_phase_when_bulk_vapor_fraction_rounds_to_one() {
    let thermo = FixedRatios::new([1.5000600012000154, 0.49999999999999994]);
    let input = TpFlashInput::new(
        "feed",
        "Feed",
        300.0,
        1_000.0,
        10.0,
        vec![0.7499850005999782, 0.2500149994000218],
    );
    let result = PlaceholderTpFlashSolver.flash(&thermo, &input).unwrap();
    assert_eq!(result.vapor_fraction, Some(1.0));
    let liquid = result
        .stream
        .phases
        .iter()
        .find(|phase| phase.label == PhaseLabel::Liquid)
        .unwrap();
    let reference_liquid_fraction = 3.6453385297076105e-17;
    assert!(
        (liquid.phase_fraction - reference_liquid_fraction).abs()
            <= 0.01 * reference_liquid_fraction
    );
    assert!(liquid.molar_enthalpy_j_per_mol.is_some());
}

#[test]
fn reports_when_a_positive_phase_cannot_be_bounded_to_required_precision() {
    let thermo = FixedRatios::new([1.5000000000000004, 0.7499999999999999]);
    let input = TpFlashInput::new("feed", "Feed", 300.0, 1_000.0, 10.0, vec![0.5, 0.5]);
    let error = PlaceholderTpFlashSolver.flash(&thermo, &input).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Flash);
    assert_eq!(
        error.context().diagnostic_code(),
        Some("flash.phase_fraction_uncertain")
    );
    assert_eq!(
        error.context().related_stream_ids(),
        &[StreamId::new("feed")]
    );
}

#[test]
fn does_not_materialize_absent_phase_composition_for_inactive_k_value() {
    let thermo = FixedRatios::new([2.0, f64::from_bits(1)]);
    let input = TpFlashInput::new("feed", "Feed", 300.0, 1_000.0, 10.0, vec![1.0, 0.0]);
    let result = PlaceholderTpFlashSolver.flash(&thermo, &input).unwrap();
    assert_eq!(result.vapor_fraction, Some(1.0));
    assert_eq!(result.stream.phases.len(), 2);
    assert_eq!(result.stream.phases[1].label, PhaseLabel::Vapor);
    assert_eq!(
        result.stream.phases[1].mole_fractions,
        result.stream.overall_mole_fractions
    );
}
