import Kasumi.AtomicSource
import Kasumi.Replay

namespace Kasumi.Atomic

/-- A selection at the preparation boundary has either the previous documents
    or the complete batch's documents. A failed attempt can carry an arbitrary
    partial scratch state; the rejected candidate must agree with the previous
    generation on all documents even when that scratch state is different. -/
def AtomicSelection (previous : Docs) (changed : Changes) (work : Attempt Docs Receipt Error) :
    Selection Docs Receipt Error → Prop
  | .fault _ => True
  | .observe docs _ => docs = previous
  | .candidate docs ids event (.error _) => docs = previous ∧ ids = [] ∧ event = .rejected
  | .candidate docs ids event (.ok receipt) =>
    work = .complete docs receipt ∧ ids = changed ∧ event = .committed

private theorem reject_atomic (previous : Docs) (changed : Changes) (work : Attempt Docs Receipt Error)
    (g : Gates) (e : Rejection Error) :
    AtomicSelection previous changed work (Source.reject previous g e) := by
  unfold Source.reject
  split
  · trivial
  · split
    · trivial
    · split <;> simp [AtomicSelection]

private theorem attempt_atomic (previous : Docs) (changed : Changes) (g : Gates)
    (work : Attempt Docs Receipt Error) :
    AtomicSelection previous changed work (Source.attempt previous changed g work) := by
  cases work with
  | complete docs receipt =>
    simp only [Source.attempt]
    split
    · trivial
    · split
      · split <;> simp [AtomicSelection]
      · apply reject_atomic
  | query scratch e => apply reject_atomic
  | corrupt => trivial
  | source => trivial

/-- Document atomicity for every fresh ordinary mutation preparation, including
    receipt/audit admission, failed validation, post-write quota rejection,
    and outer failures. The complete state is the output of the whole validated
    attempt. This theorem ends at candidate selection. -/
theorem fresh_atomic (previous : Docs) (changed : Changes) (g : Gates)
    (work : Attempt Docs Receipt Error) :
    AtomicSelection previous changed work (Source.fresh previous changed g work) := by
  unfold Source.fresh
  split
  · trivial
  · rfl
  · split
    · trivial
    · split
      · rfl
      · split
        · apply attempt_atomic
        · trivial

/-- Each successful write attempt which fits the acceptance budgets selects the
    full generation provided index materialization and receipt preparation succeed. -/
theorem complete_selection (previous docs : Docs) (changed : Changes) (receipt : Receipt) (g : Gates)
    (cap : Capacity) (hcap : g.accepted = some cap) (fits : Kasumi.Replay.Source.fits cap = true)
    (hfinish : g.finishAccepted = true) :
    Source.attempt (Error := Error) previous changed g (.complete docs receipt) =
      .candidate docs changed .committed (.ok receipt) := by
  simp [Source.attempt, hcap, fits, hfinish]

/-- A post-write quota failure discards the entire successful scratch generation.
    If the reserved rejection itself fails its budget, preparation faults. -/
theorem quota_rollback (previous docs : Docs) (changed : Changes) (receipt : Receipt) (g : Gates)
    (accept reject : Capacity) (ha : g.accepted = some accept) (hr : g.rejected = some reject)
    (quota : Kasumi.Replay.Source.fits accept = false) (hfinish : g.finishRejected = true) :
    Source.attempt (Error := Error) previous changed g (.complete docs receipt) =
    if Kasumi.Replay.Source.fits reject then .candidate previous [] .rejected (.error .quotaExceeded)
    else .fault .corruption := by
  cases h : Kasumi.Replay.Source.fits reject <;>
    simp [Source.attempt, Source.reject, ha, hr, quota, h, hfinish]

/-- Every deterministic query rejection retains its error and selects the old
    documents irrespective of partial writes, when rejection preparation finishes. -/
theorem query_rollback (previous scratch : Docs) (changed : Changes) (e : Error) (g : Gates)
    (cap : Capacity) (hr : g.rejected = some cap) (fits : Kasumi.Replay.Source.fits cap = true)
    (hfinish : g.finishRejected = true) :
    Source.attempt (Receipt := Receipt) previous changed g (.query scratch e) =
      .candidate previous [] .rejected (.error (.query e)) := by
  simp [Source.attempt, Source.reject, hr, fits, hfinish]

/-- Corruption and source failures bypass permanent rejection preparation. -/
theorem outer_failures (previous scratch : Docs) (changed : Changes) (g : Gates) :
    Source.attempt (Receipt := Receipt) (Error := Error) previous changed g (.corrupt scratch) =
      .fault .corruption ∧
    Source.attempt (Receipt := Receipt) (Error := Error) previous changed g (.source scratch) =
      .fault .source := ⟨rfl, rfl⟩

/-- When reserved audit capacity fails, the observer starts from the previous
    generation before any scratch document attempt begins. -/
theorem audit_reservation (previous : Docs) (changed : Changes) (g : Gates) (cap : Capacity)
    (work : Attempt Docs Receipt Error) (granted : g.permit = .granted)
    (hr : g.reserve = some cap) (full : Kasumi.Replay.Source.fits cap = false) :
    Source.fresh previous changed g work = .observe previous .auditUnavailable := by
  simp [Source.fresh, granted, hr, full]

end Kasumi.Atomic
