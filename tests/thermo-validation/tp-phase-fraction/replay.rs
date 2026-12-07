mod prototype;

use prototype::{SolveError, solve};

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
        if region == "flat" {
            assert_eq!(result, Err(SolveError::Indeterminate), "{case}");
            continue;
        }

        let beta = result.unwrap_or_else(|error| panic!("{case}: {error:?}"));
        let expected = reference.parse::<f64>().unwrap();
        if region == "two-phase" {
            assert!(beta > 0.0 && beta < 1.0, "{case}: {beta:e}");
            let error = (beta - expected).abs();
            assert!(error <= MAX_FRACTION_ERROR, "{case}: |Δβ| = {error:e}");
        } else {
            assert_eq!(beta, expected, "{case}: {region}");
        }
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
