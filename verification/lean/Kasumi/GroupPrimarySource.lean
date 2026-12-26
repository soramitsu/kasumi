-- Checked against the primary directory step, its Rust policy, both ID
-- callbacks, the completion paths and the workspace ledger.
import Kasumi.GroupLeaf
import Kasumi.GroupRow

namespace Kasumi.GroupPrimary.Source
open GroupCutoff.Source (maxWord)
open GroupLeaf.Source (Bytes idTag)
open GroupStored.Source (Failure)

-- GroupLeaf, GroupRefill and GroupRange check the three imported operations.
def admit (last id : Bytes) (count slots cap : Nat) : UInt8 :=
  if count ≠ 0 ∧ GroupRefill.Source.resume (idTag last id).toNat = 0 then 0
  else if GroupRange.Source.admit count cap = 0 then 1
  else if count = slots then 2 else 3

def grow (slots cap : Nat) : Nat :=
  let base := if slots < 16 then 16 else slots
  if base > cap / 2 then cap else base * 2

-- The generated step repeats its imports as private helpers. Casting an
-- Ordering to i8 gives -1, 0 or 1.
def castOrder : Ordering → Int8
  | .lt => -1
  | .eq => 0
  | .gt => 1

def inlineId (a b : Bytes) : UInt8 := (castOrder (compare a b) + 1).toUInt8
def inlineResume (order : UInt8) : UInt8 := if order == 0 then 1 else 0
def inlineVisit (visited cap : UInt64) : UInt8 := if visited < cap then 1 else 0

def inlineAdmit (last id : Bytes) (count slots cap : UInt64) : UInt8 :=
  let reject := if count != 0 then inlineResume (inlineId last id) == 0 else false
  if reject then 0
  else if inlineVisit count cap == 0 then 1
  else if count == slots then 2 else 3

def inlineGrow (slots cap : UInt64) : UInt64 :=
  let base := if slots < 16 then 16 else slots
  let half := cap / 2
  if base > half then cap else base * 2

inductive Step where
  | unordered | full | grow | append
  deriving DecidableEq

inductive Visit where
  | declined | complete | incomplete
  deriving DecidableEq

inductive Domain where
  | resident | restricted | directory
  deriving DecidableEq

-- None stands for the unreachable arm of each Rust match.
def step (tag : UInt8) : Option Step :=
  if tag = 0 then some .unordered else if tag = 1 then some .full
  else if tag = 2 then some .grow else if tag = 3 then some .append else none

def outcome (tag : UInt8) : Option Visit :=
  if tag = 0 then some .declined else if tag = 1 then some .complete
  else if tag = 2 then some .incomplete else none

def source (tag : UInt8) : Option Domain :=
  if tag = 0 then some .resident else if tag = 1 then some .restricted
  else if tag = 2 then some .directory else none

-- A missing predecessor is passed as the empty string.
def wrapper (last : Option Bytes) (id : Bytes) (count slots cap : Nat) : Option Step :=
  step (admit (last.getD []) id count slots cap)

structure Policy where
  insert : Option Bytes → Bytes → Nat → Nat → Option Step
  append : List Bytes → Bytes → Nat → Nat → Option Step
  grow : Nat → Nat → Nat
  finish : Bool → Bool → Option Visit
  domain : Bool → Bool → Option Domain
  resident : Bool → Nat → Bool

def makoto : Policy where
  insert last id count cap := wrapper last id count maxWord cap
  append ids id slots cap := wrapper ids.getLast? id ids.length slots cap
  grow := grow
  finish available visited :=
    outcome (GroupRow.Source.route available.toUInt8 visited.toUInt8)
  domain restricted directory :=
    source (GroupRow.Source.route restricted.toUInt8 directory.toUInt8)
  resident shared n := shared && GroupProbe.Source.nonempty n == 1

def rust : Policy where
  insert last id count cap :=
    if last.any fun prior => decide (prior ≥ id) then some .unordered
    else if count ≥ cap then some .full
    else some .append
  append ids id slots cap :=
    if ids.getLast?.any fun prior => decide (prior ≥ id) then some .unordered
    else if ids.length ≥ cap then some .full
    else if ids.length = slots then some .grow
    else some .append
  grow slots cap := min (max (min (slots * 2) maxWord) 32) cap
  finish available visited :=
    some (if available then .complete else if visited then .incomplete else .declined)
  domain restricted directory :=
    some (if restricted then .restricted else if directory then .directory else .resident)
  resident shared n := shared && n != 0

def choose (mask : UInt8) : Policy where
  insert := if mask &&& 1 == 0 then makoto.insert else rust.insert
  append := if mask &&& 2 == 0 then makoto.append else rust.append
  grow := if mask &&& 4 == 0 then makoto.grow else rust.grow
  finish := if mask &&& 8 == 0 then makoto.finish else rust.finish
  domain := if mask &&& 16 == 0 then makoto.domain else rust.domain
  resident := if mask &&& 32 == 0 then makoto.resident else rust.resident

-- Costs are the results of vec_bytes::<String>, string_clone_bytes and the
-- argument of reserve_posting_id. The provider sees the visit and the
-- live total that it must cover. Floor belongs to the enclosing scope.
structure Host where
  poll : Nat → Bool
  ensure : Nat → Nat → Except Failure Unit
  buffer : Nat → Except Failure Nat
  text : Bytes → Except Failure Nat
  node : Bytes → Except Failure Nat
  floor : Nat
  overflow : Failure
  inconsistent : Failure
  panic : Failure

-- Capacity is the length last requested from the vector's allocator.
-- A candidate set lists its members in ascending order.
structure State where
  ids : List Bytes
  slots : Nat
  capacity : Nat
  live : Nat
  peak : Nat

inductive Action where
  | reserve (cost : Except Failure Nat)
  | extend (additional : Nat)
  | release (cost : Except Failure Nat)
  | resize (slots : Nat)
  | push (id : Bytes)
  | insert (id : Bytes)

def place (x : Bytes) : List Bytes → List Bytes
  | [] => [x]
  | y :: ys =>
    match compare x y with
    | .lt => x :: y :: ys
    | .eq => y :: ys
    | .gt => y :: place x ys

-- QueryMemory consults its provider only for a new peak.
def reserve (h : Host) (i : Nat) (s : State) (n : Nat) : Except Failure State :=
  if s.live + n > maxWord then .error h.overflow
  else if s.live + n > s.peak then
    match h.ensure i (s.live + n) with
    | .error e => .error e
    | .ok () => .ok { s with live := s.live + n, peak := s.live + n }
  else .ok { s with live := s.live + n }

def release (h : Host) (s : State) (n : Nat) : Except Failure State :=
  if n ≤ s.live ∧ h.floor ≤ s.live - n then .ok { s with live := s.live - n }
  else .error h.inconsistent

def act (h : Host) (i : Nat) (s : State) : Action → Except Failure State
  | .reserve (.error e) => .error e
  | .reserve (.ok n) => reserve h i s n
  | .extend n => .ok { s with capacity := max s.capacity (s.ids.length + n) }
  | .release (.error e) => .error e
  | .release (.ok n) => release h s n
  | .resize n => .ok { s with slots := n }
  | .push id => .ok { s with ids := s.ids ++ [id] }
  | .insert id => .ok { s with ids := place id s.ids }

def perform (h : Host) (i : Nat) (s : State) : List Action → Except Failure State
  | [] => .ok s
  | a :: as =>
    match act h i s a with
    | .error e => .error e
    | .ok t => perform h i t as

-- Statements of the two callbacks after their cancellation poll.
def growth (h : Host) (slots next : Nat) : List Action :=
  [.reserve (h.buffer next), .extend (next - slots), .release (h.buffer slots), .resize next]

def list (d : Policy) (h : Host) (cap : Nat) (s : State) (id : Bytes) :
    Except Failure (List Action) :=
  match d.append s.ids id s.slots cap with
  | some .unordered => .error .unordered
  | some .full => .error .budget
  | some .grow =>
    .ok (growth h s.slots (d.grow s.slots cap) ++ [.reserve (h.text id), .push id])
  | some .append => .ok [.reserve (h.text id), .push id]
  | none => .error h.panic

def collect (d : Policy) (h : Host) (cap : Nat) (s : State) (id : Bytes) :
    Except Failure (List Action) :=
  match d.insert s.ids.getLast? id s.ids.length cap with
  | some .unordered => .error .unordered
  | some .full => .error .budget
  | some .grow | some .append => .ok [.reserve (h.node id), .insert id]
  | none => .error h.panic

abbrev Callback := State → Bytes → Except Failure (List Action)

def lend (h : Host) (f : Callback) (i : Nat) (s : State) (id : Bytes) : Except Failure State :=
  if h.poll i then
    match f s id with
    | .error e => .error e
    | .ok actions => perform h i s actions
  else .error .cancelled

def walk (h : Host) (f : Callback) (i : Nat) (s : State) : List Bytes → Except Failure State
  | [] => .ok s
  | x :: xs =>
    match lend h f i s x with
    | .error e => .error e
    | .ok t => walk h f (i + 1) t xs

-- The IDs actually lent by a source and its final status. A source error
-- after a prefix is that prefix with an error status.
structure Rows (α : Type) where
  ids : List Bytes
  status : Except Failure α

-- LogicalIds::visit_selected. Declining the directory replays the same
-- callback over the logical row roots.
def selected (d : Policy) (h : Host) (f : Callback) (s : State) (primary : Rows Bool)
    (logical : Rows Unit) : Except Failure State :=
  match walk h f 0 s primary.ids with
  | .error e => .error e
  | .ok t =>
    match primary.status with
    | .error e => .error e
    | .ok available =>
      match d.finish available (!primary.ids.isEmpty) with
      | some .complete => .ok t
      | some .incomplete => .error .incomplete
      | some .declined =>
        match walk h f primary.ids.length t logical.ids with
        | .error e => .error e
        | .ok u =>
          match logical.status with
          | .error e => .error e
          | .ok () => .ok u
      | none => .error h.panic

def start (base peak : Nat) : State := ⟨[], 0, 0, base, peak⟩

-- The unfiltered branch of indexed_candidate_ids_in, with its additional
-- live bytes. None continues with the stored postings.
def all (d : Policy) (h : Host) (cap base peak : Nat) (primary : Rows Bool)
    (logical : Option (Rows Unit)) : Except Failure (Option (List Bytes × Nat)) :=
  let finish (t : State) : Option Visit → Except Failure (Option (List Bytes × Nat))
    | some .complete => .ok (some (t.ids, t.live - base))
    | some .incomplete => .error .incomplete
    | some .declined => .ok none
    | none => .error h.panic
  match logical with
  | some rows =>
    match selected d h (list d h cap) (start base peak) primary rows with
    | .error e => .error e
    | .ok t => finish t (some .complete)
  | none =>
    match walk h (list d h cap) 0 (start base peak) primary.ids with
    | .error e => .error e
    | .ok t =>
      match primary.status with
      | .error e => .error e
      | .ok available => finish t (d.finish available (!t.ids.isEmpty))

-- The universe match in fallback_candidates. Constant reports whether a
-- filter without leaves is false, which returns no candidates at once.
def fallback (d : Policy) (h : Host) (cap base peak : Nat) (restricted : Option (List Bytes))
    (own : List Bytes) (constant : Except Failure Bool) (primary : Rows Bool)
    (logical : Option (Rows Unit)) : Except Failure (Option (List Bytes)) :=
  match d.domain restricted.isSome logical.isSome, restricted, logical with
  | some .restricted, some ids, _ => .ok (some ids)
  | some .resident, none, none => .ok (some own)
  | some .directory, none, some rows =>
    match constant with
    | .error e => .error e
    | .ok true => .ok none
    | .ok false =>
      match selected d h (collect d h cap) (start base peak) primary rows with
      | .error e => .error e
      | .ok t => .ok (some t.ids)
  | _, _, _ => .error h.panic

end Kasumi.GroupPrimary.Source
