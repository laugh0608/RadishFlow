mod prototype;

use prototype::{SolveError, adaptive, solve};

const MAX_FRACTION_ERROR: f64 = 5e-13;

fn parse_vector(values: &str) -> Vec<f64> {
    values
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect()
}

fn compare_matrix(matrix: &str) {
    for row in matrix.lines().skip(1) {
        let mut fields = row.split('\t');
        let case = fields.next().unwrap();
        let z = parse_vector(fields.next().unwrap());
        let k = parse_vector(fields.next().unwrap());
        let region = fields.next().unwrap();
        let reference = fields.next().unwrap();

        let result = solve(&z, &k);
        let adaptive_result = adaptive::solve(&z, &k);
        if region == "flat" {
            assert_eq!(result, Err(SolveError::Indeterminate), "{case}");
            assert_eq!(adaptive_result, Err(SolveError::Indeterminate), "{case}");
            continue;
        }

        let beta = result.unwrap_or_else(|error| panic!("{case}: {error:?}"));
        let split = adaptive_result.unwrap_or_else(|error| panic!("{case}: {error:?}"));
        let expected = reference.parse::<f64>().unwrap();
        if region == "two-phase" {
            assert!(beta > 0.0 && beta < 1.0, "{case}: {beta:e}");
            let error = (beta - expected).abs();
            assert!(error <= MAX_FRACTION_ERROR, "{case}: |Δβ| = {error:e}");
            assert_bounded_split(case, split, expected < 0.5, expected.min(1.0 - expected));
        } else {
            assert_eq!(beta, expected, "{case}: {region}");
            assert_eq!(split.vapor, expected, "{case}: {region}");
            assert_eq!(split.liquid, 1.0 - expected, "{case}: {region}");
        }
    }
}

fn assert_bounded_split(
    case: &str,
    split: adaptive::PhaseSplit,
    vapor_minor: bool,
    reference_minor: f64,
) {
    let (minor, major) = if vapor_minor {
        (split.vapor, split.liquid)
    } else {
        (split.liquid, split.vapor)
    };
    assert!(minor > 0.0 && major > 0.0, "{case}: {split:?}");
    assert_eq!(split.vapor + split.liquid, 1.0, "{case}");
    let error = (minor - reference_minor).abs();
    assert!(error <= MAX_FRACTION_ERROR, "{case}: |Δβ| = {error:e}");
    assert!(
        error <= 0.01 * reference_minor,
        "{case}: relative error = {:e}",
        error / reference_minor
    );
    if 1.0 - reference_minor == 1.0 {
        assert_eq!(major, 1.0, "{case}: {split:?}");
    }
}

#[test]
fn frozen_matrix_preserves_regions_and_fraction_accuracy() {
    compare_matrix(include_str!("matrix.tsv"));
}

#[test]
fn further_endpoint_and_ratio_cases_match_the_reference() {
    compare_matrix(include_str!("candidate-cases.tsv"));
}

#[test]
fn relative_accuracy_preserves_minor_phase_below_complement_resolution() {
    for row in include_str!("relative-cases.tsv").lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [case, z, k, minor_phase, expected, outcome] = fields[..] else {
            panic!("invalid relative accuracy fixture: {row}");
        };
        let result = adaptive::solve(&parse_vector(z), &parse_vector(k));
        match outcome {
            "bounded" => assert_bounded_split(
                case,
                result.unwrap_or_else(|error| panic!("{case}: {error:?}")),
                minor_phase == "vapor",
                expected.parse().unwrap(),
            ),
            "uncertain" => assert_eq!(result, Err(SolveError::InteriorSign), "{case}"),
            _ => panic!("invalid outcome: {row}"),
        }
    }
}
