import Kasumi.CompoundUniqueKeys
import Kasumi.CompoundUniqueSource

namespace Kasumi.CompoundUnique
open UniqueRelease

/-- Two independent resident tuple maps, selected by bounded encoding. The
maps hold the full typed tuple in both cases. Normalized scalar strings stand
for equality classes, so sharing a string component keeps the same address. -/
structure Roots where
  directory : Key → Option String
  overflow : Key → Option String

def Roots.get (t : Roots) (fits : Key → Bool) (k : Key) : Option String :=
  if Source.overflow (fits k) then t.overflow k else t.directory k

def Roots.set (t : Roots) (fits : Key → Bool) (k : Key) (v : Option String) : Roots :=
  if Source.overflow (fits k) then { t with overflow := fun x => if x = k then v else t.overflow x }
  else { t with directory := fun x => if x = k then v else t.directory x }

theorem write_lookup (t : Roots) (fits : Key → Bool) (k x : Key) (v : Option String) :
    (t.set fits k v).get fits x = if x = k then v else t.get fits x := by
  by_cases h : x = k
  · subst x; cases e : fits k <;> simp [Roots.set,Roots.get,Source.overflow,e]
  · cases a : fits k <;> cases b : fits x <;> simp [Roots.set,Roots.get,Source.overflow,h,a,b]

theorem tier_selection (t : Roots) (fits : Key → Bool) (k : Key) :
    t.get fits k = if fits k then t.directory k else t.overflow k := by
  cases h : fits k <;> simp [Roots.get, Source.overflow,h]

structure Change where
  id : String
  old : Option Key
  next : Option Key
  unchanged : Bool

def Change.project (d : Change) : Delta := ⟨d.id,d.old.map name,d.next.map name,d.unchanged⟩

/-- The first visit checks the singleton tuple owner even if the payload-only
edit leaves all fields identical. Missing tuples have no mapping to remove. -/
def release (fits : Key → Bool) (t : Roots) : List Change → Option Roots
  | [] => some t
  | d :: ds =>
    match d.old with
    | none => release fits t ds
    | some k =>
      if t.get fits k = some d.id then
        release fits (if d.unchanged then t else t.set fits k none) ds
      else none

/-- insert_tuple writes the actual document owner. An occupied address makes
the entire private candidate fail immediately. -/
def claim (fits : Key → Bool) (t : Roots) : List Change → Option Roots
  | [] => some t
  | d :: ds =>
    if d.unchanged then claim fits t ds else
    match d.next with
    | none => claim fits t ds
    | some k => if (t.get fits k).isSome then none else claim fits (t.set fits k (some d.id)) ds

def check (fits : Key → Bool) (t : Roots) (ds : List Change) : Except Client.Rust.DatabaseCode Unit :=
  match release fits t ds with
  | none => .error UniqueIndex.Source.oldOwnerError
  | some u => match claim fits u ds with
    | none => .error UniqueIndex.Source.claimError
    | some _ => .ok ()

def Represents (fits : Key → Bool) (t : Roots) (p : Posting) : Prop :=
  ∀ k, p (name k) = (t.get fits k).map (fun id => [id])

/-- Every pair of physical roots admits a posting view. This view is used only
to transport earlier uniqueness lemmas across the lossless logical key name. -/
noncomputable def posting (fits : Key → Bool) (t : Roots) (s : String) : Option (List String) := by
  classical
  exact if h : ∃ k, name k = s then (t.get fits h.choose).map (fun id => [id]) else none

theorem represents_posting (fits : Key → Bool) (t : Roots) : Represents fits t (posting fits t) := by
  intro k
  unfold posting
  split
  · rename_i h; rw [name_injective _ _ h.choose_spec]
  · rename_i h; exact False.elim (h ⟨k,rfl⟩)

private theorem after_release (f : Key → Bool) (t : Roots) (p : Posting) (r : Represents f t p)
    (k : Key) : Represents f (t.set f k none) (fun s => if s = name k then none else p s) := by
  intro x
  rw [write_lookup]
  by_cases eq : x = k
  · simp [eq]
  · have ne : name x ≠ name k := fun h => eq (name_injective _ _ h)
    simp [eq,ne,r x]

private theorem owner_iff (v : Option String) (id : String) :
    v.map (fun x => [x]) = some [id] ↔ v = some id := by cases v <;> simp

private theorem release_refines (f : Key → Bool) (ds : List Change) (t : Roots) (p : Posting)
    (r : Represents f t p) :
    match release f t ds, UniqueRelease.run p (ds.map Change.project) with
    | none,none => True
    | some u,some q => Represents f u q
    | _,_ => False := by
  induction ds generalizing t p with
  | nil => exact r
  | cons d ds ih =>
    cases prior : d.old with
    | none => simpa [release,UniqueRelease.run,Change.project,prior] using ih t p r
    | some k =>
      have correct : p (name k) = some [d.id] ↔ t.get f k = some d.id := by rw [r k,owner_iff]
      by_cases owner : t.get f k = some d.id
      · cases flag : d.unchanged with
        | true =>
          simpa [release,UniqueRelease.run,Change.project,prior,owner,correct.mpr owner,flag] using ih t p r
        | false =>
          simpa [release,UniqueRelease.run,Change.project,prior,owner,correct.mpr owner,flag] using
            ih _ _ (after_release f t p r k)
      · simp [release,UniqueRelease.run,Change.project,prior,owner,mt correct.mp owner]

private def Occupied (f : Key → Bool) (t : Roots) (p : Posting) : Prop :=
  ∀ k, (p (name k)).isSome = (t.get f k).isSome

private theorem after_claim (f : Key → Bool) (t : Roots) (p : Posting) (h : Occupied f t p)
    (k : Key) (owner : String) : Occupied f (t.set f k (some owner)) (UniqueClaims.occupy p (name k)) := by
  intro x
  rw [write_lookup]
  by_cases eq : x = k
  · simp [eq,UniqueClaims.occupy]
  · have ne : name x ≠ name k := fun same => eq (name_injective _ _ same)
    simp [eq,ne,UniqueClaims.occupy,h x]

private theorem claim_refines (f : Key → Bool) (ds : List Change) (t : Roots) (p : Posting)
    (r : Occupied f t p) :
    (claim f t ds).isSome = (UniqueClaims.insertRows p (ds.map Change.project)).isSome := by
  induction ds generalizing t p with
  | nil => rfl
  | cons d ds ih =>
    cases flag : d.unchanged with
    | true => simpa [claim,Change.project,UniqueClaims.insertRows,flag] using ih t p r
    | false =>
      cases key : d.next with
      | none => simpa [claim,Change.project,UniqueClaims.insertRows,flag,key] using ih t p r
      | some k =>
        cases full : (t.get f k).isSome with
        | true => simp [claim,Change.project,UniqueClaims.insertRows,UniqueIndex.Source.claimConflicts,flag,key,r k,full]
        | false =>
          simpa [claim,Change.project,UniqueClaims.insertRows,UniqueIndex.Source.claimConflicts,flag,key,r k,full] using
            ih _ _ (after_claim f t p r k d.id)

theorem check_refines (f : Key → Bool) (ds : List Change) (t : Roots) (p : Posting)
    (r : Represents f t p) : check f t ds = UniqueIndex.validate p (ds.map Change.project) := by
  have releaseOK := release_refines f ds t p r
  cases a : release f t ds <;> cases b : UniqueRelease.run p (ds.map Change.project) <;>
    simp only [a,b] at releaseOK
  · simp [check,UniqueIndex.validate,UniqueIndex.Source.phases,UniqueIndex.runPhases,a,b]
  · rename_i u q
    have occ : Occupied f u q := fun k => by rw [releaseOK k,Option.isSome_map]
    have ins := claim_refines f ds u q occ
    cases c : claim f u ds <;> cases e : UniqueClaims.insertRows q (ds.map Change.project) <;>
      simp_all [check,UniqueIndex.validate,UniqueIndex.Source.phases,UniqueIndex.runPhases]

end Kasumi.CompoundUnique
