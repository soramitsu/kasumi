//! Validate independent raw slot/capacity pairs. Grouping changes the
//! number of calls, but neither side receives prevalidated indices.
use super::{Policy, RUST, inline::slot_makoto_6kasumi_7posting_full::Slot, inputs};
use crate::paired_bench::compare;

#[test]
fn fresh_slot_batches_keep_invalid_pairs_and_order() {
    assert_eq!(Slot::check([]), [false; 0]);
    let max = u64::MAX;
    let mut x = 57u64;
    for _ in 0..1024 {
        let pairs = std::array::from_fn::<_, 17, _>(|i| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            match i {
                0 => (max, 0),
                1 => (max, max),
                2 => (max - 1, max),
                3 => (0, 0),
                4 => (0, 1),
                _ if i % 3 == 0 => (x, x.wrapping_add(1)),
                _ if i % 3 == 1 => (x, x),
                _ => (x, x.rotate_left(13)),
            }
        });
        assert_eq!(
            Slot::check(pairs),
            pairs.map(|(i, end)| u128::from(i) + 1 == u128::from(end))
        );
        for block in pairs.array_windows::<4>() {
            let expected = block.map(|(i, end)| i.checked_add(1) == Some(end));
            assert_eq!(Slot::check(*block), expected);
            assert_eq!(
                Slot::check([block[0], block[1]]),
                [expected[0], expected[1]]
            );
        }
    }
}

// Keep the original forward loop for the two scalar baselines. An array
// map can introduce an out-of-line call and temporary copies in release tests.
#[inline(always)]
fn apply<const N: usize>(pairs: &[(u64, u64); N], check: impl Fn(u64, u64) -> bool) -> [bool; N] {
    let mut results = [false; N];
    let mut i = 0;
    while i < N {
        let (index, end) = pairs[i];
        results[i] = check(index, end);
        i += 1;
    }
    results
}

fn batch<const N: usize>(label: &str, pairs: &[(u64, u64)]) {
    let blocks: &[[(u64, u64); N]] = pairs.as_chunks::<N>().0;
    assert_eq!(blocks.len() * N, pairs.len());
    let old = |block: &[(u64, u64); N]| {
        apply(block, |i, end| {
            Policy::default().full(i as usize, end as usize)
        })
    };
    let new = |block: &[(u64, u64); N]| Slot::check(*block);
    if label == "overflow" {
        // Only this control includes MAX. The original Rust addition
        // assumes a representable successor and cannot serve as its oracle.
        let rust = |block: &[(u64, u64); N]| apply(block, |i, end| i.checked_add(1) == Some(end));
        compare(&format!("fresh_old_{N}_{label}"), blocks, 256, old, rust);
        compare(&format!("fresh_new_{N}_{label}"), blocks, 256, new, rust);
    } else {
        let rust =
            |block: &[(u64, u64); N]| apply(block, |i, end| RUST.full(i as usize, end as usize));
        compare(&format!("fresh_old_{N}_{label}"), blocks, 256, old, rust);
        compare(&format!("fresh_new_{N}_{label}"), blocks, 256, new, rust);
    }
}

#[test]
#[ignore = "paired release-mode raw slot validations"]
fn bench_makoto_fresh_slots() {
    let max = u64::MAX;
    let labels = ["first", "near", "last", "past", "one", "wide"];
    let pool = [
        (0, 128),
        (126, 128),
        (127, 128),
        (128, 128),
        (0, 1),
        (max - 1, max),
        (0, 0),
        (127, 129),
    ];
    let mut extreme = pool;
    extreme[0] = (max, 0);
    extreme[1] = (max, max);
    let overflow = inputs([], extreme).map(|(_, pairs)| ("overflow", pairs));
    for (label, pairs) in inputs(labels, pool).chain(overflow) {
        batch::<8>(label, &pairs);
        batch::<16>(label, &pairs);
        batch::<32>(label, &pairs);
        if label == "mixed" {
            batch::<2>(label, &pairs);
            batch::<4>(label, &pairs);
            batch::<64>(label, &pairs);
        }
    }
}
