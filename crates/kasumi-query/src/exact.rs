//! Exact aggregate arithmetic that allocates only for long numbers.
//!
//! Almost every stored number is plain decimal text of at most 18 digits
//! ([`scalar::short_parts`]): a coefficient below 10^18 in magnitude at a
//! scale between -17 and 17. Such a value times 10^17 stays below 10^35, so
//! two of them compare exactly in `i128` once both are aligned to the larger
//! scale. A sum keeps an `i128` coefficient at the largest scale it has seen
//! while every checked step fits: at least 1,700 inputs of 18 digits each,
//! and far more for ordinary amounts. When a step would overflow, or an input
//! is not short, the value moves to `BigDecimal` for good. Every result is the
//! value the `BigDecimal` arithmetic gives, and `numeric_value` normalizes it,
//! so the returned text is the same byte for byte.
use crate::scalar::{self, Scalar, invalid};
use bigdecimal::BigDecimal;
use bigdecimal::num_bigint::BigInt;
use kasumi_types::{Result, ScalarType};
use serde_json::Value;
use std::borrow::Cow;
use std::cmp::Ordering;

#[cfg(all(test, feature = "makoto-exact"))]
mod bench;
#[cfg(feature = "makoto-exact")]
mod makoto;
#[cfg(all(test, feature = "makoto-exact"))]
mod parity;
#[cfg(all(test, feature = "makoto-exact"))]
mod query_bench;
#[cfg(feature = "makoto-exact")]
use makoto::Makoto as Selected;
#[cfg(not(feature = "makoto-exact"))]
type Selected = Rust;

/// An exact decimal, `coefficient × 10^-scale` while that fits.
#[derive(Clone, Debug)]
pub(crate) enum Exact {
    Small { coefficient: i128, scale: i64 },
    Big(BigDecimal),
}

impl Default for Exact {
    fn default() -> Self {
        Self::Small {
            coefficient: 0,
            scale: 0,
        }
    }
}

// Exponents are nonnegative differences from a common scale. A failed
// alignment must fall back even if cancellation would make the sum fit.
trait Arithmetic {
    fn add(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<i128>;
    fn compare(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<Ordering>;
    fn average(coefficient: i128, from: i64, count: u64, scale: i64) -> Option<(i128, i64)>;
}

#[cfg(any(test, not(feature = "makoto-exact")))]
struct Rust;

/// 10^0 through 10^38, every power of ten an `i128` holds.
#[cfg(any(test, not(feature = "makoto-exact")))]
const POWERS: [i128; 39] = {
    let mut powers = [1i128; 39];
    let mut exponent = 1;
    while exponent < powers.len() {
        powers[exponent] = powers[exponent - 1] * 10;
        exponent += 1;
    }
    powers
};

#[cfg(any(test, not(feature = "makoto-exact")))]
impl Rust {
    /// `coefficient × 10^exponent` for a nonnegative exponent, if it fits.
    fn scaled(coefficient: i128, exponent: i64) -> Option<i128> {
        let power = POWERS.get(usize::try_from(exponent).ok()?)?;
        coefficient.checked_mul(*power)
    }
}

#[cfg(any(test, not(feature = "makoto-exact")))]
impl Arithmetic for Rust {
    fn add(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<i128> {
        Self::scaled(a, a_exp)
            .zip(Self::scaled(b, b_exp))
            .and_then(|(left, right)| left.checked_add(right))
    }

    fn compare(a: i128, a_exp: i64, b: i128, b_exp: i64) -> Option<Ordering> {
        if a_exp == 0 && b_exp == 0 {
            return Some(a.cmp(&b));
        }
        Self::scaled(a, a_exp)
            .zip(Self::scaled(b, b_exp))
            .map(|(left, right)| left.cmp(&right))
    }

    fn average(coefficient: i128, from: i64, count: u64, scale: i64) -> Option<(i128, i64)> {
        small_average(coefficient, from, count, scale)
    }
}

impl Exact {
    /// The numeric input of a sum, min, max or avg, or `None` for an absent
    /// or null value. Short numbers are read straight from their text; every
    /// other value takes the general path, with its limits and its errors.
    pub(crate) fn input(value: Option<&Value>, kind: Option<ScalarType>) -> Result<Option<Self>> {
        let text = match (kind, value) {
            (Some(ScalarType::Number) | None, Some(Value::Number(number))) => Some(number.as_str()),
            (Some(ScalarType::Decimal), Some(Value::String(text))) => Some(text.as_str()),
            _ => None,
        };
        if let Some((coefficient, scale)) = text.and_then(scalar::short_parts) {
            return Ok(Some(Self::Small {
                coefficient: coefficient.into(),
                scale,
            }));
        }
        match scalar::scalar(value, kind)? {
            Scalar::Missing | Scalar::Null => Ok(None),
            Scalar::Number(number) => Ok(Some(Self::Big(number))),
            _ => Err(invalid("numeric aggregate encountered a nonnumeric value")),
        }
    }

    /// The same value as a `BigDecimal`, borrowed when it already is one.
    pub(crate) fn decimal(&self) -> Cow<'_, BigDecimal> {
        match self {
            Self::Small { coefficient, scale } => {
                Cow::Owned(BigDecimal::new(BigInt::from(*coefficient), *scale))
            }
            Self::Big(number) => Cow::Borrowed(number),
        }
    }

    /// Add `other` exactly.
    pub(crate) fn add(&mut self, other: &Self) {
        #[cfg(all(test, feature = "makoto-exact"))]
        if crate::paired_bench::Arithmetic.use_rust() {
            return self.add_with::<Rust>(other);
        }
        self.add_with::<Selected>(other)
    }

    fn add_with<A: Arithmetic>(&mut self, other: &Self) {
        if let (
            Self::Small { coefficient, scale },
            Self::Small {
                coefficient: addend,
                scale: addend_scale,
            },
        ) = (&*self, other)
        {
            let target = (*scale).max(*addend_scale);
            let sum = A::add(*coefficient, target - scale, *addend, target - addend_scale);
            if let Some(coefficient) = sum {
                *self = Self::Small {
                    coefficient,
                    scale: target,
                };
                return;
            }
        }
        let mut total = match std::mem::take(self) {
            Self::Small { coefficient, scale } => BigDecimal::new(BigInt::from(coefficient), scale),
            Self::Big(total) => total,
        };
        match other {
            Self::Small { .. } => total += other.decimal().into_owned(),
            Self::Big(addend) => total += addend,
        }
        *self = Self::Big(total);
    }

    /// The sum `self` of `count` inputs divided by `count`, rounded half-even
    /// at `scale` places: the value `exact_average` returns, or `None` when
    /// there were no inputs. Integer long division in `i128` while it fits,
    /// stopping early once the quotient is exact; `exact_average` otherwise.
    pub(crate) fn average(&self, count: u64, scale: i64) -> Option<BigDecimal> {
        #[cfg(all(test, feature = "makoto-exact"))]
        if crate::paired_bench::Arithmetic.use_rust() {
            return self.average_with::<Rust>(count, scale);
        }
        self.average_with::<Selected>(count, scale)
    }

    fn average_with<A: Arithmetic>(&self, count: u64, scale: i64) -> Option<BigDecimal> {
        if count == 0 {
            return None;
        }
        if let Self::Small {
            coefficient,
            scale: from,
        } = *self
            && let Some((quotient, places)) = A::average(coefficient, from, count, scale)
        {
            return Some(BigDecimal::new(BigInt::from(quotient), places));
        }
        Some(crate::exact_average(&self.decimal(), count, scale))
    }
}

impl Exact {
    /// Heap bytes the average of this sum at `scale` places retains at most.
    /// Its coefficient has no more bits than the sum's widened to `scale`
    /// places (under 3.33 bits a place) and a carry; the 64-bit limbs get two
    /// more for the vector's growth. Never below a decimal key's allowance.
    pub(crate) fn average_bytes(&self, scale: i64) -> u64 {
        let (bits, from) = match self {
            Self::Small { coefficient, scale } => (
                u64::from(i128::BITS - coefficient.unsigned_abs().leading_zeros()),
                *scale,
            ),
            Self::Big(number) => {
                let (coefficient, scale) = number.as_bigint_and_scale();
                (coefficient.bits(), scale)
            }
        };
        let places = u64::try_from(scale.saturating_sub(from)).unwrap_or(0);
        let bits = bits
            .saturating_add(places.saturating_mul(333).div_ceil(100))
            .saturating_add(1);
        bits.div_ceil(64)
            .saturating_add(2)
            .saturating_mul(8)
            .max(scalar::PROVISIONAL_DECIMAL_KEY_BYTES)
    }
}

/// `coefficient × 10^-from / count` rounded half-even at `scale` places,
/// unless an intermediate value leaves `i128`. Rust's integer division
/// truncates toward zero and the remainder takes the dividend's sign, as
/// `BigInt` division does in `exact_average`, so ties round identically.
#[cfg(any(test, not(feature = "makoto-exact")))]
fn small_average(coefficient: i128, from: i64, count: u64, scale: i64) -> Option<(i128, i64)> {
    let count = i128::from(count);
    let shift = scale.checked_sub(from)?;
    let (quotient, remainder, divisor) = if shift <= 0 {
        // Fewer places than the sum has: the divisor absorbs the difference.
        // At most 17 places, so count × 10^17 < 2^64 × 10^17 fits.
        let divisor = Rust::scaled(count, shift.checked_neg()?)?;
        (coefficient / divisor, coefficient % divisor, divisor)
    } else {
        // One more place per step. |remainder| < count, so ten times it fits,
        // and a quotient that keeps growing leaves i128 within 39 steps.
        let mut quotient = coefficient / count;
        let mut remainder = coefficient % count;
        let mut places = 0;
        while places < shift {
            if remainder == 0 {
                return Some((quotient, from + places));
            }
            let widened = remainder * 10;
            quotient = quotient.checked_mul(10)?.checked_add(widened / count)?;
            remainder = widened % count;
            places += 1;
        }
        (quotient, remainder, count)
    };
    // |remainder| < divisor < 2^127, so doubling it fits a u128.
    let doubled = remainder.unsigned_abs() * 2;
    let divisor = divisor.unsigned_abs();
    let quotient = if doubled > divisor || (doubled == divisor && quotient % 2 != 0) {
        quotient.checked_add(coefficient.signum())?
    } else {
        quotient
    };
    Some((quotient, scale))
}

impl Exact {
    // Keep the small-coefficient comparison in the caller so a minimum or
    // maximum can use just the ordering bit it needs with either backend.
    #[inline(always)]
    fn compare_with<A: Arithmetic>(&self, other: &Self) -> Ordering {
        if let (
            Self::Small { coefficient, scale },
            Self::Small {
                coefficient: right,
                scale: right_scale,
            },
        ) = (self, other)
        {
            let target = (*scale).max(*right_scale);
            if let Some(order) =
                A::compare(*coefficient, target - scale, *right, target - right_scale)
            {
                return order;
            }
        }
        self.decimal().cmp(&other.decimal())
    }
}
impl Ord for Exact {
    fn cmp(&self, other: &Self) -> Ordering {
        #[cfg(all(test, feature = "makoto-exact"))]
        if crate::paired_bench::Arithmetic.use_rust() {
            return self.compare_with::<Rust>(other);
        }
        self.compare_with::<Selected>(other)
    }
}
impl PartialOrd for Exact {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Exact {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Exact {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::numeric_value;
    use std::str::FromStr;

    /// Deterministic xorshift values.
    pub(super) struct Random(pub(super) u64);
    impl Random {
        pub(super) fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub(super) fn below(&mut self, bound: u64) -> u64 {
            self.next() % bound
        }
    }

    /// Number text of every shape the parser meets: short decimals at every
    /// scale and sign, zeros, trailing zeros, and long or exponent forms
    /// that take the general parser.
    fn number_text(random: &mut Random) -> String {
        let longest = if random.below(8) == 0 { 30 } else { 18 };
        let digits = 1 + random.below(longest) as usize;
        let fraction = random.below(digits as u64) as usize;
        // A digit, nonzero when it leads: JSON allows no leading zero,
        // except a whole part that is just 0.
        fn digit(random: &mut Random, leading: bool) -> char {
            let lowest = u8::from(leading);
            char::from(b'0' + lowest + random.below(10 - u64::from(lowest)) as u8)
        }
        let mut text: String = if random.below(5) == 0 {
            "0".into()
        } else {
            (0..digits - fraction)
                .map(|place| digit(random, place == 0))
                .collect()
        };
        if fraction > 0 {
            text.push('.');
            for _ in 0..fraction {
                text.push(digit(random, false));
            }
        }
        match random.below(6) {
            // Trailing zeros, which normalization strips.
            0 if !text.contains('.') && text != "0" => text.push_str("0000"),
            1 => text = "0".into(),
            _ => {}
        }
        if random.below(9) == 0 {
            text.push_str(&format!("e{}", random.below(40) as i64 - 20));
        }
        if random.below(2) == 0 {
            text.insert(0, '-');
        }
        text
    }

    fn json_number(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn reference(value: &Value, kind: Option<ScalarType>) -> Result<Option<BigDecimal>> {
        match scalar::scalar(Some(value), kind)? {
            Scalar::Missing | Scalar::Null => Ok(None),
            Scalar::Number(number) => Ok(Some(number)),
            _ => Err(invalid("numeric aggregate encountered a nonnumeric value")),
        }
    }

    fn input(value: &Value, kind: Option<ScalarType>) -> Exact {
        Exact::input(Some(value), kind).unwrap().unwrap()
    }

    #[test]
    fn inputs_read_the_same_values_and_errors_as_the_general_path() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let mut small = 0;
        for _ in 0..20_000 {
            let text = number_text(&mut random);
            for (value, kind) in [
                (json_number(&text), Some(ScalarType::Number)),
                (json_number(&text), None),
                (Value::String(text.clone()), Some(ScalarType::Decimal)),
            ] {
                let expected = reference(&value, kind);
                let actual = Exact::input(Some(&value), kind);
                match (&expected, &actual) {
                    (Ok(Some(expected)), Ok(Some(actual))) => {
                        small += usize::from(matches!(actual, Exact::Small { .. }));
                        assert_eq!(&*actual.decimal(), expected, "{text}");
                        assert_eq!(
                            numeric_value(&actual.decimal(), kind).unwrap(),
                            numeric_value(expected, kind).unwrap(),
                            "{text}"
                        );
                    }
                    (Err(expected), Err(actual)) => {
                        assert_eq!(
                            (expected.code, &expected.message),
                            (actual.code, &actual.message),
                            "{text}"
                        );
                    }
                    other => panic!("{text}: {other:?}"),
                }
            }
        }
        assert!(small > 30_000, "{small} short inputs");
        let wrong = [
            (Value::String("1".into()), Some(ScalarType::Number)),
            (Value::String("1".into()), None),
            (json_number("1"), Some(ScalarType::Decimal)),
            (Value::Bool(true), None),
            (Value::Bool(true), Some(ScalarType::Number)),
            (serde_json::json!([1]), None),
            (serde_json::json!({"a": 1}), Some(ScalarType::Decimal)),
            (
                Value::String(format!("1e{}", 2000)),
                Some(ScalarType::Decimal),
            ),
            (Value::String("9".repeat(101)), Some(ScalarType::Decimal)),
        ];
        for (value, kind) in wrong {
            let expected = reference(&value, kind).unwrap_err();
            let actual = Exact::input(Some(&value), kind).unwrap_err();
            assert_eq!(
                (expected.code, expected.message),
                (actual.code, actual.message)
            );
        }
        assert!(Exact::input(None, None).unwrap().is_none());
        assert!(Exact::input(Some(&Value::Null), None).unwrap().is_none());
    }

    #[test]
    fn sums_equal_bigdecimal_sums_and_move_to_bigdecimal_only_on_overflow() {
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        for round in 0..400 {
            let mut exact = Exact::default();
            let mut expected = BigDecimal::from(0);
            for _ in 0..1 + random.below(300) {
                let value = json_number(&number_text(&mut random));
                let addend = input(&value, None);
                exact.add(&addend);
                expected += &*addend.decimal();
                assert_eq!(&*exact.decimal(), &expected, "round {round}");
            }
            assert_eq!(
                numeric_value(&exact.decimal(), None).unwrap(),
                numeric_value(&expected, None).unwrap()
            );
            assert_eq!(
                numeric_value(&exact.decimal(), Some(ScalarType::Decimal)).unwrap(),
                numeric_value(&expected, Some(ScalarType::Decimal)).unwrap()
            );
        }
        // The first sum that leaves i128: 10^-17 aligns every later input to
        // 17 places, and 1,702 inputs of eighteen nines then exceed 2^127.
        let nines = input(&json_number("999999999999999999"), None);
        let mut exact = input(&json_number("0.00000000000000001"), None);
        let mut expected = BigDecimal::from_str("0.00000000000000001").unwrap();
        for added in 1..=1702 {
            exact.add(&nines);
            expected += &*nines.decimal();
            assert_eq!(
                matches!(exact, Exact::Small { .. }),
                added < 1702,
                "after {added} additions"
            );
        }
        assert_eq!(&*exact.decimal(), &expected);
        // A long input moves the sum to BigDecimal, which then stays exact.
        exact = Exact::default();
        exact.add(&input(&json_number("1.5"), None));
        exact.add(&input(&json_number(&format!("1{}", "0".repeat(40))), None));
        exact.add(&input(&json_number("-2.25"), None));
        assert!(matches!(exact, Exact::Big(_)));
        assert_eq!(
            numeric_value(&exact.decimal(), None).unwrap(),
            json_number(&format!("{}.25", "9".repeat(40)))
        );
        // Zero and negative zero are one value, written 0.
        exact = Exact::default();
        exact.add(&input(&json_number("-0.000"), None));
        exact.add(&input(&json_number("5000"), None));
        exact.add(&input(&json_number("-5000"), None));
        assert_eq!(
            numeric_value(&exact.decimal(), None).unwrap(),
            json_number("0")
        );
    }

    #[test]
    fn comparisons_equal_bigdecimal_comparisons() {
        let mut random = Random(0x5851_f42d_4c95_7f2d);
        let mut values: Vec<Exact> = (0..600)
            .map(|_| input(&json_number(&number_text(&mut random)), None))
            .collect();
        // Sums with wide coefficients compare too, aligned or as BigDecimal.
        for index in 0..100 {
            let mut sum = values[index].clone();
            for _ in 0..random.below(2000) {
                sum.add(&values[index + 100]);
            }
            values.push(sum);
        }
        for left in &values {
            for right in &values {
                assert_eq!(
                    left.cmp(right),
                    left.decimal().cmp(&right.decimal()),
                    "{left:?} {right:?}"
                );
            }
        }
    }

    #[test]
    fn averages_equal_exact_average_at_every_scale_and_tie() {
        let mut random = Random(0x1405_7b7e_f767_814f);
        let check = |sum: &Exact, count: u64, scale: i64| {
            let expected = crate::exact_average(&sum.decimal(), count, scale);
            let actual = sum.average(count, scale).unwrap();
            assert_eq!(actual, expected, "{sum:?} / {count} at {scale}");
            assert_eq!(
                numeric_value(&actual, None).unwrap(),
                numeric_value(&expected, None).unwrap()
            );
        };
        for _ in 0..20_000 {
            let mut sum = Exact::default();
            let inputs = 1 + random.below(40);
            for _ in 0..inputs {
                sum.add(&input(&json_number(&number_text(&mut random)), None));
            }
            let count = match random.below(4) {
                0 => inputs,
                1 => 1 + random.below(10),
                2 => 1 + random.below(1 << 40),
                _ => random.next().max(1),
            };
            let scale = match random.below(6) {
                0 => 1000,
                1 => random.below(60) as i64,
                _ => random.below(12) as i64,
            };
            check(&sum, count, scale);
        }
        // Half-way cases round to the even neighbour, also below zero.
        for (sum, count, scale) in [
            ("5", 2, 0),
            ("7", 2, 0),
            ("-5", 2, 0),
            ("-7", 2, 0),
            ("0.01", 2, 2),
            ("0.03", 2, 2),
            ("-0.03", 2, 2),
            ("1", 3, 4),
            ("1", 3, 1000),
            ("2.5", 1, 0),
            ("-2.5", 1, 0),
            ("100000000000000000", 7, 0),
            ("999999999999999999", u64::MAX, 17),
            ("-999999999999999999", u64::MAX, 40),
            ("0.00000000000000001", 2, 0),
            ("0.00000000000000015", 1, 16),
            ("0.00000000000000025", 1, 16),
        ] {
            check(&input(&json_number(sum), None), count, scale);
        }
        assert!(Exact::default().average(0, 2).is_none());
    }
}
