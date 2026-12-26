#!/usr/bin/env python3
"""Check the byte allowance, ID gathering and sort cutoff for a run page."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/request/src/request.mkt")
    exactly(body(src, "pub fn within(cost: u64, budget: u64) -> u8"),
            "if cost <= budget { 1 } else { 0 }")
    exactly(body(src, "pub fn small_page(ids: u64) -> u8"),
            "if ids <= 1024 { 1 } else { 0 }")

    inline = read(QUERY + "makoto/request/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7request_within(v0: u64, v1: u64) -> bool"),
            "v0 <= v1")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7request_small_page(v0: u64) -> bool"),
            "v0 <= 1024u64")

    bridge = read(QUERY + "src/group_counts/request.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/request/inline.rs");')
    exactly(body(bridge, "fn prepaid(bytes: u64, allowance: u64, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_7request_within(bytes, allowance);
        }
        bytes <= allowance
    """)
    exactly(body(bridge, "fn small_page(ids: usize, _rust: bool) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !_rust {
            return inline::predicate_makoto_6kasumi_7request_small_page(ids as u64);
        }
        ids <= 1024
    """)


def check_charge():
    allocation = read(QUERY + "src/allocation.rs")
    exactly(body(allocation, "fn overflow() -> Error"), """
        Error::new(ErrorCode::ResourceExhausted, "query allocation size overflow",)
    """)
    exactly(body(allocation, "fn add(left: u64, right: u64) -> Result<u64>"),
            "left.checked_add(right).ok_or_else(overflow)")
    exactly(body(allocation, "fn allocation_bytes(requested: u64) -> Result<u64>"), """
        if requested == 0 { return Ok(0); }
        add(requested.checked_next_power_of_two().ok_or_else(overflow)?, 64,)
    """)
    exactly(body(allocation, "pub fn vec_bytes<T>(len: usize) -> Result<u64>"), """
        let requested = len.checked_mul(size_of::<T>()).ok_or_else(overflow)?;
        allocation_bytes(u64::try_from(requested).map_err(|_| overflow())?)
    """)


def check_page():
    runs = read(QUERY + "src/group_counts/runs.rs")
    exactly(body(runs, "enum OrderedRunIds<'a>"),
            "Set(IdSet), Page(Vec<&'a Arc<str>>),")
    exactly(body(runs, """fn from_page(
        page: GroupPostings<'a>, matched: usize, prepaid: u64, cancellation: &QueryCancellation,
    ) -> Result<Option<Self>>"""), """
        let bytes = allocation::vec_bytes::<&Arc<str>>(matched)?;
        #[cfg(all(test, feature = "makoto-counts"))]
        let (rust_prepaid, rust_sort) = {
            use crate::paired_bench::{CountPageSort, CountPrepaid, Counts, reference};
            let component = reference();
            (
                matches!(component, Some(Counts | CountPrepaid)),
                matches!(component, Some(Counts | CountPageSort)),
            )
        };
        #[cfg(not(all(test, feature = "makoto-counts")))]
        let (rust_prepaid, rust_sort) = (
            !cfg!(feature = "makoto-counts"),
            !cfg!(feature = "makoto-counts"),
        );
        if !super::request::prepaid(bytes, prepaid, rust_prepaid) {
            return Ok(None);
        }
        let mut ids = Vec::with_capacity(matched);
        for posting in page {
            for id in posting {
                cancellation.check()?;
                ids.push(id);
            }
        }
        debug_assert_eq!(ids.len(), matched);
        let small = super::request::small_page(ids.len(), rust_sort);
        #[cfg(all(test, feature = "makoto-counts"))]
        super::makoto::ordered_pages::observed_page(ids.len(), small);
        if small {
            ids.sort_unstable();
            cancellation.check()?;
        } else {
            crate::cancellation::sort(&mut ids, cancellation, |a, b| a.cmp(b))?;
        }
        Ok(Some(Self::Page(ids)))
    """)
    exactly(body(runs, "fn visit<E>("), """
        match self {
            Self::Set(ids) => { for id in ids { f(id)?; } }
            Self::Page(ids) => { for &id in ids { f(id)?; } }
        }
        Ok(())
    """)
    # group_sample binds when collect_runs invokes this candidate supplier.
    caller = body(read(QUERY + "src/lib.rs"), "fn collect_groups<")
    at(caller, """
        let page = postings.clone();
        let groups = group_counts::collect_runs(
            source, field, &request.group_by[0], postings, matched,
            |memory| {
                if let Some(ids) = group_counts::OrderedRunIds::from_page(
                    page, matched, prepaid_candidate_bytes, cancellation,
                )? {
                    return Ok(ids);
                }
                candidate_ids(memory).map(group_counts::OrderedRunIds::Set)
            },
    """)


def generate():
    check_decisions()
    check_charge()
    check_page()
    return """-- Checked against allocation::vec_bytes, OrderedRunIds::from_page and its caller.
import Kasumi.GroupRequest

namespace Kasumi.GroupRunPage.Source
open ClassifierWords GroupCutoff.Source GroupRequest.Source

def smallPage (ids : Nat) : UInt8 := if ids ≤ 1024 then 1 else 0
def inlineSmallPage (ids : UInt64) : Bool := ids ≤ 1024

-- Mathematical next power of two. Rust signals an error when this
-- value exceeds u64::MAX.
def rounded (bytes : Nat) : Nat :=
  if bytes ≤ 1 then 1 else 2 ^ ((bytes - 1).log2 + 1)

-- &Arc<str> is a thin, eight-byte reference on the 64-bit host.
-- Multiplication, power-of-two rounding and metadata addition are checked.
def vecBytes (matched : Nat) : Option Nat :=
  let requested := matched * 8
  if requested > maxWord then none else
  if requested = 0 then some 0 else
    let rounded := rounded requested
    if rounded > maxWord then none else
    if rounded + 64 > maxWord then none else some (rounded + 64)

abbrev Ids := List Bytes

-- check i gives the cancellation check after i successful pushes.
-- The small sort gets a final check. The large sort reports its own result.
structure Host where
  check : Nat → Bool
  small : Ids → Ids
  large : Ids → Option Ids

inductive Outcome where
  | overflow
  | fallback
  | cancelledAt (index : Nat)
  | cancelledSmall
  | cancelledLarge
  | page (ids : Ids)

def finish (host : Host) (ids : Ids) : Outcome :=
  if smallPage ids.length == 1 then
    let ordered := host.small ids
    if host.check ids.length then .page ordered else .cancelledSmall
  else
    match host.large ids with
    | none => .cancelledLarge
    | some ordered => .page ordered

def gather (host : Host) (ids : Ids) : Ids → Outcome
  | [] => finish host ids
  | id :: rest =>
    if host.check ids.length then gather host (ids ++ [id]) rest
    else .cancelledAt ids.length

def fromPage (matched prepaid : Nat) (postings : List Ids) (host : Host) : Outcome :=
  match vecBytes matched with
  | none => .overflow
  | some bytes =>
    if within bytes prepaid != 1 then .fallback
    else gather host [] postings.flatten

-- The caller supplies the original union only for Ok(None). Successful
-- Page and Set visits yield their stored IDs in iteration order.
def visit (union : Unit → Option Ids) : Outcome → Option Ids
  | .fallback => union ()
  | .page ids => some ids
  | _ => none

end Kasumi.GroupRunPage.Source
"""


if __name__ == "__main__":
    write_or_check("GroupRunPageSource", generate())
