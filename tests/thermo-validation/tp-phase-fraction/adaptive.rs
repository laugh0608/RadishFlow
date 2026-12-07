//! 使用两相绝对误差与较小相相对误差的离线停止条件。

use super::{Bounds, Residual, Seed, SolveError, Term, bisect, seed, two_sum};
use std::cmp::Ordering::{self, Equal, Greater, Less};

const ABSOLUTE_TARGET: f64 = 5e-13;
const RELATIVE_TARGET: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PhaseSplit {
    pub vapor: f64,
    pub liquid: f64,
}

#[derive(Clone, Copy)]
enum Fraction {
    Vapor,
    Liquid { initial: Bounds },
}

impl Fraction {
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

    fn estimate(self, z: &[f64], k: &[f64], mut high: f64) -> f64 {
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
    fraction: Fraction,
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

fn compensated_dew(residual: &Residual) -> Bounds {
    // R(1) = Σ(z − z/K)。用 FMA 括住每项除法余数，再补偿相消的求和。
    let mut sum = 0.0;
    let mut tails = Bounds::point(0.0);
    for term in &residual.terms {
        let quotient = term.weight / term.k;
        let remainder = (-quotient).mul_add(term.k, term.weight);
        if !remainder.is_finite() {
            return Bounds::unbounded();
        }
        let quotient_error = Bounds {
            low: remainder.next_down(),
            high: remainder.next_up(),
        }
        .divide_positive(Bounds::point(term.k));
        let (difference, difference_tail) = two_sum(term.weight, -quotient);
        let (updated_sum, addition_tail) = two_sum(sum, difference);
        sum = updated_sum;
        tails = tails
            .add(Bounds::point(difference_tail))
            .add(Bounds::point(addition_tail))
            .subtract(quotient_error);
    }
    Bounds::point(sum).add(tails)
}

pub(crate) fn solve(z: &[f64], k: &[f64]) -> Result<PhaseSplit, SolveError> {
    let mut dew_bounds = None;
    let residual = match seed(z, k, |residual| {
        residual.dew_sign().or_else(|| {
            let bounds = compensated_dew(residual);
            dew_bounds = Some(bounds);
            bounds.sign()
        })
    })? {
        Seed::Endpoint(vapor) => return Ok(Fraction::Vapor.split(vapor)),
        Seed::Interior(residual) => residual,
    };
    let (fraction, high) = match Fraction::Vapor.sign(&residual, 0.5) {
        Some(Equal) => return Ok(Fraction::Vapor.split(0.5)),
        Some(Less) => (Fraction::Vapor, 0.5),
        Some(Greater) => {
            let (numerator, denominator) = residual.dew_ratio();
            let compensated = dew_bounds.unwrap_or_else(|| compensated_dew(&residual));
            let initial = residual
                .at(1.0)
                .intersect(compensated)
                .intersect(numerator.divide_positive(denominator))
                .negate();
            (Fraction::Liquid { initial }, 0.5)
        }
        None => (Fraction::Vapor, 1.0),
    };

    // 牛顿结果只提出括区。两个端点仍须通过残差包络核查。
    let estimate = fraction.estimate(z, k, high);
    if let Some(point) = certify_estimate(fraction, &residual, estimate, high) {
        return Ok(fraction.split(point));
    }

    bisect(
        high,
        |point| fraction.sign(&residual, point),
        accurate_midpoint,
    )
    .map(|point| fraction.split(point))
}
