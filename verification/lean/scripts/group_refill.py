#!/usr/bin/env python3
"""Check posting page capacity, strict resume, range bounds and iterator steps."""

from group_request import QUERY
from mutation import exactly
from publication import at
from rust_source import body, read, write_or_check


def check_decisions():
    src = read(QUERY + "makoto/posting/src/posting.mkt")
    exactly(body(src, "pub fn full(slot: u64, capacity: u64) -> u8"),
            "if slot < capacity && slot + 1 == capacity { 1 } else { 0 }")
    exactly(body(src, "pub fn resume(order: u8) -> u8"),
            "if order == 0 { 1 } else { 0 }")
    inline = read(QUERY + "makoto/posting/inline.rs")
    exactly(body(inline, "pub fn makoto_6kasumi_7posting_full(v0: u64, v1: u64) -> u8"), """
        let mut v2: bool; let mut v3: bool; let mut v4: u64; let mut v5: bool; let mut v6: u8;
        v2 = v0 < v1;
        if v2 {
            v4 = (v0).wrapping_add(1u64);
            v5 = v4 == v1;
            v3 = v5;
        } else { v3 = false; }
        if v3 { v6 = 1u8; } else { v6 = 0u8; }
        return v6;
    """)
    exactly(body(inline, "pub fn predicate_makoto_6kasumi_7posting_resume(v0: u8) -> bool"),
            "v0 == 0u8")
    exactly(body(inline, "pub mod slot_makoto_6kasumi_7posting_full"), """
        #[derive(Clone, Copy)]
        #[repr(transparent)]
        pub struct Slot(u64);
        impl Slot {
            #[inline(always)]
            pub fn new(index: u64) -> Option<Self> {
                (index < 18446744073709551615u64).then_some(Self(index))
            }
            #[inline(always)]
            pub fn index(self) -> u64 { self.0 }
            #[inline(always)]
            pub fn advance(self) -> u64 { self.0 + 1 }
        }
    """)
    exactly(body(inline, "impl slot_makoto_6kasumi_7posting_full::Slot"), """
        #[inline(always)]
        pub fn precedes(self, end: u64) -> bool { self.advance() == end }
        #[inline(always)]
        pub fn check<const N: usize>(pairs: [(u64, u64); N]) -> [bool; N] {
            let mut results = [false; N];
            #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
            if N == 2 || N == 4 {
                use ::core::arch::aarch64::*;
                unsafe {
                    let lanes = |i: usize| {
                        let a = vcombine_u64(vcreate_u64(pairs[i].0), vcreate_u64(pairs[i + 1].0));
                        let b = vcombine_u64(vcreate_u64(pairs[i].1), vcreate_u64(pairs[i + 1].1));
                        let one = vdupq_n_u64(1);
                        let hit = vceqq_u64(vqsubq_u64(b, a), one);
                        vreinterpretq_u8_u64(hit)
                    };
                    let low = lanes(0);
                    if N == 2 {
                        let packed = vshr_n_u8::<7>(vqtbl1_u8(low, vcreate_u8(0x0f07)));
                        let bytes = vget_lane_u16::<0>(vreinterpret_u16_u8(packed)).to_le_bytes();
                        results[0] = bytes[0] != 0;
                        results[1] = bytes[1] != 0;
                    } else {
                        let both = uint8x16x2_t(low, lanes(2));
                        let packed = vshr_n_u8::<7>(vqtbl2_u8(both, vcreate_u8(0x1f17_0f07)));
                        let bytes = vget_lane_u32::<0>(vreinterpret_u32_u8(packed)).to_le_bytes();
                        results[0] = bytes[0] != 0;
                        results[1] = bytes[1] != 0;
                        results[2] = bytes[2] != 0;
                        results[3] = bytes[3] != 0;
                    }
                }
                return results;
            }
            let width = if N == 4 || N == 8 { N / 2 } else if N > 32 && N.is_multiple_of(16) { 16 } else { N };
            let mut stop = N;
            while stop > 0 {
                let start = stop.saturating_sub(width);
                let mut i = start;
                while i < stop {
                    let (index, end) = pairs[i];
                    if N < 4 {
                        results[i] = index < end && index + 1 == end;
                    } else {
                        results[i] = end.saturating_sub(index) == 1;
                    }
                    i += 1;
                }
                stop = start;
            }
            results
        }
    """)
    exactly(body(inline, """pub fn order_makoto_6kasumi_7posting_resume(
            order: ::core::cmp::Ordering) -> bool"""), "order.is_lt()")


def check_binding():
    # group_posting.py checks the common policy, selectors and include.
    bridge = read(QUERY + "src/structured/posting.rs")
    exactly(body(bridge, "fn order_tag(order: Ordering) -> u8"), """
        match order {
            Ordering::Less => 0, Ordering::Equal => 1, Ordering::Greater => 2,
        }
    """)
    exactly(body(bridge, "fn full(self, slot: usize, capacity: usize) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_full {
            return inline::slot_makoto_6kasumi_7posting_full::Slot::new(slot as u64)
                .is_some_and(|slot| slot.precedes(capacity as u64));
        }
        slot + 1 == capacity
    """)
    exactly(body(bridge, "fn resume(self, order: Ordering) -> bool"), """
        #[cfg(feature = "makoto-counts")]
        if !self.rust_resume {
            return inline::order_makoto_6kasumi_7posting_resume(order);
        }
        order.is_lt()
    """)


def check_iterator():
    host = read(QUERY + "src/structured.rs")
    at(host, "const POSTINGS_PER_PAGE: usize = 128;")
    exactly(body(host, "pub(crate) struct PostingPage<'a>"), """
        page: std::array::IntoIter<Option<&'a Posting>, POSTINGS_PER_PAGE>,
        tail: Option<(&'a FieldIndex, &'a Scalar, &'a Scalar)>,
    """)
    exactly(body(host, "impl<'a> PostingPage<'a>"), """
        #[inline(never)]
        fn refill(&mut self) -> Option<&'a Posting> {
            let (field, after, last) = self.tail.take()?;
            let mut page = [None; POSTINGS_PER_PAGE];
            let bounds = (Bound::Excluded(after), Bound::Included(last));
            let policy = posting::Policy::current();
            #[cfg(all(test, feature = "makoto-counts"))]
            let (mut slots, mut comparisons) = (0, 0);
            for (i, (key, posting)) in field.entries.range::<_, Scalar>(bounds)
                    .take(page.len()).enumerate() {
                page[i] = Some(posting);
                #[cfg(all(test, feature = "makoto-counts"))] { slots += 1; }
                if policy.full(i, page.len()) {
                    #[cfg(all(test, feature = "makoto-counts"))] { comparisons += 1; }
                    if policy.resume(key.cmp(last)) {
                        self.tail = Some((field, key, last));
                    }
                }
            }
            #[cfg(all(test, feature = "makoto-counts"))]
            posting::observe_refill(slots, comparisons, self.tail.is_some());
            self.page = page.into_iter();
            self.page.next().flatten()
        }
    """)
    exactly(body(host, "impl<'a> Iterator for GroupPostings<'a>"), """
        type Item = &'a Posting;
        fn next(&mut self) -> Option<Self::Item> {
            match self {
                Self::Single(posting) => posting.take(),
                Self::Page(page) => page.page.next().unwrap_or_else(|| page.refill()),
            }
        }
    """)


def generate():
    check_decisions()
    check_binding()
    check_iterator()
    return """-- Checked against the refill decisions, bounded dictionary range and page iterator.
import Std

namespace Kasumi.GroupRefill.Source

def width : Nat := 128

def full (slot capacity : Nat) : UInt8 :=
  if slot < capacity ∧ slot + 1 = capacity then 1 else 0

def resume (order : Nat) : UInt8 := if order = 0 then 1 else 0

def inlineFull (slot capacity : UInt64) : UInt8 :=
  if slot < capacity && slot + 1 == capacity then 1 else 0

def inlineResume (order : UInt8) : Bool := order == 0

def checkedSlot (slot : UInt64) : Option UInt64 :=
  if slot < 18446744073709551615 then some slot else none

def nativeFull (slot capacity : UInt64) : Bool :=
  (checkedSlot slot).any fun s => s + 1 == capacity

-- Short arrays test the guarded increment directly. For longer arrays
-- unsigned saturation is truncated subtraction of the natural values.
def freshFull (n : Nat) (slot capacity : UInt64) : Bool :=
  if n < 4 then slot < capacity && slot + 1 == capacity
  else capacity.toNat - slot.toNat == 1

def blockWidth (n : Nat) : Nat :=
  if n = 4 ∨ n = 8 then n / 2 else if n > 32 ∧ n % 16 = 0 then 16 else n

-- Visit a single block from its first position to its exclusive end.
def checkUntil {n : Nat} (pairs : Vector (UInt64 × UInt64) n)
    (stop : Nat) (bounded : stop ≤ n) (i : Nat) (out : Vector Bool n) : Vector Bool n :=
  if h : i < stop then
    have valid : i < n := by omega
    checkUntil pairs stop bounded (i + 1) (out.set i (freshFull n pairs[i].1 pairs[i].2))
  else out
termination_by stop - i

-- Visit equal-width blocks from the end of the array.
def checkFrom {n : Nat} (pairs : Vector (UInt64 × UInt64) n)
    (stop : Nat) (bounded : stop ≤ n) (out : Vector Bool n) : Vector Bool n :=
  if active : 0 < stop then
    let start := stop - blockWidth n
    checkFrom pairs start (by omega) (checkUntil pairs stop bounded start out)
  else out
termination_by stop
decreasing_by
  unfold blockWidth
  split
  · omega
  · split <;> omega

def check {n : Nat} (pairs : Vector (UInt64 × UInt64) n) : Vector Bool n :=
  checkFrom pairs n (Nat.le_refl n) (Vector.replicate n false)

-- Little-endian AArch64 NEON. A true equality supplies all one bits.
-- The low lane is placed first by vcombine. Byte indices past a
-- sixteen-byte table return zero.
def lane (p : UInt64 × UInt64) : UInt64 :=
  if p.2.toNat - p.1.toNat = 1 then 18446744073709551615 else 0

def byteAt (x i : Nat) : Nat := x / 256^i % 256

def lanes (a b : UInt64 × UInt64) (i : Nat) : Nat :=
  if i < 8 then byteAt (lane a).toNat i
  else if i < 16 then byteAt (lane b).toNat (i - 8)
  else 0

-- Only the first two or four output bytes are observed. Reinterpreting
-- this prefix as a little-endian integer and calling to_le_bytes preserves
-- these bytes in order.
def neon {n : Nat} (pairs : Vector (UInt64 × UInt64) n) (size : n = 2 ∨ n = 4) : Vector Bool n :=
  have lo : 1 < n := by omega
  let low := lanes pairs[0] pairs[1]
  if small : n = 2 then
    Vector.ofFn fun i => (low (byteAt 0x0f07 i.val) >>> 7) != 0
  else
    have hi : 3 < n := by omega
    let high := lanes pairs[2] pairs[3]
    Vector.ofFn fun i =>
      let j := byteAt 0x1f170f07 i.val
      ((if j < 16 then low j else high (j - 16)) >>> 7) != 0

def dispatch {n : Nat} (enabled : Bool) (pairs : Vector (UInt64 × UInt64) n) : Vector Bool n :=
  if live : enabled ∧ (n = 2 ∨ n = 4) then neon pairs live.2 else check pairs

def nativeResume (order : Ordering) : Bool := order == .lt

def tag : Ordering → UInt8
  | .lt => 0
  | .eq => 1
  | .gt => 2

structure Decisions where
  isFull : Nat → Nat → Bool
  keep : Ordering → Bool

def makoto : Decisions where
  isFull slot capacity := full slot capacity == 1
  keep ord := resume (tag ord).toNat == 1

def rust : Decisions where
  isFull slot capacity := slot + 1 == capacity
  keep ord := ord == .lt

-- One-based key ranks in the same immutable dictionary. A rank is
-- mathematical notation for a key, never an offset stored by the host.
def interval (field : List α) (after last : Nat) : List α :=
  (field.take last).drop after

structure Page (α : Type) where
  slots : List (Option α)
  bounds : Option (Nat × Nat)

def pad (xs : List α) : List (Option α) :=
  xs.map some ++ List.replicate (width - xs.length) none

-- The initial scan retains the first page and zips its last key with
-- the final key of the range only when there are more entries.
def initial (field : List α) (after last : Nat) : Page α :=
  ⟨pad ((interval field after last).take width),
   if after + width < last then some (after + width, last) else none⟩

-- tail.take() starts the fold with no saved cursor. Only evaluate the
-- key comparison upon reaching the final slot.
def save (d : Decisions) (after last n : Nat) : Option (Nat × Nat) :=
  (List.range n).foldl (fun bounds slot =>
    if d.isFull slot width then
      let key := after + (slot + 1)
      if d.keep (compare key last) then some (key, last) else bounds
    else bounds) none

def refill (d : Decisions) (field : List α) (after last : Nat) : Page α :=
  let page := (interval field after last).take width
  ⟨pad page, save d after last page.length⟩

-- Iterating an array yields some none in an unused slot. Only running
-- out of array slots entirely can trigger another refill.
def pop (p : Page α) : Option α × Page α :=
  (p.slots.head?.join, ⟨p.slots.tail, p.bounds⟩)

def next (d : Decisions) (field : List α) (p : Page α) : Option α × Page α :=
  match p.slots, p.bounds with
  | [], some (after, last) => pop (refill d field after last)
  | _, _ => pop p

end Kasumi.GroupRefill.Source
"""


if __name__ == "__main__":
    write_or_check("GroupRefillSource", generate())
