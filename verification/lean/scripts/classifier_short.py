#!/usr/bin/env python3
"""Check ShortId admission and the grouped-run membership path."""

from group_intake import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def generate():
    src = read(QUERY + "makoto/cost/src/cost.mkt")
    exactly(body(src, "pub fn short_key(length: u64) -> u8"),
            "if length >= 8 && length <= 16 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/cost/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_4cost_short_key(v0: u64) -> u8"), """
        let mut v1: bool; let mut v2: bool; let mut v3: bool; let mut v4: u8;
        v1 = v0 >= 8u64;
        if v1 { v3 = v0 <= 16u64; v2 = v3; } else { v2 = false; }
        if v2 { v4 = 1u8; } else { v4 = 0u8; }
        return v4;
    """)
    binding = read(QUERY + "src/group_counts/makoto.rs")
    exactly(body(binding, "fn short_key(width: usize) -> bool"),
            "inline::makoto_6kasumi_4cost_short_key(width as u64) == 1")
    counts = read(QUERY + "src/group_counts.rs")
    at(counts, '#[cfg(all(feature = "makoto-counts", not(test)))] use makoto as costs;')
    at(counts, "priority, rankable, route, short_key, };")
    at(counts, "rust_short_key as short_key, };")
    classifier = read(QUERY + "src/group_counts/classify.rs")
    at(classifier, 'const USE_RUST: bool = !cfg!(feature = "makoto-counts");')
    exactly(body(classifier, "fn rust_short_key(width: usize) -> bool"), "(8..=16).contains(&width)")
    exactly(body(classifier, "fn contains(posting: &Posting, id: &str) -> bool"), """
        #[cfg(all(test, feature = "makoto-counts"))]
        match crate::paired_bench::reference() {
            Some(crate::paired_bench::Counts) => return contains_with::<true, true>(posting, id),
            Some(crate::paired_bench::CountShort) => return contains_with::<false, true>(posting, id),
            _ => {}
        }
        contains_with::<USE_RUST, USE_RUST>(posting, id)
    """)
    exactly(body(classifier, """fn contains_with<const RUST: bool, const RUST_SHORT: bool>(
        posting: &Posting, id: &str) -> bool"""), """
        if let Posting::Many(keys) = posting && let Some(key) = ShortId::<RUST, RUST_SHORT>::new(id) {
            keys.contains(&key)
        } else { posting.contains(id) }
    """)
    posting = body(read(QUERY + "src/structured.rs"), "impl Posting")
    exactly(body(posting, "fn contains(&self, id: &str) -> bool"), """
        match self {
            Self::One(owner) => owner.as_ref() == id,
            Self::Many(ids) => ids.contains(id),
        }
    """)

    runs = read(QUERY + "src/group_counts/runs.rs")
    # group_schedule checks the caller of matching_tail.
    exactly(body(runs, """fn matching_tail(
        ids: &mut Peekable<PostingIter<'_>>, group: &Posting, cancellation: &QueryCancellation,
    ) -> Result<u64>"""), """
        let increment = super::histogram::tail_step();
        let mut matched = 0;
        while let Some(id) = ids.peek() {
            cancellation.check()?;
            if !super::classify::contains(group, id) { break; }
            ids.next();
            matched = increment(matched);
        }
        Ok(matched)
    """)

    # classifier_words binds the constructor, owner guard and window loads.
    # classifier_bins checks tail dispatch. classifier_tiny binds the lookup tags.
    return """-- Checked against the short-key guards, comparator, and membership callers.
import Kasumi.ClassifierTiny
import Kasumi.ClassifierBins

namespace Kasumi.ClassifierShort.Source
open ClassifierWords

def shortKey (n : Nat) : UInt8 := if n ≥ 8 ∧ n ≤ 16 then 1 else 0

def inlineShort (n : UInt64) : UInt8 :=
  if n ≥ 8 && n ≤ 16 then 1 else 0

def windowOrder (x y : Bytes) : Nat :=
  let tails := if y.length = 8 then none else some (last 8 x, last 8 y)
  tag (ClassifierWords.Source.nativePair (first 8 x) (first 8 y) tails)

def ownerOrder (x y : Bytes) : Nat :=
  if ClassifierEligibility.Source.exactTag y.length x.length = 1 then
    windowOrder x y
  else tag (compare x y)

-- The small-collection path and a failed prefix inspection use the same
-- constructor on each remaining candidate, including interior keys.
def tailOrder (head lo hi total : Nat) (offset : Option Nat) (x y : Bytes) : Option Nat :=
  let mode := ClassifierTiny.Source.lookup head lo hi total
  if mode = 3 ∨ (mode = 2 ∧ offset = none) then
    some (if shortKey x.length = 1 then ownerOrder x y else tag (compare x y))
  else none

inductive Posting where
  | one (owner : Bytes)
  | many (keys : List Bytes)

-- An ordered set is modeled by its keys. A successful probe has a
-- matching owner with comparison tag one, independent of traversal.
def containsWith (x : Bytes) : Posting → Bool
  | .one y => y == x
  | .many keys =>
    if shortKey x.length = 1 then keys.any (fun y => ownerOrder x y == 1)
    else keys.contains x

-- Actual accumulator order, with an uninterrupted membership scan.
def countedTail (posting : Posting) (xs : List Bytes) : Except Nat Nat × List Bytes :=
  ClassifierBins.Source.matched (fun x => .ok (containsWith x posting))
    GroupHistogram.Source.fastIncrement 0 xs

-- Mathematical reference for a successful scan. The second component
-- describes the bytes left in the caller's peekable iterator.
def matchingTail (posting : Posting) : List Bytes → Nat × List Bytes
  | [] => (0, [])
  | x :: xs =>
    if containsWith x posting then
      let (n, rest) := matchingTail posting xs
      (n + 1, rest)
    else (0, x :: xs)

end Kasumi.ClassifierShort.Source
"""


if __name__ == "__main__":
    write_or_check("ClassifierShortSource", generate())
