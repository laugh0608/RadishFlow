//! 固定 K 的离线 TP 相分率候选。输入沿用公开闪蒸入口验证后的 z 和正 K。

use std::cmp::Ordering::{self, Equal, Greater, Less};

#[path = "adaptive.rs"]
pub(crate) mod adaptive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SolveError {
    Indeterminate,
    BubbleSign,
    DewSign,
    InteriorSign,
}

#[derive(Clone, Copy)]
struct Bounds {
    low: f64,
    high: f64,
}

impl Bounds {
    fn point(value: f64) -> Self {
        Self {
            low: value,
            high: value,
        }
    }

    fn unbounded() -> Self {
        Self {
            low: f64::NEG_INFINITY,
            high: f64::INFINITY,
        }
    }

    fn rounded(value: f64, residual: f64) -> Self {
        if !value.is_finite() || !residual.is_finite() {
            return Self::unbounded();
        }
        Self {
            low: if residual < 0.0 {
                value.next_down()
            } else {
                value
            },
            high: if residual > 0.0 {
                value.next_up()
            } else {
                value
            },
        }
    }

    fn add(self, other: Self) -> Self {
        let (lo, lo_error) = two_sum(self.low, other.low);
        let (hi, hi_error) = two_sum(self.high, other.high);
        Self {
            low: Self::rounded(lo, lo_error).low,
            high: Self::rounded(hi, hi_error).high,
        }
    }

    fn subtract(self, other: Self) -> Self {
        self.add(other.negate())
    }

    fn negate(self) -> Self {
        Self {
            low: -self.high,
            high: -self.low,
        }
    }

    fn combine(self, other: Self, operation: impl Fn(f64, f64) -> Self) -> Self {
        let corners = [
            operation(self.low, other.low),
            operation(self.low, other.high),
            operation(self.high, other.low),
            operation(self.high, other.high),
        ];
        Self {
            low: corners.iter().map(|x| x.low).fold(f64::INFINITY, f64::min),
            high: corners
                .iter()
                .map(|x| x.high)
                .fold(f64::NEG_INFINITY, f64::max),
        }
    }

    fn multiply(self, other: Self) -> Self {
        self.combine(other, |a, b| {
            let rounded = a * b;
            if residual_representable(rounded)
                || (a == 0.0 && b.is_finite())
                || (b == 0.0 && a.is_finite())
            {
                Self::rounded(rounded, a.mul_add(b, -rounded))
            } else if rounded.is_finite() {
                Self {
                    low: rounded.next_down(),
                    high: rounded.next_up(),
                }
            } else {
                Self::unbounded()
            }
        })
    }

    fn divide_positive(self, other: Self) -> Self {
        if other.low <= 0.0 || !other.high.is_finite() {
            return Self::unbounded();
        }
        self.combine(other, |num, den| {
            let rounded = num / den;
            if rounded.is_finite() && (num == 0.0 || residual_representable(num)) {
                Self::rounded(rounded, (-rounded).mul_add(den, num))
            } else if rounded.is_finite() {
                Self {
                    low: rounded.next_down(),
                    high: rounded.next_up(),
                }
            } else {
                Self::unbounded()
            }
        })
    }

    fn intersect(self, other: Self) -> Self {
        let low = self.low.max(other.low);
        let high = self.high.min(other.high);
        if low > high {
            Self::unbounded()
        } else {
            Self { low, high }
        }
    }

    fn sign(self) -> Option<Ordering> {
        if self.low > 0.0 {
            Some(Greater)
        } else if self.high < 0.0 {
            Some(Less)
        } else if self.low == 0.0 && self.high == 0.0 {
            Some(Equal)
        } else {
            None
        }
    }
}

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let value = a + b;
    let b_approximation = value - a;
    let a_approximation = value - b_approximation;
    let error = (a - a_approximation) + (b - b_approximation);
    (value, error)
}

fn residual_representable(value: f64) -> bool {
    // 以 2^-900 为下限，为乘法残差的有效位保留充足的指数空间。
    const FLOOR: f64 = f64::from_bits(123_u64 << 52);
    value.is_finite() && value.abs() >= FLOOR
}

struct Term {
    k: f64,
    weight: f64,
    numerator: Bounds,
    square_numerator: Bounds,
}

struct Residual {
    initial: Bounds,
    terms: Vec<Term>,
}

impl Residual {
    fn new(z: &[f64], k: &[f64]) -> Self {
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

    fn dew_sign(&self) -> Option<Ordering> {
        self.at(1.0).sign().or_else(|| self.dew_ratio().0.sign())
    }

    fn dew_ratio(&self) -> (Bounds, Bounds) {
        // R(1) 的分母乘积恒正。通分后用分子区间判定符号或精确零。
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

    fn at(&self, beta: f64) -> Bounds {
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
}

enum Seed {
    Endpoint(f64),
    Interior(Residual),
}

fn seed(
    z: &[f64],
    k: &[f64],
    dew_sign: impl FnOnce(&Residual) -> Option<Ordering>,
) -> Result<Seed, SolveError> {
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k == 1.0) {
        return Err(SolveError::Indeterminate);
    }
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k <= 1.0) {
        return Ok(Seed::Endpoint(0.0));
    }
    if z.iter().zip(k).all(|(&z, &k)| z == 0.0 || k >= 1.0) {
        return Ok(Seed::Endpoint(1.0));
    }
    let residual = Residual::new(z, k);
    let bubble = residual.at(0.0).sign().ok_or(SolveError::BubbleSign)?;
    if matches!(bubble, Less | Equal) {
        return Ok(Seed::Endpoint(0.0));
    }
    let dew = dew_sign(&residual).ok_or(SolveError::DewSign)?;
    if matches!(dew, Greater | Equal) {
        return Ok(Seed::Endpoint(1.0));
    }
    Ok(Seed::Interior(residual))
}

pub(crate) fn solve(z: &[f64], k: &[f64]) -> Result<f64, SolveError> {
    const WIDTH_TARGET: f64 = 1e-12;
    let residual = match seed(z, k, Residual::dew_sign)? {
        Seed::Endpoint(vapor) => return Ok(vapor),
        Seed::Interior(residual) => residual,
    };
    bisect(
        1.0,
        |point| residual.at(point).sign(),
        |low, high| (high - low <= WIDTH_TARGET).then(|| low.midpoint(high)),
    )
}

fn bisect(
    mut high: f64,
    sign: impl Fn(f64) -> Option<Ordering>,
    stop: impl Fn(f64, f64) -> Option<f64>,
) -> Result<f64, SolveError> {
    let mut low = 0.0_f64;
    loop {
        if let Some(point) = stop(low, high) {
            return Ok(point);
        }
        let middle = low.midpoint(high);
        let before = (low, high);
        match sign(middle) {
            Some(Equal) => return Ok(middle),
            Some(Greater) => low = middle,
            Some(Less) => high = middle,
            None => {
                // 中点符号未决时，只由四分点的已证符号更新括区。
                for point in [low.midpoint(middle), middle.midpoint(high)] {
                    match sign(point) {
                        Some(Equal) => return Ok(point),
                        Some(Greater) => low = low.max(point),
                        Some(Less) => high = high.min(point),
                        None => {}
                    }
                }
            }
        }
        if (low, high) == before {
            return Err(SolveError::InteriorSign);
        }
    }
}
