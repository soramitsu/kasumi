namespace Kasumi.UniqueRelease

/-- Point lookup in the cloned single-field posting tree. The list enumerates
    all owners. An absent posting is distinct from an occupied empty posting. -/
abbrev Posting := String → Option (List String)

structure Delta where
  id : String
  old : Option String
  newKey : Option String
  /-- The source compares raw field values before scalar normalization. -/
  unchanged : Bool
  deriving DecidableEq, Repr

def oldKeys (xs : List Delta) : List String := xs.filterMap Delta.old

def freed (xs : List Delta) : List String :=
  xs.filterMap fun d => if d.unchanged then none else d.old

def Owns (prior : Posting) (xs : List Delta) : Prop :=
  ∀ d ∈ xs, ∀ k, d.old = some k → prior k = some [d.id]

private def erase (prior : Posting) (key : String) : Posting :=
  fun k => if k = key then none else prior k

theorem singleton_owner_iff (ids : List String) (owner : String) :
    ids.length = 1 ∧ owner ∈ ids ↔ ids = [owner] := by
  cases ids with
  | nil => simp
  | cons head tail => cases tail <;> simp [eq_comm]

/-- The old-mapping visit for one single-field unique constraint, observing
    the key after record lookup and successful scalar conversion. The Rust
    cardinality and membership checks require exactly the singleton owner. -/
def run (prior : Posting) : List Delta → Option Posting
  | [] => some prior
  | d :: ds =>
    match d.old with
    | none => run prior ds
    | some k =>
      if prior k = some [d.id] then
        run (if d.unchanged then prior else erase prior k) ds
      else none

theorem old_owner_mismatch {prior : Posting} {d : Delta} {ds : List Delta} {k : String}
    (old : d.old = some k) (bad : prior k ≠ some [d.id]) : run prior (d :: ds) = none := by
  simp [run, old, bad]

/-- Validation of all distinct, correctly owned old keys removes exactly the
    keys whose raw indexed field changed. -/
theorem run_frees {prior : Posting} {xs : List Delta} (distinct : (oldKeys xs).Nodup)
    (owners : Owns prior xs) :
    run prior xs = some (fun k => if k ∈ freed xs then none else prior k) := by
  induction xs generalizing prior with
  | nil => simp [run, freed]
  | cons d ds ih =>
    have rest : Owns prior ds := fun e mem => owners e (List.mem_cons_of_mem _ mem)
    cases old : d.old with
    | none =>
      have nodup : (oldKeys ds).Nodup := by simpa [oldKeys, old] using distinct
      cases flag : d.unchanged <;> simpa [run, old, freed, flag] using ih nodup rest
    | some key =>
      have valid := owners d (by simp) key old
      have parts : key ∉ oldKeys ds ∧ (oldKeys ds).Nodup := by
        simpa [oldKeys, old] using distinct
      cases flag : d.unchanged with
      | true => simpa [run, old, valid, flag, freed] using ih parts.2 rest
      | false =>
        have stillOwns : Owns (erase prior key) ds := by
          intro e mem k hit
          have ne : k ≠ key := by
            rintro rfl
            exact parts.1 (List.mem_filterMap.mpr ⟨e, mem, hit⟩)
          simpa [erase, ne] using rest e mem k hit
        simp only [run, old, if_pos valid, flag, Bool.false_eq_true, if_false]
        rw [ih parts.2 stillOwns]
        congr 1
        funext k
        have removed : freed (d :: ds) = key :: freed ds := by simp [freed, flag, old]
        rw [removed]
        by_cases eq : k = key <;> by_cases already : k ∈ freed ds <;>
          simp [eq, already, erase] at *

end Kasumi.UniqueRelease
