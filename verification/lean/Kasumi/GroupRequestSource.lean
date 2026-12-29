-- Checked against the request decisions and the joint-count selection guards.
import Kasumi.ClassifierWords
import Kasumi.GroupCutoff
namespace Kasumi.GroupRequest.Source
open ClassifierWords GroupCutoff.Source

def ranks (limited : UInt8) (head : Nat) : UInt8 :=
  if limited = 0 ∨ head = 3420028085488415535 then 1 else 0

def complete (n rows : Nat) : UInt8 :=
  if n = 0 ∨ n = rows then 1 else 0

def within (cost cap : Nat) : UInt8 := if cost ≤ cap then 1 else 0

def selective (n rows : Nat) (ranked : UInt8) : UInt8 :=
  if ranked = 1 ∧ n ≤ rows / 2 then 1 else 0

def inlineRanks (limited : UInt8) (head : UInt64) : UInt8 :=
  if (if limited == 0 then true else head == 3420028085488415535) then 1 else 0

def inlineComplete (n rows : UInt64) : UInt8 :=
  if (if n == 0 then true else n == rows) then 1 else 0

def inlineWithin (cost cap : UInt64) := decide (cost ≤ cap)

def inlineSelective (n rows : UInt64) (ranked : UInt8) : UInt8 :=
  if (if ranked == 1 then decide (n ≤ rows / 2) else false) then 1 else 0

def inlineSelectiveBool (n rows : UInt64) (ranked : Bool) : Bool :=
  ranked && decide (n ≤ rows / 2)

-- The first sort field is inspected before JSON pointer resolution.
def valuesPrefix : Bytes := "/values/".toUTF8.data.toList.map UInt8.toFin

def firstWord (bytes : Bytes) : Nat :=
  if 8 ≤ bytes.length then (load 8 (bytes.take 8)).toNat else 0

def bigEndianBytes (word : UInt64) : Bytes :=
  (List.range 8).map fun i => Fin.ofNat 256 (word.toNat / 256 ^ (7 - i))

def matchesHead (bytes : Bytes) : Bool :=
  decide (8 ≤ bytes.length) && bytes.take 8 == bigEndianBytes 3420028085488415535

def inlinePrefix (limited : Bool) (getField : Unit → Option Bytes) : Bool :=
  !limited || (getField ()).any matchesHead

def rankCounts (limited : Bool) (field : Option Bytes) : Bool :=
  inlinePrefix limited (fun _ => field)

def rustRanks (limited : Bool) (field : Option Bytes) : Bool :=
  !limited || field.any (fun bytes => valuesPrefix.isPrefixOf bytes)

-- Project the cost functions onto the estimates consumed by the planner.
def posting (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat) : Bool :=
  if complete n rows = 1 then true else
  if within upper documents = 1 then true else
    selective n rows (if rankCounts limited field then 1 else 0) == 1 &&
      estimate.any fun cost => within cost (budget documents upper 1 values) == 1

def rustPosting (limited : Bool) (field : Option Bytes)
    (n rows values documents upper : Nat) (estimate : Option Nat) : Bool :=
  if n = 0 ∨ n = rows then true else
  if upper ≤ documents then true else
    rustRanks limited field && decide (n ≤ rows / 2) &&
      estimate.any fun cost => decide (cost ≤ rustBudget documents upper 1 values)

end Kasumi.GroupRequest.Source
