use super::*;

fn solve(
    f: impl FnMut(f64) -> Result<f64, &'static str>,
) -> Result<Solution, Failure<&'static str>> {
    bisect((-2., 2.), 1e-12, 64, f)
}

#[test]
fn deterministic_trace_and_residual_in_both_directions() {
    for sign in [-1., 1.] {
        let run = || solve(|x| Ok(sign * (x * x * x - 2.))).unwrap();
        let result = run();
        assert_eq!(result, run());
        assert_eq!(result.bracket.0.input, 1.);
        assert_eq!(result.bracket.1.input, 1.5);
        assert!((result.root.input - 2f64.cbrt()).abs() < 1e-12);
        assert!(result.root.residual.abs() <= 1e-12);
        assert!(result.samples.len() <= 9 + 64);
    }
}

#[test]
fn closed_interval_and_extreme_finite_values() {
    for x in [-2., 0., 2.] {
        let result = solve(|v| Ok(v - x)).unwrap();
        assert_eq!(result.root.input, x);
        assert_eq!(result.samples.len(), 9);
    }
    let wide = bisect((-f64::MAX, f64::MAX), 1e-6, 64, Ok::<_, ()>).unwrap();
    assert_eq!(wide.root.input, 0.);
    assert!(wide.samples.windows(2).all(|s| s[0].input < s[1].input));
    let tiny = bisect((1., 1f64.next_up()), 1e-6, 64, |x| {
        Ok::<_, ()>(if x == 1. { -1. } else { 0. })
    })
    .unwrap();
    assert_eq!(tiny.samples.len(), 2);
    assert_eq!(tiny.root.input, 1f64.next_up());
}

#[test]
fn rejects_invalid_settings_before_calling_model() {
    for (a, b, t, n) in [
        (1., 1., 1., 4),
        (2., 1., 1., 4),
        (f64::NEG_INFINITY, 2., 1., 4),
        (1., f64::NAN, 1., 4),
        (1., 2., f64::INFINITY, 4),
        (1., 2., 0., 4),
        (1., 2., 1., 0),
    ] {
        let failure = bisect::<()>((a, b), t, n, |_| panic!("invalid trial")).unwrap_err();
        assert_eq!(failure.reason, Stop::InvalidSettings);
        assert!(failure.samples.is_empty());
    }
}

#[test]
fn no_extrapolation_or_automatic_root_selection() {
    assert_eq!(solve(|x| Ok(x - 3.)).unwrap_err().reason, Stop::NoBracket);
    assert_eq!(solve(|_| Ok(1.)).unwrap_err().reason, Stop::NoBracket);
    for c in [1e-14, 0.6, 1., 4.] {
        assert_eq!(
            solve(|x| Ok(x * x - c)).unwrap_err().reason,
            Stop::Ambiguous
        );
    }
    assert_eq!(
        solve(|x| Ok(x * (x - 1.1))).unwrap_err().reason,
        Stop::Ambiguous
    );
    assert_eq!(solve(|_| Ok(0.)).unwrap_err().reason, Stop::Ambiguous);
}

#[test]
fn failed_probe_never_bridges_a_gap_or_publishes_an_earlier_hit() {
    for (root, gap) in [(-2., 0.), (0.2, 0.25)] {
        let mut calls = vec![];
        let failed = solve(|x| {
            calls.push(x);
            if x == gap { Err("inner") } else { Ok(x - root) }
        })
        .unwrap_err();
        assert_eq!(
            failed.reason,
            Stop::Evaluation {
                input: gap,
                error: "inner"
            }
        );
        assert_eq!(calls.last(), Some(&gap));
        assert_eq!(calls.len(), failed.samples.len() + 1);
    }
    for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let failure = solve(|_| Ok(bad)).unwrap_err();
        assert_eq!(failure.reason, Stop::NonFiniteResidual { input: -2. });
    }
}

#[test]
fn discontinuity_and_exhaustion_never_return_a_last_iterate() {
    let jump = solve(|x| Ok(if x < 0.31 { -1. } else { 1. })).unwrap_err();
    assert_eq!(jump.reason, Stop::ResolutionLimit);
    let short = bisect((-2., 2.), 1e-9, 1, |x| Ok::<_, ()>(x - 0.31)).unwrap_err();
    assert_eq!(short.reason, Stop::IterationLimit);
    assert_eq!(short.samples.len(), 10);
}
