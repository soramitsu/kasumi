//! Time the score alone, the equal-score path, and a full sort. Both
//! comparators see the same borrowed strings and shuffled score groups.
use super::parity::{c_compare, c_score};
use super::{compare, rust_compare, rust_score, score};
use crate::paired_bench;
use std::cmp::Ordering;

const ROWS: usize = 128;
type Hit<'a> = (Option<f32>, &'a str);

fn sorted(
    hits: &[Hit<'_>; ROWS],
    order: impl Fn(Option<f32>, &str, Option<f32>, &str) -> Ordering,
) -> [usize; ROWS] {
    let mut indices = std::array::from_fn(|i| i);
    indices.sort_unstable_by(|&a, &b| {
        let (x, left) = hits[a];
        let (y, right) = hits[b];
        order(x, left, y, right)
    });
    indices
}

#[test]
#[ignore = "paired release-mode search ranking benchmark"]
fn bench_makoto_rank() {
    let ids: Vec<_> = (0..1024).map(|i| format!("document-{i:06}")).collect();
    let hit = |i: usize| {
        let n = (i * 977 + 37) % ids.len();
        let value = (!n.is_multiple_of(37)).then_some((n % 19) as f32 * 0.125);
        (value, ids[n].as_str())
    };
    let pairs: Vec<_> = (0..ids.len()).map(|i| (hit(i), hit(i + 1))).collect();
    paired_bench::compare(
        "rank_score",
        &pairs,
        256,
        |&((a, _), (b, _))| score(a, b),
        |&((a, _), (b, _))| rust_score(a, b),
    );
    paired_bench::compare(
        "rank_c_score",
        &pairs,
        256,
        |&((a, _), (b, _))| c_score(a, b),
        |&((a, _), (b, _))| rust_score(a, b),
    );
    paired_bench::compare(
        "rank_id_tie",
        &pairs,
        128,
        |&((a, left), (_, right))| compare(a, left, a, right),
        |&((a, left), (_, right))| rust_compare(a, left, a, right),
    );
    paired_bench::compare(
        "rank_c_id_tie",
        &pairs,
        128,
        |&((a, left), (_, right))| c_compare(a, left, a, right),
        |&((a, left), (_, right))| rust_compare(a, left, a, right),
    );
    let batches: Vec<_> = (0..64)
        .map(|start| std::array::from_fn(|i| hit(start * 17 + i)))
        .collect();
    paired_bench::compare(
        "rank_sort_128",
        &batches,
        8,
        |hits| sorted(hits, compare),
        |hits| sorted(hits, rust_compare),
    );
    paired_bench::compare(
        "rank_c_sort_128",
        &batches,
        8,
        |hits| sorted(hits, c_compare),
        |hits| sorted(hits, rust_compare),
    );
}
