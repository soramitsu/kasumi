import Kasumi.MergeLimit
import Kasumi.Mutation

namespace Kasumi.MergePatch

/- `Atom` ranges over the non-object, non-null JSON values, including entire
    arrays and exact numbers. The merge routine only copies these values. -/
mutual
inductive Value (Atom : Type) where
  | null
  | atom (value : Atom)
  | object (fields : Fields Atom)
inductive Fields (Atom : Type) where
  | nil
  | entry (key : String) (value : Value Atom) (rest : Fields Atom)
end

def Value.fields : Value Atom → Fields Atom
  | .object f => f
  | _ => .nil

def Fields.get (key : String) : Fields Atom → Option (Value Atom)
  | .nil => none
  | .entry k v rest => if key = k then some v else rest.get key

def Fields.erase (key : String) : Fields Atom → Fields Atom
  | .nil => .nil
  | .entry k v rest => if key = k then rest else .entry k v (rest.erase key)

def Fields.put (key : String) (value : Value Atom) : Fields Atom → Fields Atom
  | .nil => .entry key value .nil
  | .entry k v rest =>
    if key = k then .entry k value rest else .entry k v (rest.put key value)

/- The RFC 7396 merge function, including non-object recursive arguments.
    Rust maps have unique keys. Their field lists represent the same object
    when lookups agree recursively. Member order and serialization are outside
    the projection. -/
mutual
def rfc (target : Value Atom) : Value Atom → Value Atom
  | .null => .null
  | .atom a => .atom a
  | .object entries => .object (rfcFields target.fields entries)
def rfcFields (target : Fields Atom) : Fields Atom → Fields Atom
  | .nil => target
  | .entry k v tail =>
    let updated := match v with
      | .null => target.erase k
      | _ => target.put k (rfc ((target.get k).getD .null) v)
    rfcFields updated tail
end

/- Direct projection of the fallible Rust loop. An error discards the return
    value; this function does not model a partially mutated temporary. -/
mutual
def checked (depth : Nat) (target : Value Atom) : Value Atom → Option (Value Atom)
  | .null => some .null
  | .atom a => some (.atom a)
  | .object entries =>
    if depth > maxDepth then none
    else (checkedFields (depth+1) target.fields entries).map .object
def checkedFields (depth : Nat) (target : Fields Atom) : Fields Atom → Option (Fields Atom)
  | .nil => some target
  | .entry k v tail =>
    match v with
    | .null => checkedFields depth (target.erase k) tail
    | _ => (checked depth ((target.get k).getD .null) v).bind fun w =>
        checkedFields depth (target.put k w) tail
end

mutual
def depthOK (depth : Nat) : Value Atom → Bool
  | .object entries => decide (depth ≤ maxDepth) && membersOK (depth+1) entries
  | _ => true
def membersOK (depth : Nat) : Fields Atom → Bool
  | .nil => true
  | .entry _ v rest => depthOK depth v && membersOK depth rest
end

mutual
theorem checked_eq (depth : Nat) (target patch : Value Atom) :
    checked depth target patch = if depthOK depth patch then some (rfc target patch) else none := by
  cases patch with
  | null => rfl
  | atom => rfl
  | object entries =>
    rw [checked, depthOK, rfc, checkedFields_eq]
    by_cases d : depth ≤ maxDepth <;> cases h : membersOK (depth+1) entries <;> simp_all
theorem checkedFields_eq (depth : Nat) (target patch : Fields Atom) :
    checkedFields depth target patch =
      if membersOK depth patch then some (rfcFields target patch) else none := by
  cases patch with
  | nil => rfl
  | entry k v tail =>
    cases v with
    | null =>
      rw [checkedFields, rfcFields, membersOK, checkedFields_eq]
      simp [depthOK]
    | atom a =>
      rw [checkedFields, checked_eq, rfcFields, membersOK] <;> try (intro h; contradiction)
      simp only [depthOK, if_true, Option.bind_some, Bool.true_and]
      exact checkedFields_eq ..
    | object entries =>
      rw [checkedFields, checked_eq, rfcFields, membersOK] <;> try (intro h; contradiction)
      cases depthOK depth (.object entries)
      · simp
      · simp only [if_true, Bool.true_and, Option.bind_some]
        exact checkedFields_eq ..
end

def applyDocument (target patch : Value Atom) : Option (Value Atom) :=
  match patch with
  | .object _ => checked 0 target patch
  | _ => none

def validDocument : Value Atom → Bool
  | p@(.object _) => depthOK 0 p
  | _ => false

/-- A document patch succeeds exactly on object patches within the nesting
    bound, and its result agrees with the unbounded merge semantics. -/
theorem document_correct (target patch result : Value Atom) :
    applyDocument target patch = some result ↔ validDocument patch = true ∧ result = rfc target patch := by
  cases patch with
  | null | atom => simp [applyDocument, validDocument]
  | object entries =>
    rw [applyDocument, checked_eq, validDocument]
    cases depthOK 0 (.object entries) <;> simp [eq_comm]

private theorem get_erase_other (f : Fields Atom) (a b : String) (h : a ≠ b) :
    (f.erase a).get b = f.get b := by
  induction f using Fields.rec (motive_1 := fun _ => True)
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => rfl
  case entry k v rest _ ih =>
    by_cases same : a = k
    · subst k
      simp [Fields.erase, Fields.get, Ne.symm h]
    · simp [Fields.erase, Fields.get, same, ih]

private theorem get_put_other (f : Fields Atom) (a b : String) (v : Value Atom) (h : a ≠ b) :
    (f.put a v).get b = f.get b := by
  induction f using Fields.rec (motive_1 := fun _ => True)
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => simp [Fields.put, Fields.get, Ne.symm h]
  case entry k w rest _ ih =>
    by_cases same : a = k
    · subst k
      simp [Fields.put, Fields.get, Ne.symm h]
    · simp [Fields.put, Fields.get, same, ih]

/-- serde_json maps have unique keys. A set followed by lookup returns the
    new value. An erasure followed by lookup returns absence. -/
def Fields.keys : Fields Atom → List String
  | .nil => []
  | .entry k _ rest => k :: rest.keys

private theorem absent_get (f : Fields Atom) (k : String) (h : k ∉ f.keys) : f.get k = none := by
  induction f using Fields.rec (motive_1 := fun _ => True)
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => rfl
  case entry key val rest _ ih =>
    simp only [Fields.keys, List.mem_cons, not_or] at h
    simp [Fields.get, h.1, ih h.2]

theorem put_at_key (f : Fields Atom) (key : String) (v : Value Atom) :
    (f.put key v).get key = some v := by
  induction f using Fields.rec (motive_1 := fun _ => True)
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => simp [Fields.put, Fields.get]
  case entry k w rest _ ih =>
    by_cases h : key = k <;> simp [Fields.put, Fields.get, h, ih]

theorem erase_at_key (f : Fields Atom) (key : String) (unique : f.keys.Nodup) :
    (f.erase key).get key = none := by
  induction f using Fields.rec (motive_1 := fun _ => True)
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => rfl
  case entry k w rest _ ih =>
    simp only [Fields.keys, List.nodup_cons] at unique
    by_cases h : key = k
    · subst k
      simpa [Fields.erase] using absent_get rest key unique.1
    · simp [Fields.erase, Fields.get, h, ih unique.2]

/-- Members omitted from the patch retain their previous values, including
    a previous explicit null or an absent member. -/
theorem unmentioned_preserved (key : String) (target patch : Fields Atom)
    (absent : patch.get key = none) :
    (rfcFields target patch).get key = target.get key := by
  induction patch using Fields.rec (motive_1 := fun _ => True) generalizing target
  case null => trivial
  case atom => trivial
  case object => trivial
  case nil => rfl
  case entry k v rest _ ih =>
    by_cases eq : key = k
    · simp [Fields.get, eq] at absent
    · have tail : rest.get key = none := by simpa [Fields.get, eq] using absent
      cases v <;> simp [rfcFields, ih _ tail, get_put_other, get_erase_other, Ne.symm eq]

/-- Compose the successful JSON merge with the ordered document projection.
    Other store, validation and budget calls must already have succeeded. -/
theorem ordered_patch_effect (old : Mutation.Document (Value Atom)) (delta output : Value Atom)
    (epoch revision : UInt64) (versions : Bool) (valid : applyDocument old.body delta = some output) :
    Mutation.Source.execute rfc false .mutable (.patch delta) .any (some old) epoch revision versions =
      .ok ⟨some ⟨revision, output⟩, revision, if versions then some revision else none⟩ := by
  obtain ⟨_, rfl⟩ := (document_correct ..).mp valid
  rfl

end Kasumi.MergePatch
