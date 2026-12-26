#!/usr/bin/env python3
"""Check the narrow range candidate decision and its record callback."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # group_sparse checks the reused Makoto cutoff and below definitions,
    # along with the Boolean below predicate used for a known estimate.
    src = read(QUERY + "makoto/sparse/src/sparse.mkt")
    exactly(body(src, "pub fn narrow(remaining: u64, collection: u64) -> u8"),
            "below(remaining, cutoff(collection))")
    inline = read(QUERY + "makoto/sparse/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_narrow(v0: u64, v1: u64) -> u8"),
            "u8::from(v0.saturating_mul(8) < v1)")


def check_binding():
    bridge = read(QUERY + "src/structured/sparse.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/sparse/inline.rs");')
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct NarrowPolicy {
            #[cfg(feature = "makoto-counts")] rust_cutoff: bool,
            #[cfg(feature = "makoto-counts")] rust_estimate: bool,
        }
    """)
    exactly(body(bridge, "impl NarrowPolicy"), """
        #[inline]
        pub(super) fn current() -> Self {
            #[cfg(all(test, feature = "makoto-counts"))] {
                use crate::paired_bench::{CountNarrowCutoff, CountNarrowEstimate, Counts, reference};
                let component = reference();
                Self {
                    rust_cutoff: matches!(component, Some(Counts | CountNarrowCutoff)),
                    rust_estimate: matches!(component, Some(Counts | CountNarrowEstimate)),
                }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }
        #[inline]
        fn cutoff(self, remaining: usize, collection: usize) -> bool {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_cutoff {
                return inline::makoto_6kasumi_6sparse_narrow(
                    remaining as u64, collection as u64) == 1;
            }
            remaining.saturating_mul(8) < collection
        }
        #[inline]
        fn estimate(self, remaining: usize, size: usize) -> bool {
            #[cfg(feature = "makoto-counts")]
            if !self.rust_estimate {
                return inline::predicate_makoto_6kasumi_6sparse_below(
                    remaining as u64, size as u64);
            }
            size > remaining
        }
        #[inline]
        pub(super) fn direct(
            self, remaining: usize, collection: usize,
            lookup: impl FnOnce() -> kasumi_types::Result<Option<usize>>,
        ) -> kasumi_types::Result<bool> {
            #[cfg(all(test, feature = "makoto-counts"))]
            NARROW.set(NARROW.get() | 1);
            if !self.cutoff(remaining, collection) { return Ok(false); }
            let Some(size) = lookup()? else { return Ok(false); };
            #[cfg(all(test, feature = "makoto-counts"))]
            NARROW.set(NARROW.get() | 2);
            Ok(self.estimate(remaining, size))
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    # group_boolean checks the entry poll and all branches up to this arm.
    # The query_api fence covers the complete caller including both fallbacks.
    walk = body(host, "pub(crate) fn candidates<")
    start = at(walk, "Node::Leaf { path, test } => {")
    stop = at(walk, "match self.fields.get(*path) {")
    exactly(walk[start:stop], """
        Node::Leaf { path, test } => {
            let kind = self.field_kind(path, allow_scan)?;
            if allow_index_reads
                && kind.is_some()
                && matches!(test, Test::Range { .. })
                && !universe.ptr_eq(&self.ids)
                && sparse::NarrowPolicy::current().direct(
                    universe.len(),
                    self.ids.len(),
                    || self.estimate(node, self.ids.len(), universe.len(), resident_universe),
                )?
            {
                let prepared = PreparedTest::new(test, kind)?;
                #[cfg(feature = "makoto-predicate")]
                let prepared = predicate::Test::new(&prepared, universe.len());
                let mut selected = IdSet::new();
                for id in universe {
                    let matched = source.with_record(id, None, cancellation, |record| {
                        cancellation.check()?;
                        let record = record.ok_or_else(|| {
                            Error::new(
                                ErrorCode::Corruption,
                                "index/document generation mismatch",
                            )
                        })?;
                        if matches!(record, Record::Live(document) if document.id != id.as_ref()) {
                            return Err(Error::new(
                                ErrorCode::Corruption,
                                "source document identity/version differs",
                            ));
                        }
                        prepared.evaluate(record_value(record, path), kind, cancellation)
                    })?;
                    if matched { selected.insert(id.clone()); }
                }
                return Ok(selected);
            }
    """)
    exactly(body(host, "fn record_value<'a>(record: Record<'a>, path: &str) -> Option<&'a Value>"),
            """
        match record {
            Record::Live(document) => document.body.pointer(path),
            Record::Archived(document) => document.indexed_fields.get(path),
        }
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against the narrow range leaf in Structured::candidates,
-- the sparse Makoto source, generated Rust and NarrowPolicy.
import Kasumi.GroupSparseSource

namespace Kasumi.GroupNarrow.Source

def narrow (remaining collection : Nat) : UInt8 :=
  GroupSparse.Source.below remaining (GroupSparse.Source.cutoff collection)

def inlineNarrow (remaining collection : UInt64) : UInt8 :=
  if min (remaining.toNat * 8) (2^64 - 1) < collection.toNat then 1 else 0

structure Policy where
  cutoff : Nat → Nat → Bool
  estimate : Nat → Nat → Bool

def makoto : Policy where
  cutoff n total := narrow n total == 1
  estimate n size := GroupSparse.Source.below n size == 1

def maxWord : Nat := 2 ^ 64 - 1

def rust : Policy where
  cutoff n total := min (n * 8) maxWord < total
  estimate n size := size > n

def choose (c e : Bool) : Policy where
  cutoff := if c then rust.cutoff else makoto.cutoff
  estimate := if e then rust.estimate else makoto.estimate

-- The guards precede the lazy estimate. Distinguish a skipped lookup
-- from a lookup with no estimate or one which selects the posting walk.
structure Guards where
  entryPoll : Bool
  fieldOk : Bool
  allowReads : Bool
  indexed : Bool
  rangeTest : Bool
  sameRoot : Bool

inductive Lookup where
  | failed
  | unknown
  | known (size : Nat)

inductive Route where
  | cancelled
  | fieldError
  | skipped
  | estimateError
  | fallback
  | direct

def route (d : Policy) (g : Guards) (n total : Nat) (lookup : Lookup) : Route :=
  if !g.entryPoll then .cancelled
  else if !g.fieldOk then .fieldError
  else if g.allowReads && g.indexed && g.rangeTest && !g.sameRoot && d.cutoff n total then
    match lookup with
    | .failed => .estimateError
    | .unknown => .fallback
    | .known size => if d.estimate n size then .direct else .fallback
  else .skipped

-- Each successful loan supplies the evaluation outcome on the chosen
-- field. None denotes an evaluation error. A failed loan is observed
-- before entering the callback.
inductive Loan where
  | failed
  | missing
  | live (actual : Nat) (bodyField : Option Bool)
  | archived (indexedField : Option Bool)

structure Row where
  id : Nat
  loan : Loan
  poll : Bool

inductive Failure where
  | source
  | cancelled
  | missing
  | identity
  | evaluation

def evaluate : Option Bool → Except Failure Bool
  | none => .error .evaluation
  | some b => .ok b

def inspect (row : Row) : Except Failure Bool :=
  match row.loan with
  | .failed => .error .source
  | .missing => if row.poll then .error .missing else .error .cancelled
  | .live actual field =>
    if !row.poll then .error .cancelled
    else if actual != row.id then .error .identity else evaluate field
  | .archived field => if row.poll then evaluate field else .error .cancelled

-- The first list records all attempted record reads, in order.
abbrev Trace := List Nat × Except Failure (List Nat)

def walk : List Row → Trace
  | [] => ([], .ok [])
  | row :: rest =>
    match inspect row with
    | .error f => ([row.id], .error f)
    | .ok keep =>
      let (reads, result) := walk rest
      (row.id :: reads, match result with
        | .error f => .error f
        | .ok ids => .ok (if keep then row.id :: ids else ids))

inductive Outcome where
  | routed (decision : Route)
  | prepareError
  | records (trace : Trace)

def run (d : Policy) (g : Guards) (total : Nat) (lookup : Lookup)
    (prepared : Bool) (rows : List Row) : Outcome :=
  match route d g rows.length total lookup with
  | .direct => if prepared then .records (walk rows) else .prepareError
  | other => .routed other

end Kasumi.GroupNarrow.Source
"""


if __name__ == "__main__":
    write_or_check("GroupNarrowSource", generate())
