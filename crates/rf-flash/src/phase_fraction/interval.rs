use std::cmp::Ordering::{self, Equal, Greater, Less};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) low: f64,
    pub(super) high: f64,
}

impl Bounds {
    pub(super) fn point(value: f64) -> Self {
        Self {
            low: value,
            high: value,
        }
    }

    pub(super) fn unbounded() -> Self {
        Self {
            low: f64::NEG_INFINITY,
            high: f64::INFINITY,
        }
    }

    pub(super) fn rounded(value: f64, residual: f64) -> Self {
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

    pub(super) fn add(self, other: Self) -> Self {
        let (lo, lo_error) = two_sum(self.low, other.low);
        let (hi, hi_error) = two_sum(self.high, other.high);
        Self {
            low: Self::rounded(lo, lo_error).low,
            high: Self::rounded(hi, hi_error).high,
        }
    }

    pub(super) fn subtract(self, other: Self) -> Self {
        self.add(other.negate())
    }

    pub(super) fn negate(self) -> Self {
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

    pub(super) fn multiply(self, other: Self) -> Self {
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

    pub(super) fn divide_positive(self, other: Self) -> Self {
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

    pub(super) fn intersect(self, other: Self) -> Self {
        let low = self.low.max(other.low);
        let high = self.high.min(other.high);
        if low > high {
            Self::unbounded()
        } else {
            Self { low, high }
        }
    }

    pub(super) fn sign(self) -> Option<Ordering> {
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

pub(super) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let value = a + b;
    let b_approximation = value - a;
    let a_approximation = value - b_approximation;
    let error = (a - a_approximation) + (b - b_approximation);
    (value, error)
}

pub(super) fn residual_representable(value: f64) -> bool {
    // Leave enough exponent range for the low bits of a product near zero.
    const FLOOR: f64 = f64::from_bits(123_u64 << 52);
    value.is_finite() && value.abs() >= FLOOR
}
