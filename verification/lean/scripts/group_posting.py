#!/usr/bin/env python3
"""Check grouped posting selection, coverage and the shared sparse dictionary test."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import Cursor, body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn bounded(matches: u64, universe: u64) -> u8"),
            "if matches >= 2 && matches <= universe / 2 { 1 } else { 0 }")
    exactly(body(src, "pub fn repeated(entries: u64, universe: u64) -> u8"),
            "if entries != universe { 1 } else { 0 }")
    exactly(body(src, "pub fn scalar(kind: u8) -> u8"),
            "if kind < 4 { 1 } else { 0 }")
    exactly(body(src, "pub fn covers(rows: u64, matches: u64) -> u8"),
            "if rows == matches { 1 } else { 0 }")
    exactly(body(src, "pub fn too_many(count: u64, matches: u64) -> u8"),
            "if count > matches / 2 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_bounded(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u64; let mut v5: bool; let mut v6: u8;
        v2 = v0 >= 2u64;
        if v2 { v4 = v1 / 2u64; v5 = v0 <= v4; v3 = v5; } else { v3 = false; }
        if v3 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_repeated(v0: u64, v1: u64) -> bool"),
            "v0 != v1")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_scalar(v0: u8) -> bool"),
            "v0 < 4u8")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_covers(v0: u64, v1: u64) -> bool"),
            "v0 == v1")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_too_many(v0: u64, v1: u64) -> u8"), """
        let mut v2: u64; let mut v3: bool; let mut v4: u8;
        v2 = v1 / 2u64; v3 = v0 > v2;
        if v3 { v4 = 1u8; } else { v4 = 0u8; }
        return v4;
    """)


def check_binding():
    exactly(body(read("crates/kasumi-types/src/lib.rs"), "pub enum ScalarType"), """
        String, Number, Boolean, Decimal, StringArray, NumberArray,
    """)
    bridge = read(QUERY + "src/structured/posting.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    exactly(body(bridge, "fn kind_tag(kind: ScalarType) -> u8"), """
        match kind {
            ScalarType::String => 0, ScalarType::Number => 1,
            ScalarType::Boolean => 2, ScalarType::Decimal => 3,
            ScalarType::StringArray => 4, ScalarType::NumberArray => 5,
        }
    """)
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct Policy {
            #[cfg(feature = "makoto-counts")] rust_bounds: bool,
            #[cfg(feature = "makoto-counts")] rust_repeated: bool,
            #[cfg(feature = "makoto-counts")] rust_scalar: bool,
            #[cfg(feature = "makoto-counts")] rust_equal: bool,
            #[cfg(feature = "makoto-counts")] rust_cutoff: bool,
            #[cfg(feature = "makoto-counts")] rust_coverage: bool,
            #[cfg(feature = "makoto-counts")] rust_full: bool,
            #[cfg(feature = "makoto-counts")] rust_resume: bool,
            #[cfg(feature = "makoto-counts")] rust_nonempty: bool,
            #[cfg(feature = "makoto-counts")] rust_size: bool,
            #[cfg(feature = "makoto-counts")] rust_visit: bool,
            #[cfg(feature = "makoto-counts")] rust_rows: bool,
            #[cfg(feature = "makoto-counts")] rust_values: bool,
            #[cfg(feature = "makoto-counts")] rust_limit: bool,
        }
    """)
    exactly(body(body(bridge, "impl Policy"), "fn current() -> Self"), """
        #[cfg(all(test, feature = "makoto-counts"))] {
            use crate::paired_bench::{
                CountPageFull, CountPageResume, CountPostingBounds, CountPostingCoverage,
                CountPostingCutoff, CountPostingEqual, CountPostingRepeated, CountPostingScalar,
                CountProbeNonempty, CountProbeSize, CountRangeLimit, CountRangeRows,
                CountRangeValues, CountRangeVisit, Counts, reference,
            };
            let component = reference();
            Self {
                rust_bounds: matches!(component, Some(Counts | CountPostingBounds)),
                rust_repeated: matches!(component, Some(Counts | CountPostingRepeated)),
                rust_scalar: matches!(component, Some(Counts | CountPostingScalar)),
                rust_equal: matches!(component, Some(Counts | CountPostingEqual)),
                rust_cutoff: matches!(component, Some(Counts | CountPostingCutoff)),
                rust_coverage: matches!(component, Some(Counts | CountPostingCoverage)),
                rust_full: matches!(component, Some(Counts | CountPageFull)),
                rust_resume: matches!(component, Some(Counts | CountPageResume)),
                rust_nonempty: matches!(component, Some(Counts | CountProbeNonempty)),
                rust_size: matches!(component, Some(Counts | CountProbeSize)),
                rust_visit: matches!(component, Some(Counts | CountRangeVisit)),
                rust_rows: matches!(component, Some(Counts | CountRangeRows)),
                rust_values: matches!(component, Some(Counts | CountRangeValues)),
                rust_limit: matches!(component, Some(Counts | CountRangeLimit)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    """)
    exactly(body(bridge, "fn bounded(self, matches: usize, universe: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_bounds {
            return inline::makoto_6kasumi_7posting_bounded(matches as u64, universe as u64) == 1;
        }
        matches >= 2 && matches <= universe / 2
    """)
    exactly(body(bridge, "fn repeated(self, entries: usize, universe: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_repeated {
            return inline::predicate_makoto_6kasumi_7posting_repeated(entries as u64, universe as u64,);
        }
        entries != universe
    """)
    exactly(body(bridge, "fn scalar(self, kind: ScalarType) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_scalar {
            return inline::predicate_makoto_6kasumi_7posting_scalar(kind_tag(kind));
        }
        !matches!(kind, ScalarType::StringArray | ScalarType::NumberArray)
    """)
    for method, flag in (("equal", "rust_equal"), ("covered", "rust_coverage")):
        exactly(body(bridge, f"fn {method}(self, rows: usize, matches: usize) -> bool"), f"""
            #[cfg(feature = "makoto-counts")]
            if !self.{flag} {{
                return inline::predicate_makoto_6kasumi_7posting_covers(rows as u64, matches as u64);
            }}
            rows == matches
        """)
    exactly(body(bridge, "fn too_many(self, count: usize, matches: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_cutoff {
            return inline::makoto_6kasumi_7posting_too_many(count as u64, matches as u64) == 1;
        }
        count > matches / 2
    """)


# The sparse walk's complete body is checked in group_sparse.py. Keep
# both projections tied to the same early return before memory.scope.
SPARSE_ENTRY = """
    let Some(range) = self.count_range(filter, &[])? else { return Ok(None); };
    let repeated = posting::Policy::current().repeated(range.field.entries.len(), self.ids.len());
    #[cfg(all(test, feature = "makoto-counts"))]
    posting::observe_sparse(repeated);
    if !repeated { return Ok(None); }
"""


def check_calls():
    host = read(QUERY + "src/structured.rs")
    exactly(body(host, "fn count_range("), """
        let Node::Leaf { path, test: Test::Range { lower, upper }, } = node
            else { return Ok(None); };
        if !groups.is_empty() && !matches!(groups, [group] if group == path) {
            return Ok(None);
        }
        let Some(field) = self.fields.get(*path) else { return Ok(None); };
        if self.ids.is_empty() ||
            matches!(field.kind, ScalarType::StringArray | ScalarType::NumberArray)
        { return Ok(None); }
        ScalarRange::new(field, *lower, *upper).map(Some)
    """)
    Cursor(body(host, "fn sparse_run_postings<")).expect(SPARSE_ENTRY + "memory.scope(|memory| {")
    exactly(body(host, "fn len(&self) -> usize"), """
        match self { Self::One(_) => 1, Self::Many(ids) => ids.len(), }
    """)
    at(host, "const POSTINGS_PER_PAGE: usize = 128;")
    exactly(body(host, """fn group_postings<'a, W: crate::QueryWorkspace>(
        &'a self, node: &Node<'_>, matches: usize, cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> Result<Option<GroupPostings<'a>>>"""), """
        let Node::Leaf { path, test } = node else { return Ok(None); };
        let Some(field) = self.fields.get(*path) else { return Ok(None); };
        let policy = posting::Policy::current();
        let universe = self.ids.len();
        let eligible = policy.bounded(matches, universe)
            && policy.repeated(field.entries.len(), universe)
            && policy.scalar(field.kind);
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_group(eligible);
        if !eligible { return Ok(None); }
        let mut postings = [None; POSTINGS_PER_PAGE];
        let mut tail = None;
        match test {
            Test::Eq(value) => {
                let key = scalar(Some(value), Some(field.kind))?;
                return Ok(field.entries.get(&key).filter(|p| {
                    let rows = p.len();
                    let equal = policy.equal(rows, matches);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_coverage(posting::Coverage::Equal(rows, equal));
                    equal
                }).map(|posting| GroupPostings::Single(Some(posting))));
            }
            Test::Range { lower, upper } => {
                let range = index_range(*lower, *upper, Some(field.kind))?;
                if empty_range(&range) { return Ok(None); }
                let covered = memory.scope(|memory| -> Result<_> {
                    memory.reserve(crate::workspace::imbl_iterator_bytes()?)?;
                    let mut rows = 0;
                    let mut count = 0;
                    let mut after_page = None;
                    let mut last = None;
                    for (key, posting) in field.entries.range(range) {
                        cancellation.check()?;
                        if matches!(key, Scalar::Missing | Scalar::Null) { continue; }
                        count += 1;
                        if policy.too_many(count, matches) {
                            #[cfg(all(test, feature = "makoto-counts"))]
                            posting::observe_coverage(posting::Coverage::Cutoff(count));
                            return Ok((false, 0));
                        }
                        if let Some(slot) = postings.get_mut(count - 1) {
                            *slot = Some(posting);
                            after_page = Some(key);
                        } else {
                            last = Some(key);
                        }
                        rows += posting.len();
                    }
                    tail = after_page.zip(last).map(|(after, end)| (field, after, end));
                    let covered = policy.covered(rows, matches);
                    #[cfg(all(test, feature = "makoto-counts"))]
                    posting::observe_coverage(posting::Coverage::Final(count, rows, covered));
                    Ok((covered, 0))
                })?;
                if !covered { return Ok(None); }
            }
            _ => return Ok(None),
        }
        Ok(Some(GroupPostings::Page(PostingPage { page: postings.into_iter(), tail, })))
    """)
    at(body(read(QUERY + "src/lib.rs"), "fn collect_groups<"), """
        && let Some(postings) =
            structured.group_postings(filter, candidates.len(), cancellation, memory)?
    """)


def generate():
    check_decisions()
    check_binding()
    check_calls()
    return """-- Checked against the posting predicates, field tags and both planner paths.
import Std

namespace Kasumi.GroupPosting.Source

inductive Kind where
  | string | number | boolean | decimal | stringArray | numberArray

def tag : Kind → UInt8
  | .string => 0
  | .number => 1
  | .boolean => 2
  | .decimal => 3
  | .stringArray => 4
  | .numberArray => 5

def array : Kind → Bool
  | .stringArray | .numberArray => true
  | _ => false

def bounded (rows size : Nat) : UInt8 := if rows ≥ 2 ∧ rows ≤ size / 2 then 1 else 0
def repeated (entries size : Nat) : UInt8 := if entries ≠ size then 1 else 0
def scalar (kind : Nat) : UInt8 := if kind < 4 then 1 else 0

def inlineBounded (rows size : UInt64) : UInt8 :=
  if rows ≥ 2 && rows ≤ size / 2 then 1 else 0
def inlineRepeated (entries size : UInt64) : Bool := entries != size
def inlineScalar (kind : UInt8) : Bool := kind < 4

-- At this point the filter is a leaf and the field exists. Passing these
-- tests permits dispatch on the filter, which may still return no postings.
def group (rows size entries : Nat) (kind : Kind) : Bool :=
  bounded rows size == 1 && repeated entries size == 1 && scalar (tag kind).toNat == 1

def rust (rows size entries : Nat) (kind : Kind) : Bool :=
  !(rows < 2 || rows > size / 2 || entries == size || array kind)

-- A successful count_range has already established a scalar field. Only
-- the dictionary comparison precedes the attempt to reserve an iterator.
def sparse (entries size : Nat) : Bool := repeated entries size == 1

def covers (rows target : Nat) : UInt8 := if rows = target then 1 else 0
def tooMany (count target : Nat) : UInt8 := if count > target / 2 then 1 else 0
def inlineCovers (rows target : UInt64) : Bool := rows == target
def inlineTooMany (count target : UInt64) : UInt8 := if count > target / 2 then 1 else 0

structure Decisions where
  exactSize : Nat → Nat → Bool
  stop : Nat → Nat → Bool

def makoto : Decisions where
  exactSize n t := covers n t == 1
  stop c t := tooMany c t == 1

def reference : Decisions where
  exactSize n t := n == t
  stop c t := c > t / 2

-- The equality lookup can miss. Only a found key has a length to compare.
def equality (d : Decisions) (target : Nat) (found : Option Nat) : Bool :=
  found.any fun n => d.exactSize n target

-- One poll result per dictionary entry. Missing and null entries carry
-- no selected length. The host stores the first page and the resume keys
-- separately, with the same running counters across both parts.
abbrev Entry := Bool × Option Nat

inductive Outcome where
  | cancelled
  | cutoff
  | uncovered
  | accepted

def walk (d : Decisions) (target count rows : Nat) : List Entry → Outcome
  | [] => if d.exactSize rows target then .accepted else .uncovered
  | (ok, value) :: rest =>
    if ok then
      match value with
      | none => walk d target count rows rest
      | some n =>
        if d.stop (count + 1) target then .cutoff
        else walk d target (count + 1) (rows + n) rest
    else .cancelled

end Kasumi.GroupPosting.Source
"""


if __name__ == "__main__":
    write_or_check("GroupPostingSource", generate())
