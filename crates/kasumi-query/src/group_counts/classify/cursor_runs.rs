//! Compare complete classifier calls. Check the exact prefix consumed and
//! the first untouched candidate independently of the final counts.
use super::*;
use crate::{
    paired_bench::{Counts, compare},
    scalar::{Scalar, exhausted},
    structured::posting_pairs,
};
use kasumi_types::ScalarType;

struct Limit {
    bytes: u64,
    requested: u64,
}

impl QueryWorkspace for Limit {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        self.requested = bytes;
        if bytes > self.bytes {
            return Err(exhausted("cursor reservation refused"));
        }
        Ok(())
    }
}

// Even IDs belong to the missing posting, odd IDs to null. Candidate
// sets share owners with the postings unless explicitly copied.
fn partition(keys: &[Arc<str>]) -> FieldIndex {
    let missing = keys.iter().step_by(2).cloned().collect();
    let present: IdSet = keys.iter().skip(1).step_by(2).cloned().collect();
    FieldIndex {
        kind: ScalarType::Boolean,
        share_strings: false,
        max_posting_len: present.len(),
        equal_pairs: posting_pairs(present.len()) * 2,
        entries: [
            (Scalar::Missing, Posting::Many(missing)),
            (Scalar::Null, Posting::Many(present.clone())),
        ]
        .into_iter()
        .collect(),
        present,
    }
}

fn run(timed: bool) {
    let keys: Vec<Arc<str>> = (0..2050).map(|i| format!("{i:08}").into()).collect();
    let usual = partition(&keys[..1024]);
    let full = partition(&keys[..2048]);
    let over = partition(&keys);
    let evens = |n| keys.iter().step_by(2).take(n).cloned().collect::<IdSet>();
    let small = evens(63);
    let boundary = evens(64);
    let cluster = evens(128);
    let copied = cluster.iter().map(|id| Arc::from(id.as_ref())).collect();
    let alternating = keys[..128].iter().cloned().collect();
    // The first hit consumes posting index zero. The next candidate at
    // index 32 is the last reachable hit, while 33 must remain untouched.
    let gap = |n| {
        std::iter::once(keys[0].clone())
            .chain(keys.iter().step_by(2).skip(n).take(63).cloned())
            .collect::<IdSet>()
    };
    let hit = gap(32);
    let miss = gap(33);
    let odd = keys.iter().skip(1).step_by(2).take(64).cloned().collect();
    // Two disjoint filters. After the initial uniform run, both tails
    // start in the opposite posting and interleave in document order.
    let filters = |prefix: usize| {
        let mut sets = [IdSet::new(), IdSet::new()];
        for (i, id) in keys[..256].iter().enumerate() {
            let side = if i < prefix * 2 {
                i % 2
            } else {
                usize::from(matches!(i % 4, 0 | 3))
            };
            sets[side].insert(id.clone());
        }
        sets
    };
    let [left, right] = filters(64);
    let [a, b] = filters(0);
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    let memory = |slots: u64| {
        QueryMemory::new(
            Limit {
                bytes: slots * cursor,
                requested: 0,
            },
            cursor,
        )
        .unwrap()
    };
    // Slots include one admitted input iterator, a second for a pair,
    // and one reusable forward cursor. A denied request leaves the peak unchanged.
    for (label, field, first, second, available, requested, consumed) in [
        ("short63", &usual, &small, None, 2, 1, 0),
        ("threshold64", &usual, &boundary, None, 2, 2, 64),
        ("clustered", &usual, &cluster, None, 2, 2, 128),
        ("independent", &usual, &copied, None, 2, 1, 0),
        ("interleaved", &usual, &alternating, None, 2, 2, 1),
        ("lookahead32", &full, &hit, None, 2, 2, 64),
        ("gap33", &full, &miss, None, 2, 2, 1),
        ("dense_limit", &over, &boundary, None, 2, 1, 0),
        ("denied", &usual, &cluster, None, 1, 2, 0),
        ("pair_short", &usual, &small, Some(&odd), 3, 1, 0),
        ("pair_clustered", &usual, &left, Some(&right), 3, 3, 64),
        ("pair_interleaved", &usual, &a, Some(&b), 3, 3, 1),
        ("pair_denied", &usual, &left, Some(&right), 1, 2, 0),
        ("pair_limited", &usual, &left, Some(&right), 2, 3, 0),
    ] {
        let universe = field.present.len() * 2;
        let mut expected = [0; MAX_VALUES];
        for id in first.iter().chain(second.into_iter().flat_map(IdSet::iter)) {
            expected[id.parse::<usize>().unwrap() % 2] += 1;
        }
        let declined = second.is_some() && (requested == 1 || available == 1);
        let postings = [
            (&field.entries[&Scalar::Missing], 0),
            (&field.entries[&Scalar::Null], 1),
        ];
        let execute = |&(ids, other): &(&IdSet, Option<&IdSet>),
                       token: &QueryCancellation,
                       mem: &mut QueryMemory<Limit>| {
            match other {
                Some(rhs) => pair_counts(field, ids, rhs, universe, token, mem),
                None => counts(field, ids, Some(universe), token, mem).map(Some),
            }
        };
        let input = (first, second);
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                let mut mem = memory(available);
                let found = execute(&input, &cancel, &mut mem).unwrap();
                assert_eq!(found, (!declined).then_some(expected), "{label}");
                assert_eq!(mem.workspace().requested, requested * cursor, "{label}");
                assert_eq!(mem.peak_bytes(), available.min(requested) * cursor);
                assert_eq!(mem.live_bytes(), cursor);
                if !declined {
                    for set in [Some(first), second].into_iter().flatten() {
                        let mut it = set.iter().peekable();
                        let mut bins = [0; MAX_VALUES];
                        let mut mem = memory(available - u64::from(second.is_some()));
                        count_prefix(set.len(), &mut it, &postings, &mut bins, &cancel, &mut mem)
                            .unwrap();
                        assert_eq!(bins.iter().sum::<usize>(), consumed, "{label}");
                        assert!(it.eq(set.iter().skip(consumed)), "{label}");
                        assert_eq!(mem.live_bytes(), cursor);
                    }
                    let stopped = QueryCancellation::after_checks(8);
                    let error = execute(&input, &stopped, &mut mem).unwrap_err();
                    assert_eq!(error.message, "query work cancelled");
                    assert_eq!(mem.live_bytes(), cursor);
                }
            });
        }
        if timed {
            let measure = |case: &(&IdSet, Option<&IdSet>), rust| {
                let mut mem = memory(available);
                Counts.with_rust(rust, || execute(case, &cancel, &mut mem).unwrap())
            };
            compare(
                &format!("cursor_run_{label}"),
                &[input],
                if declined { 4096 } else { 16 },
                |case| measure(case, false),
                |case| measure(case, true),
            );
        }
    }
}

#[test]
fn cursor_runs_preserve_counts_tails_and_workspace() {
    run(false);
}

#[test]
#[ignore = "paired release-mode individual and disjoint classifier runs"]
fn bench_makoto_cursor_runs() {
    run(true);
}
