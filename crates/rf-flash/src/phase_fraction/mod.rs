//! Certified Rachford–Rice phase fractions for validated z and fixed positive K.

mod interval;
mod residual;

use interval::Bounds;
use residual::{Residual, Term};
use std::cmp::Ordering::{self, Equal, Greater, Less};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PhaseFractionError {
    Indeterminate,
    BubbleSignUncertain,
    DewSignUncertain,
    RootUncertain,
}

const ABSOLUTE_TARGET: f64 = 5e-13;
const RELATIVE_TARGET: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PhaseSplit {
    pub vapor: f64,
    pub liquid: f64,
}

#[derive(Clone, Copy)]
enum FractionCoordinate {
    Vapor,
    Liquid { initial: Bounds },
}

impl FractionCoordinate {
    fn split(self, fraction: f64) -> PhaseSplit {
        match self {
            Self::Vapor => PhaseSplit {
                vapor: fraction,
                liquid: 1.0 - fraction,
            },
            Self::Liquid { .. } => PhaseSplit {
                vapor: 1.0 - fraction,
                liquid: fraction,
            },
        }
    }

    fn denominator(self, fraction: Bounds, term: &Term) -> Bounds {
        let complement = Bounds::point(1.0).subtract(fraction);
        let k = Bounds::point(term.k);
        match self {
            Self::Vapor => complement.add(fraction.multiply(k)),
            Self::Liquid { .. } => fraction.add(complement.multiply(k)),
        }
    }

    fn sign(self, residual: &Residual, fraction: f64) -> Option<Ordering> {
        let fraction_bounds = Bounds::point(fraction);
        let direct = residual.terms.iter().fold(Bounds::point(0.0), |sum, term| {
            sum.add(
                term.numerator
                    .divide_positive(self.denominator(fraction_bounds, term)),
            )
        });
        match self {
            Self::Vapor => direct.sign().or_else(|| residual.at(fraction).sign()),
            Self::Liquid { initial } => direct.negate().sign().or_else(|| {
                // −R(1−λ) = −R(1) − λ Σ z d² / [K(λ + (1−λ)K)].
                let correction = residual.terms.iter().fold(Bounds::point(0.0), |sum, term| {
                    let denominator =
                        Bounds::point(term.k).multiply(self.denominator(fraction_bounds, term));
                    sum.add(term.square_numerator.divide_positive(denominator))
                });
                initial
                    .subtract(fraction_bounds.multiply(correction))
                    .sign()
            }),
        }
    }

    fn newton_estimate(self, z: &[f64], k: &[f64], mut high: f64) -> f64 {
        let mut low = 0.0_f64;
        let mut point = low.midpoint(high);
        for _ in 0..12 {
            let (residual, derivative_magnitude) = z
                .iter()
                .zip(k)
                .filter(|&(&z, _)| z != 0.0)
                .fold((0.0, 0.0), |(sum, derivative_magnitude), (&z, &k)| {
                    let ratio = match self {
                        Self::Vapor => (k - 1.0) / ((1.0 - point) + point * k),
                        Self::Liquid { .. } => (1.0 - k) / (point + (1.0 - point) * k),
                    };
                    (sum + z * ratio, derivative_magnitude + z * ratio * ratio)
                });
            let next = point + residual / derivative_magnitude;
            let target = ABSOLUTE_TARGET.min(RELATIVE_TARGET * point) * 0.125;
            if next == point || (next - point).abs() <= target {
                return next;
            }
            if residual > 0.0 {
                low = point;
            } else {
                high = point;
            }
            point = if next > low && next < high {
                next
            } else {
                low.midpoint(high)
            };
        }
        point
    }
}

fn accurate_midpoint(low: f64, high: f64) -> Option<f64> {
    let midpoint = low.midpoint(high);
    let radius = (midpoint - low).max(high - midpoint);
    let smaller_phase_lower_bound = low.min(1.0 - high);
    let target = ABSOLUTE_TARGET.min((RELATIVE_TARGET * smaller_phase_lower_bound).next_down());
    (radius <= target).then_some(midpoint)
}

fn certify_estimate(
    fraction: FractionCoordinate,
    residual: &Residual,
    estimate: f64,
    high: f64,
) -> Option<f64> {
    if !(estimate > 0.0 && estimate < high) {
        return None;
    }
    let radius = (ABSOLUTE_TARGET * 0.75).min(RELATIVE_TARGET * 0.5 * estimate.min(1.0 - estimate));
    let lower = estimate - radius;
    let upper = estimate + radius;
    let midpoint = accurate_midpoint(lower, upper)?;
    let lower_sign = fraction.sign(residual, lower)?;
    let upper_sign = fraction.sign(residual, upper)?;
    (lower_sign != Less && upper_sign != Greater).then_some(midpoint)
}

pub(crate) fn solve(z: &[f64], k: &[f64]) -> Result<PhaseSplit, PhaseFractionError> {
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k == 1.0) {
        return Err(PhaseFractionError::Indeterminate);
    }
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k <= 1.0) {
        return Ok(FractionCoordinate::Vapor.split(0.0));
    }
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k >= 1.0) {
        return Ok(FractionCoordinate::Vapor.split(1.0));
    }

    let residual = Residual::new(z, k);
    let bubble = residual
        .at(0.0)
        .sign()
        .ok_or(PhaseFractionError::BubbleSignUncertain)?;
    if matches!(bubble, Less | Equal) {
        return Ok(FractionCoordinate::Vapor.split(0.0));
    }
    let (dew, dew_bounds) = match residual.dew_sign() {
        Some(sign) => (sign, None),
        None => {
            let bounds = residual.compensated_dew();
            (
                bounds.sign().ok_or(PhaseFractionError::DewSignUncertain)?,
                Some(bounds),
            )
        }
    };
    if matches!(dew, Greater | Equal) {
        return Ok(FractionCoordinate::Vapor.split(1.0));
    }

    let (fraction, high) = match FractionCoordinate::Vapor.sign(&residual, 0.5) {
        Some(Equal) => return Ok(FractionCoordinate::Vapor.split(0.5)),
        Some(Less) => (FractionCoordinate::Vapor, 0.5),
        Some(Greater) => {
            let (numerator, denominator) = residual.dew_ratio();
            let compensated = dew_bounds.unwrap_or_else(|| residual.compensated_dew());
            let initial = residual
                .at(1.0)
                .intersect(compensated)
                .intersect(numerator.divide_positive(denominator))
                .negate();
            (FractionCoordinate::Liquid { initial }, 0.5)
        }
        None => (FractionCoordinate::Vapor, 1.0),
    };

    // A Newton estimate only proposes a bracket. Both endpoint signs need certification.
    let estimate = fraction.newton_estimate(z, k, high);
    if let Some(point) = certify_estimate(fraction, &residual, estimate, high) {
        return Ok(fraction.split(point));
    }

    bisect(fraction, &residual, high).map(|point| fraction.split(point))
}

fn bisect(
    fraction: FractionCoordinate,
    residual: &Residual,
    mut high: f64,
) -> Result<f64, PhaseFractionError> {
    let mut low = 0.0_f64;
    loop {
        if let Some(point) = accurate_midpoint(low, high) {
            return Ok(point);
        }
        let middle = low.midpoint(high);
        let before = (low, high);
        match fraction.sign(residual, middle) {
            Some(Equal) => return Ok(middle),
            Some(Greater) => low = middle,
            Some(Less) => high = middle,
            None => {
                // If the midpoint sign is uncertain, only certified quarter points can shrink the bracket.
                for point in [low.midpoint(middle), middle.midpoint(high)] {
                    match fraction.sign(residual, point) {
                        Some(Equal) => return Ok(point),
                        Some(Greater) => low = low.max(point),
                        Some(Less) => high = high.min(point),
                        None => {}
                    }
                }
            }
        }
        if (low, high) == before {
            return Err(PhaseFractionError::RootUncertain);
        }
    }
}
