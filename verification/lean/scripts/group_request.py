#!/usr/bin/env python3
"""Check raw count sort prefixes and posting-only eligibility for joint counts."""

from group_admission import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/request/src/request.mkt")
    exactly(body(src, "pub fn ranks(limited: u8, head: u64) -> u8"),
            "if limited == 0 || head == 3420028085488415535 { 1 } else { 0 }")
    exactly(body(src, "pub fn complete(n: u64, universe: u64) -> u8"),
            "if n == 0 || n == universe { 1 } else { 0 }")
    exactly(body(src, "pub fn within(cost: u64, budget: u64) -> u8"),
            "if cost <= budget { 1 } else { 0 }")
    exactly(body(src, "pub fn selective(n: u64, universe: u64, ranked: u8) -> u8"),
            "if ranked == 1 && n <= universe / 2 { 1 } else { 0 }")

    inline = read(QUERY + "makoto/request/inline.rs")
    exactly(body(inline, """pub fn prefix_makoto_6kasumi_7request_ranks<'a>(
        v0: bool, v1: impl FnOnce() -> Option<&'a [u8]>) -> bool"""), """
        #[inline]
        fn matches(b: &[u8]) -> bool {
            b.first_chunk::<8>().is_some_and(|h| *h == 3420028085488415535u64.to_be_bytes())
        }
        !v0 || v1().is_some_and(matches)
    """)
    exactly(body(inline, """pub fn predicate_makoto_6kasumi_7request_selective(
        v0: u64, v1: u64, v2: bool) -> bool"""), "v2 && v0 <= v1 / 2u64")
    exactly(body(inline, "pub fn makoto_6kasumi_7request_ranks(v0: u8, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: bool; let mut v5: u8;
        v2 = v0 == 0u8;
        if v2 { v3 = true; } else { v4 = v1 == 3420028085488415535u64; v3 = v4; }
        if v3 { v5 = 1u8; } else { v5 = 0u8; }
        return v5;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_7request_complete(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: bool; let mut v5: u8;
        v2 = v0 == 0u64;
        if v2 { v3 = true; } else { v4 = v0 == v1; v3 = v4; }
        if v3 { v5 = 1u8; } else { v5 = 0u8; }
        return v5;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7request_within(v0: u64, v1: u64) -> bool"),
            "v0 <= v1")
    exactly(body(inline, "pub fn makoto_6kasumi_7request_selective(v0: u64, v1: u64, v2: u8) -> u8"), """
        let mut v3: bool; let mut v4: bool; let mut v5: u64; let mut v6: bool; let mut v7: u8;
        v3 = v2 == 1u8;
        if v3 { v5 = v1 / 2u64; v6 = v0 <= v5; v4 = v6; } else { v4 = false; }
        if v4 { v7 = 1u8; } else { v7 = 0u8; }
        return v7;
    """)


def check_binding():
    bridge = read(QUERY + "src/group_counts/request.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/request/inline.rs");')
    exactly(body(bridge, "fn rust_reference() -> bool"), """
        #[cfg(all(test, feature = "makoto-counts"))] {
            use crate::paired_bench::{CountRequest, Counts};
            Counts.use_rust() || CountRequest.use_rust()
        }
        #[cfg(not(all(test, feature = "makoto-counts")))] {
            !cfg!(feature = "makoto-counts")
        }
    """)
    exactly(body(bridge, "fn ranked<const RUST: bool>(request: &QueryRequest) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::prefix_makoto_6kasumi_7request_ranks(request.limit.is_some(), || {
                request.sort.first().map(|key| key.field.as_bytes())
            });
        }
        request.limit.is_none()
            || request.sort.first().is_some_and(|key| key.field.starts_with("/values/"))
    """)
    exactly(body(bridge, "fn complete<const RUST: bool>(n: usize, universe: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::makoto_6kasumi_7request_complete(n as u64, universe as u64) == 1;
        }
        n == 0 || n == universe
    """)
    exactly(body(bridge, "fn within<const RUST: bool>(cost: usize, budget: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_7request_within(cost as u64, budget as u64);
        }
        cost <= budget
    """)
    exactly(body(bridge, "fn selective<const RUST: bool>(n: usize, universe: usize, ranked: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_7request_selective(
                n as u64, universe as u64, ranked,
            );
        }
        ranked && n <= universe / 2
    """)
    exactly(body(bridge, """fn ready<const RUST: bool>(
        request: &QueryRequest, n: usize, values: usize, universe: usize,
    ) -> bool"""), """
        if complete::<RUST>(n, universe) { return true; }
        let budget = document_cost(n, universe);
        let upper = ordered_upper(values, n, universe);
        if within::<RUST>(upper, budget) { return true; }
        selective::<RUST>(n, universe, ranked::<RUST>(request))
            && classify::cost(values, n, universe)
                .is_some_and(|cost| within::<RUST>(cost, cutoff::budget(budget, upper, 1, values)))
    """)
    exactly(body(bridge, "fn ranks(request: &QueryRequest) -> bool"), """
        if rust_reference() { ranked::<true>(request) } else { ranked::<false>(request) }
    """)
    exactly(body(bridge, "fn posting(request: &QueryRequest, n: usize, values: usize, universe: usize) -> bool"), """
        if rust_reference() { ready::<true>(request, n, values, universe) }
        else { ready::<false>(request, n, values, universe) }
    """)


def check_calls():
    host = read(QUERY + "src/group_counts.rs")
    exactly(body(host, "fn ranks_counts(request: &QueryRequest) -> bool"), "request::ranks(request)")
    at(body(host, "fn range_hash_counts<"), """
        if values > crate::joint_counts::MAX_ROWS || !ranks_counts(request)
            || cost > document_cost(matched, universe) { return Ok(None); }
    """)
    at(body(host, "fn plan<"), """
        let ranked = ranks_counts(request);
        let start = |packable| route(n, universe, whole, ranked, packable);
    """)
    at(body(host, "fn classify_in<"), """
        if !intake::operands(operands.len()) || !ranks_counts(request) {
            return Ok(None);
        }
    """)
    exactly(body(host, "fn posting_only_counts(request: &QueryRequest, counts: &KnownCounts<'_>, universe: usize) -> bool"),
            "request::posting(request, counts.matched, counts.field.entries.len(), universe,)")
    at(body(host, "fn selected_counts<"), """
        if let Some(table) = &structured.joint
            && let Some(counts) =
                table.counts(structured, filter, &request.group_by, cap, cancellation)?
        {
            if posting_only_counts(request, &counts, structured.ids.len()) {
                return Ok(Some(SelectedCounts::Ready(counts)));
            }
            deferred = Some(SelectedCounts::AfterPostingPlan(counts));
        }
    """)


def generate():
    check_decisions()
    check_binding()
    check_calls()
    return """-- Checked against the request decisions and the joint-count selection guards.
import Kasumi.ClassifierWords
import Kasumi.GroupCutoff
namespace Kasumi.GroupRequest.Source
open ClassifierWords GroupCutoff.Source

def ranks (limited : UInt8) (head : Nat) : UInt8 :=
  if limited = 0 ∨ head = 3420028085488415535 then 1 else 0

def complete (n rows : Nat) : UInt8 :=
  if n = 0 ∨ n = rows then 1 else 0

def within (cost cap : Nat) : UInt8 := if cost ≤ cap then 1 else 0

def selective (n rows : Nat) (ranked : UInt8) : UInt8 :=
  if ranked = 1 ∧ n ≤ rows / 2 then 1 else 0

def inlineRanks (limited : UInt8) (head : UInt64) : UInt8 :=
  if (if limited == 0 then true else head == 3420028085488415535) then 1 else 0

def inlineComplete (n rows : UInt64) : UInt8 :=
  if (if n == 0 then true else n == rows) then 1 else 0

def inlineWithin (cost cap : UInt64) := decide (cost ≤ cap)

def inlineSelective (n rows : UInt64) (ranked : UInt8) : UInt8 :=
  if (if ranked == 1 then decide (n ≤ rows / 2) else false) then 1 else 0

def inlineSelectiveBool (n rows : UInt64) (ranked : Bool) : Bool :=
  ranked && decide (n ≤ rows / 2)

-- The first sort field is inspected before JSON pointer resolution.
def valuesPrefix : Bytes := "/values/".toUTF8.data.toList.map UInt8.toFin

def firstWord (bytes : Bytes) : Nat :=
  if 8 ≤ bytes.length then (load 8 (bytes.take 8)).toNat else 0

def bigEndianBytes (word : UInt64) : Bytes :=
  (List.range 8).map fun i => Fin.ofNat 256 (word.toNat / 256 ^ (7 - i))

def matchesHead (bytes : Bytes) : Bool :=
  decide (8 ≤ bytes.length) && bytes.take 8 == bigEndianBytes 3420028085488415535

def inlinePrefix (limited : Bool) (getField : Unit → Option Bytes) : Bool :=
  !limited || (getField ()).any matchesHead

def rankCounts (limited : Bool) (field : Option Bytes) : Bool :=
  inlinePrefix limited (fun _ => field)

def rustRanks (limited : Bool) (field : Option Bytes) : Bool :=
  !limited || field.any (fun bytes => valuesPrefix.isPrefixOf bytes)

-- Project the cost functions onto the estimates consumed by the planner.
def posting (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat) : Bool :=
  if complete n rows = 1 then true else
  if within upper documents = 1 then true else
    selective n rows (if rankCounts limited field then 1 else 0) == 1 &&
      estimate.any fun cost => within cost (budget documents upper 1 values) == 1

def rustPosting (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat) : Bool :=
  if n = 0 ∨ n = rows then true else
  if upper ≤ documents then true else
    rustRanks limited field && decide (n ≤ rows / 2) &&
      estimate.any fun cost => decide (cost ≤ rustBudget documents upper 1 values)

end Kasumi.GroupRequest.Source
"""


if __name__ == "__main__":
    write_or_check("GroupRequestSource", generate())
