use super::interval::{Bounds, residual_representable, two_sum};
use std::cmp::Ordering;

pub(super) struct Term {
    pub(super) k: f64,
    weight: f64,
    pub(super) numerator: Bounds,
    pub(super) square_numerator: Bounds,
}

pub(super) struct Residual {
    initial: Bounds,
    pub(super) terms: Vec<Term>,
}

impl Residual {
    pub(super) fn new(z: &[f64], k: &[f64]) -> Self {
        let mut terms = Vec::with_capacity(z.len());
        let mut sum = 0.0;
        let mut tails = Bounds::point(0.0);
        for (&weight, &k) in z.iter().zip(k) {
            if weight == 0.0 || k == 1.0 {
                continue;
            }
            let (d, difference_tail) = two_sum(k, -1.0);
            let numerator_high = weight * d;
            let product_tail = if residual_representable(numerator_high) {
                Bounds::point(weight.mul_add(d, -numerator_high))
            } else {
                Bounds::point(weight)
                    .multiply(Bounds::point(d))
                    .subtract(Bounds::point(numerator_high))
            };
            let difference_term = Bounds::point(weight).multiply(Bounds::point(difference_tail));
            let (updated_sum, addition_tail) = two_sum(sum, numerator_high);
            sum = updated_sum;
            tails = tails
                .add(product_tail)
                .add(difference_term)
                .add(Bounds::point(addition_tail));

            let difference = Bounds::rounded(d, difference_tail);
            let numerator = Bounds::point(weight).multiply(difference);
            terms.push(Term {
                k,
                weight,
                numerator,
                square_numerator: Bounds::point(weight).multiply(difference.multiply(difference)),
            });
        }

        Self {
            initial: Bounds::point(sum).add(tails),
            terms,
        }
    }

    pub(super) fn dew_sign(&self) -> Option<Ordering> {
        self.at(1.0).sign().or_else(|| self.dew_ratio().0.sign())
    }

    pub(super) fn dew_ratio(&self) -> (Bounds, Bounds) {
        // The common denominator is positive, so its numerator can certify the sign and exact zero.
        let (mut numerator, mut denominator) = (Bounds::point(0.0), Bounds::point(1.0));
        for term in &self.terms {
            let k = Bounds::point(term.k);
            numerator = numerator
                .multiply(k)
                .add(term.numerator.multiply(denominator));
            denominator = denominator.multiply(k);
        }
        (numerator, denominator)
    }

    pub(super) fn at(&self, beta: f64) -> Bounds {
        if beta == 0.0 {
            return self.initial;
        }
        let beta = Bounds::point(beta);
        let one_minus_beta = Bounds::point(1.0).subtract(beta);
        let mut direct = Bounds::point(0.0);
        let mut correction = Bounds::point(0.0);
        for term in &self.terms {
            let denominator = one_minus_beta.add(beta.multiply(Bounds::point(term.k)));
            direct = direct.add(term.numerator.divide_positive(denominator));
            correction = correction.add(term.square_numerator.divide_positive(denominator));
        }
        direct.intersect(self.initial.subtract(beta.multiply(correction)))
    }

    pub(super) fn compensated_dew(&self) -> Bounds {
        // R(1) = Σ(z − z/K). Enclose the division remainder with an FMA and compensate the sum.
        let mut sum = 0.0;
        let mut tails = Bounds::point(0.0);
        for term in &self.terms {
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
}
