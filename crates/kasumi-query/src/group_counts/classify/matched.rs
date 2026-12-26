//! Change only the counter inside the shared-owner scan.
use super::{
    IdSet, MAX_VALUES, Posting, QueryCancellation, QueryMemory, QueryWorkspace, Result,
    count_prefix, shared_prefix, workspace,
};
use crate::{
    paired_bench::{CountShared, compare},
    scalar::exhausted,
};
use std::sync::Arc;

struct Budget(u64);

impl QueryWorkspace for Budget {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("shared cursor reservation refused"));
        }
        Ok(())
    }
}

#[test]
fn shared_scan_requires_a_shared_first_owner() {
    let group: IdSet = (0..64)
        .map(|i| Arc::<str>::from(format!("{i:08}")))
        .collect();
    let copied = group.iter().map(|id| Arc::from(id.as_ref())).collect();
    let posting = Posting::Many(group);
    for ids in [IdSet::new(), copied] {
        for rust in [false, true] {
            CountShared.with_rust(rust, || {
                let mut candidates = ids.iter().peekable();
                let mut bins = [0; MAX_VALUES];
                let mut memory = QueryMemory::empty(Budget(u64::MAX));
                count_prefix(
                    ids.len(),
                    &mut candidates,
                    &[(&posting, 0)],
                    &mut bins,
                    &QueryCancellation::default(),
                    &mut memory,
                )
                .unwrap();
                assert_eq!(bins, [0; MAX_VALUES]);
                assert!(candidates.eq(ids.iter()));
                assert_eq!(memory.peak_bytes(), 0);
            });
        }
    }
}

fn run(timed: bool) {
    // Start inside the tree. An odd ID first misses by value, while a
    // copied ID still belongs to the group but fails the identity check.
    let keys: Vec<Arc<str>> = (0..2048).map(|i| format!("{i:08}").into()).collect();
    let group: IdSet = keys.iter().step_by(2).cloned().collect();
    let cursor = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    // With 1,024 posted IDs and 64 candidates the next search can examine
    // exactly 32 owners after the first. Index 33 must stay in the tail.
    for (name, n, gap, miss, copy, denied, expected) in [
        ("full", 64, 1, None, None, false, 64),
        ("long", 256, 1, None, None, false, 256),
        ("one", 64, 1, Some(1), None, false, 1),
        ("partial", 64, 1, Some(32), None, false, 32),
        ("copied", 64, 1, None, Some(19), false, 19),
        ("lookahead32", 64, 32, None, None, false, 64),
        ("gap33", 64, 33, None, None, false, 1),
        ("denied", 64, 1, None, None, true, 0),
    ] {
        let ids: IdSet = (0..n)
            .map(|i| {
                let position = if i == 0 { 0 } else { gap + i - 1 };
                let owner = &keys[64 + 2 * position + usize::from(miss == Some(i))];
                if copy == Some(i) {
                    Arc::from(owner.as_ref())
                } else {
                    owner.clone()
                }
            })
            .collect();
        assert_eq!(ids.len(), n);
        let memory = || {
            let limit = if denied { cursor } else { 2 * cursor };
            QueryMemory::new(Budget(limit), cursor).unwrap()
        };
        let start = ids.get_min().unwrap();
        assert!(Arc::ptr_eq(group.get(start).unwrap(), start));
        for rust in [false, true] {
            CountShared.with_rust(rust, || {
                let mut candidates = ids.iter().peekable();
                let mut mem = memory();
                let matched =
                    shared_prefix(&group, start, &mut candidates, n, &cancel, &mut mem).unwrap();
                assert_eq!(matched, expected, "{name}");
                assert!(candidates.eq(ids.iter().skip(expected)), "{name}");
                assert_eq!(mem.live_bytes(), cursor);
                assert_eq!(mem.peak_bytes(), if denied { cursor } else { 2 * cursor });

                // Cancel before a candidate is consumed, including exactly
                // at a miss and on the memory-denied fallback.
                let stop = expected.min(n - 1);
                let token = QueryCancellation::after_checks(stop);
                let mut candidates = ids.iter().peekable();
                let err =
                    shared_prefix(&group, start, &mut candidates, n, &token, &mut mem).unwrap_err();
                assert_eq!(err.message, "query work cancelled");
                assert!(candidates.eq(ids.iter().skip(stop)), "{name}");
                assert_eq!(mem.live_bytes(), cursor);
            });
        }
        if timed {
            let measure = |&(ids, group): &(&IdSet, &IdSet), rust| {
                let mut candidates = ids.iter().peekable();
                let mut mem = memory();
                CountShared.with_rust(rust, || {
                    shared_prefix(group, start, &mut candidates, ids.len(), &cancel, &mut mem)
                        .unwrap()
                })
            };
            compare(
                &format!("matched_shared_scan_{name}"),
                &[(&ids, &group)],
                if expected <= 1 { 512 } else { 64 },
                |case| measure(case, false),
                |case| measure(case, true),
            );
        }
    }
}

#[test]
fn shared_matches_leave_the_first_unverified_owner_and_release_the_cursor() {
    run(false);
}

#[test]
#[ignore = "paired release-mode matched counts in the shared-owner scan"]
fn bench_makoto_matched_shared_scan() {
    run(true);
}
