//! Check raw result words, including untouched outputs on overflow, as well
//! as exact representation, promotion and the scale after early division.
use super::makoto::Kernel;
use super::tests::Random;
use super::*;

const UNWRITTEN: (u64, u64) = (0x1234_5678_89ab_cdef, 0xfedc_ba98_7654_3210);

#[track_caller]
fn check_words(status: u32, out: (u64, u64), expected: Option<i128>) {
    let words = expected
        .map(|n| ((n >> 64) as u64, n as u64))
        .unwrap_or(UNWRITTEN);
    assert_eq!((status, out), (u32::from(expected.is_some()), words));
}

fn pair<const C: bool>(a: i128, ae: i64, b: i128, be: i64) {
    let mut out = UNWRITTEN;
    let status = Kernel::<C>::write_scaled(a, ae, &mut out);
    check_words(status, out, Rust::scaled(a, ae));
    out = UNWRITTEN;
    let status = Kernel::<C>::write_add(a, ae, b, be, &mut out);
    check_words(status, out, Rust::add(a, ae, b, be));
    assert_eq!(
        Kernel::<C>::compare(a, ae, b, be),
        Rust::compare(a, ae, b, be),
        "{a}e{ae} vs {b}e{be}"
    );
}

fn average<const C: bool>(n: i128, count: u64, shift: i64) {
    let mut out = (UNWRITTEN.0, UNWRITTEN.1, 1234);
    let status = Kernel::<C>::write_average(n, count, shift, &mut out);
    let expected = if count == 0 {
        None
    } else {
        Rust::average(n, 0, count, shift)
    };
    assert_eq!(
        (status, out.2),
        (
            u32::from(expected.is_some()),
            expected.map_or(1234, |(_, s)| s as u64)
        ),
        "{n} / {count} shifted {shift}"
    );
    check_words(status, (out.0, out.1), expected.map(|(q, _)| q));
}

#[test]
fn power_boundaries_signed_carries_and_shift_limits() {
    check_power_boundaries_signed_carries_and_shift_limits::<false>();
    check_power_boundaries_signed_carries_and_shift_limits::<true>();
}

fn check_power_boundaries_signed_carries_and_shift_limits<const C: bool>() {
    let edges: [i128; 12] = [
        i128::MIN,
        i128::MIN + 1,
        -(1i128 << 64),
        i128::from(i64::MIN),
        -1,
        0,
        1,
        i128::from(i64::MAX),
        i128::from(u64::MAX),
        1 << 64,
        i128::MAX - 1,
        i128::MAX,
    ];
    for a in edges {
        for b in edges {
            pair::<C>(a, 0, b, 0);
            for e in [i64::MIN, -1, 1, 9, 18, 19, 20, 37, 38, 39, i64::MAX] {
                pair::<C>(a, e, b, 0);
                pair::<C>(a, 0, b, e);
            }
        }
        for count in [0, 1, 2, 3, 8, 97, 1 << 63, u64::MAX] {
            for shift in [
                i64::MIN,
                -39,
                -38,
                -19,
                -1,
                0,
                1,
                19,
                38,
                39,
                1000,
                i64::MAX,
            ] {
                average::<C>(a, count, shift);
            }
        }
    }
    for (e, power) in POWERS.iter().copied().enumerate() {
        for limit in [i128::MAX / power, i128::MIN / power] {
            for n in [limit.saturating_sub(1), limit, limit.saturating_add(1)] {
                for b in [-10, -1, 0, 1, 10] {
                    pair::<C>(n, e as i64, b, 0);
                }
            }
        }
        for count in [1, 2, 3, u64::MAX] {
            average::<C>(i128::MIN, count, -(e as i64));
            average::<C>(i128::MAX, count, -(e as i64));
        }
    }
}

#[test]
fn signed_half_even_neighbors_and_early_termination() {
    check_signed_half_even_neighbors_and_early_termination::<false>();
    check_signed_half_even_neighbors_and_early_termination::<true>();
}

fn check_signed_half_even_neighbors_and_early_termination<const C: bool>() {
    // The appended digit just reaches MAX or MIN. A remainder of +7/9
    // or -8/9 then forces promotion solely at the rounding step.
    for n in [i128::MAX / 10 * 9 + 7, i128::MIN / 10 * 9 - 8] {
        assert_eq!(Rust::average(n, 0, 9, 1), None);
        for neighbor in [n - 1, n, n + 1] {
            average::<C>(neighbor, 9, 1);
        }
    }
    for count in [2, 4, 10, 100, 1000, u64::MAX - 1] {
        for q in -20i128..=20 {
            let tie = i128::from(count / 2) * (2 * q + 1);
            for n in [tie - 1, tie, tie + 1] {
                for shift in [-1, 0, 1, 6, 1000] {
                    average::<C>(n, count, shift);
                }
            }
        }
    }
    for (n, from, count, scale) in [
        (1, -17, 8, 1000),
        (-1, 13, 2, 99),
        (1, i64::MAX, 3, i64::MIN),
        (5, i64::MIN, 1, i64::MAX),
        (1, i64::MAX - 3, 2, i64::MAX),
    ] {
        assert_eq!(
            Kernel::<C>::average(n, from, count, scale),
            Rust::average(n, from, count, scale)
        );
    }
}

#[test]
fn fast_scale_table_agrees_at_every_power_and_signed_word_boundary() {
    for e in 0..=20 {
        for n in [
            i128::from(i64::MIN) - 1,
            i128::from(i64::MIN),
            -1,
            0,
            1,
            i128::from(i64::MAX),
            i128::from(i64::MAX) + 1,
        ] {
            let expected = n.checked_mul(10i128.pow(e));
            assert_eq!(Kernel::<false>::scaled(n, i64::from(e)), expected);
            assert_eq!(Kernel::<true>::scaled(n, i64::from(e)), expected);
        }
    }
}

#[test]
fn generated_wide_arithmetic_and_overflow() {
    check_generated_wide_arithmetic_and_overflow::<false>();
    check_generated_wide_arithmetic_and_overflow::<true>();
}

fn check_generated_wide_arithmetic_and_overflow<const C: bool>() {
    let mut random = Random(0x1382_42ba_758c_e1c9);
    let wide = |r: &mut Random| (i128::from(r.next()) << 64) | i128::from(r.next());
    for i in 0..50_000 {
        let a = wide(&mut random);
        let b = wide(&mut random);
        let e = random.below(39) as usize;
        let f = random.below(39) as usize;
        pair::<C>(a, 0, b, 0);
        pair::<C>(a / POWERS[e], e as i64, b / POWERS[f], f as i64);
        let count = if i % 2 == 0 {
            1 + random.below(1000)
        } else {
            random.next().max(1)
        };
        let shift = random.below(65) as i64 - 21;
        average::<C>(a, count, shift);
        average::<C>(b / POWERS[f], count, shift);
    }
}

#[test]
fn promotion_is_permanent_even_when_alignment_precedes_cancellation() {
    check_promotion_is_permanent_even_when_alignment_precedes_cancellation::<false>();
    check_promotion_is_permanent_even_when_alignment_precedes_cancellation::<true>();
}

fn check_promotion_is_permanent_even_when_alignment_precedes_cancellation<const C: bool>() {
    let small = |coefficient, scale| Exact::Small { coefficient, scale };
    let big = Exact::Big(BigDecimal::new(BigInt::from(i128::MAX) * 100, 5));
    for (start, next) in [
        (small(i128::MAX, 0), small(1, 0)),
        (small(i128::MIN, 0), small(-1, 0)),
        (small(i128::MAX / 10 + 1, 0), small(-10, 1)),
        (small(-1, -20), small(1, 19)),
        (small(1234, 2), big.clone()),
    ] {
        let mut actual = start.clone();
        let mut expected = start;
        for input in [&next, &small(-1, 17), &big] {
            assert_eq!(
                actual.compare_with::<Kernel<C>>(input),
                expected.compare_with::<Rust>(input)
            );
            actual.add_with::<Kernel<C>>(input);
            expected.add_with::<Rust>(input);
            assert!(matches!(actual.decimal(), Cow::Borrowed(_)));
            assert_eq!(
                actual.decimal().into_owned().into_bigint_and_scale(),
                expected.decimal().into_owned().into_bigint_and_scale()
            );
        }
    }
    for sum in [small(1, -2), small(i128::MIN, 17), small(i128::MAX, 0), big] {
        for (count, scale) in [(0, 5), (8, 17), (3, 40), (3, 1000), (u64::MAX, 0)] {
            assert_eq!(
                sum.average_with::<Kernel<C>>(count, scale)
                    .map(BigDecimal::into_bigint_and_scale),
                sum.average_with::<Rust>(count, scale)
                    .map(BigDecimal::into_bigint_and_scale)
            );
        }
    }
}
