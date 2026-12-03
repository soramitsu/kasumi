import Kasumi.ResponseWire

/-! The public Get and Collections use a bounded literal parser. These
projections operate on canonical fields, after transport admission and before
the final deadline/cancellation check. The shared JSON token budget and literal
decoder are fallible inputs. -/
namespace Kasumi.SdkReply.Reads
open Kasumi.ResponseWire
open Kasumi.RequestWire (Bytes utf8 string)

structure Doc (α : Type) where
  id : String
  version : UInt64
  body : α
  deriving DecidableEq

/-- Canonical protobuf field traversal. The request has passed the SDK's
collection and document ID validation. A missing field 3 is distinguishable
from the present empty JSON literal (which also fails JSON decoding). -/
def getCanonical (expected : String) (maxString : Nat) (readBody : String → Bytes → Option α)
    (payload : Bytes) : Option (Option (Doc α)) := do
  match ← unpack payload with
  | [] => pure none
  | [(.one,.blob docBytes)] =>
    match ← unpack docBytes with
    | [(.one,.blob name),(.two,.scalar n),(.three,.blob body)] =>
      guard (name.length ≤ maxString)
      let id ← string name
      guard (!id.isEmpty && id == expected && n != 0 && n < 2^64)
      pure (some ⟨id,UInt64.ofNat n,← readBody id body⟩)
    | _ => none
  | _ => none

theorem get_missing (expected : String) (limit : Nat) (read : String → Bytes → Option α) :
    getCanonical expected limit read ((codec .GetResponse).enc ⟨none⟩) = some none := rfl

private theorem utf8_valid (s : String) : string (utf8 s) = some s := by
  cases s with | ofByteArray bytes valid => simp [utf8,string,String.fromUTF8?,String.fromUTF8,valid]

theorem get_present (id expected : String) (revision : UInt64) (body : Bytes) (maxString : Nat)
    (read : String → Bytes → Option α) (name : id ≠ "") (r : revision ≠ 0) (literal : body ≠ []) :
    getCanonical expected maxString read ((codec .GetResponse).enc ⟨some ⟨id,revision,body⟩⟩) =
    (if (utf8 id).length ≤ maxString ∧ id = expected then
      (read id body).map fun value => some (Doc.mk id revision value) else none) := by
  have lower : revision.toNat ≠ 0 := fun h => r (UInt64.toNat_inj.mp (by simpa using h))
  have upper : revision.toNat < 2^64 := revision.toNat_lt
  simp [codec,codecGetResponse,codecDocument,message,group,present,submessage,implicitDefault,
    Kasumi.ResponseWire.text,bytes,unsigned,getCanonical,lower,upper,name,r,literal,utf8_valid,guard,Alternative.failure]
  by_cases size : (utf8 id).length ≤ maxString <;> by_cases eq : id = expected <;>
    simp_all
  all_goals first | (cases read expected body <;> rfl) | (split <;> simp_all <;> omega)

def definitions (maxRows : Nat) (consume : β → Bytes → Option (β × α)) :
    Nat → β → List Atom → Option (List α)
  | _, _, [] => some []
  | count, budget, (.one,.blob val) :: rest =>
    if count < maxRows then
      match consume budget val with
      | none => none
      | some (next,v) => (definitions maxRows consume (count+1) next rest).map (v :: ·)
    else none
  | _, _, _ :: _ => none

/-- Sequential shared-budget JSON decoding of the requested definitions. -/
def readList (maxRows : Nat) (consume : β → Bytes → Option (β × α)) :
    Nat → β → List Bytes → Option (List α)
  | _, _, [] => some []
  | count, budget, val::rest =>
    if count < maxRows then
      match consume budget val with
      | none => none
      | some (next,v) => (readList maxRows consume (count+1) next rest).map (v :: ·)
    else none

theorem definitions_group (xs : List Bytes) (limit : Nat) (consume : β → Bytes → Option (β × α))
    (count : Nat) (budget : β) :
    definitions limit consume count budget (group .one (xs.map Value.blob)) =
      readList limit consume count budget xs := by
  induction xs generalizing count budget with
  | nil => rfl
  | cons x xs ih =>
    change definitions limit consume count budget ((.one,.blob x)::group .one (xs.map Value.blob)) = _
    simp only [definitions, readList]
    by_cases h : count < limit <;> simp [h,ih]

theorem collections_in_order (xs : List Bytes) (maxRows : Nat) (budget : β)
    (consume : β → Bytes → Option (β × α)) :
    (unpack ((codec .CollectionsResponse).enc ⟨xs⟩)).bind (definitions maxRows consume 0 budget) =
      readList maxRows consume 0 budget xs := by
  simp [codec,message,codecCollectionsResponse,repeated,bytes,definitions_group]

theorem rows_bound (xs : List Bytes) (maxRows count : Nat) (budget : β)
    (consume : β → Bytes → Option (β × α)) (out : List α) (within : count ≤ maxRows)
    (ok : readList maxRows consume count budget xs = some out) :
    xs.length = out.length ∧ count + xs.length ≤ maxRows := by
  induction xs generalizing count budget out with
  | nil => simp [readList] at ok; simp [ok,within]
  | cons x xs ih =>
    unfold readList at ok
    split at ok <;> try contradiction
    rename_i h
    split at ok <;> try contradiction
    rename_i next v got
    obtain ⟨rest,hr,eq⟩ := Option.map_eq_some_iff.mp ok
    obtain ⟨len,bounded⟩ := ih _ _ _ (by omega) hr
    subst out
    simp [len]
    omega

end Kasumi.SdkReply.Reads
