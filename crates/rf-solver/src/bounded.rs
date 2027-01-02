//! A bounded scalar search over a caller-supplied, fallible residual.
//! All inputs, residuals and tolerances use the caller's canonical units.
//! A finite scan detects ambiguity, but cannot certify continuity or uniqueness.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub input: f64,
    pub residual: f64,
}

#[derive(Debug, PartialEq)]
pub enum Stop<E> {
    InvalidSettings,
    Evaluation { input: f64, error: E },
    NonFiniteResidual { input: f64 },
    NoBracket,
    Ambiguous,
    ResolutionLimit,
    IterationLimit,
}

#[derive(Debug, PartialEq)]
pub struct Failure<E> {
    pub reason: Stop<E>,
    /// Successful evaluations in execution order, excluding a failing probe.
    pub samples: Vec<Sample>,
}

#[derive(Debug, PartialEq)]
pub struct Solution {
    pub root: Sample,
    /// The original isolating scan interval, or a single sampled hit.
    pub bracket: (Sample, Sample),
    pub samples: Vec<Sample>,
}

/// Screen the full closed interval in eight equal parts before refining one
/// bracket. An error invalidates the search, including after an endpoint hit.
/// The budget covers bisections only (at most nine extra screening calls).
/// Success always requires an evaluated residual within tolerance.
pub fn bisect<E>(
    bounds: (f64, f64),
    tolerance: f64,
    max_bisections: usize,
    mut residual: impl FnMut(f64) -> Result<f64, E>,
) -> Result<Solution, Failure<E>> {
    let mut samples = Vec::new();
    let mut probe = |input| {
        let value = residual(input).map_err(|error| Stop::Evaluation { input, error })?;
        if !value.is_finite() {
            return Err(Stop::NonFiniteResidual { input });
        }
        let point = Sample {
            input,
            residual: value,
        };
        samples.push(point);
        Ok(point)
    };
    match search(bounds, tolerance, max_bisections, &mut probe) {
        Ok((root, bracket)) => Ok(Solution {
            root,
            bracket,
            samples,
        }),
        Err(reason) => Err(Failure { reason, samples }),
    }
}

type Interval = (Sample, Sample);

fn search<E>(
    (lower, upper): (f64, f64),
    tolerance: f64,
    limit: usize,
    probe: &mut impl FnMut(f64) -> Result<Sample, Stop<E>>,
) -> Result<(Sample, Interval), Stop<E>> {
    if !lower.is_finite()
        || !upper.is_finite()
        || lower >= upper
        || !tolerance.is_finite()
        || tolerance <= 0.
        || limit == 0
    {
        return Err(Stop::InvalidSettings);
    }
    // Repeated midpoint avoids overflow for opposite extrema. Rounding can
    // collapse nodes when only a handful of representable inputs remain.
    let mut grid = [lower; 9];
    grid[8] = upper;
    for half in [4, 2, 1] {
        for i in (half..8).step_by(2 * half) {
            grid[i] = grid[i - half].midpoint(grid[i + half]);
        }
    }
    let hit = |p: Sample| p.residual.abs() <= tolerance;
    let opposite =
        |a: Sample, b: Sample| a.residual.is_sign_positive() != b.residual.is_sign_positive();
    let mut previous = probe(lower)?;
    let mut crossings = 0;
    let mut bracket = hit(previous).then_some((previous, previous));
    for input in grid.into_iter().skip(1) {
        if input == previous.input {
            continue;
        }
        let next = probe(input)?;
        // A small nonzero residual can sit between two sign changes.
        // Counting only tolerance hits would silently merge those brackets.
        if previous.residual != 0. && next.residual != 0. && opposite(previous, next) {
            crossings += 1;
            if crossings > 1 {
                return Err(Stop::Ambiguous);
            }
        }
        let found = if hit(next) {
            Some((next, next))
        } else if !hit(previous) && opposite(previous, next) {
            Some((previous, next))
        } else {
            None
        };
        if let Some(pair) = found
            && bracket.replace(pair).is_some()
        {
            return Err(Stop::Ambiguous);
        }
        previous = next;
    }
    let bracket = bracket.ok_or(Stop::NoBracket)?;
    let (mut left, mut right) = bracket;
    if hit(left) {
        return Ok((left, bracket));
    }
    for _ in 0..limit {
        let input = left.input.midpoint(right.input);
        if input == left.input || input == right.input {
            return Err(Stop::ResolutionLimit);
        }
        let point = probe(input)?;
        if hit(point) {
            return Ok((point, bracket));
        }
        if opposite(left, point) {
            right = point;
        } else {
            left = point;
        }
    }
    Err(Stop::IterationLimit)
}

#[cfg(test)]
mod tests;
