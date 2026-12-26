//! Measure the counter updates independently of cursor and tree costs.
use super::{increment, increment_u64, shared_step, tail_step};
use crate::paired_bench::{CountShared, CountTail, Counts, compare};

// SAFETY: The verified C export is total for every unsigned input.
unsafe extern "C" {
    safe fn makoto_6kasumi_9histogram_increment(total: u64) -> u64;
}

#[test]
fn matched_steps_are_exact_for_every_admitted_boundary() {
    for n in (0..=256).chain([1 << 32, (1 << 63) - 1, 1 << 63, u64::MAX - 1]) {
        for selector in [Counts, CountShared, CountTail] {
            for rust in [false, true] {
                selector.with_rust(rust, || {
                    assert_eq!(shared_step()(n as usize), (n + 1) as usize);
                    assert_eq!(tail_step()(n), n + 1);
                });
            }
        }
        assert_eq!(makoto_6kasumi_9histogram_increment(n), n + 1);
    }
}

#[test]
#[ignore = "paired release-mode matched prefix and tail increments"]
fn bench_makoto_matched_steps() {
    let pool = [0, 1, 63, 255, 1 << 32, (1 << 63) - 1, 1 << 63, u64::MAX - 1];
    for (name, index) in [("zero", 0), ("ordinary", 2), ("limit", 7), ("mixed", 8)] {
        let words: Vec<_> = (0usize..4096)
            .map(|i| {
                pool.get(index)
                    .copied()
                    .unwrap_or_else(|| pool[i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61])
            })
            .collect();
        let sizes: Vec<_> = words.iter().map(|&n| n as usize).collect();
        compare(
            &format!("matched_shared_increment_{name}"),
            &sizes,
            32,
            |&n| increment::<false>(n),
            |&n| increment::<true>(n),
        );
        compare(
            &format!("matched_tail_increment_{name}"),
            &words,
            32,
            |&n| increment_u64::<false>(n),
            |&n| increment_u64::<true>(n),
        );
        compare(
            &format!("matched_c_increment_{name}"),
            &words,
            32,
            |&n| makoto_6kasumi_9histogram_increment(n),
            |&n| increment_u64::<true>(n),
        );
    }
}
