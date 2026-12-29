-- Checked against the refill decisions, bounded dictionary range and page iterator.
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
