#!/usr/bin/env python3
"""Check both lowest-count decisions and the heap loop that consumes them."""

from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check

QUERY = "crates/kasumi-query/"


def check_heap():
    host = read(QUERY + "src/group_counts.rs")
    at(body(host, "fn collect_groups<"), """
        if self.whole && let Some(rank) = CountRank::from_order(order, values, values, limits) {
            if let Some(prefix) = rank.whole_prefix(self.field, candidates.len(), cancellation)? {
                let entries = self.field.entries.iter().enumerate();
                fill.top_counts(
                    rank.tie_order(entries).take(prefix), rank.limit, rank.descending, iterator_bytes,
                )?;
                return Ok(groups);
            }
            if !rank.descending {
                fill.whole_lowest(
                    rank.tie_order(self.field.entries.iter()), rank.limit, iterator_bytes,
                )?;
                return Ok(groups);
            }
        }
    """)
    exactly(body(host, "fn whole_lowest<'e>("), """
        #[cfg(all(test, feature = "makoto-counts"))]
        if crate::paired_bench::Counts.use_rust() {
            return self.whole_lowest_with::<true>(entries, limit, iterator_bytes);
        }
        self.whole_lowest_with::<false>(entries, limit, iterator_bytes)
    """)
    exactly(body(host, "fn whole_lowest_with<'e, const RUST: bool>("), """
        type Entry<'a> = (usize, usize, &'a Scalar);
        let bytes = crate::allocation::vec_bytes::<Entry>(limit)?;
        self.memory.reserve(bytes)?;
        let mut winners = BinaryHeap::with_capacity(limit);
        let mut entries = entries.enumerate();
        for (tie, (key, posting)) in entries.by_ref().take(limit) {
            self.cancellation.check()?;
            winners.push((posting.len(), tie, key));
        }
        let mut cutoff = winners.peek().expect("nonempty rank").0;
        for (tie, (key, posting)) in entries {
            if lowest::stop::<RUST>(cutoff) { break; }
            self.cancellation.check()?;
            let count = posting.len();
            if lowest::replace::<RUST>(count, cutoff) {
                *winners.peek_mut().expect("nonempty rank") = (count, tie, key);
                cutoff = winners.peek().expect("nonempty rank").0;
            }
        }
        self.memory.release(iterator_bytes)?;
        for (count, _, key) in winners {
            self.cancellation.check()?;
            self.insert(key, count)?;
        }
        self.memory.release(bytes)
    """)


def generate():
    check_heap()
    bridge = read(QUERY + "src/group_counts/lowest.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/lowest/inline.rs");')
    exactly(body(bridge, "fn stop<const RUST: bool>(cutoff: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_6lowest_stop(cutoff as u64);
        }
        cutoff == 1
    """)
    exactly(body(bridge, "fn replace<const RUST: bool>(count: usize, cutoff: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !RUST {
            return inline::predicate_makoto_6kasumi_6lowest_replace(count as u64, cutoff as u64);
        }
        count < cutoff
    """)
    inline = read(QUERY + "makoto/lowest/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6lowest_stop(v0: u64) -> bool"),
            "v0 == 1u64")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6lowest_replace(v0: u64, v1: u64) -> bool"),
            "v0 < v1")
    src = read(QUERY + "makoto/lowest/src/lowest.mkt")
    exactly(body(src, "pub fn stop(cutoff: u64) -> u8"), """
        if cutoff == 1 { 1 } else { 0 }
    """)
    exactly(body(src, "pub fn replace(count: u64, cutoff: u64) -> u8"), """
        if count < cutoff { 1 } else { 0 }
    """)

    return """-- Checked against Fill::whole_lowest and its two decision functions.
import Std
namespace Kasumi.GroupLowest.Source

structure Decisions where
  stop : Nat → Bool
  replace : Nat → Nat → Bool

def tagged : Decisions where
  stop cutoff := (if cutoff = 1 then 1 else 0) == 1
  replace count cutoff := (if count < cutoff then 1 else 0) == 1

def makoto : Decisions where
  stop cutoff := decide (cutoff = 1)
  replace count cutoff := decide (count < cutoff)

def rust : Decisions where
  stop cutoff := cutoff == 1
  replace count cutoff := decide (count < cutoff)

-- The count and unique scan ordinal determine the tuple comparison.
abbrev Entry := Nat × Nat

-- The heap exposes its greatest entry first. Replacing the root repairs
-- that ordering before the next peek. Failed operations are excluded.
def walk (d : Decisions) (heapify : List Entry → List Entry) :
    List Entry → List Entry → List Entry
  | [], heap => heap
  | _ :: _, [] => []
  | x :: xs, w :: ws =>
      if d.stop w.1 then w :: ws
      else if d.replace x.1 w.1 then walk d heapify xs (heapify (x :: ws))
      else walk d heapify xs (w :: ws)

def page (d : Decisions) (heapify : List Entry → List Entry) (limit : Nat) (xs : List Entry) :=
  walk d heapify (xs.drop limit) (heapify (xs.take limit))

end Kasumi.GroupLowest.Source
"""


if __name__ == "__main__":
    write_or_check("GroupLowestSource", generate())
