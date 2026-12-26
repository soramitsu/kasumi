//! Start from parsed inputs. Neither side calls the decimal recognizer or
//! compares Exact values via Ord, which would select the production backend.
use super::makoto::Kernel;
use super::tests::Random;
use super::*;
use crate::paired_bench::compare;

#[derive(Debug, PartialEq)]
struct Summary {
    min: usize,
    max: usize,
    promoted: bool,
    sum: (BigInt, i64),
    average: (BigInt, i64),
}

fn aggregate<A: Arithmetic>(group: &[Exact]) -> Summary {
    let mut sum = Exact::default();
    let (mut min, mut max) = (0, 0);
    for (i, value) in group.iter().enumerate() {
        sum.add_with::<A>(value);
        if value.compare_with::<A>(&group[min]).is_lt() {
            min = i;
        }
        if value.compare_with::<A>(&group[max]).is_gt() {
            max = i;
        }
    }
    let average = sum
        .average_with::<A>(group.len() as u64, 4)
        .unwrap()
        .into_bigint_and_scale();
    Summary {
        min,
        max,
        average,
        promoted: matches!(sum, Exact::Big(_)),
        sum: match sum {
            Exact::Small { coefficient, scale } => (BigInt::from(coefficient), scale),
            Exact::Big(n) => n.into_bigint_and_scale(),
        },
    }
}

// Isolate the same 64 updates without materializing a decimal or average.
fn sum<A: Arithmetic>(group: &[Exact]) -> (i128, i64) {
    let mut total = Exact::default();
    for value in group {
        total.add_with::<A>(value);
    }
    match total {
        Exact::Small { coefficient, scale } => (coefficient, scale),
        Exact::Big(_) => panic!("fixed and mixed groups must remain in i128"),
    }
}

fn extrema<A: Arithmetic, const MIN: bool, const MAX: bool>(group: &[Exact]) -> (usize, usize) {
    let (mut min, mut max) = (0, 0);
    for (i, value) in group.iter().enumerate() {
        if MIN && value.compare_with::<A>(&group[min]).is_lt() {
            min = i;
        }
        if MAX && value.compare_with::<A>(&group[max]).is_gt() {
            max = i;
        }
    }
    (min, max)
}

fn components(name: &str, cases: &[Vec<Exact>]) {
    compare(
        &format!("exact_{name}_sum"),
        cases,
        32,
        |g| sum::<Kernel<false>>(g),
        |g| sum::<Rust>(g),
    );
    compare(
        &format!("exact_{name}_min"),
        cases,
        32,
        |g| extrema::<Kernel<false>, true, false>(g),
        |g| extrema::<Rust, true, false>(g),
    );
    compare(
        &format!("exact_{name}_max"),
        cases,
        32,
        |g| extrema::<Kernel<false>, false, true>(g),
        |g| extrema::<Rust, false, true>(g),
    );
    compare(
        &format!("exact_{name}_extrema"),
        cases,
        32,
        |g| extrema::<Kernel<false>, true, true>(g),
        |g| extrema::<Rust, true, true>(g),
    );
}

#[test]
#[ignore = "paired release-mode exact arithmetic benchmark"]
fn bench_makoto_exact() {
    benchmark::<false>("exact");
    benchmark::<true>("exact_c");
}

fn benchmark<const C: bool>(prefix: &str) {
    let mut random = Random(0x65da_243c_b428_f391);
    let mut pairs = Vec::new();
    let mut divisions = Vec::new();
    let mut fallback = Vec::new();
    for i in 0..1024 {
        let a = i128::from(random.next() as i64);
        let b = i128::from(random.next() as i64);
        let e = random.below(18) as i64;
        pairs.push(match i % 8 {
            0 => (i128::MAX - i, 1, b, 0), // Alignment fails.
            1 => (a << 64, 0, b << 64, 0), // Sum may overflow.
            2 | 3 => (a, 0, b, e),
            _ => (a, e, b, 0),
        });
        let n = if i % 4 == 0 { a << 32 } else { a };
        divisions.push((n, random.below(10) as i64, 1 + random.below(1000), 4));
        // Nonterminating quotient, guaranteed to exceed i128.
        let coefficient = 3 * a + 1;
        assert!(Rust::average(coefficient, 0, 3, 60).is_none());
        fallback.push(Exact::Small {
            coefficient,
            scale: 0,
        });
    }
    compare(
        &format!("{prefix}_scaled"),
        &pairs,
        32,
        |&(a, e, _, _)| Kernel::<C>::scaled(a, e),
        |&(a, e, _, _)| Rust::scaled(a, e),
    );
    compare(
        &format!("{prefix}_add"),
        &pairs,
        32,
        |&(a, e, b, f)| Kernel::<C>::add(a, e, b, f),
        |&(a, e, b, f)| Rust::add(a, e, b, f),
    );
    compare(
        &format!("{prefix}_compare"),
        &pairs,
        32,
        |&(a, e, b, f)| Kernel::<C>::compare(a, e, b, f),
        |&(a, e, b, f)| Rust::compare(a, e, b, f),
    );
    compare(
        &format!("{prefix}_average"),
        &divisions,
        8,
        |&(n, from, count, scale)| Kernel::<C>::average(n, from, count, scale),
        |&(n, from, count, scale)| Rust::average(n, from, count, scale),
    );
    compare(
        &format!("{prefix}_average_fallback"),
        &fallback,
        1,
        |x| {
            x.average_with::<Kernel<C>>(3, 60)
                .unwrap()
                .into_bigint_and_scale()
        },
        |x| {
            x.average_with::<Rust>(3, 60)
                .unwrap()
                .into_bigint_and_scale()
        },
    );

    // One operation is a 64-row group. For fallback groups the 32nd
    // input is already BigDecimal, so every later addition stays wide.
    let amounts: Vec<Vec<_>> = (0..32)
        .map(|_| {
            (0..64)
                .map(|_| Exact::Small {
                    coefficient: i128::from(random.below(2_000_000)) - 1_000_000,
                    scale: 2,
                })
                .collect()
        })
        .collect();
    let mut mixed = amounts.clone();
    for value in mixed.iter_mut().flatten() {
        if let Exact::Small { scale, .. } = value {
            *scale = random.below(10) as i64 - 2;
        }
    }
    let mut wide = mixed.clone();
    for group in &mut wide {
        group[31] = Exact::Big(BigDecimal::new(BigInt::from(random.next()) << 64, 17));
    }
    for (name, cases, repeats, promoted) in [
        ("group_fixed", amounts, 8, false),
        ("group_mixed", mixed, 8, false),
        ("group_fallback", wide, 2, true),
    ] {
        assert!(
            cases
                .iter()
                .all(|group| aggregate::<Rust>(group).promoted == promoted)
        );
        compare(
            &format!("{prefix}_{name}"),
            &cases,
            repeats,
            |g| aggregate::<Kernel<C>>(g),
            |g| aggregate::<Rust>(g),
        );
        if !C && !promoted {
            components(name, &cases);
        }
    }
}
