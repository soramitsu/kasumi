//! Compare both Makoto backends with handwritten Rust in one release executable.
use super::*;

type Case = (Interval, Interval, u32);
const REPEATS: usize = 64;

fn cases() -> Vec<Case> {
    let mut seed = 726_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let ordered = |a: u32, b: u32| Interval {
        lo: a.min(b),
        hi: a.max(b),
    };
    let point = Interval::point;
    let mut cases = vec![
        (point(0), point(u32::MAX), 4096),
        (point(0), point(0), 4097),
        (ordered(0, u32::MAX), point(u32::MAX), u32::MAX),
        (ordered(40000, 50000), point(50000), 0),
        (ordered(40001, 50000), point(50001), 0),
    ];
    while cases.len() < 4096 {
        let (x, y, z, id) = (next(), next(), next(), next());
        let near = x.saturating_add(y % 2048);
        cases.push(match z % 4 {
            0 => (ordered(x, y), ordered(z, id), id),
            1 => (ordered(x, near), ordered(z, near), x),
            2 => (ordered(x, near), point(id), id),
            _ => (point(x), point(y), z),
        });
    }
    cases
}

fn compare(
    name: &str,
    cases: &[Case],
    inline: impl Fn(Interval, Interval, u32) -> u32,
    c: impl Fn(Interval, Interval, u32) -> u32,
    rust: impl Fn(Interval, Interval, u32) -> u32,
) {
    let reference = |&(a, b, id): &Case| rust(a, b, id);
    crate::paired_bench::compare(
        name,
        cases,
        REPEATS,
        |&(a, b, id)| inline(a, b, id),
        reference,
    );
    crate::paired_bench::compare(
        &format!("{name}_c"),
        cases,
        REPEATS,
        |&(a, b, id)| c(a, b, id),
        reference,
    );
}

#[test]
#[ignore = "paired release-mode arithmetic benchmark"]
fn bench_makoto_arithmetic() {
    let inputs = cases();
    // Time each half of Interval::union separately.
    compare(
        "lower",
        &inputs,
        |a, b, _| model::makoto_6kasumi_5model_lower(a.lo, b.lo),
        |a, b, _| kasumi_model_lower(a.lo, b.lo),
        |a, b, _| a.lo.min(b.lo),
    );
    compare(
        "upper",
        &inputs,
        |a, b, _| model::makoto_6kasumi_5model_upper(a.hi, b.hi),
        |a, b, _| kasumi_model_upper(a.hi, b.hi),
        |a, b, _| a.hi.max(b.hi),
    );
    compare(
        "span",
        &inputs,
        |a, _, _| a.span(),
        |a, _, _| kasumi_model_span(a.lo, a.hi),
        |a, _, _| reference::span(a),
    );
    compare(
        "overlap",
        &inputs,
        |a, b, _| u32::from(a.overlaps(b)),
        |a, b, _| kasumi_model_overlap(a.lo, a.hi, b.lo, b.hi),
        |a, b, _| u32::from(reference::overlaps(a, b)),
    );
    compare(
        "distance",
        &inputs,
        |a, _, id| a.distance(id),
        |a, _, id| kasumi_model_distance(id, a.lo, a.hi),
        |a, _, id| reference::distance(a, id),
    );
    compare(
        "outlier",
        &inputs,
        |a, _, id| u32::from(a.outlier(id)),
        |a, _, id| kasumi_model_outlier(id, a.lo, a.hi),
        |a, _, id| u32::from(reference::outlier(a, id)),
    );
    compare(
        "merge_cost",
        &inputs,
        |a, b, _| a.merge_cost(b),
        |a, b, _| kasumi_model_merge_cost(a.lo, a.hi, b.lo, b.hi),
        |a, b, _| reference::span(reference::union(a, b)),
    );
}
