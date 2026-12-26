//! Exercise the real posting-length walk, including the exact point at which
//! an over-budget prefix decides the result.
use super::{
    FieldIndex, IdSet, Posting, QueryCancellation, QueryMemory, QueryWorkspace, Result, Scalar,
    ScalarType, ordered_within, rust_document_cost, rust_hash_steps, rust_ordered_lower,
    rust_ordered_upper, workspace,
};
use crate::{
    paired_bench::{Counts, compare},
    scalar::exhausted,
    structured::posting_pairs,
};

struct Capacity(u64);

impl QueryWorkspace for Capacity {
    fn ensure_peak(&mut self, bytes: u64) -> Result<()> {
        if bytes > self.0 {
            return Err(exhausted("posting walk refused"));
        }
        Ok(())
    }
}

const VALUES: usize = 64;
const ROWS: usize = 4096;

// The skewed fields differ only in the position of their largest posting.
fn field(large: Option<usize>) -> FieldIndex {
    let mut present = IdSet::new();
    let mut equal_pairs = 0;
    let mut max_posting_len = 0;
    let entries = (0..VALUES)
        .map(|i| {
            let len = match large {
                None => ROWS / VALUES,
                Some(j) if i == j => ROWS - VALUES + 1,
                Some(_) => 1,
            };
            let ids: IdSet = (0..len).map(|k| format!("{i:02}-{k:04}")).collect();
            present.extend(ids.iter().cloned());
            equal_pairs += posting_pairs(len);
            max_posting_len = max_posting_len.max(len);
            (
                Scalar::String(format!("{i:02}").into()),
                Posting::from_set(&ids),
            )
        })
        .collect();
    assert_eq!(present.len(), ROWS);
    FieldIndex {
        kind: ScalarType::String,
        share_strings: false,
        max_posting_len,
        equal_pairs,
        entries,
        present,
    }
}

fn run(timed: bool) {
    let uniform = field(None);
    let first = field(Some(0));
    let last = field(Some(VALUES - 1));
    let iterator = workspace::imbl_iterator_bytes().unwrap();
    let cancel = QueryCancellation::default();
    let lower = rust_ordered_lower(VALUES, 64, ROWS);
    let upper = rust_ordered_upper(VALUES, 64, ROWS);
    let documents = rust_document_cost(64, ROWS);
    let hash = rust_hash_steps(VALUES, 512, ROWS);
    // A singleton costs 7 probes. The large posting costs 64 * 12.
    let exact = VALUES + 63 * 7 + 64 * 12;
    // The uniform walks reach budget exactly at posting 22 (documents)
    // and 32 (hash). Only the *next* posting can justify an early exit.
    for (label, field, n, cutoff, visits, ordered) in [
        ("lower", &uniform, 64, lower - 1, 0, false),
        ("upper", &uniform, 64, upper, 0, true),
        ("documents", &uniform, 64, documents, 23, false),
        ("hash", &uniform, 512, hash, 33, false),
        ("first", &first, 64, 768, 1, false),
        ("last", &last, 64, 768, 64, false),
        ("below", &last, 64, exact - 1, 64, false),
        ("equal", &last, 64, exact, 64, true),
        ("above", &last, 64, exact + 1, 64, true),
    ] {
        let upper = rust_ordered_upper(VALUES, n, ROWS);
        let execute =
            |index: &FieldIndex, token: &QueryCancellation, memory: &mut QueryMemory<Capacity>| {
                ordered_within(index, n, ROWS, upper, cutoff, token, memory)
            };
        for rust in [false, true] {
            Counts.with_rust(rust, || {
                // There is one cancellation check per visited posting. Allow
                // exactly this many and ensure the very next check fails.
                let token = QueryCancellation::after_checks(visits);
                let mut mem = QueryMemory::empty(Capacity(iterator));
                assert_eq!(
                    execute(field, &token, &mut mem).unwrap(),
                    ordered,
                    "{label}"
                );
                assert!(token.check().is_err(), "{label}");
                assert_eq!(mem.live_bytes(), 0);
                assert_eq!(mem.peak_bytes(), if visits == 0 { 0 } else { iterator });
                if visits > 0 {
                    let token = QueryCancellation::after_checks(visits - 1);
                    let mut mem = QueryMemory::empty(Capacity(iterator));
                    let error = mem
                        .scope(|m| execute(field, &token, m).map(|ok| (ok, 0)))
                        .unwrap_err();
                    assert_eq!(error.message, "query work cancelled");
                    assert_eq!(mem.live_bytes(), 0);
                    assert_eq!(mem.peak_bytes(), iterator);

                    let mut denied = QueryMemory::empty(Capacity(iterator - 1));
                    let error = execute(field, &cancel, &mut denied).unwrap_err();
                    assert_eq!(error.message, "posting walk refused");
                    assert_eq!(denied.peak_bytes(), 0);
                    assert_eq!(denied.live_bytes(), 0);
                }
            });
        }
        if timed {
            let measure = |input: &&FieldIndex, rust| {
                let mut mem = QueryMemory::empty(Capacity(iterator));
                Counts.with_rust(rust, || execute(input, &cancel, &mut mem).unwrap())
            };
            compare(
                &format!("cutoff_run_{label}"),
                &[field],
                if visits == 0 { 4096 } else { 128 },
                |case| measure(case, false),
                |case| measure(case, true),
            );
        }
    }
}

#[test]
fn ordered_walk_stops_after_the_first_excess_and_preserves_workspace() {
    run(false);
}

#[test]
#[ignore = "paired release-mode ordered cost walks"]
fn bench_makoto_cutoff_runs() {
    run(true);
}
