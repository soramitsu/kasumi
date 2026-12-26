-- Checked against the narrow range leaf in Structured::candidates,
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
