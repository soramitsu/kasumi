//! Compare every generated step with the Rust field. The checks after each
//! fit cover the complete state, so a wrong choice cannot stay hidden until
//! a later prediction happens to reach it.
use super::{
    EXCEPTIONS, Interval, LEAVES,
    field::{self, End, INVALID},
    reference::{self, Field, Leaf},
};
use crate::paired_bench::compare;
use std::{collections::BTreeSet, hint::black_box};

const MAX: u32 = u32::MAX;
const ADDED: u32 = 64;
const WIDENED: u32 = 65;
const RECORDED: u32 = 66;

pub(super) struct Random(pub(super) u32);
impl Random {
    pub(super) fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    pub(super) fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
    /// Near a boundary, near `base` or anywhere.
    fn word(&mut self, base: u32) -> u32 {
        match self.below(5) {
            0 => self.below(3),
            1 => MAX - self.below(3),
            2 | 3 => base.wrapping_add(self.below(9)).wrapping_sub(4),
            _ => self.next(),
        }
    }
}

struct Pair {
    makoto: field::State,
    rust: Field,
}

impl Pair {
    fn new() -> Self {
        Self {
            makoto: field::State::new(),
            rust: Field::default(),
        }
    }

    fn build(rows: impl IntoIterator<Item = (u32, u32)>) -> Self {
        let mut pair = Self::new();
        for (x, id) in rows {
            pair.fit(x, id);
        }
        pair
    }

    /// Fit both, then check the complete state and the reported action.
    fn fit(&mut self, x: u32, id: u32) -> u32 {
        let before = self.rust.clone();
        let [position, action, price] = self.makoto.step(x, id);
        self.rust.fit(x, id);
        self.check();
        let at = before.leaves.partition_point(|l| l.values.hi < x);
        assert_eq!(position as usize, at, "position of {x}");
        let rust = &self.rust;
        let expected = if rust.exceptions.len() > before.exceptions.len() {
            (RECORDED, 0)
        } else if before.leaves.get(at).is_some_and(|l| l.values.lo <= x) {
            (WIDENED, 0)
        } else if rust.leaves.len() > before.leaves.len() {
            (ADDED, 0)
        } else {
            // The joined pair is the only place where all 65 leaves and the
            // result differ. Its price is the least of all neighbors.
            let mut all = before.leaves;
            let (values, ids) = (Interval::point(x), Interval::point(id));
            all.insert(at, Leaf { values, ids });
            let costs = all
                .windows(2)
                .map(|p| reference::span(reference::union(p[0].ids, p[1].ids)));
            let cut = all.iter().zip(&rust.leaves).position(|(a, b)| a != b);
            let cut = cut.unwrap_or(LEAVES);
            // Values are disjoint, so a merge always extends its left leaf.
            let least = costs.clone().min().unwrap();
            assert_eq!(costs.clone().position(|cost| cost == least), Some(cut));
            (cut as u32, least)
        };
        assert_eq!((action, price), expected, "action for {x}, {id}");
        action
    }

    fn check(&self) {
        let leaves: Vec<_> = self
            .makoto
            .leaves()
            .into_iter()
            .map(|(values, ids)| Leaf { values, ids })
            .collect();
        assert_eq!(leaves, self.rust.leaves);
        assert_eq!(self.makoto.exceptions(), self.rust.exceptions);
        assert!(self.makoto.spare_leaves_are_neutral());
    }

    fn query(&self, values: Interval) {
        let main = self.makoto.predict(values);
        assert_eq!(main, self.rust.predict(values), "{values:?}");
        self.windows(values, main);
        // The caller may pass any interval. Check the sorting and the
        // removal of repeated IDs apart from the prediction.
        for &(_, id) in &self.rust.exceptions {
            for main in [
                Interval::point(id),
                Interval { lo: id, hi: MAX },
                Interval { lo: 0, hi: id },
            ] {
                self.windows(values, Some(main));
            }
        }
        self.windows(values, None);
    }

    fn windows(&self, values: Interval, main: Option<Interval>) {
        // The buffer may hold anything, and only the IDs found are read.
        let mut buffer = [7; EXCEPTIONS];
        let windows: Vec<_> = self.makoto.windows(values, main, &mut buffer).collect();
        // Without exceptions the binding returns before the call. The
        // generated function must agree and leave the buffer alone too.
        let outer = main.unwrap_or(Interval { lo: 1, hi: 0 });
        let (counts, ids) = self.makoto.raw_windows(values, outer);
        assert_eq!(ids, buffer);
        assert_eq!(
            counts[0] as usize + usize::from(main.is_some()),
            windows.len()
        );
        if self.rust.exceptions.is_empty() {
            assert_eq!((counts, ids), ([0, 0], [7; EXCEPTIONS]));
        }
        assert_eq!(
            windows,
            self.rust.windows(values, main).collect::<Vec<_>>(),
            "{values:?} {main:?}"
        );
        // State the result once more without either algorithm.
        let ids: BTreeSet<_> = self
            .rust
            .exceptions
            .iter()
            .filter(|(x, _)| (values.lo..=values.hi).contains(x))
            .map(|&(_, id)| id)
            .filter(|id| !main.is_some_and(|r| (r.lo..=r.hi).contains(id)))
            .collect();
        let mut expected: Vec<_> = ids.into_iter().map(Interval::point).chain(main).collect();
        expected.sort_by_key(|r| r.lo);
        assert_eq!(windows, expected);
        assert!(windows.len() <= EXCEPTIONS + 1);
        assert!(windows.windows(2).all(|w| w[0].hi < w[1].lo));
    }

    /// Ranges with ends on, inside and next to each leaf and exception.
    fn query_edges(&self, random: &mut Random) {
        let mut edges = vec![0, 1, MAX - 1, MAX];
        for leaf in &self.rust.leaves {
            edges.extend([leaf.values.lo, leaf.values.hi]);
        }
        edges.extend(self.rust.exceptions.iter().map(|&(x, _)| x));
        let near = |random: &mut Random| {
            let edge = edges[random.below(edges.len() as u32) as usize];
            edge.wrapping_add(random.below(3)).wrapping_sub(1)
        };
        for _ in 0..12 {
            let (lo, hi) = (near(random), near(random));
            self.query(Interval { lo, hi });
            self.query(Interval::point(lo));
        }
        self.query(Interval { lo: 0, hi: MAX });
        self.query(Interval { lo: MAX, hi: 0 });
    }
}

fn permutations(n: u32, visit: &mut impl FnMut(&[u32])) {
    fn go(k: usize, order: &mut Vec<u32>, visit: &mut impl FnMut(&[u32])) {
        if k == order.len() {
            visit(order);
        }
        for i in k..order.len() {
            order.swap(k, i);
            go(k + 1, order, visit);
            order.swap(k, i);
        }
    }
    go(0, &mut (0..n).collect(), visit);
}

#[test]
fn every_short_sequence_at_the_word_boundaries_matches() {
    let values = [0, 1, MAX - 1, MAX];
    let ids = [0, 4096, 4097, MAX];
    let pairs: Vec<_> = values
        .into_iter()
        .flat_map(|x| ids.map(|id| (x, id)))
        .collect();
    let mut random = Random(5);
    for &a in &pairs {
        for &b in &pairs {
            for &c in &pairs {
                let pair = Pair::build([a, b, c]);
                for lo in values {
                    for hi in values {
                        pair.query(Interval { lo, hi });
                    }
                }
                let mut pair = pair;
                let d = pairs[random.below(16) as usize];
                pair.fit(d.0, d.1);
            }
        }
    }
    permutations(6, &mut |order| {
        Pair::build(order.iter().map(|&x| (x * 7, x)));
    });
}

#[test]
fn random_sequences_match_after_every_fit() {
    let mut random = Random(0x2545_f491);
    // Small ranges give repeated values, equal costs and nested ID
    // intervals. Larger ones fill all leaves and force a merge per row.
    for value_range in [1, 2, 3, 5, 40, 70, 600, 1 << 20, MAX] {
        for id_range in [1, 3, 50, 5_000, 200_000, MAX] {
            for _ in 0..2 {
                let mut pair = Pair::new();
                for i in 0..400 {
                    let (x, id) = (random.below(value_range), random.below(id_range));
                    pair.fit(x, id);
                    if i % 25 == 0 {
                        pair.query_edges(&mut random);
                    }
                }
            }
        }
    }
    for _ in 0..60 {
        let mut pair = Pair::new();
        let (mut x, mut id) = (random.next(), random.next());
        for i in 0..300 {
            (x, id) = (random.word(x), random.word(id));
            pair.fit(x, id);
            if i % 50 == 0 {
                pair.query_edges(&mut random);
            }
        }
    }
}

#[test]
fn ordered_and_clustered_sequences_match() {
    let n = 4_000;
    let mut random = Random(77);
    let mut shapes: Vec<Vec<(u32, u32)>> = vec![
        (0..n).map(|i| (i, i)).collect(),
        (0..n).map(|i| (n - i, i)).collect(),
        (0..n).map(|i| (i / 40, i)).collect(),
        (0..n).map(|i| (7, i)).collect(),
        (0..n).map(|i| (MAX - i, MAX - i)).collect(),
        // Alternate ends, so that each insertion moves half of the leaves.
        (0..n)
            .map(|i| (if i % 2 == 0 { i } else { MAX - i }, i))
            .collect(),
    ];
    shapes.push(
        (0..n)
            .map(|i| (random.below(32) * 100_000 + random.below(64), i))
            .collect(),
    );
    shapes.push(
        (0..n)
            .map(|i| {
                let id = if i % 8 == 0 { random.next() } else { i };
                (i / 50, id)
            })
            .collect(),
    );
    for rows in shapes {
        let pair = Pair::build(rows);
        pair.query_edges(&mut random);
    }
}

#[test]
fn a_full_field_merges_the_first_cheapest_pair() {
    // Give the 64 leaves widely spaced values and choose their IDs so that
    // few distinct prices occur and most minima are tied.
    let mut random = Random(9_001);
    let mut merged = BTreeSet::new();
    for round in 0..400 {
        let step = [0, 1, 2, 10][round % 4];
        let ids: Vec<u32> = (0..LEAVES as u32)
            .map(|i| match round % 5 {
                0 => i * step,
                1 => random.below(3),
                2 => (i / 7) * 50,
                3 => MAX - i * step,
                _ => random.next(),
            })
            .collect();
        for at in [0, 1, 2, 31, 32, 62, 63, 64, random.below(65)] {
            let mut pair = Pair::build((0..64).map(|i| (i * 10 + 10, ids[i as usize])));
            assert_eq!(pair.rust.leaves.len(), LEAVES);
            let id = match random.below(4) {
                0 => ids[at.min(63) as usize],
                1 => ids[at.saturating_sub(1) as usize],
                2 => random.below(700),
                _ => random.next(),
            };
            let action = pair.fit(at * 10 + 5, id);
            assert!(action < ADDED);
            merged.insert((i64::from(action) - i64::from(at)).clamp(-2, 1));
            assert_eq!(pair.rust.leaves.len(), LEAVES);
        }
    }
    // Merges on both sides, with the left and with the right neighbor.
    assert_eq!(merged, BTreeSet::from([-2, -1, 0, 1]));
    // Equal prices everywhere. The first pair wins whether the new leaf
    // stands in front of it, inside it or behind it.
    for at in 0..=64 {
        let mut pair = Pair::build((0..64).map(|i| (i * 10 + 10, 5)));
        assert_eq!(pair.fit(at * 10 + 5, 5), 0);
    }
}

#[test]
fn exceptions_stop_at_capacity_and_outliers_are_exact() {
    for (lo, hi) in [
        (0, 0),
        (10_000, 10_000),
        (10_000, 11_023),
        (10_000, 11_024),
        (10_000, 11_025),
        (10_000, 14_000),
        (MAX, MAX),
    ] {
        for id in [
            0,
            1,
            4096,
            4097,
            5903,
            5904,
            lo.saturating_sub(4096),
            lo.saturating_sub(4097),
            hi.saturating_add(4095),
            hi.saturating_add(4096),
            hi.saturating_add(4097),
            hi.saturating_add(4100),
            hi.saturating_add(4101),
            hi.saturating_add(4 * (hi - lo)),
            hi.saturating_add(4 * (hi - lo) + 1),
            MAX - 1,
            MAX,
        ] {
            let mut pair = Pair::build([(3, lo), (3, hi)]);
            assert!(pair.rust.exceptions.is_empty());
            let far = pair.fit(3, id) == RECORDED;
            let distance = u64::from(if id < lo {
                lo - id
            } else {
                id.saturating_sub(hi)
            });
            assert_eq!(far, distance > 4096 && distance > 4 * u64::from(hi - lo));
        }
    }
    let mut pair = Pair::build((0..5).map(|i| (i, 100)));
    for i in 0..EXCEPTIONS as u32 {
        // Repeat some pairs and give two values the same ID.
        let (x, id) = [(i % 3, 100_000), (1, 900_000 - i * 5_000)][i as usize % 2];
        assert_eq!(pair.fit(x, id), RECORDED);
        for x in 0..5 {
            pair.query(Interval::point(x));
            pair.query(Interval { lo: x, hi: 4 });
        }
    }
    // The seventeenth outlier widens its leaf.
    assert_eq!(pair.fit(2, 800_000), WIDENED);
    assert_eq!(pair.rust.exceptions.len(), EXCEPTIONS);
    pair.query(Interval { lo: 0, hi: 4 });
}

#[test]
fn sixteen_exceptions_sort_in_every_order() {
    let mut random = Random(31);
    for _ in 0..500 {
        let ids: Vec<u32> = (0..EXCEPTIONS as u32)
            .map(|i| 50_000 + random.below(2 + i % 9) * 10_000)
            .collect();
        let mut pair = Pair::build([(1, 0), (2, 0), (3, 0)]);
        for id in ids {
            assert_eq!(pair.fit(1 + random.below(3), id), RECORDED);
        }
        for (lo, hi) in [(1, 3), (1, 1), (2, 3), (3, 3), (0, 0), (4, 9)] {
            pair.query(Interval { lo, hi });
        }
    }
}

#[test]
fn lengths_out_of_range_change_and_predict_nothing() {
    let mut pair = Pair::build((0..64).map(|i| (i, i)));
    for id in 0..EXCEPTIONS as u32 {
        pair.fit(0, 1_000_000 + id);
    }
    let all = Interval { lo: 0, hi: MAX };
    for (leaves, exceptions) in [(65, 0), (MAX, 16), (64, 17), (0, MAX), (MAX, MAX)] {
        let mut state = pair.makoto.clone();
        state.set_lengths(leaves, exceptions);
        let words = state.words();
        for x in [0, 63, 64, MAX] {
            assert_eq!(state.step(x, 9)[1], INVALID);
        }
        assert_eq!(state.words(), words);
        if leaves > 64 {
            assert_eq!(state.predict(all), None);
        }
        if exceptions > 16 {
            let (counts, _) = state.raw_windows(all, Interval { lo: 1, hi: 0 });
            assert_eq!(counts[0], 17);
        }
    }
}

#[test]
fn domains_and_limits_match_at_the_word_boundaries() {
    let points = [0, 1, 2, 5, 1 << 31, MAX - 1, MAX];
    for a in points {
        for b in points {
            let lowers = [
                (End::Unbounded, Some(0)),
                (End::Included(a), Some(a)),
                (End::Excluded(a), a.checked_add(1)),
            ];
            let uppers = [
                (End::Unbounded, Some(MAX)),
                (End::Included(b), Some(b)),
                (End::Excluded(b), b.checked_sub(1)),
            ];
            for (lower, lo) in lowers {
                for (upper, hi) in uppers {
                    let expected = lo.zip(hi).map(|(lo, hi)| Interval { lo, hi });
                    assert_eq!(field::domain(lower, upper), expected);
                }
            }
            let extent = Interval { lo: a, hi: b };
            for rows in [0, 1, 255, 256, 257, usize::MAX] {
                for cap in [0, 255, 256, 257, usize::MAX - 1, usize::MAX] {
                    let admitted = (reference::MIN_ROWS..=cap).contains(&rows);
                    let expected = if admitted {
                        reference::span(extent) / 2 + 1
                    } else {
                        0
                    };
                    assert_eq!(field::allowance(rows, cap, extent), expected);
                }
            }
            for main in [None, Some(extent)] {
                for limit in points {
                    let width = main.map_or(0, reference::span);
                    let mut next = limit;
                    assert_eq!(field::prefer(main, &mut next), width < limit);
                    assert_eq!(next, width.min(limit));
                }
            }
        }
    }
}

type Shape = (&'static str, Vec<(u32, u32)>);

fn bench_fit(rows: &[Shape]) {
    for (name, rows) in rows {
        // Start empty, so that each batch grows and then compacts the field.
        compare(
            &format!("learned_fit_{name}"),
            std::slice::from_ref(rows),
            (400_000 / rows.len()).max(4),
            |rows| {
                let mut state = field::State::new();
                for &(x, id) in rows {
                    state.fit(x, id);
                }
                black_box(&state).predict(Interval { lo: 0, hi: MAX })
            },
            |rows| {
                let mut field = Field::default();
                for &(x, id) in rows {
                    field.fit(x, id);
                }
                black_box(&field).predict(Interval { lo: 0, hi: MAX })
            },
        );
    }
}

/// Take each window in a numbered loop, as the scan does. How the windows
/// are taken matters: `Iterator::fold` nearly doubles the Rust time for a
/// field without exceptions.
#[inline]
fn walk(windows: impl Iterator<Item = Interval>) -> [u64; 3] {
    let mut sums = [0; 3];
    for (i, window) in windows.enumerate() {
        sums[0] = i as u64 + 1;
        sums[1] += u64::from(window.lo);
        sums[2] += u64::from(window.hi);
    }
    sums
}

#[test]
#[ignore = "paired release-mode fits, predictions and windows of one field"]
fn bench_makoto_learned_steps() {
    let mut random = Random(726);
    let mut shapes = |n: u32| -> Vec<Shape> {
        vec![
            ("sequential", (0..n).map(|i| (i, i)).collect()),
            ("days", (0..n).map(|i| (i / 1_000, i)).collect()),
            ("constant", (0..n).map(|i| (7, i)).collect()),
            ("random", (0..n).map(|i| (random.next(), i)).collect()),
            (
                "clustered",
                (0..n)
                    .map(|i| (random.below(32) * 100_000 + random.below(64), i))
                    .collect(),
            ),
            ("flags", (0..n).map(|i| (random.below(2), i)).collect()),
            ("duplicate", (0..n).map(|i| (random.below(8), i)).collect()),
            (
                "outlier",
                (0..n)
                    .map(|i| {
                        let far = random.below(8) == 0;
                        (i / 500, if far { random.next() } else { i })
                    })
                    .collect(),
            ),
        ]
    };
    bench_fit(&shapes(4_096));
    let large: Vec<_> = shapes(100_000)
        .into_iter()
        .map(|(name, rows)| (["100000", name].join("_").leak() as &str, rows))
        .collect();
    bench_fit(&large);

    for leaves in [1, 2, 3, 8, 20, 64] {
        // Each leaf ends below the next one, so some points miss.
        let pair = Pair::build((0..leaves).map(|i| (i * 10, i * 50)));
        let points: Vec<_> = (0..512)
            .map(|_| Interval::point(random.below(leaves) * 10))
            .collect();
        let ranges: Vec<_> = (0..512)
            .map(|_| {
                let lo = random.below(leaves * 10);
                let hi = lo + random.below(leaves * 5 + 1);
                Interval { lo, hi }
            })
            .collect();
        let misses: Vec<_> = (0..512)
            .map(|_| Interval::point(random.below(leaves) * 10 + 5))
            .collect();
        for (name, cases) in [("point", points), ("range", ranges), ("miss", misses)] {
            compare(
                &format!("learned_predict_{leaves}_{name}"),
                &cases,
                256,
                |&values| pair.makoto.predict(values),
                |&values| pair.rust.predict(values),
            );
        }
    }

    // Matching exceptions in ascending order, shuffled and all repeated.
    let ids = |n: u32, step: u32| (0..n).map(move |i| 100_000 + i * 7 % 16 * step);
    for (name, ids) in [
        ("0", Vec::new()),
        ("1", vec![100_000]),
        ("4", ids(4, 10_000).collect()),
        ("16", (0..16).map(|i| 100_000 + i * 10_000).collect()),
        ("16_shuffled", ids(16, 10_000).collect()),
        ("16_repeated", ids(16, 0).collect()),
    ] {
        let pair = Pair::build(std::iter::once((3, 5)).chain(ids.iter().map(|&id| (3, id))));
        assert_eq!(pair.rust.exceptions.len(), ids.len());
        let values = Interval::point(3);
        let main = pair.rust.predict(values);
        compare(
            &format!("learned_windows_{name}"),
            &[(values, main)],
            65_536,
            |&(values, main)| walk(pair.makoto.windows(values, main, &mut [0; EXCEPTIONS])),
            |&(values, main)| walk(pair.rust.windows(values, main)),
        );
    }
}
