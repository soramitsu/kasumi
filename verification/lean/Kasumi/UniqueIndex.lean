import Kasumi.UniqueClaims
import Kasumi.UniqueLogical
import Kasumi.StagedFinalize

/-! Resident single-field unique constraint in one changed collection. A
string key represents a successfully interpreted scalar, with equality
preserved by its representation. A missing field has no key. A present
JSON null is a key. Source reads, repeatable immutable deltas, context,
definition and index-generation validation are premises of this projection. -/
namespace Kasumi.UniqueIndex
open UniqueRelease UniqueKeys UniqueClaims

def runPhases (p : Posting) (xs : List Delta) : List Phase → Except Client.Rust.DatabaseCode Unit
  | [] => .ok ()
  | .release :: rest =>
    match run p xs with
    | none => .error Source.oldOwnerError
    | some remaining => runPhases remaining xs rest
  | .claim :: rest =>
    match insertRows p xs with
    | none => .error Source.claimError
    | some occupied => runPhases occupied xs rest

def validate (p : Posting) (xs : List Delta) := runPhases p xs Source.phases

def Available (p : Posting) (xs : List Delta) : Prop :=
  (claims xs).Nodup ∧ ∀ k ∈ claims xs, k ∈ freed xs ∨ p k = none

instance (p : Posting) (xs : List Delta) : Decidable (Available p xs) :=
  inferInstanceAs (Decidable ((claims xs).Nodup ∧ ∀ k ∈ claims xs, k ∈ freed xs ∨ p k = none))

/-- Arbitrarily many changed rows may simultaneously exchange old keys.
A new claim conflicts exactly when a second changed row claims it, or an
existing owner retains it. Old ownership is measured on the predecessor. -/
theorem decision (p : Posting) (xs : List Delta) (distinct : (oldKeys xs).Nodup)
    (owners : Owns p xs) :
    validate p xs = if Available p xs then .ok () else .error .Conflict := by
  let remaining : Posting := fun k => if k ∈ freed xs then none else p k
  have released : run p xs = some remaining := run_frees distinct owners
  have possible : (insertRows remaining xs).isSome = true ↔ Available p xs := by
    rw [insert_projection,insert_exact]
    unfold Available
    refine and_congr_right (fun _ => forall_congr' fun k => forall_congr' fun _ => ?_)
    by_cases h : k ∈ freed xs <;> simp [remaining,h]
  cases result : insertRows remaining xs with
  | none =>
    have unavailable : ¬ Available p xs := by simpa [result] using possible.symm
    simp [validate,Source.phases,runPhases,released,result,Source.claimError,unavailable]
  | some marked =>
    have available := possible.mp (by simp [result])
    simp [validate,Source.phases,runPhases,released,result,available]

def finalKeys (resident : List String) (xs : List Delta) :=
  resident.filter (fun k => !(freed xs).contains k) ++ claims xs

/-- An independent uniqueness specification over every retained resident key
and every arriving key. A conflict cannot be hidden by an earlier deletion
or a repeated new key. -/
theorem final_unique (p : Posting) (xs : List Delta) (resident : List String)
    (distinct : (oldKeys xs).Nodup) (owners : Owns p xs) (uniquePrior : resident.Nodup)
    (faithful : ∀ k, k ∈ resident ↔ (p k).isSome = true) :
    validate p xs = if (finalKeys resident xs).Nodup then .ok () else .error .Conflict := by
  rw [decision p xs distinct owners]
  have test : (finalKeys resident xs).Nodup ↔ Available p xs :=
    final_keys_nodup xs uniquePrior faithful
  by_cases allowed : Available p xs
  · simp [allowed,test.mpr allowed]
  · simp [allowed,mt test.mp allowed]

theorem old_index_corrupt (p : Posting) (d : Delta) (ds : List Delta) (k : String)
    (old : d.old = some k) (wrong : p k ≠ some [d.id]) :
    validate p (d :: ds) = .error .Corruption := by
  simp [validate, Source.phases, runPhases, old_owner_mismatch old wrong, Source.oldOwnerError]

theorem swap (p : Posting) (left right a b : String) (diff : left ≠ right)
    (l : p left = some [a]) (r : p right = some [b]) :
    validate p [⟨a,some left,some right,false⟩,⟨b,some right,some left,false⟩] = .ok () := by
  apply (decision p _ _ _).trans
  · simp [Available,claims,freed,diff,diff.symm]
  · simp [oldKeys,diff]
  · simp [Owns,l,r]

/-- A captured single-field descriptor. The list enumerates IDs from the
ordered change journal. Each stored raw value is a value at the JSON pointer.
Its scalar encoding is canonical and equality-faithful, including a distinct
encoding for null. Absence of the pointer is represented by none. -/
structure Index (B Raw : Type) where
  collection : String
  ids : List String
  field : B → Option Raw
  scalar : Raw → String
  prior : Posting

def deltas [DecidableEq Raw] (index : Index B Raw) (old next : BatchWriteApi.Store B)
    (changed : BatchWriteApi.Target → Bool) : List Delta :=
  (index.ids.filter (fun id => changed (index.collection,id))).map fun id =>
    let a := old.slot (index.collection,id)
    let b := next.slot (index.collection,id)
    let raw := fun (o : Mutation.Document B) => index.field o.body
    ⟨id,(a.bind raw).map index.scalar,(b.bind raw).map index.scalar,
     match a,b with | some x,some y => decide (raw x = raw y) | _,_ => false⟩

/-- Compare the actual projected old and new JSON fields. Equal raw fields
necessarily have equal canonical unique keys, even for a payload-only edit. -/
theorem stable_keys [DecidableEq Raw] (index : Index B Raw) (old next : BatchWriteApi.Store B)
    (changed : BatchWriteApi.Target → Bool) :
    ∀ d ∈ deltas index old next changed, d.unchanged = true → d.old = d.newKey := by
  intro d member
  obtain ⟨id,_,rfl⟩ := List.mem_map.mp member
  cases a : old.slot (index.collection,id) <;> cases b : next.slot (index.collection,id) <;>
    simp <;> exact fun eq => congrArg (Option.map index.scalar) eq

def Complete (index : Index B Raw) (changed : BatchWriteApi.Target → Bool) : Prop :=
  index.ids.Nodup ∧ ∀ k, changed k = true ↔ k.1 = index.collection ∧ k.2 ∈ index.ids

/-- Exact coverage of all touched documents for the selected single changed
collection, assuming its IDs enumerate the BTreeMap/BTreeSet journal. -/
theorem journal_coverage [DecidableEq Raw] (index : Index B Raw) (old next : BatchWriteApi.Store B)
    (changed : BatchWriteApi.Target → Bool) (complete : Complete index changed) (k : BatchWriteApi.Target) :
    changed k = true ↔ k.1 = index.collection ∧ k.2 ∈ (deltas index old next changed).map Delta.id := by
  rcases k with ⟨coll,id⟩
  simp only [deltas,List.map_map,Function.comp_def]
  by_cases same : coll = index.collection
  · subst coll
    have iff := complete.2 (index.collection,id)
    simp_all
  · simpa [same] using complete.2 (coll,id)

/-- The source validator can yield only these two query errors in this branch
once both visits and all scalar conversions succeed. -/
def stageResult : Except Client.Rust.DatabaseCode Unit → Except StagedApi.Error Unit
  | .ok _ => .ok ()
  | .error .Conflict => .error .conflict
  | .error .Corruption => .error .corrupt
  | .error other => .error (.rejected (reprStr other))

def withIndex [DecidableEq Raw] (checks : StagedFinalize.Checks B) (index : Index B Raw) :
    StagedFinalize.Checks B := {checks with
      indexes := fun old next changed => stageResult (validate index.prior (deltas index old next changed))}

/-- The prepared staged transition, on one changed collection with one
single-field constraint and a complete enumeration of its changed IDs.
Old/new document values are read directly from the original generation and
the ordinary batch specification. A uniqueness collision therefore rolls back
the entire multi-operation candidate. -/
theorem staged_decision [DecidableEq Raw] (index : Index B Raw) (checks : StagedFinalize.Checks B)
    (s : StagedApi.Stage B) (old : BatchWriteApi.Store B) (env : BatchWriteApi.Rules B)
    (ctx : BatchWriteApi.Context) (limit : Nat) (rev : UInt64)
    (admitted : StagedFinalize.Admitted s old env (withIndex checks index) ctx limit rev) :
    let os := StagedFinalize.operations s
    let next := os.foldl (BatchWriteApi.applySpec env.merge rev) old
    let touched := StagedFinalize.changed os
    let xs := deltas index old next touched
    Complete index touched → ∀ (unaffected : List String), Owns index.prior xs →
      (unaffected ++ oldKeys xs).Nodup →
      (∀ k, k ∈ unaffected ++ oldKeys xs ↔ (index.prior k).isSome = true) →
      (∀ k, touched k = true ↔ k.1 = index.collection ∧ k.2 ∈ xs.map Delta.id) ∧
      StagedApi.finalize s old Get.validName (BatchWriteApi.snapshot env old ctx) ctx.evaluatedAt limit
        (StagedFinalize.writer (withIndex checks index) env rev) =
      if (unaffected ++ xs.filterMap Delta.newKey).Nodup then
        .selected (StagedApi.clear s (.finished (.ok rev))) next (.ok rev) true
      else
        .selected (StagedApi.clear s (.finished (.error .conflict))) old (.error .conflict) false := by
  intro os next touched xs complete unaffected owners uniquePrior faithful
  refine ⟨journal_coverage index old next touched complete, ?_⟩
  have distinct := (List.nodup_append.mp uniquePrior).2.1
  have verdict := final_unique index.prior xs (unaffected ++ oldKeys xs) distinct owners uniquePrior faithful
  have perm := UniqueLogical.final_keys_perm unaffected xs uniquePrior (stable_keys index old next touched)
  have uniqueFinal : (finalKeys (unaffected ++ oldKeys xs) xs).Nodup ↔
      (unaffected ++ xs.filterMap Delta.newKey).Nodup := perm.nodup_iff
  rw [StagedFinalize.finalize_batch _ _ _ _ _ _ _ admitted]
  change (match stageResult (validate index.prior xs) with
      | .ok _ => _ | .error .source => _ | .error .corrupt => _ | .error e => _) = _
  rw [verdict]
  by_cases yes : (unaffected ++ xs.filterMap Delta.newKey).Nodup
  · simp [yes,uniqueFinal.mpr yes,stageResult]
    rfl
  · simp [yes,mt uniqueFinal.mp yes,stageResult]

end Kasumi.UniqueIndex
