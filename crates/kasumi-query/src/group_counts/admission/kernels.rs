//! Per-posting admission and the capacity calculation on a growth event.
use super::{Action, admit, decode, grow};
use crate::paired_bench::compare;

// Regeneration checks both value-only signatures against the emitted header.
unsafe extern "C" {
    safe fn makoto_6kasumi_9admission_admit(count: u64, used: u64, limit: u64) -> u8;
    safe fn makoto_6kasumi_9admission_grow(slots: u64, limit: u64) -> u64;
}

fn c_admit(n: usize, used: usize, limit: usize) -> Action {
    decode(makoto_6kasumi_9admission_admit(
        n as u64,
        used as u64,
        limit as u64,
    ))
}

fn c_grow(slots: usize, limit: usize) -> usize {
    makoto_6kasumi_9admission_grow(slots as u64, limit as u64) as usize
}

#[test]
fn heap_admission_and_growth_match_at_word_limits() {
    let half = usize::MAX / 2;
    let words = || (0..=256).chain([1 << 32, half, half + 1, usize::MAX - 1, usize::MAX]);
    for limit in words() {
        for used in words() {
            for n in [0, 1, 31, usize::MAX] {
                let expected = admit::<true>(n, used, limit);
                assert_eq!(admit::<false>(n, used, limit), expected);
                assert_eq!(c_admit(n, used, limit), expected);
            }
            let next = grow::<true>(used, limit);
            assert_eq!(grow::<false>(used, limit), next);
            assert_eq!(c_grow(used, limit), next);
            assert!(next <= limit);
            if used < limit {
                assert!(next > used);
            }
        }
    }
}

#[test]
#[ignore = "paired release-mode heap admission and growth decisions"]
fn bench_makoto_admission_kernels() {
    for name in ["zero", "insert", "compare", "mixed"] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let limit = i % 64 + 1;
                let count = i / 64 + 1;
                let shape = if name == "mixed" {
                    ["zero", "insert", "compare", "compare"]
                        [i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62]
                } else {
                    name
                };
                match shape {
                    "zero" => (0, count % (limit + 1), limit),
                    "insert" => (count, count % limit, limit),
                    "compare" => (count, limit, limit),
                    _ => unreachable!(),
                }
            })
            .collect();
        let reference = |&(n, used, limit): &_| admit::<true>(n, used, limit);
        compare(
            &format!("admission_{name}"),
            &cases,
            32,
            |&(n, used, limit)| admit::<false>(n, used, limit),
            reference,
        );
        compare(
            &format!("admission_c_{name}"),
            &cases,
            32,
            |&(n, used, limit)| c_admit(n, used, limit),
            reference,
        );
    }
    for name in ["first", "double", "clip", "wide", "mixed"] {
        let cases: Vec<_> = (0..4096usize)
            .map(|i| {
                let slots = 2usize << (i % 16);
                let shape = if name == "mixed" {
                    ["first", "double", "clip", "wide"][i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 62]
                } else {
                    name
                };
                match shape {
                    "first" => (0, i + 1),
                    "double" => (slots, 2 * slots + i),
                    "clip" => (slots, slots + 1 + i % (slots - 1)),
                    "wide" => ((1 << 63) + i, usize::MAX - i),
                    _ => unreachable!(),
                }
            })
            .collect();
        let reference = |&(slots, limit): &_| grow::<true>(slots, limit);
        compare(
            &format!("admission_grow_{name}"),
            &cases,
            32,
            |&(s, k)| grow::<false>(s, k),
            reference,
        );
        compare(
            &format!("admission_c_grow_{name}"),
            &cases,
            32,
            |&(s, k)| c_grow(s, k),
            reference,
        );
    }
}
