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

