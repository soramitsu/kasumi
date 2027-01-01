//! Check the generated C exports and the inline implementation separately.
//! Each benchmark compares one decision against the original Rust rule.
use super::super::{
    rust_bin_pending, rust_bin_record, rust_bins, rust_count_key, rust_frontier, rust_prefix,
    rust_priority, rust_rankable,
};
use super::{
    Frontier, Prefix, bin_pending, bin_record, bins, count_key, decode_frontier, decode_prefix,
    frontier, prefix, priority, rankable,
};
use crate::paired_bench::compare;

// SAFETY: There are no scalar preconditions. The two functions taking
// output pointers are unsafe and called only with exclusive loans below.
unsafe extern "C" {
    safe fn makoto_6kasumi_4cost_bins(distinct: u64, left: u64, strings: u8, ranked: u8) -> u8;
    safe fn makoto_6kasumi_4cost_record(i: u64, count: u64, ranked: u8) -> u8;
    safe fn makoto_6kasumi_4cost_pending(i: u64, count: u64, ranked: u8) -> u64;
    safe fn makoto_6kasumi_4cost_count_key(count: u64, descending: u8) -> u64;
    fn makoto_6kasumi_4cost_priority(count: u64, i: u8, desc: u8, reverse: u8, tie: *mut u8)
    -> u64;
    safe fn makoto_6kasumi_4cost_frontier(left: u64, posting: u64, cutoff: u64, desc: u8) -> u8;
    safe fn makoto_6kasumi_4cost_rankable(bound: u64, budget: u64, possible: u64, limit: u64)
    -> u8;
    fn makoto_6kasumi_4cost_prefix(
        values: u64,
        limit: u64,
        low: u64,
        high: u64,
        desc: u8,
        probe: *mut u64,
        best: *mut u64,
    ) -> u8;
}

fn c_bins(d: usize, left: usize, strings: bool, ranked: bool) -> bool {
    makoto_6kasumi_4cost_bins(d as u64, left as u64, strings.into(), ranked.into()) == 1
}

fn c_record(i: usize, count: u64, ranked: bool) -> bool {
    makoto_6kasumi_4cost_record(i as u64, count, ranked.into()) == 1
}

fn c_pending(i: usize, count: u64, ranked: bool) -> u64 {
    makoto_6kasumi_4cost_pending(i as u64, count, ranked.into())
}

fn c_key(count: usize, desc: bool) -> usize {
    makoto_6kasumi_4cost_count_key(count as u64, desc.into()) as usize
}

fn c_priority(count: u64, i: u8, desc: bool, reverse: bool) -> (u64, u8) {
    let mut tie = 0;
    // SAFETY: The output is initialized, aligned and exclusively borrowed for this call.
    let key =
        unsafe { makoto_6kasumi_4cost_priority(count, i, desc.into(), reverse.into(), &mut tie) };
    (key, tie)
}

fn c_frontier(left: usize, p: usize, cutoff: usize, desc: bool) -> Frontier {
    decode_frontier(makoto_6kasumi_4cost_frontier(
        left as u64,
        p as u64,
        cutoff as u64,
        desc.into(),
    ))
}

fn c_rankable(bound: usize, budget: usize, possible: usize, limit: usize) -> bool {
    makoto_6kasumi_4cost_rankable(bound as u64, budget as u64, possible as u64, limit as u64) == 1
}

fn c_prefix(values: usize, limit: usize, low: usize, high: usize, desc: bool) -> Prefix {
    let (mut probe, mut best) = (0, 0);
    // SAFETY: Both outputs are initialized, aligned, distinct and uniquely borrowed.
    let code = unsafe {
        makoto_6kasumi_4cost_prefix(
            values as u64,
            limit as u64,
            low as u64,
            high as u64,
            desc.into(),
            &mut probe,
            &mut best,
        )
    };
    decode_prefix(code, probe, best)
}

#[test]
fn prefix_obeys_the_probe_cap_and_only_scans_when_needed() {
    for values in (0..=2080).chain([usize::MAX]) {
        let probe = (values / 32).min(64);
        for limit in [0, 1, probe, probe + 1, usize::MAX] {
            for (low, high) in [(1, 1), (1, 2), (2, usize::MAX)] {
                for desc in [false, true] {
                    let want = rust_prefix(values, limit, low, high, desc);
                    assert_eq!(prefix(values, limit, low, high, desc), want);
                    assert_eq!(c_prefix(values, limit, low, high, desc), want);
                }
            }
        }
    }
}

#[test]
fn bin_thresholds_and_admissions_count_every_record_once() {
    for ranked in [false, true] {
        for i in (0..=66).chain([usize::MAX]) {
            for left in (0..=65).chain([usize::MAX]) {
                for strings in [false, true] {
                    let expected = rust_bins(i, left, strings, ranked);
                    assert_eq!(bins(i, left, strings, ranked), expected);
                    assert_eq!(c_bins(i, left, strings, ranked), expected);
                }
            }
            for n in [0, 1, 2, 3, u64::MAX] {
                let keep = rust_bin_record(i, n, ranked);
                let pending = rust_bin_pending(i, n, ranked);
                assert_eq!(bin_record(i, n, ranked), keep);
                assert_eq!(c_record(i, n, ranked), keep);
                assert_eq!(bin_pending(i, n, ranked), pending);
                assert_eq!(c_pending(i, n, ranked), pending);
                let admitted = n > 0 && !bin_record(i, 1, ranked);
                assert_eq!(pending.checked_add(u64::from(admitted)), Some(n));
                if n >= 2 {
                    assert!(keep);
                }
            }
        }
    }
}

#[test]
fn rank_budget_and_full_heap_respect_equality_and_word_limits() {
    let edges = [0, 1, 2, 3, 7, 8, 63, 64, 65, usize::MAX - 1, usize::MAX];
    for a in edges {
        for b in edges {
            for c in edges {
                for d in edges {
                    let want = rust_rankable(a, b, c, d);
                    assert_eq!(rankable(a, b, c, d), want);
                    assert_eq!(c_rankable(a, b, c, d), want);
                }
                for desc in [false, true] {
                    let want = rust_frontier(a, b, c, desc);
                    assert_eq!(frontier(a, b, c, desc), want);
                    assert_eq!(c_frontier(a, b, c, desc), want);
                }
            }
        }
    }
}

#[test]
fn priority_orders_every_ordinal_and_decodes_the_original_count() {
    for count in [0, 1, 2, u64::MAX / 2, 1 << 63, u64::MAX - 1, u64::MAX] {
        for desc in [true, false] {
            let key = rust_count_key(count as usize, desc);
            assert_eq!(count_key(count as usize, desc), key);
            assert_eq!(c_key(count as usize, desc), key);
            assert_eq!(count_key(key, desc) as u64, count);
            for reverse in [true, false] {
                for i in 0..=u8::MAX {
                    let want = rust_priority(count, i, desc, reverse);
                    assert_eq!(priority(count, i, desc, reverse), want);
                    assert_eq!(c_priority(count, i, desc, reverse), want);
                }
            }
        }
    }
}

// Match the partial selection in collect_mixed. Rotate the cutoff and both
// directions. The first slice need not be sorted, so check its set separately.
struct Page {
    counts: [u64; 64],
    desc: bool,
    reverse: bool,
    limit: usize,
}

fn select(page: &Page, key: impl Fn(u64, u8, bool, bool) -> (u64, u8)) -> [u8; 64] {
    let mut ids = std::array::from_fn(|i| i as u8);
    ids.select_nth_unstable_by_key(page.limit, |&i| {
        key(page.counts[i as usize], i, page.desc, page.reverse)
    });
    ids
}

fn pages(ties: bool) -> Vec<Page> {
    (0..128)
        .map(|i| Page {
            counts: std::array::from_fn(|j| {
                let n = (i * 37 + j * 17 + i / 4) % 64;
                if ties {
                    1 + (n % 3) as u64
                } else {
                    1 + n as u64
                }
            }),
            desc: i & 1 == 0,
            reverse: i & 2 == 0,
            limit: 1 + i % 63,
        })
        .collect()
}

#[test]
fn the_selected_strings_match_a_full_sort_including_cutoff_ties() {
    for page in pages(true).into_iter().chain(pages(false)) {
        let mut expected = std::array::from_fn::<_, 64, _>(|i| i as u8);
        expected.sort_unstable_by(|&a, &b| {
            let counts = page.counts[a as usize].cmp(&page.counts[b as usize]);
            let cmp = if page.desc { counts.reverse() } else { counts };
            cmp.then_with(|| if page.reverse { b.cmp(&a) } else { a.cmp(&b) })
        });
        expected[..page.limit].sort_unstable();
        for mut ids in [
            select(&page, priority),
            select(&page, c_priority),
            select(&page, rust_priority),
        ] {
            ids[..page.limit].sort_unstable();
            assert_eq!(ids[..page.limit], expected[..page.limit]);
        }
    }
}

#[test]
#[ignore = "paired release-mode ordered grouped-count decisions"]
fn bench_makoto_ordered_counts() {
    macro_rules! measure {
        ($name:literal, $sample:expr, ($($arg:ident),+), $inline:ident, $c:ident, $rust:ident) => {{
            let cases: Vec<_> = (0..2048usize).map($sample).collect();
            compare(concat!("cost_", $name), &cases, 64,
                |&($($arg),+)| $inline($($arg),+), |&($($arg),+)| $rust($($arg),+));
            compare(concat!("cost_c_", $name), &cases, 64,
                |&($($arg),+)| $c($($arg),+), |&($($arg),+)| $rust($($arg),+));
        }};
    }
    measure!(
        "bins",
        |i| (1 + i * 17 % 75, i * 29 % 71, i % 11 != 0, i % 2 != 0),
        (d, left, s, r),
        bins,
        c_bins,
        rust_bins
    );
    // Alternate first admissions and repeats. Include the two non-string
    // slots and sampled groups which have no remaining occurrences.
    let slot = |i: usize| {
        if i.is_multiple_of(5) {
            64 + i % 2
        } else {
            i * 17 % 64
        }
    };
    measure!(
        "record",
        |i| (slot(i), 1 + (i % 4) as u64, i % 7 < 4),
        (j, n, r),
        bin_record,
        c_record,
        rust_bin_record
    );
    measure!(
        "pending",
        |i| (slot(i), (i % 7) as u64, i % 9 < 5),
        (j, n, r),
        bin_pending,
        c_pending,
        rust_bin_pending
    );
    measure!(
        "count_key",
        |i| (i.wrapping_mul(0x9e37_79b9_7f4a_7c15), i % 3 != 0),
        (n, d),
        count_key,
        c_key,
        rust_count_key
    );
    measure!(
        "priority",
        |i| (
            (i * 37 % 53) as u64,
            (i * 17 % 64) as u8,
            i % 3 != 0,
            i % 5 < 2
        ),
        (n, j, d, r),
        priority,
        c_priority,
        rust_priority
    );
    measure!(
        "frontier",
        |i| {
            let cutoff = 1 + i % 17;
            let left = if i % 5 == 0 { cutoff } else { cutoff + i % 32 };
            (left, 1 + i * 7 % 23, cutoff, i % 3 != 0)
        },
        (n, p, c, d),
        frontier,
        c_frontier,
        rust_frontier
    );
    measure!(
        "rankable",
        |i| {
            let bound = 1 + i % 256;
            (bound, 128, bound.min(1 + i * 5 % 64), 1 + i * 7 % 32)
        },
        (b, g, p, l),
        rankable,
        c_rankable,
        rust_rankable
    );
    measure!(
        "prefix",
        |i| (3 + i * 79 % 4096, 1 + i * 17 % 72, 2, 2 + i % 4, i % 3 != 0),
        (v, l, low, high, d),
        prefix,
        c_prefix,
        rust_prefix
    );

    for (name, ties) in [("cost_select_unique", false), ("cost_select_ties", true)] {
        compare(
            name,
            &pages(ties),
            4,
            |page| select(page, priority),
            |page| select(page, rust_priority),
        );
    }
}
