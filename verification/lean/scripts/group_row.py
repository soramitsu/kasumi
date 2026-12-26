#!/usr/bin/env python3
"""Check batched scalar row counts and the bounded complement probe."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    # group_range.py covers rows and over, including their inline forms.
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn batch(visited: u64) -> u8"),
            "if visited < 32 { 1 } else { 0 }")
    exactly(body(src, "pub fn route(upper: u8, lower: u8) -> u8"), """
        if upper == 1 {
            return 1;
        }
        if lower == 1 { 2 } else { 0 }
    """)
    exactly(body(src, "pub fn edge(visited: u64) -> u8"),
            "if visited < 8 { 1 } else { 0 }")
    exactly(body(src, "pub fn present(order: u8) -> u8"),
            "if order == 2 { 1 } else { 0 }")
    exactly(body(src, "pub fn net(present: u64, nulls: u64, outside: u64) -> u64"), """
        if nulls > present {
            return 0;
        }
        let rows = present - nulls;
        if outside > rows {
            return 0;
        }
        rows - outside
    """)
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_batch(v0: u64) -> bool"),
            "v0 < 32u64")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_route(v0: u8, v1: u8) -> u8"), """
        let mut v2: bool;
        let mut v3: bool;
        let mut v4: u8;
        v2 = v0 == 1u8;
        if v2 {
            return 1u8;
        }
        v3 = v1 == 1u8;
        if v3 {
            v4 = 2u8;
        }
        else {
            v4 = 0u8;
        }
        return v4;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_edge(v0: u64) -> bool"),
            "v0 < 8u64")
    exactly(body(inline, """pub fn order_makoto_6kasumi_7posting_present(
            order: ::core::cmp::Ordering) -> bool"""),
            "order.is_gt()")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_net(v0: u64, v1: u64, v2: u64) -> u64"), """
        let mut v3: bool;
        let mut v4: u64;
        let mut v5: bool;
        let mut v6: u64;
        v3 = v1 > v0;
        if v3 {
            return 0u64;
        }
        v4 = (v0).wrapping_sub(v1);
        v5 = v2 > v4;
        if v5 {
            return 0u64;
        }
        v6 = (v4).wrapping_sub(v2);
        return v6;
    """)


def check_binding():
    bridge = read(QUERY + "src/structured/posting.rs")
    # Check both selector defaults and all eight benchmark overrides.
    at(bridge, """
        #[derive(Clone, Copy, Default)]
        pub(super) struct RowPolicy {
            #[cfg(feature = "makoto-counts")] rust_batch: bool,
            #[cfg(feature = "makoto-counts")] rust_sum: bool,
            #[cfg(feature = "makoto-counts")] rust_limit: bool,
            #[cfg(feature = "makoto-counts")] rust_route: bool,
            #[cfg(feature = "makoto-counts")] rust_edge: bool,
            #[cfg(feature = "makoto-counts")] rust_present: bool,
            #[cfg(feature = "makoto-counts")] rust_outside: bool,
            #[cfg(feature = "makoto-counts")] rust_net: bool,
        }

        impl RowPolicy {
            #[inline]
            pub(super) fn current() -> Self {
                #[cfg(all(test, feature = "makoto-counts"))]
                {
                    use crate::paired_bench::{
                        CountRowBatch, CountRowEdge, CountRowLimit, CountRowNet, CountRowOutside,
                        CountRowPresent, CountRowRoute, CountRowSum, Counts, reference,
                    };
                    let component = reference();
                    Self {
                        rust_batch: matches!(component, Some(Counts | CountRowBatch)),
                        rust_sum: matches!(component, Some(Counts | CountRowSum)),
                        rust_limit: matches!(component, Some(Counts | CountRowLimit)),
                        rust_route: matches!(component, Some(Counts | CountRowRoute)),
                        rust_edge: matches!(component, Some(Counts | CountRowEdge)),
                        rust_present: matches!(component, Some(Counts | CountRowPresent)),
                        rust_outside: matches!(component, Some(Counts | CountRowOutside)),
                        rust_net: matches!(component, Some(Counts | CountRowNet)),
                    }
                }
                #[cfg(not(all(test, feature = "makoto-counts")))]
                Self::default()
            }

            #[inline]
            pub(super) fn batch(self, visited: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_batch {
                    return inline::predicate_makoto_6kasumi_7posting_batch(visited as u64);
                }
                visited < 32
            }

            #[inline]
            pub(super) fn sum(self, total: usize, length: usize) -> usize {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_sum {
                    return Self::add(total, length);
                }
                total + length
            }

            #[inline]
            pub(super) fn limit(self, total: usize, cap: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_limit {
                    return inline::predicate_makoto_6kasumi_7posting_over(total as u64, cap as u64);
                }
                total > cap
            }

            #[inline]
            pub(super) fn route(self, upper: bool, lower: bool) -> u8 {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_route {
                    return inline::makoto_6kasumi_7posting_route(u8::from(upper), u8::from(lower));
                }
                if upper {
                    1
                } else if lower {
                    2
                } else {
                    0
                }
            }

            #[inline]
            pub(super) fn edge(self, visited: usize) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_edge {
                    return inline::predicate_makoto_6kasumi_7posting_edge(visited as u64);
                }
                visited < 8
            }

            #[inline]
            pub(super) fn present(self, order: Ordering) -> bool {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_present {
                    return inline::order_makoto_6kasumi_7posting_present(order);
                }
                order.is_gt()
            }

            #[inline]
            pub(super) fn outside(self, total: usize, length: usize) -> usize {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_outside {
                    return Self::add(total, length);
                }
                total + length
            }

            #[cfg(feature = "makoto-counts")]
            #[inline]
            fn add(total: usize, length: usize) -> usize {
                let (sum, overflow) =
                    inline::overflowing_makoto_6kasumi_7posting_rows(total as u64, length as u64);
                debug_assert!(!overflow);
                sum as usize
            }

            #[inline]
            pub(super) fn net(self, present: usize, nulls: usize, outside: usize) -> usize {
                #[cfg(feature = "makoto-counts")]
                if !self.rust_net {
                    return inline::makoto_6kasumi_7posting_net(present as u64, nulls as u64, outside as u64)
                        as usize;
                }
                present - nulls - outside
            }
        }
    """)


def generate():
    check_decisions()
    check_binding()
    host = read(QUERY + "src/structured.rs")
    exactly(body(host, """fn row_count(
            &self, cap: usize, cancellation: &QueryCancellation) -> Result<usize>"""), """
        cancellation.check()?;
        let Some(bounds) = &self.bounds else {
            return Ok(0);
        };
        let policy = posting::RowPolicy::current();
        let charge = |rows| {
            cancellation.check()?;
            if policy.limit(rows, cap) {
                return Err(exhausted("query candidate budget exceeded"));
            }
            Ok(())
        };
        let entries = &self.field.entries;
        let (lower, upper) = (bounds.0.as_ref(), bounds.1.as_ref());
        let mut postings = entries.range::<_, Scalar>((lower, upper));
        let mut rows = 0;
        let mut route = policy.route(
            matches!(upper, Bound::Unbounded),
            matches!(lower, Bound::Excluded(Scalar::Null)),
        );
        #[cfg(all(test, feature = "makoto-counts"))]
        posting::observe_row(posting::Row::Scan);
        loop {
            let mut last = None;
            let mut visited = 0;
            while policy.batch(visited) {
                let Some((key, posting)) = postings.next() else {
                    charge(rows)?;
                    return Ok(rows);
                };
                rows = policy.sum(rows, posting.len());
                last = Some(key);
                visited += 1;
            }
            charge(rows)?;
            if route != 0 {
                drop(postings);
                let outside = if route == 1 {
                    Self::excluded_tail(entries.iter(), bounds, policy)
                } else {
                    Self::excluded_tail(entries.iter().rev(), bounds, policy)
                };
                #[cfg(all(test, feature = "makoto-counts"))]
                posting::observe_row(posting::Row::Tail(route, outside));
                if let Some(outside) = outside {
                    let nulls = entries.get(&Scalar::Null).map_or(0, Posting::len);
                    let count = policy.net(self.field.present.len(), nulls, outside);
                    charge(count)?;
                    return Ok(count);
                }
                route = 0;
                postings = entries
                    .range::<_, Scalar>((Bound::Excluded(last.expect("one full batch")), upper));
            }
        }
    """)
    exactly(body(host, """fn excluded_tail(
            mut edge: impl Iterator<Item = (&'a Scalar, &'a Posting)>,
            bounds: &(Bound<Scalar>, Bound<Scalar>), policy: posting::RowPolicy,
    ) -> Option<usize>"""), """
        let mut rows = 0;
        let mut visited = 0;
        while policy.edge(visited) {
            let Some((key, posting)) = edge.next() else {
                return Some(rows);
            };
            if policy.present(key.cmp(&Scalar::Null)) {
                if bounds.contains(key) {
                    return Some(rows);
                }
                rows = policy.outside(rows, posting.len());
            }
            visited += 1;
        }
        None
    """)
    return """\
-- Checked against ScalarRange::row_count, excluded_tail, the Makoto
-- posting module, generated inline Rust and the policy binding.
import Kasumi.GroupRange
import Kasumi.GroupRefill

namespace Kasumi.GroupRow.Source
open GroupProbe.Source (Failure)

def batch (i : Nat) : UInt8 := if i < 32 then 1 else 0
def edge (i : Nat) : UInt8 := if i < 8 then 1 else 0
def route (upper lower : UInt8) : UInt8 :=
  if upper == 1 then 1 else if lower == 1 then 2 else 0
def present (tag : UInt8) : UInt8 := if tag == 2 then 1 else 0
def net (size nulls outside : Nat) : Nat :=
  if nulls > size then 0 else if outside > size - nulls then 0 else size - nulls - outside

def inlineBatch (i : UInt64) : Bool := i < 32
def inlineEdge (i : UInt64) : Bool := i < 8
def inlinePresent (ord : Ordering) : Bool := ord == .gt

def inlineNet (size nulls outside : UInt64) : UInt64 :=
  if nulls > size then 0 else
    let rows := size - nulls
    if outside > rows then 0 else rows - outside

structure Policy where
  more : Nat → Bool
  add : Nat → Nat → Nat
  reject : Nat → Nat → Bool
  direction : Bool → Bool → UInt8
  probe : Nat → Bool
  above : Ordering → Bool
  extend : Nat → Nat → Nat
  subtract : Nat → Nat → Nat → Nat

def makoto : Policy where
  more i := batch i == 1
  add := GroupRange.Source.makoto.add
  reject := GroupRange.Source.makoto.reject
  direction hi lo := route hi.toUInt8 lo.toUInt8
  probe i := edge i == 1
  above ord := present (GroupRefill.Source.tag ord) == 1
  extend := GroupRange.Source.makoto.add
  subtract := net

def rust : Policy where
  more i := i < 32
  add := Nat.add
  reject n cap := n > cap
  direction hi lo := if hi then 1 else if lo then 2 else 0
  probe i := i < 8
  above ord := ord == .gt
  extend := Nat.add
  subtract n z m := n - z - m

-- Observations at each key in the ordered dictionary. Only a key
-- strictly greater than null can contribute or terminate the probe.
structure Key where
  order : Ordering
  hit : Bool
  rows : Nat

structure Window where
  upper : Bool
  lower : Bool
  entries : List Key
  size : Nat
  nulls : Nat

def excluded (d : Policy) (i n : Nat) : List Key → Option Nat
  | [] => if d.probe i then some n else none
  | k :: ks =>
    if d.probe i then
      if d.above k.order then
        if k.hit then some n
        else excluded d (i+1) (d.extend n k.rows) ks
      else excluded d (i+1) n ks
    else none

def shortcut (d : Policy) (w : Window) : Option Nat :=
  let dir := d.direction w.upper w.lower
  if dir == 0 then none else
    let keys := if dir == 1 then w.entries else w.entries.reverse
    (excluded d 0 0 keys).map (d.subtract w.size w.nulls)

-- Cumulative counts at cancellation checkpoints. A full last batch
-- has both a boundary poll and a separate exhaustion poll.
def chunks (d : Policy) (i n : Nat) : List Nat → List Nat
  | [] => if d.more i then [n] else [n, n]
  | p :: ps =>
    if d.more i then chunks d (i+1) (d.add n p) ps
    else n :: chunks d 1 (d.add n p) ps

-- The tail can replace the continuation exactly once, following a
-- complete batch. Only the prefix up to a failed checkpoint is used.
def charges (d : Policy) (w : Window) (ps : List Nat) : List Nat :=
  match chunks d 0 0 ps with
  | n :: m :: ms => n :: (shortcut d w).elim (m :: ms) (fun total => [total])
  | ns => ns

def run (d : Policy) (cap : Nat) (poll : Nat → Bool) (j : Nat) :
    List Nat → Except Failure Nat
  | [] => .ok 0
  | n :: ns =>
    if poll j then
      if d.reject n cap then .error .budget
      else if ns.isEmpty then .ok n else run d cap poll (j+1) ns
    else .error .cancelled

def rowCount (d : Policy) (cap : Nat) (poll : Nat → Bool)
    (bounds : Option Window) (ps : List Nat) : Except Failure Nat :=
  if poll 0 then
    match bounds with
    | none => .ok 0
    | some w => run d cap poll 1 (charges d w ps)
  else .error .cancelled

end Kasumi.GroupRow.Source

"""


if __name__ == "__main__":
    write_or_check("GroupRowSource", generate())
