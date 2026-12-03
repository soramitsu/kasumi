import Kasumi.QuerySdkWire

namespace Kasumi.QuerySdk
open RequestWire (Bytes utf8)

structure Usage where
  json : Nat
  nodes : Nat
  charge : Nat
  deriving DecidableEq, Repr

def add (a b : Usage) : Usage := ⟨a.json+b.json,a.nodes+b.nodes,a.charge+b.charge⟩
def zero : Usage := ⟨0,0,0⟩
def Fits (u cap : Usage) : Prop := u.json ≤ cap.json ∧ u.nodes ≤ cap.nodes ∧ u.charge ≤ cap.charge
instance (u cap : Usage) : Decidable (Fits u cap) := inferInstanceAs (Decidable (_ ∧ _ ∧ _))

private theorem add_assoc (a b c : Usage) : add (add a b) c = add a (add b c) := by
  simp [add,Nat.add_assoc]
private theorem fits_left {a b cap : Usage} (h : Fits (add a b) cap) : Fits a cap := by
  simp [Fits,add] at h ⊢; omega
private theorem add_zero (a : Usage) : add a zero = a := by cases a; simp [add,zero]
private theorem zero_add (a : Usage) : add zero a = a := by cases a; simp [add,zero]

def metadata (s : String) (n : Nat) : Usage :=
  ⟨0,n,(utf8 s).length * byteCharge + n * nodeCharge⟩

/-- Extra nodes and decoded-byte charges of a syntactically accepted body.
Literal tokenization, depth, scalar-token limits and cancellation are external.
JSON byte usage is computed from the actual protobuf field. -/
abbrev TokenCost := Bytes → Nat × Nat

def rowCost (tokens : TokenCost) (r : Row Bytes) : Usage :=
  add (metadata r.id idNodes) ⟨r.body.length,(tokens r.body).1,(tokens r.body).2⟩

def cursorCost : Option String → Usage
  | none => zero
  | some c => metadata c cursorNodes

def total (tokens : TokenCost) (cursor : Option String) : List (Row Bytes) → Usage
  | [] => cursorCost cursor
  | r :: rest => add (rowCost tokens r) (total tokens cursor rest)

/-- First-pass admission over immutable borrowed fields. Since charges only
increase, checking a combined row charge also covers its preceding id charge.
The row cap is decremented exactly once for each accepted row. -/
def preflight (tokens : TokenCost) (cap : Usage) (cursor : Option String) :
    Nat → Usage → List (Row Bytes) → Bool
  | _, spent, [] => decide (Fits (add spent (cursorCost cursor)) cap)
  | 0, _, _ :: _ => false
  | remaining+1, spent, r :: rest =>
    let used := add spent (rowCost tokens r)
    decide (Fits used cap) && preflight tokens cap cursor remaining used rest

theorem preflight_iff (tokens : TokenCost) (cap spent : Usage) (cursor : Option String)
    (left : Nat) (rs : List (Row Bytes)) :
    preflight tokens cap cursor left spent rs = true ↔
      rs.length ≤ left ∧ Fits (add spent (total tokens cursor rs)) cap := by
  induction rs generalizing left spent with
  | nil => simp [preflight,total]
  | cons r rs ih =>
    cases left with
    | zero => simp [preflight]
    | succ n =>
      simp only [preflight,Bool.and_eq_true,decide_eq_true_eq,ih,List.length_cons,
        Nat.add_le_add_iff_right,total]
      rw [← add_assoc]
      exact ⟨fun h => h.2,fun h => ⟨fits_left h.2,h⟩⟩

theorem initial_preflight (tokens : TokenCost) (cap : Usage) (cursor : Option String)
    (left : Nat) (rs : List (Row Bytes)) :
    preflight tokens cap cursor left zero rs = true ↔ rs.length ≤ left ∧ Fits (total tokens cursor rs) cap := by
  rw [preflight_iff,zero_add]

/-- A first-page body and a continuation cursor both charge the shared
metadata budget. Each UTF-8 byte incurs the SDK multiplier. -/
theorem singleton_cost (tokens : TokenCost) (row : Row Bytes) (cursor : String) :
    total tokens (some cursor) [row] =
      ⟨row.body.length,(tokens row.body).1 + 9,
       (utf8 row.id).length * 8 + (utf8 cursor).length * 8 + 4608 + (tokens row.body).2⟩ := by
  simp [total,rowCost,cursorCost,metadata,add,idNodes,cursorNodes,byteCharge,nodeCharge]
  omega

end Kasumi.QuerySdk
