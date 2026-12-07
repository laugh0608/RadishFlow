use super::build_provider;
use crate::{FlashStatus, PlaceholderTpFlashSolver, TpFlashInput, TpFlashSolver};
use rf_types::{ErrorCode, StreamId};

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
    let thermo = build_provider([1.000001, 0.999999], 100_000.0);
    let input = TpFlashInput::new(
        "feed",
        "Feed",
        300.0,
        100_000.0,
        10.0,
        vec![0.500000125, 0.499999875],
    );
    let result = PlaceholderTpFlashSolver.flash(&thermo, &input).unwrap();
    assert_eq!(result.status, FlashStatus::Converged);
    let beta = result.vapor_fraction.unwrap();
    assert!(beta > 0.0 && beta < 1.0);
}
