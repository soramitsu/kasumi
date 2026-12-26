-- Checked against allocation::vec_bytes, OrderedRunIds::from_page and its caller.
import Kasumi.GroupRequest

namespace Kasumi.GroupRunPage.Source
open ClassifierWords GroupCutoff.Source GroupRequest.Source

def smallPage (ids : Nat) : UInt8 := if ids ≤ 1024 then 1 else 0
def inlineSmallPage (ids : UInt64) : Bool := ids ≤ 1024

-- Mathematical next power of two. Rust signals an error when this
-- value exceeds u64::MAX.
def rounded (bytes : Nat) : Nat :=
  if bytes ≤ 1 then 1 else 2 ^ ((bytes - 1).log2 + 1)

-- &Arc<str> is a thin, eight-byte reference on the 64-bit host.
-- Multiplication, power-of-two rounding and metadata addition are checked.
def vecBytes (matched : Nat) : Option Nat :=
  let requested := matched * 8
  if requested > maxWord then none else
  if requested = 0 then some 0 else
    let rounded := rounded requested
    if rounded > maxWord then none else
    if rounded + 64 > maxWord then none else some (rounded + 64)

abbrev Ids := List Bytes

-- check i gives the cancellation check after i successful pushes.
-- The small sort gets a final check. The large sort reports its own result.
structure Host where
  check : Nat → Bool
  small : Ids → Ids
  large : Ids → Option Ids

inductive Outcome where
  | overflow
  | fallback
  | cancelledAt (index : Nat)
  | cancelledSmall
  | cancelledLarge
  | page (ids : Ids)

def finish (host : Host) (ids : Ids) : Outcome :=
  if smallPage ids.length == 1 then
    let ordered := host.small ids
    if host.check ids.length then .page ordered else .cancelledSmall
  else
    match host.large ids with
    | none => .cancelledLarge
    | some ordered => .page ordered

def gather (host : Host) (ids : Ids) : Ids → Outcome
  | [] => finish host ids
  | id :: rest =>
    if host.check ids.length then gather host (ids ++ [id]) rest
    else .cancelledAt ids.length

def fromPage (matched prepaid : Nat) (postings : List Ids) (host : Host) : Outcome :=
  match vecBytes matched with
  | none => .overflow
  | some bytes =>
    if within bytes prepaid != 1 then .fallback
    else gather host [] postings.flatten

-- The caller supplies the original union only for Ok(None). Successful
-- Page and Set visits yield their stored IDs in iteration order.
def visit (union : Unit → Option Ids) : Outcome → Option Ids
  | .fallback => union ()
  | .page ids => some ids
  | _ => none

end Kasumi.GroupRunPage.Source
