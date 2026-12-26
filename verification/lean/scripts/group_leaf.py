#!/usr/bin/env python3
"""Check the stored posting callback, predicate tags and strict ID test."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # GroupRange and GroupRefill check the shared visit and resume exports.
    posting = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(posting, "pub fn by_value(kind: u8) -> u8"), "if kind >= 2 { 1 } else { 0 }")
    exactly(body(posting, "pub fn incomplete(available: u8, visited: u8) -> u8"),
            "if available == 0 && visited != 0 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_by_value(v0: u8) -> bool"),
            "v0 >= 2u8")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_by_value(v0: u8) -> u8"), """
        let mut v1: bool;
        let mut v2: u8;
        v1 = v0 >= 2u8;
        if v1 { v2 = 1u8; } else { v2 = 0u8; }
        return v2;
    """)
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_incomplete(v0: u8, v1: u8) -> u8"), """
        let mut v2: bool;
        let mut v3: bool;
        let mut v4: bool;
        let mut v5: u8;
        v2 = v0 == 0u8;
        if v2 { v4 = v1 != 0u8; v3 = v4; } else { v3 = false; }
        if v3 { v5 = 1u8; } else { v5 = 0u8; }
        return v5;
    """)
    rank = read(QUERY + "makoto/rank/src/rank.mkt")
    exactly(body(rank, "pub fn id(a: &[u8], b: &[u8]) -> u8"), """
        let mut i: usize = 0;
        while i < a.len() && i < b.len()
            invariant i <= a.len() && i <= b.len()
            invariant forall |j in 0..i| a[j] == b[j]
            invariant order(a, b, 0, a.len()) == order(a, b, i as int, a.len())
            decreases a.len() - i
        {
            if a[i] < b[i] { return 0; }
            if a[i] > b[i] { return 2; }
            i += 1;
        }
        if i < a.len() { return 2; }
        if i < b.len() { return 0; }
        1
    """)
    spec = read(QUERY + "makoto/rank/src/rank.spec.mkt")
    exactly(body(spec, "pub spec fn shorter(a: Seq<u8>, b: Seq<u8>) -> int"),
            "if a.len() < b.len() { 0 } else if a.len() == b.len() { 1 } else { 2 }")
    at(spec, """
        pub spec fn order(a: Seq<u8>, b: Seq<u8>, i: int, end: int) -> int
            decreases end - i
        {
            if end <= i { shorter(a, b) }
            else if i < 0 || a.len() <= i || b.len() <= i { shorter(a, b) }
            else if a[i] < b[i] { 0 }
            else if a[i] > b[i] { 2 }
            else { order(a, b, i + 1, end) }
        }
    """)
    at(spec, """
        pub fn id(a: &[u8], b: &[u8]) -> u8
            ensures result == order(a, b, 0, a.len())
            ensures result <= 2
            ensures result == 1 ==> a.len() == b.len()
            ensures result == 1 ==> forall |j in 0..a.len()| a[j] == b[j]
            ensures a.len() == 0 && b.len() > 0 ==> result == 0
            ensures a.len() > 0 && b.len() == 0 ==> result == 2
            ensures a.len() == 0 && b.len() == 0 ==> result == 1;
    """)
    exactly(body(read(QUERY + "makoto/rank/inline.rs"), """
        pub fn ordering_makoto_6kasumi_4rank_id(v0: &[u8], v1: &[u8]) -> ::core::cmp::Ordering
    """), "v0.cmp(v1)")


def check_binding():
    bridge = read(QUERY + "src/structured/posting.rs")
    at(bridge, "pub(crate) mod leaf;")
    exactly(body(bridge, "mod inline"), 'include!("../../makoto/posting/inline.rs");')
    at(read(QUERY + "src/rank.rs"), """
        #[cfg(any(feature = "makoto-rank", feature = "makoto-counts"))]
        #[allow(dead_code)]
        mod inline { include!("../makoto/rank/inline.rs"); }

        #[cfg(feature = "makoto-counts")]
        pub(crate) use inline::ordering_makoto_6kasumi_4rank_id as id_order;
    """)
    leaf = read(QUERY + "src/structured/posting/leaf.rs")
    at(leaf, '#[cfg(feature = "makoto-counts")] use super::inline; use crate::FieldPredicate;')
    for i, name in enumerate(("LIMIT", "MODE", "ORDER", "PARTIAL")):
        at(leaf, f"""
            #[cfg(feature = "makoto-counts")]
            pub(in crate::structured) const {name}: u8 = {1 << i};
        """)
    exactly(body(leaf, "fn kind(predicate: FieldPredicate<'_>) -> u8"), """
        match predicate {
            FieldPredicate::Exists(_) => 0,
            FieldPredicate::Equals { .. } => 1,
            FieldPredicate::Range { .. } => 2,
            FieldPredicate::In { .. } => 3,
        }
    """)
    at(leaf, """
        #[derive(Clone, Copy, Default)]
        pub(in crate::structured) struct Policy {
            #[cfg(feature = "makoto-counts")]
            pub(super) rust: u8,
        }
    """)
    exactly(body(leaf, "impl Policy"), """
        #[inline]
        pub(in crate::structured) fn current() -> Self {
            #[cfg(all(test, feature = "makoto-counts"))]
            {
                use crate::paired_bench::{
                    CountLeafLimit, CountLeafMode, CountLeafOrder, CountLeafPartial, Counts, reference,
                };
                let rust = match reference() {
                    Some(Counts) => u8::MAX,
                    Some(CountLeafLimit) => LIMIT,
                    Some(CountLeafMode) => MODE,
                    Some(CountLeafOrder) => ORDER,
                    Some(CountLeafPartial) => PARTIAL,
                    _ => 0,
                };
                Self { rust }
            }
            #[cfg(not(all(test, feature = "makoto-counts")))]
            Self::default()
        }

        #[inline]
        pub(in crate::structured) fn by_value(self, predicate: FieldPredicate<'_>) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & MODE == 0 {
                return inline::predicate_makoto_6kasumi_7posting_by_value(kind(predicate));
            }
            matches!(predicate, FieldPredicate::Range { .. } | FieldPredicate::In { .. })
        }

        #[inline]
        pub(in crate::structured) fn fits(self, size: usize, cap: usize) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & LIMIT == 0 {
                return inline::predicate_makoto_6kasumi_7posting_visit(size as u64, cap as u64);
            }
            size < cap
        }

        #[inline]
        pub(in crate::structured) fn before(self, previous: &str, id: &str) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & ORDER == 0 {
                let order = crate::rank::id_order(previous.as_bytes(), id.as_bytes());
                return inline::order_makoto_6kasumi_7posting_resume(order);
            }
            previous < id
        }

        #[inline]
        pub(in crate::structured) fn incomplete(self, available: bool, visited: bool) -> bool {
            #[cfg(feature = "makoto-counts")]
            if self.rust & PARTIAL == 0 {
                return inline::makoto_6kasumi_7posting_incomplete(available.into(), visited.into()) == 1;
            }
            !available && visited
        }
    """)


def check_walk():
    host = read(QUERY + "src/structured.rs")
    at(host, "use posting::leaf;")
    exactly(body(host, """
        fn stored_leaf<S: DocumentSource + ?Sized, W: crate::QueryWorkspace>(
            &self, source: &S, node: &Node<'_>, restrict: Option<&IdSet>, cap: usize,
            cancellation: &QueryCancellation, memory: &mut crate::QueryMemory<W>,
        ) -> ReadResult<Option<IdSet>, S::Failure>
    """), """
        let Node::Leaf { path, test } = node else { return Ok(None); };
        let Some((field, (_, index))) = self.fields.iter().enumerate()
            .find(|(_, (key, _))| key.as_str() == *path)
        else { return Ok(None); };
        let predicate = match test {
            Test::Exists(present) => crate::FieldPredicate::Exists(*present),
            Test::Eq(value) | Test::Contains(value) => crate::FieldPredicate::Equals {
                value, kind: index.kind,
            },
            Test::Range { lower, upper } => crate::FieldPredicate::Range {
                lower: *lower, upper: *upper, kind: index.kind,
            },
            Test::In(values) => crate::FieldPredicate::In { values, kind: index.kind, },
        };
        let policy = leaf::Policy::current();
        #[cfg(all(test, feature = "makoto-counts"))]
        leaf::observe(leaf::MODE);
        let ordered_by_value = policy.by_value(predicate);
        let mut ids = IdSet::new();
        let mut visited = false;
        let available = source.visit_field_posting(field, predicate, cancellation, |id| {
            cancellation.check()?;
            visited = true;
            if restrict.is_some_and(|ids| !ids.contains(id)) { return Ok(()); }
            #[cfg(all(test, feature = "makoto-counts"))]
            leaf::observe(leaf::LIMIT);
            if !policy.fits(ids.len(), cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            reserve_posting_id(memory, id)?;
            let invalid_order = if ordered_by_value {
                ids.contains(id)
            } else {
                ids.get_max().is_some_and(|previous: &Arc<str>| {
                    #[cfg(all(test, feature = "makoto-counts"))]
                    leaf::observe(leaf::ORDER);
                    !policy.before(previous, id)
                })
            };
            if invalid_order {
                return Err(Error::new(ErrorCode::Corruption, "unordered field postings", ));
            }
            ids.insert(self.ids.get(id).cloned().unwrap_or_else(|| Arc::from(id)));
            Ok(())
        })?;
        #[cfg(all(test, feature = "makoto-counts"))]
        leaf::observe(leaf::PARTIAL);
        if policy.incomplete(available, visited) {
            return Err(Error::new(ErrorCode::Corruption, "partial field postings").into());
        }
        Ok(available.then_some(ids))
    """)


def generate():
    check_decisions()
    check_binding()
    check_walk()
    return """-- Checked against the stored leaf callback, posting policy and ID ordering.
import Kasumi.GroupStored
import Kasumi.GroupRefill

namespace Kasumi.GroupLeaf.Source
open GroupCandidate.Source (Ids)
open GroupStored.Source (Batch Child Failure Result)

inductive Kind where
  | existsKey | equals | range | member

def tag : Kind → UInt8
  | .existsKey => 0
  | .equals => 1
  | .range => 2
  | .member => 3

def byValue (kind : UInt8) : UInt8 := if kind ≥ 2 then 1 else 0

def incomplete (available visited : UInt8) : UInt8 :=
  if available = 0 ∧ visited ≠ 0 then 1 else 0

def inlineMode (kind : UInt8) : Bool := kind ≥ 2

def inlineIncomplete (available visited : UInt8) : UInt8 :=
  let reject := if available == 0 then visited != 0 else false
  if reject then 1 else 0

-- Each recursive call removes one pair of equal bytes from the front.
abbrev Bytes := List (Fin 256)

def idTag : Bytes → Bytes → UInt8
  | [], [] => 1
  | [], _ :: _ => 0
  | _ :: _, [] => 2
  | a :: xs, b :: ys =>
    if a < b then 0 else if a > b then 2 else idTag xs ys

-- The executable loop entered with index i.
def idFrom (a b : Bytes) (i : Nat) : UInt8 :=
  if h : i < a.length ∧ i < b.length then
    if a[i]'h.1 < b[i]'h.2 then 0
    else if a[i]'h.1 > b[i]'h.2 then 2
    else idFrom a b (i + 1)
  else if i < a.length then 2 else if i < b.length then 0 else 1
termination_by a.length - i

-- The recursive functions in the Makoto contract. Its integers are
-- unbounded and can be negative.
def shorter (a b : Bytes) : Int :=
  if a.length < b.length then 0 else if a.length = b.length then 1 else 2

def order (a b : Bytes) (i stop : Int) : Int :=
  if stop ≤ i then shorter a b
  else if h : i < 0 ∨ a.length ≤ i ∨ b.length ≤ i then shorter a b
  else
    have ha : i.toNat < a.length := by omega
    have hb : i.toNat < b.length := by omega
    if a[i.toNat] < b[i.toNat] then 0
    else if a[i.toNat] > b[i.toNat] then 2
    else order a b (i + 1) stop
termination_by (stop - i).toNat

structure Policy where
  fits : Nat → Nat → Bool
  mode : Kind → Bool
  before : Nat → Nat → Bool
  corrupt : Bool → Bool → Bool

def makoto : Policy where
  fits := GroupRange.Source.makoto.allow
  mode k := byValue (tag k) == 1
  before x y := GroupRefill.Source.makoto.keep (compare x y)
  corrupt a v := incomplete a.toUInt8 v.toUInt8 == 1

def rust : Policy where
  fits size cap := size < cap
  mode k := match k with
    | .range | .member => true
    | _ => false
  before x y := x < y
  corrupt a v := !a && v

def choose (mask : UInt8) : Policy where
  fits := if mask &&& 1 == 0 then makoto.fits else rust.fits
  mode := if mask &&& 2 == 0 then makoto.mode else rust.mode
  before := if mask &&& 4 == 0 then makoto.before else rust.before
  corrupt := if mask &&& 8 == 0 then makoto.corrupt else rust.corrupt

-- One resolved field. The callback observes ID ranks in source order.
-- Reservations receive the visit index, ID and current live byte count.
structure Stream where
  kind : Kind
  rows : Ids
  poll : Nat → Bool
  reserve : Nat → Nat → Nat → Except Failure Nat
  finish : Except Failure Bool

def kept (r : Option Ids) (x : Nat) : Bool := r.all fun ids => ids.contains x

def invalid (d : Policy) (value : Bool) (held : Ids) (x : Nat) : Bool :=
  if value then held.contains x else held.max?.any fun prev => !d.before prev x

def walk (d : Policy) (s : Stream) (value : Bool) (r : Option Ids) (cap base i : Nat)
    (p : Batch) : Ids → Except Failure Batch
  | [] => .ok p
  | x :: xs =>
    if s.poll i then
      if kept r x then
        if d.fits p.ids.length cap then
          match s.reserve i x (base + p.bytes) with
          | .error e => .error e
          | .ok n =>
            if invalid d value p.ids x then .error .unordered
            else walk d s value r cap base (i + 1) ⟨x :: p.ids, p.bytes + n⟩ xs
        else .error .budget
      else walk d s value r cap base (i + 1) p xs
    else .error .cancelled

def finish (d : Policy) (visited : Bool) (p : Batch) : Except Failure Bool → Result
  | .error e => .error e
  | .ok available =>
    if d.corrupt available visited then .error .incomplete
    else if available then .ok (some p) else .ok none

-- On success every callback was reached, including any filtered rows.
def leaf (d : Policy) (s : Stream) (cap : Nat) : Child := fun r base =>
  match walk d s (d.mode s.kind) r cap base 0 ⟨[], 0⟩ s.rows with
  | .error e => .error e
  | .ok p => finish d (!s.rows.isEmpty) p s.finish

end Kasumi.GroupLeaf.Source
"""


if __name__ == "__main__":
    write_or_check("GroupLeafSource", generate())
