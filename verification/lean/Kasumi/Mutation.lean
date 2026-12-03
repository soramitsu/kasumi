import Kasumi.MutationSource

namespace Kasumi.Mutation

/-- On an append-only collection the only legal command shape is an insert. -/
def ModeAllows (mode : Mode) (op : Write Body) (expected : Expected) : Prop :=
  mode = .mutable ∨ (∃ body, op = .put body) ∧ expected = .absent

/-- Compare the requested version with the document visible before the write. -/
def PreconditionHolds (old : Option (Document Body)) : Expected → Prop
  | .any => True
  | .absent => old = none
  | .version v => old.map Document.version = some v

/-- Relates the old document, command and complete projected effect. The
    supplied merge denotes the result of a successful Rust merge-patch call. -/
def Post (merge : Body → Body → Body) (op : Write Body)
    (old : Option (Document Body)) (epoch revision : UInt64) (versions : Bool)
    (result : Effect Body) : Prop :=
  result.receiptEntry = (if versions then some revision else none) ∧
  match op with
  | .put body => result.slot = some ⟨revision, body⟩ ∧ result.collectionEpoch = revision
  | .patch delta => ∃ previous, old = some previous ∧
      result.slot = some ⟨revision, merge previous.body delta⟩ ∧ result.collectionEpoch = revision
  | .delete => result.slot = none ∧
      result.collectionEpoch = (if old = none then epoch else revision)

private theorem mode_ok (mode : Mode) (op : Write Body) (expected : Expected) :
    Source.forbiddenMode mode op expected = false ↔ ModeAllows mode op expected := by
  cases mode <;> cases op <;> cases expected <;> simp [ModeAllows, Source.forbiddenMode, BEq.beq]

private theorem precondition_ok (expected : Expected) (old : Option (Document Body)) :
    Source.precondition expected old = true ↔ PreconditionHolds old expected := by
  cases expected <;> cases old <;> simp [PreconditionHolds, Source.precondition]

private theorem effect_ok (merge : Body → Body → Body) (op : Write Body)
    (old : Option (Document Body)) (epoch revision : UInt64) (versions : Bool) (result : Effect Body) :
    (Source.replacement merge op old).map (fun body => Source.install body old epoch revision versions)
      = .ok result ↔ Post merge op old epoch revision versions result := by
  cases result with
  | mk slot e r =>
    cases op <;> cases old <;>
      simp [Post, Source.replacement, Source.install, Except.map, eq_comm, and_assoc, and_comm, and_left_comm]

/-- Exact success criterion for the extracted projection. This includes the
    final document, collection epoch and optional per-target receipt version. -/
theorem execute_correct (merge : Body → Body → Body) (archived : Bool) (mode : Mode)
    (op : Write Body) (expected : Expected) (old : Option (Document Body))
    (epoch revision : UInt64) (versions : Bool) (result : Effect Body) :
    Source.execute merge archived mode op expected old epoch revision versions = .ok result ↔
    archived = false ∧ ModeAllows mode op expected ∧ PreconditionHolds old expected ∧
    Post merge op old epoch revision versions result := by
  rw [← mode_ok, ← precondition_ok, ← effect_ok]
  cases archived <;> cases hmode : Source.forbiddenMode mode op expected <;>
    cases hpre : Source.precondition expected old <;> simp [Source.execute, hmode, hpre]

/-- The archived-identity guard takes precedence over every document command. -/
theorem archived_conflict (merge : Body → Body → Body) (mode : Mode) (op : Write Body)
    (expected : Expected) (old : Option (Document Body)) (epoch revision : UInt64) (versions : Bool) :
    Source.execute merge true mode op expected old epoch revision versions = .error .conflict := rfl

/-- A version-fenced write can succeed only against that exact version. -/
theorem stale_version_conflict (merge : Body → Body → Body) (op : Write Body) (old : Option (Document Body))
    (epoch revision requested : UInt64) (versions : Bool) (stale : old.map Document.version ≠ some requested) :
    Source.execute merge false .mutable op (.version requested) old epoch revision versions = .error .conflict := by
  have h : Source.precondition (.version requested) old = false := by
    cases h : Source.precondition (.version requested) old
    · rfl
    · exact False.elim (stale ((precondition_ok _ _).mp h))
  have m := (mode_ok (.mutable) op (.version requested)).mpr (Or.inl rfl)
  simp [Source.execute, m, h]

/-- Missing patch targets report NotFound after the version guard succeeds. -/
theorem missing_patch (merge : Body → Body → Body) (delta : Body) (epoch revision : UInt64) (versions : Bool) :
    Source.execute merge false .mutable (.patch delta) .any none epoch revision versions = .error .notFound := rfl

/-- Every SDK builder projects to the specified operation and precondition. -/
theorem builder_contracts (value : Body) (v : UInt64) :
    Source.insert value = (.put value, .absent) ∧
    Source.upsert value = (.put value, .any) ∧
    Source.replace value v = (.put value, .version v) ∧
    Source.patch value = (.patch value, .any) ∧
    Source.patch_version value v = (.patch value, .version v) ∧
    (Source.delete : Write Body × Expected) = (.delete, .any) ∧
    (Source.delete_version v : Write Body × Expected) = (.delete, .version v) := by
  repeat' constructor

end Kasumi.Mutation
