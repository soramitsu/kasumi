//! Compare the directory steps on complete unsigned and byte inputs.
use super::{super::primary::*, compare, inputs};
use std::cmp::Ordering;

const RUST: Policy = Policy { rust: u8::MAX };

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: u64,
}

// SAFETY: These generated functions are total on their unsigned inputs.
unsafe extern "C" {
    safe fn makoto_6kasumi_7primary_grow(slots: u64, cap: u64) -> u64;
    safe fn makoto_6kasumi_7posting_route(upper: u8, lower: u8) -> u8;
    fn makoto_6kasumi_7primary_admit(
        last: *const Bytes,
        id: *const Bytes,
        count: u64,
        slots: u64,
        cap: u64,
    ) -> u8;
}

fn c_admit(last: &str, id: &str, [count, slots, cap]: [usize; 3]) -> Step {
    let read = |text: &str| Bytes {
        data: text.as_ptr(),
        len: text.len() as u64,
    };
    // SAFETY: Both strings are live for the call. The generated function
    // reads the given lengths synchronously and retains neither descriptor.
    match unsafe {
        makoto_6kasumi_7primary_admit(
            &read(last),
            &read(id),
            count as u64,
            slots as u64,
            cap as u64,
        )
    } {
        0 => Step::Unordered,
        1 => Step::Full,
        2 => Step::Grow,
        3 => Step::Append,
        tag => panic!("unexpected step {tag}"),
    }
}

// The first test that fails decides the outcome. Widen the sums so that
// neither the size check nor the doubling can wrap.
fn expected(last: &str, id: &str, [count, slots, cap]: [usize; 3]) -> Step {
    if count > 0 && last.as_bytes().cmp(id.as_bytes()) != Ordering::Less {
        Step::Unordered
    } else if count as u128 + 1 > cap as u128 {
        Step::Full
    } else if count == slots {
        Step::Grow
    } else {
        Step::Append
    }
}

const EDGES: [usize; 19] = [
    0,
    1,
    2,
    7,
    8,
    15,
    16,
    17,
    31,
    32,
    33,
    63,
    64,
    65,
    1 << 32,
    (1 << 63) - 1,
    1 << 63,
    usize::MAX - 1,
    usize::MAX,
];

#[test]
fn directory_admission_checks_order_then_limit_then_capacity() {
    let prefix = "x".repeat(1024);
    let longer = format!("{prefix}z");
    let ids = [
        "", "\0", "a", "a\0", "a1", "a10", "a2", "e\u{301}", "z", "é", "東京", &prefix, &longer,
    ];
    for last in ids {
        for id in ids {
            for count in EDGES {
                for slots in EDGES {
                    for cap in EDGES {
                        let sizes = [count, slots, cap];
                        let step = expected(last, id, sizes);
                        assert_eq!(c_admit(last, id, sizes), step);
                        let previous = (count > 0).then_some(last);
                        assert_eq!(admit(previous, id, count, slots, cap), step);
                        // Only the vector has a buffer that can be full.
                        let step = if step == Step::Grow {
                            Step::Append
                        } else {
                            step
                        };
                        for policy in [Policy::default(), RUST] {
                            assert_eq!(policy.insert(previous, id, count, cap), step);
                        }
                    }
                }
            }
        }
    }
    let list = ["a", "b", "c"].map(String::from);
    for n in 0..=3 {
        for id in ["", "a", "b", "bb", "c", "d"] {
            for slots in n..=4 {
                for cap in 0..=5 {
                    let last = if n > 0 { &list[n - 1] } else { "" };
                    let step = expected(last, id, [n, slots, cap]);
                    for policy in [Policy::default(), RUST] {
                        assert_eq!(policy.append(&list[..n], id, slots, cap), step);
                    }
                }
            }
        }
    }
}

#[test]
fn directory_growth_saturates_and_always_adds_a_permitted_slot() {
    let sizes = (0..=130).chain(EDGES);
    for slots in sizes.clone() {
        for cap in sizes.clone() {
            let exact = (slots as u128 * 2).max(32).min(cap as u128) as usize;
            assert_eq!(slots.saturating_mul(2).max(32).min(cap), exact);
            assert_eq!(Policy::default().grow(slots, cap), exact);
            assert_eq!(RUST.grow(slots, cap), exact);
            assert_eq!(
                makoto_6kasumi_7primary_grow(slots as u64, cap as u64),
                exact as u64
            );
            assert!(exact <= cap && (slots >= cap || exact > slots));
        }
    }
}

#[test]
fn directory_completion_and_selection_cover_both_flags() {
    let flags = [false, true];
    for a in flags {
        for b in flags {
            let tag = makoto_6kasumi_7posting_route(a.into(), b.into());
            assert_eq!(tag, if a { 1 } else { 2 * u8::from(b) });
            let visit = [Visit::Declined, Visit::Complete, Visit::Partial][usize::from(tag)];
            let universe = [
                Universe::Resident,
                Universe::Restricted,
                Universe::Directory,
            ][usize::from(tag)];
            for policy in [Policy::default(), RUST] {
                assert_eq!(policy.finish(a, b), visit);
                assert_eq!(policy.universe(a, b), universe);
            }
        }
        for n in EDGES {
            for policy in [Policy::default(), RUST] {
                assert_eq!(policy.resident(a, n), a && n > 0);
            }
        }
    }
}

fn measure<T: Copy, U: std::fmt::Debug + PartialEq, const N: usize>(
    name: &str,
    labels: [&'static str; N],
    pool: [T; 8],
    call: impl Fn(Policy, T) -> U,
    export: Option<&dyn Fn(T) -> U>,
) {
    for (label, cases) in inputs(labels, pool) {
        let rust = |&x: &T| call(RUST, x);
        compare(
            &format!("primary_{name}_{label}"),
            &cases,
            32,
            |&x| call(Policy::default(), x),
            rust,
        );
        if let Some(export) = export {
            compare(
                &format!("primary_c_{name}_{label}"),
                &cases,
                32,
                |&x| export(x),
                rust,
            );
        }
    }
}

#[test]
#[ignore = "paired release-mode primary directory decisions"]
fn bench_makoto_primary_decisions() {
    let max = usize::MAX;
    let prefix = "x".repeat(1024);
    let (near, far) = (format!("{prefix}y"), format!("{prefix}z"));
    // Cover every outcome for ordinary, shared and multibyte IDs.
    let ids = [
        ["order-00000001", "order-00000002"],
        ["order-00000001", "order-00000002"],
        ["order-00000001", "order-00000002"],
        ["order-00000002", "order-00000002"],
        ["order-00000002", "order-00000001"],
        [&near, &far],
        [&far, &far],
        ["e\u{301}", "é"],
    ];
    let labels = [
        "append",
        "grow",
        "full",
        "equal",
        "reverse",
        "long",
        "long_equal",
        "utf8",
    ];
    let lists = ids.map(|[last, _]| [last.to_owned()]);
    let sizes = [
        (32, 8),
        (1, 8),
        (32, 1),
        (32, 8),
        (32, 1),
        (32, 8),
        (32, 8),
        (32, 8),
    ];
    let pool: [_; 8] = std::array::from_fn(|i| (&lists[i][..], ids[i][1], sizes[i].0, sizes[i].1));
    measure(
        "append",
        labels,
        pool,
        |policy, (ids, id, slots, cap)| policy.append(ids, id, slots, cap),
        Some(&|(ids, id, slots, cap)| c_admit(&ids[0], id, [1, slots, cap])),
    );
    let pool: [_; 8] = std::array::from_fn(|i| {
        let count = if i == 1 { 0 } else { 1 };
        (
            (count > 0).then_some(ids[i][0]),
            ids[i][1],
            count,
            sizes[i].1,
        )
    });
    measure(
        "insert",
        [
            "next",
            "first",
            "full",
            "equal",
            "reverse",
            "long",
            "long_equal",
            "utf8",
        ],
        pool,
        |policy, (last, id, count, cap)| policy.insert(last, id, count, cap),
        Some(&|(last, id, count, cap)| c_admit(last.unwrap_or_default(), id, [count, max, cap])),
    );
    measure(
        "grow",
        [
            "first", "small", "double", "clamp", "none", "half", "wide", "max",
        ],
        [
            (0, 4096),
            (0, 20),
            (32, 4096),
            (64, 100),
            (0, 0),
            (1 << 62, max),
            (1 << 63, max),
            (max - 1, max),
        ],
        |policy, (slots, cap)| policy.grow(slots, cap),
        Some(&|(slots, cap)| makoto_6kasumi_7primary_grow(slots as u64, cap as u64) as usize),
    );
    let flags = [
        (false, false),
        (false, true),
        (true, false),
        (true, true),
        (false, true),
        (true, true),
        (true, false),
        (false, false),
    ];
    measure(
        "finish",
        ["declined", "partial", "empty", "complete"],
        flags,
        |policy, (available, visited)| policy.finish(available, visited),
        None,
    );
    measure(
        "universe",
        ["resident", "directory", "restricted", "both"],
        flags,
        |policy, (restricted, directory)| policy.universe(restricted, directory),
        None,
    );
    measure(
        "resident",
        ["other", "copied", "empty", "one", "many", "max"],
        [
            (false, 0),
            (false, 64),
            (true, 0),
            (true, 1),
            (true, 64),
            (true, max),
            (false, 1),
            (true, 32),
        ],
        |policy, (shared, ids)| policy.resident(shared, ids),
        None,
    );
}
