use super::{advance, inline, nonempty, partition};
use crate::paired_bench::compare;
use inline::slot_makoto_6kasumi_7ordinal_advance::Slot;

// SAFETY: Regeneration checks the signatures and the exports are total.
unsafe extern "C" {
    safe fn makoto_6kasumi_7ordinal_nonempty(count: u64) -> u8;
    safe fn makoto_6kasumi_7ordinal_advance(used: u64) -> u64;
    safe fn makoto_6kasumi_7ordinal_partition(limit: u64, used: u64) -> u8;
}

fn total_advance(used: u64) -> u64 {
    if used < 64 { used + 1 } else { used }
}

#[test]
fn ordinal_exports_preserve_the_last_slot_and_strict_cutoff() {
    let words = || (0u64..=65).chain([1 << 32, 1 << 63, u64::MAX - 1, u64::MAX]);
    for n in words() {
        let hit = u8::from(n != 0);
        assert_eq!(inline::makoto_6kasumi_7ordinal_nonempty(n), hit);
        assert_eq!(makoto_6kasumi_7ordinal_nonempty(n), hit);
        assert_eq!(nonempty(n, false), n != 0);
        assert_eq!(inline::makoto_6kasumi_7ordinal_advance(n), total_advance(n));
        assert_eq!(makoto_6kasumi_7ordinal_advance(n), total_advance(n));
        assert_eq!(Slot::new(n).map(Slot::index), (n < 64).then_some(n));
        if n < 64 {
            assert_eq!(advance(n as usize, false), n as usize + 1);
        }
        for limit in words() {
            let split = u8::from(limit < n);
            assert_eq!(inline::makoto_6kasumi_7ordinal_partition(limit, n), split);
            assert_eq!(makoto_6kasumi_7ordinal_partition(limit, n), split);
            assert_eq!(partition(limit as usize, n as usize, false), limit < n);
        }
    }
}

fn cases<T: Copy>(pool: [T; 8], index: Option<usize>) -> Vec<T> {
    (0usize..4096)
        .map(|i| pool[index.unwrap_or_else(|| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61)])
        .collect()
}

#[test]
#[ignore = "paired release-mode nonempty tests, ordinal positions and rank cutoffs"]
fn bench_makoto_ordinal_kernels() {
    for (name, index) in [
        ("zero", Some(0)),
        ("one", Some(1)),
        ("max", Some(2)),
        ("mixed", None),
    ] {
        let counts = cases([0, 1, u64::MAX, 0, 1 << 63, 0, 5, 0], index);
        compare(
            &format!("ordinal_nonempty_{name}"),
            &counts,
            32,
            |&n| nonempty(n, false),
            |&n| nonempty(n, true),
        );
        compare(
            &format!("ordinal_c_nonempty_{name}"),
            &counts,
            32,
            |&n| makoto_6kasumi_7ordinal_nonempty(n),
            |&n| u8::from(n > 0),
        );
    }
    for (name, index) in [
        ("first", Some(0)),
        ("last", Some(1)),
        ("full", Some(2)),
        ("mixed", None),
    ] {
        let positions = cases([0, 63, 64, 32, 62, 65, 17, u64::MAX], index);
        compare(
            &format!("ordinal_advance_{name}"),
            &positions,
            32,
            |&n| inline::makoto_6kasumi_7ordinal_advance(n),
            |&n| total_advance(n),
        );
        compare(
            &format!("ordinal_c_advance_{name}"),
            &positions,
            32,
            |&n| makoto_6kasumi_7ordinal_advance(n),
            |&n| total_advance(n),
        );
    }
    // The actual store checks the index before advancing. Compare just
    // that successful step here and time the complete loop separately.
    for (name, index) in [
        ("first", Some(0)),
        ("middle", Some(1)),
        ("last", Some(2)),
        ("mixed", None),
    ] {
        let slots = cases(
            [0, 32, 63, 1, 17, 31, 2, 62].map(|n| Slot::new(n).unwrap()),
            index,
        );
        compare(
            &format!("ordinal_slot_{name}"),
            &slots,
            32,
            |s| s.advance(),
            |s| s.index() + 1,
        );
    }
    for (name, index) in [
        ("empty", Some(0)),
        ("below", Some(1)),
        ("equal", Some(2)),
        ("above", Some(3)),
        ("mixed", None),
    ] {
        let inputs = cases(
            [
                (5, 0),
                (5, 4),
                (5, 5),
                (5, 6),
                (63, 64),
                (0, 1),
                (usize::MAX, 64),
                (1, 32),
            ],
            index,
        );
        compare(
            &format!("ordinal_partition_{name}"),
            &inputs,
            32,
            |&(limit, used)| partition(limit, used, false),
            |&(limit, used)| partition(limit, used, true),
        );
        compare(
            &format!("ordinal_c_partition_{name}"),
            &inputs,
            32,
            |&(limit, used)| makoto_6kasumi_7ordinal_partition(limit as u64, used as u64),
            |&(limit, used)| u8::from(limit < used),
        );
    }
}
