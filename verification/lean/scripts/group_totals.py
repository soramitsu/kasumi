#!/usr/bin/env python3
"""Bind mixed posting bins and checked count updates to the grouped run collector."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_arithmetic(runs):
    # group_histogram checks the increment and checked merge projections,
    # including the debug carry check and the Makoto source definitions.
    bridge = read(QUERY + "src/group_counts/histogram.rs")
    exactly(body(bridge, "fn bin_increment(total: u64, rust: bool) -> u64"), """
        if rust { increment_u64::<true>(total) } else { increment_u64::<false>(total) }
    """)
    exactly(body(bridge, "fn checked_add_u64(total: u64, count: u64, _rust: bool) -> Option<u64>"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::checked_makoto_6kasumi_9histogram_merge(total, count);
        }
        total.checked_add(count)
    """)
    exactly(body(runs, "fn add_count(values: &mut [Accumulator], n: u64, rust: bool) -> Result<()>"), """
        for value in values {
            let Accumulator::Count(count) = value else {
                unreachable!("filter runs require document counts");
            };
            *count = histogram::checked_add_u64(*count, n, rust)
                .ok_or_else(|| exhausted("count overflow"))?;
        }
        Ok(())
    """)


def check_credits(runs):
    costs = read(QUERY + "makoto/cost/src/cost.mkt")
    exactly(body(costs, "pub fn record(ordinal: u64, count: u64, ranked: u8) -> u8"), """
        if (ranked == 1 && ordinal < 64) || count > 1 { 1 } else { 0 }
    """)
    exactly(body(costs, "pub fn pending(ordinal: u64, count: u64, ranked: u8) -> u64"), """
        if ranked == 1 && ordinal < 64 { return count; }
        if count > 0 { count - 1 } else { 0 }
    """)
    inline = read(QUERY + "makoto/cost/inline.rs")
    exactly(body(inline, "fn makoto_6kasumi_4cost_record(v0: u64, v1: u64, v2: u8) -> u8"), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool;
        let mut v6: bool; let mut v7: bool; let mut v8: u8;
        v3 = v2 == 1u8;
        if v3 { v5 = v0 < 64u64; v4 = v5; } else { v4 = false; }
        if v4 { v6 = true; } else { v7 = v1 > 1u64; v6 = v7; }
        if v6 { v8 = 1u8; } else { v8 = 0u8; }
        return v8;
    """)
    exactly(body(inline, "fn makoto_6kasumi_4cost_pending(v0: u64, v1: u64, v2: u8) -> u64"), """
        let mut v3: bool; let mut v4: bool; let mut v5: bool;
        let mut v6: bool; let mut v7: u64;
        v3 = v2 == 1u8;
        if v3 { v5 = v0 < 64u64; v4 = v5; } else { v4 = false; }
        if v4 { return v1; }
        v6 = v1 > 0u64;
        if v6 { v7 = (v1).wrapping_sub(1u64); } else { v7 = 0u64; }
        return v7;
    """)
    binding = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(binding, "fn bin_record(i: usize, count: u64, ranked: bool) -> bool"),
            "inline::makoto_6kasumi_4cost_record(i as u64, count, ranked.into()) == 1")
    exactly(body(binding, "fn bin_pending(i: usize, count: u64, ranked: bool) -> u64"),
            "inline::makoto_6kasumi_4cost_pending(i as u64, count, ranked.into())")
    exactly(body(runs, "fn rust_bin_record(i: usize, count: u64, ranked: bool) -> bool"),
            "(ranked && i < MAX_STRINGS) || count > 1")
    exactly(body(runs, "fn rust_bin_pending(i: usize, count: u64, ranked: bool) -> u64"), """
        if ranked && i < MAX_STRINGS { count } else { count.saturating_sub(1) }
    """)


def check_bins(runs):
    at(runs, "const MAX_STRINGS: usize = 64;")
    at(runs, "counts: [u64; MAX_STRINGS + 2],")
    exactly(body(runs, "fn new(field: &'a FieldIndex) -> Self"), """
        let mut bins = Self {
            names: [""; MAX_STRINGS], len: 0, counts: [0; MAX_STRINGS + 2],
            #[cfg(all(test, feature = "makoto-counts"))]
            rust_bin: {
                use crate::paired_bench::{CountBin, Counts, reference};
                matches!(reference(), Some(Counts | CountBin))
            },
        };
        for key in field.entries.keys() {
            if let Scalar::String(s) = key {
                bins.names[bins.len] = s;
                bins.len += 1;
            }
        }
        bins
    """)
    exactly(body(runs, "fn find(&self, text: &str) -> Option<usize>"),
            "self.names[..self.len].binary_search(&text).ok()")
    exactly(body(runs, "fn ordinal(&self, raw: Option<&Value>) -> Option<usize>"), """
        match raw {
            Some(Value::String(s)) => self.find(s),
            None => Some(MAX_STRINGS),
            Some(Value::Null) => Some(MAX_STRINGS + 1),
            _ => None,
        }
    """)
    exactly(body(runs, "fn record(&mut self, raw: Option<&Value>, defer_strings: bool) -> bool"), """
        let Some(i) = self.ordinal(raw) else { return false; };
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust = self.rust_bin;
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust = !cfg!(feature = "makoto-counts");
        self.counts[i] = histogram::bin_increment(self.counts[i], rust);
        super::bin_record(i, self.counts[i], defer_strings)
    """)


def check_mixed(runs):
    # group_sample checks the sample and remaining length, and group_schedule
    # checks that the admitted run goes through this same add_count loop.
    at(body(runs, "fn collect_runs<"), """
        let remaining = matched - sampled.len();
        let rank = CountRank::from_order(order, field.entries.len().min(remaining), matched, limits);
        if StringBins::worthwhile(field, remaining, rank.is_some()) {
            return collect_mixed(
                source, field, path, candidates, sampled, groups, rank, descending, aggregates,
                limits, admission, cancellation, memory,
            );
        }
    """)
    exactly(body(runs, "fn collect_mixed<"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        super::makoto::ordered_pages::entered_bins(rank.is_some());
        #[cfg(all(test, feature = "makoto-counts"))]
        let rust_mixed = {
            use crate::paired_bench::{CountMixed, Counts, reference};
            matches!(reference(), Some(Counts | CountMixed))
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let rust_mixed = !cfg!(feature = "makoto-counts");
        let mut bins = StringBins::new(field);
        let mut seen = sampled.into_iter().peekable();
        candidates.visit(|id| -> ReadResult<(), S::Failure> {
            cancellation.check()?;
            if seen.next_if_eq(&id).is_some() { return Ok(()); }
            let value = document_source::with_live(source, id, None, cancellation, |document| {
                let raw = allocation::pointer(&document.body, path);
                if bins.record(raw, rank.is_some()) { Ok(None) }
                else { scalar(raw, Some(field.kind)).map(Some) }
            })?;
            if let Some(value) = value {
                let key = vec![Directed { value, descending }];
                if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                    add_count(values, 1, rust_mixed)?;
                }
            }
            Ok(())
        })?;
        for (key, values) in &mut groups {
            cancellation.check()?;
            let i = match &key[0].value {
                Scalar::String(s) => bins.find(s),
                Scalar::Missing => Some(MAX_STRINGS),
                Scalar::Null => Some(MAX_STRINGS + 1),
                _ => None,
            };
            if let Some(i) = i {
                let count = std::mem::take(&mut bins.counts[i]);
                add_count(values, super::bin_pending(i, count, rank.is_some()), rust_mixed,)?;
            }
        }
        if let Some(rank) = rank {
            let mut ordinals = [0u8; MAX_STRINGS];
            for &i in ordinal::winners(&bins.counts[..bins.len], rank, &mut ordinals) {
                cancellation.check()?;
                let i = usize::from(i);
                let key = vec![Directed {
                    value: Scalar::String(bins.names[i].into()), descending,
                }];
                if let Some(values) = admission.admit(&mut groups, key, aggregates, limits, memory)? {
                    add_count(values, bins.counts[i], rust_mixed)?;
                }
            }
        }
        Ok(groups)
    """)


def generate():
    runs = read(QUERY + "src/group_counts/runs.rs")
    check_arithmetic(runs)
    check_credits(runs)
    check_bins(runs)
    check_mixed(runs)
    return """-- Checked against the mixed string bins, run admission and alias updates.
import Kasumi.GroupSample
import Kasumi.GroupHistogram

namespace Kasumi.GroupTotals.Source
open GroupHistogram.Source (checkedMerge fastIncrement)

-- The ordered dictionary supplies slots 0..63. Missing and null have
-- distinct slots 64 and 65. None means the value bypasses the bins.
abbrev Slot := Fin 66
abbrev Bins := Slot → Nat

def defer (ranked : Bool) (i : Slot) (n : Nat) : Bool :=
  (ranked && i.val < 64) || n > 1

def pending (ranked : Bool) (i : Slot) (n : Nat) : Nat :=
  if ranked && i.val < 64 then n else if n > 0 then n - 1 else 0

def record (ranked : Bool) (bins : Bins) : Option Slot → Bins × Bool
  | none => (bins, false)
  | some i =>
    let n := fastIncrement (bins i)
    (fun j => if j = i then n else bins j, defer ranked i n)

-- For each known slot, count the direct admissions requested by the
-- record decision. Unknown values have no corresponding bin.
def walk (ranked : Bool) (bins : Bins) : List (Option Slot) → Bins × Bins
  | [] => (bins, fun _ => 0)
  | x :: xs =>
    let (next, deferred) := record ranked bins x
    let (out, direct) := walk ranked next xs
    (out, fun i => (if x = some i ∧ !deferred then 1 else 0) + direct i)

-- The flag is the "count overflow" error. The returned list records the
-- caller's mutable slice at return, including any unvisited suffix.
def addCount (n : Nat) : List Nat → List Nat × Bool
  | [] => ([], false)
  | count :: counts =>
    match checkedMerge count n with
    | none => (count :: counts, true)
    | some total =>
      let (rest, failed) := addCount n counts
      (total :: rest, failed)

end Kasumi.GroupTotals.Source
"""


if __name__ == "__main__":
    write_or_check("GroupTotalsSource", generate())
