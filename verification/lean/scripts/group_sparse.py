#!/usr/bin/env python3
"""Check the sparse scalar range decisions, candidate cap and page walk."""

from group_posting import SPARSE_ENTRY
from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/sparse/src/sparse.mkt")
    exactly(body(src, "pub fn cutoff(universe: u64) -> u64"), """
        let whole = universe / 8;
        if universe % 8 == 0 { whole } else { whole + 1 }
    """)
    exactly(body(src, "pub fn single(rows: u64, cutoff: u64) -> u8"),
            "if rows >= 2 && rows < cutoff { 1 } else { 0 }")
    exactly(body(src, "pub fn below(rows: u64, cutoff: u64) -> u8"),
            "if rows < cutoff { 1 } else { 0 }")
    exactly(body(src, "pub fn multiple(values: u64, rows: u64) -> u8"),
            "if values != 0 && values <= rows / 2 { 1 } else { 0 }")

    inline = read(QUERY + "makoto/sparse/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_cutoff(v0: u64) -> u64"), """
        let mut v1: u64; let mut v2: u64; let mut v3: bool; let mut v4: u64;
        v1 = v0 / 8u64;
        v2 = v0 % 8u64;
        v3 = v2 == 0u64;
        if v3 { v4 = v1; } else { v4 = (v1).wrapping_add(1u64); }
        return v4;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_single(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: bool; let mut v5: u8;
        v2 = v0 >= 2u64;
        if v2 { v4 = v0 < v1; v3 = v4; } else { v3 = false; }
        if v3 { v5 = 1u8; } else { v5 = 0u8; }
        return v5;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_6sparse_below(v0: u64, v1: u64) -> bool"),
            "v0 < v1")
    exactly(body(inline, "pub fn makoto_6kasumi_6sparse_multiple(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u64; let mut v5: bool; let mut v6: u8;
        v2 = v0 != 0u64;
        if v2 { v4 = v1 / 2u64; v5 = v0 <= v4; v3 = v5; } else { v3 = false; }
        if v3 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)


def check_binding():
    bridge = read(QUERY + "src/structured/sparse.rs")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/sparse/inline.rs");')
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct Policy {
            #[cfg(feature = "makoto-counts")] rust_cutoff: bool,
            #[cfg(feature = "makoto-counts")] rust_single: bool,
            #[cfg(feature = "makoto-counts")] rust_below: bool,
            #[cfg(feature = "makoto-counts")] rust_multiple: bool,
        }
    """)
    bridge = body(bridge, "impl Policy")
    exactly(body(bridge, "fn current() -> Self"), """
        #[cfg(all(test, feature = "makoto-counts"))] {
            use crate::paired_bench::{
                CountSparseBelow, CountSparseCutoff, CountSparseMultiple, CountSparseSingle,
                Counts, reference,
            };
            let component = reference();
            Self {
                rust_cutoff: matches!(component, Some(Counts | CountSparseCutoff)),
                rust_single: matches!(component, Some(Counts | CountSparseSingle)),
                rust_below: matches!(component, Some(Counts | CountSparseBelow)),
                rust_multiple: matches!(component, Some(Counts | CountSparseMultiple)),
            }
        }
        #[cfg(not(all(test, feature = "makoto-counts")))]
        Self::default()
    """)

    def policy(name, args, result, reference, generated):
        exactly(body(bridge, f"fn {name}(self, {args}) -> {result}"), f"""
            #[cfg(feature = "makoto-counts")]
            if !self.rust_{name} {{
                return inline::{generated};
            }}
            {reference}
        """)

    policy("cutoff", "universe: usize", "usize",
           "universe.div_ceil(8)", "makoto_6kasumi_6sparse_cutoff(universe as u64) as usize")
    policy("single", "rows: usize, cutoff: usize", "bool",
           "rows >= 2 && rows < cutoff",
           "makoto_6kasumi_6sparse_single(rows as u64, cutoff as u64) == 1")
    policy("below", "rows: usize, cutoff: usize", "bool",
           "rows < cutoff", "predicate_makoto_6kasumi_6sparse_below(rows as u64, cutoff as u64)")
    policy("multiple", "values: usize, rows: usize", "bool",
           "values != 0 && values <= rows / 2",
           "makoto_6kasumi_6sparse_multiple(values as u64, rows as u64) == 1")


def check_walk():
    host = read(QUERY + "src/structured.rs")
    exactly(body(host, "fn len(&self) -> usize"), """
        match self {
            Self::One(_) => 1,
            Self::Many(ids) => ids.len(),
        }
    """)
    exactly(body(host, "fn check_size(size: usize, limit: usize) -> Result<()>"), """
        if size > limit { Err(exhausted("query candidate budget exceeded")) } else { Ok(()) }
    """)
    at(host, "const POSTINGS_PER_PAGE: usize = 128;")
    exactly(body(host, """fn sparse_run_postings<'a, W: crate::QueryWorkspace>(
        &'a self, filter: &Node<'_>, cap: usize, cancellation: &QueryCancellation,
        memory: &mut crate::QueryMemory<W>,
    ) -> Result<Option<(usize, GroupPostings<'a>)>>"""), SPARSE_ENTRY + """
        memory.scope(|memory| {
            if let Err(error) = memory.reserve(crate::workspace::imbl_iterator_bytes()?) {
                cancellation.check()?;
                return if error.code == kasumi_types::ErrorCode::ResourceExhausted {
                    Ok((None, 0))
                } else { Err(error) };
            }
            let Some((lower, upper)) = range.bounds.as_ref() else { return Ok((None, 0)); };
            let prefix = {
                let mut entries = range.field.entries
                    .range::<_, Scalar>((lower.as_ref(), Bound::Unbounded))
                    .take_while(|(key, _)| (Bound::Unbounded, upper.as_ref()).contains(key))
                    .fuse();
                std::array::from_fn::<_, 4, _>(|_| entries.next())
            };
            let policy = sparse::Policy::current();
            let cutoff = policy.cutoff(self.ids.len());
            if prefix[1].is_none() {
                let Some((_, posting)) = prefix[0] else { return Ok((None, 0)); };
                cancellation.check()?;
                let rows = posting.len();
                check_size(rows, cap)?;
                let accepted = policy.single(rows, cutoff);
                #[cfg(all(test, feature = "makoto-counts"))]
                sparse::observe(rows, 1, accepted);
                let single = accepted.then_some((rows, GroupPostings::Single(Some(posting))));
                return Ok((single, 0));
            }
            let mut page = [None; POSTINGS_PER_PAGE];
            let mut rows = 0;
            let mut values = 0;
            let mut sparse = |posting: &Posting| -> Result<bool> {
                cancellation.check()?;
                rows += posting.len();
                check_size(rows, cap)?;
                values += 1;
                let below = policy.below(rows, cutoff);
                #[cfg(all(test, feature = "makoto-counts"))]
                if !below { sparse::observe(rows, values, false); }
                Ok(below)
            };
            let tail = prefix.last().copied().flatten().map(|(last, _)| {
                range.field.entries.range::<_, Scalar>((Bound::Excluded(last), upper.as_ref()))
            });
            let mut entries = prefix.into_iter().flatten().chain(tail.into_iter().flatten());
            let mut after = None;
            for (slot, (key, posting)) in page.iter_mut().zip(&mut entries) {
                if !sparse(posting)? { return Ok((None, 0)); }
                *slot = Some(posting);
                after = Some(key);
            }
            let mut last = None;
            for (key, posting) in entries {
                if !sparse(posting)? { return Ok((None, 0)); }
                last = Some(key);
            }
            let accepted = policy.multiple(values, rows);
            #[cfg(all(test, feature = "makoto-counts"))]
            sparse::observe(rows, values, accepted);
            if !accepted { return Ok((None, 0)); }
            Ok((
                Some((
                    rows, GroupPostings::Page(PostingPage {
                        page: page.into_iter(),
                        tail: after.zip(last).map(|(after, last)| (range.field, after, last)),
                    }),
                )), 0,
            ))
        })
    """)
    caller = body(read(QUERY + "src/lib.rs"), "fn collect_groups<")
    at(caller, """
        && let Some((matched, postings)) = structured.sparse_run_postings(
            filter, limits.max_query_candidates, cancellation, memory,
        )?
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against Makoto sparse, the generated inline functions,
-- structured/sparse.rs and Structured::sparse_run_postings.
import Std

namespace Kasumi.GroupSparse.Source

def cutoff (size : Nat) : Nat :=
  if size % 8 = 0 then size / 8 else size / 8 + 1
def single (rows limit : Nat) : UInt8 := if rows ≥ 2 ∧ rows < limit then 1 else 0
def below (rows limit : Nat) : UInt8 := if rows < limit then 1 else 0
def multiple (values rows : Nat) : UInt8 :=
  if values ≠ 0 ∧ values ≤ rows / 2 then 1 else 0

def inlineCutoff (size : UInt64) : UInt64 :=
  if size % 8 == 0 then size / 8 else size / 8 + 1
def inlineSingle (rows limit : UInt64) : UInt8 :=
  if rows ≥ 2 && rows < limit then 1 else 0
def inlineBelow (rows limit : UInt64) : Bool := rows < limit
def inlineMultiple (values rows : UInt64) : UInt8 :=
  if values != 0 && values ≤ rows / 2 then 1 else 0

structure Decisions where
  limit : Nat → Nat
  one : Nat → Nat → Bool
  more : Nat → Nat → Bool
  accept : Nat → Nat → Bool

def makoto : Decisions where
  limit := cutoff
  one n k := single n k == 1
  more n k := below n k == 1
  accept v n := multiple v n == 1

def rust : Decisions where
  limit n := (n + 7) / 8
  one n k := n ≥ 2 && n < k
  more n k := n < k
  accept v n := !(v == 0 || v > n / 2)

inductive Outcome where
  | fallback
  | cancelled (prior : Nat)
  | overCap (prior rows : Nat)
  | accepted (rows : Nat)

-- Lengths of the ordered scalar postings after range and workspace
-- setup. The same step visits the retained page and the remaining keys.
-- poll i is the check just before the posting with zero-based index i.
def walk (d : Decisions) (limit cap : Nat) (poll : Nat → Bool)
    (values rows : Nat) : List Nat → Outcome
  | [] => if d.accept values rows then .accepted rows else .fallback
  | n :: ns =>
    if poll values then
      let total := rows + n
      if total > cap then .overCap values total
      else if d.more total limit then walk d limit cap poll (values + 1) total ns
      else .fallback
    else .cancelled values

def select (d : Decisions) (size cap : Nat) (poll : Nat → Bool)
    (lengths : List Nat) : Outcome :=
  let limit := d.limit size
  match lengths with
  | [] => .fallback
  | [n] =>
    if poll 0 then
      if n > cap then .overCap 0 n
      else if d.one n limit then .accepted n
      else .fallback
    else .cancelled 0
  | _ :: _ :: _ => walk d limit cap poll 0 0 lengths

end Kasumi.GroupSparse.Source
"""


if __name__ == "__main__":
    write_or_check("GroupSparseSource", generate())
