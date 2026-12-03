import Kasumi.ReplaySource

namespace Kasumi.Replay

def CanRelease (capacity : Capacity) : Prop :=
  capacity.audit = true ∧ capacity.snapshot = true ∧ capacity.completion = true

private theorem fits_iff (capacity : Capacity) : Source.fits capacity = true ↔ CanRelease capacity := by
  simp [Source.fits, CanRelease, and_assoc]

variable (documents : Documents) (rows : Rows) (indexes : Indexes) (revision : UInt64)
         (primary fallback : Capacity) (digest : String)

/-- An authorized lookup may enter fresh materialization iff the selected
    receipt store certified absence. Admission errors also exit this path. -/
theorem fresh_iff (denial : Option (Failure OtherError)) (lookup : Option (Row Receipt OtherError)) :
    Source.prepare documents rows indexes revision primary fallback denial digest lookup = .fresh ↔
    denial = none ∧ lookup = none := by
  cases denial <;> cases lookup <;> simp [Source.prepare]

/-- All returning observations preserve the projected document state, existing
    receipt table and indexes. They advance the revision, report an empty change
    set and request no receipt publication, including when audit capacity fails. -/
theorem observation_effects (denial : Option (Failure OtherError)) (lookup : Option (Row Receipt OtherError))
    (candidate : Prepared Receipt OtherError Documents Rows Indexes)
    (h : Source.prepare documents rows indexes revision primary fallback denial digest lookup =
      .observation candidate) :
    candidate.documents = documents ∧ candidate.rows = rows ∧ candidate.indexes = indexes ∧
    candidate.revision = revision ∧ candidate.changed = [] ∧ candidate.publishesReceipt = false := by
  cases denial <;> cases lookup <;> simp [Source.prepare] at h <;> subst candidate <;>
    simp [Source.observe]

/-- If the requested observation has capacity, an exact replay delivers the
    original successful or rejected outcome, and a different digest delivers
    Conflict. Either outcome keeps the previously selected row. -/
theorem found_response (row : Row Receipt OtherError)
    (candidate : Prepared Receipt OtherError Documents Rows Indexes)
    (h : Source.prepare documents rows indexes revision primary fallback none digest (some row) =
      .observation candidate) (capacity : CanRelease primary) :
    (digest = row.digest → candidate.outcome = row.outcome) ∧
    (digest ≠ row.digest → candidate.outcome = .error .conflict) ∧ candidate.rows = rows := by
  simp [Source.prepare] at h
  subst candidate
  by_cases same : digest = row.digest <;>
    simp [Source.observe, (fits_iff primary).mpr capacity, eq_comm, same]

/-- Replaying a found row cannot reach fresh application. Any eventual response
    equals the selected outcome (or digest conflict), unless the first audit did
    not fit. A fallback rejection audit can itself be omitted. -/
theorem audit_fallback (row : Row Receipt OtherError)
    (candidate : Prepared Receipt OtherError Documents Rows Indexes)
    (h : Source.prepare documents rows indexes revision primary fallback none digest (some row) =
      .observation candidate) (noCapacity : ¬ CanRelease primary) :
    candidate.outcome = .error .auditUnavailable ∧
      (candidate.newAudit = some .rejected ↔ CanRelease fallback) ∧
      (candidate.newAudit = none ↔ ¬ CanRelease fallback) := by
  simp [Source.prepare] at h
  subst candidate
  have first : Source.fits primary = false := by
    cases h : Source.fits primary <;> simp_all [← fits_iff]
  rw [← fits_iff]
  cases second : Source.fits fallback <;> simp [Source.observe, first, second]

/-- Current admission errors take precedence over the retained row. Even its
    existence and digest do not affect the prepared observation. -/
theorem admission_precedes_replay (denial : Failure OtherError) (lookup : Option (Row Receipt OtherError)) :
    Source.prepare documents rows indexes revision primary fallback (some denial) digest lookup =
      .observation (Source.observe documents rows indexes revision primary fallback (.error denial)) := rfl

end Kasumi.Replay
