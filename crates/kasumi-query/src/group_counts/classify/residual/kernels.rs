//! Check the coverage fold and the per-candidate choice separately.
use super::{Selection, histogram, inline, last_with};
use crate::paired_bench::compare;

// SAFETY: Regeneration checks these signatures. Both exports are total on
// integer arguments passed by value.
unsafe extern "C" {
    safe fn makoto_6kasumi_8residual_limit(size: u64, total: u64, values: u64) -> u64;
    safe fn makoto_6kasumi_8residual_prefer(present: u8, index: u64, fallback: u64) -> u64;
}

fn words() -> impl Iterator<Item = usize> {
    (0..=16).chain([
        (1 << 32) - 1,
        1 << 32,
        usize::MAX / 2,
        usize::MAX / 2 + 1,
        usize::MAX - 1,
        usize::MAX,
    ])
}

#[test]
fn residual_checked_add_preserves_carry() {
    for total in words() {
        for count in words() {
            let expected = usize::try_from(total as u128 + count as u128).ok();
            assert_eq!(histogram::checked_add(total, count), expected);
        }
    }
}

fn rust_limit(&(size, total, values): &(u64, u64, u64)) -> u64 {
    if size > 0 && total == size && values > 0 {
        values - 1
    } else {
        values
    }
}

fn rust_prefer(&(present, index, fallback): &(u8, u64, u64)) -> u64 {
    if present != 0 { index } else { fallback }
}

#[test]
fn residual_exports_cover_zero_full_width_and_all_presence_tags() {
    for x in words().map(|n| n as u64) {
        for y in words().map(|n| n as u64) {
            for values in words().map(|n| n as u64) {
                let expected = rust_limit(&(x, y, values));
                assert_eq!(
                    inline::makoto_6kasumi_8residual_limit(x, y, values),
                    expected
                );
                assert_eq!(makoto_6kasumi_8residual_limit(x, y, values), expected);
            }
            for tag in 0..=u8::MAX {
                let expected = rust_prefer(&(tag, x, y));
                assert_eq!(inline::makoto_6kasumi_8residual_prefer(tag, x, y), expected);
                assert_eq!(makoto_6kasumi_8residual_prefer(tag, x, y), expected);
            }
        }
    }
}

fn check_fold<const RUST: bool>(
    size: Option<usize>,
    lengths: &[usize],
    expected: Option<usize>,
    consumed: usize,
) {
    let mut seen = 0;
    let result = last_with::<RUST>(size, lengths.iter().copied().inspect(|_| seen += 1));
    assert_eq!(result, expected, "size={size:?}, lengths={lengths:?}");
    assert_eq!(seen, consumed, "size={size:?}, lengths={lengths:?}");
}

#[test]
fn residual_fold_skips_unknown_or_zero_and_stops_on_first_overflow() {
    let check = |size, lengths: &[usize], expected, consumed| {
        check_fold::<true>(size, lengths, expected, consumed);
        check_fold::<false>(size, lengths, expected, consumed);
    };
    check(None, &[usize::MAX, 1], None, 0);
    check(Some(0), &[usize::MAX, 1], None, 0);
    check(Some(1), &[], None, 0);
    check(Some(usize::MAX), &[usize::MAX - 1, 1], Some(1), 2);
    // A saturated sum would match MAX, and a wrapping sum would match 2.
    check(Some(usize::MAX), &[usize::MAX, 2, 1], None, 2);
    check(Some(2), &[usize::MAX, 2, 1], None, 2);

    let lengths = [2, 5, 3, 8, 13, 21, 1, 34];
    for n in 1..=lengths.len() {
        let rows = &lengths[..n];
        let total = rows.iter().sum::<usize>();
        check(Some(total), rows, Some(n - 1), n);
        check(Some(total - 1), rows, None, n);
        check(Some(total + 1), rows, None, n);
    }
}

#[test]
fn residual_probes_and_resolution_cover_every_admitted_slot() {
    for rust in [false, true] {
        for values in 1..=8 {
            for residual in [None, Some(values - 1)] {
                let probes = residual.unwrap_or(values);
                assert_eq!(Selection(rust).probes(residual, values), probes);
                for hit in (0..probes).map(Some).chain([None]) {
                    assert_eq!(Selection(rust).resolve(hit, residual), hit.or(residual));
                }
            }
        }
    }
}

// The first entries supply fixed cases. The mixed case samples all eight
// entries in a deterministic order outside the timed loop.
fn sweep<T: Copy>(names: &[&str], pool: [T; 8], mut run: impl FnMut(&str, &[T])) {
    for (i, &name) in names.iter().enumerate() {
        // The largest fold fixture occupies 320 KiB. Keep it on the heap
        // like the mixed samples, outside the measured operation.
        let samples = vec![pool[i]; 4096];
        run(name, &samples);
    }
    let mixed: Vec<_> = (0usize..4096)
        .map(|i| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
        .collect();
    run("mixed", &mixed);
}

#[test]
#[ignore = "paired release-mode residual eligibility, probing and hit resolution"]
fn bench_makoto_residual_kernels() {
    sweep(
        &["empty", "ordinary", "limit", "overflow"],
        [
            (0usize, 0usize),
            (41, 73),
            (usize::MAX - 1, 1),
            (usize::MAX, 1),
            (1 << 32, 13),
            (1, usize::MAX),
            (usize::MAX, 0),
            (1 << 63, 1 << 63),
        ],
        |name, cases| {
            compare(
                &format!("residual_add_{name}"),
                cases,
                32,
                |&(a, b)| histogram::checked_add(a, b),
                |&(a, b)| a.checked_add(b),
            );
        },
    );
    sweep(
        &["zero", "equal", "under", "over", "single"],
        [
            (0, 0, 8),
            (128, 128, 8),
            (128, 127, 8),
            (128, 129, 8),
            (128, 128, 1),
            (u64::MAX, u64::MAX, 2),
            (9, 9, 0),
            (32, 32, 4),
        ],
        |name, cases| {
            compare(
                &format!("residual_limit_{name}"),
                cases,
                32,
                |&(s, t, n)| inline::makoto_6kasumi_8residual_limit(s, t, n),
                rust_limit,
            );
            compare(
                &format!("residual_c_limit_{name}"),
                cases,
                32,
                |&(s, t, n)| makoto_6kasumi_8residual_limit(s, t, n),
                rust_limit,
            );
        },
    );
    sweep(
        &["present", "missing"],
        [
            (1, 3, 7),
            (0, 3, 7),
            (0, 0, 1),
            (1, 0, 7),
            (1, 1, 2),
            (0, 4, 5),
            (0, 1, 4),
            (1, 6, 7),
        ],
        |name, cases| {
            compare(
                &format!("residual_prefer_{name}"),
                cases,
                32,
                |&(p, i, f)| inline::makoto_6kasumi_8residual_prefer(p, i, f),
                rust_prefer,
            );
            compare(
                &format!("residual_c_prefer_{name}"),
                cases,
                32,
                |&(p, i, f)| makoto_6kasumi_8residual_prefer(p, i, f),
                rust_prefer,
            );
        },
    );
    sweep(
        &["all", "last"],
        [
            (None, 8),
            (Some(7), 8),
            (Some(0), 1),
            (None, 1),
            (None, 2),
            (Some(3), 4),
            (None, 6),
            (Some(1), 2),
        ],
        |name, cases| {
            compare(
                &format!("residual_probes_{name}"),
                cases,
                32,
                |&(r, n)| Selection(false).probes(r, n),
                |&(r, n)| Selection(true).probes(r, n),
            );
        },
    );
    sweep(
        &["explicit", "residual", "missing"],
        [
            (Some(3), Some(7)),
            (None, Some(7)),
            (None, None),
            (Some(0), None),
            (Some(1), Some(2)),
            (None, Some(0)),
            (Some(7), None),
            (None, None),
        ],
        |name, cases| {
            compare(
                &format!("residual_resolve_{name}"),
                cases,
                32,
                |&(h, r)| Selection(false).resolve(h, r),
                |&(h, r)| Selection(true).resolve(h, r),
            );
        },
    );
    let lengths = [2usize, 5, 3, 8, 13, 21, 1, 34];
    sweep(
        &["unknown", "zero", "complete", "incomplete", "overflow"],
        [
            (None, lengths),
            (Some(0), lengths),
            (Some(87), lengths),
            (Some(88), lengths),
            (Some(7), [usize::MAX, 2, 1, 1, 1, 1, 1, 1]),
            (Some(8), [1; 8]),
            (Some(86), lengths),
            (Some(128), [16; 8]),
        ],
        |name, cases| {
            compare(
                &format!("residual_fold_{name}"),
                cases,
                32,
                |(size, rows)| last_with::<false>(*size, rows.iter().copied()),
                |(size, rows)| last_with::<true>(*size, rows.iter().copied()),
            );
        },
    );
}
