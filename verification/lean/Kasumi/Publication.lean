import Kasumi.PublicationSource

namespace Kasumi.Publication

/-- Independent visibility contract for the six normal publication paths. -/
def Requirements (pass : Gate → Bool) : Route → Prop
  | .singleDirect => True
  | .singleInstalled | .groupInstalled =>
    pass .receipt ∧ pass .capture ∧ pass .resolver ∧ pass .selection
  | .frozenDirect | .frozenInstalled | .frozenGroup => False

private theorem visible_general (route : Route) (ready callbackOK : Bool) (pass : Gate → Bool) :
    .visible ∈ (Source.run route ready callbackOK pass).2 ↔ ready = true ∧ callbackOK = true ∧
    (Source.plan route).gates.all pass = true ∧ (Source.plan route).swap = true := by
  cases ready <;> cases callbackOK <;> simp [Source.run]

/-- The candidate can become reader-visible iff its publisher confirmed and
    the checks corresponding to its route all completed. Frozen paths never
    exchange the visible pointer, including when their callback succeeds. -/
theorem visibility_iff (route : Route) (ready callbackOK : Bool) (pass : Gate → Bool) :
    .visible ∈ (Source.run route ready callbackOK pass).2 ↔
    ready = true ∧ callbackOK = true ∧ Requirements pass route := by
  rw [visible_general]
  cases route <;> simp [Source.plan, Requirements]

/-- Even a failure after the callback releases the apply guard. For an actual
    swap the release is later than visibility. -/
theorem release_last (route : Route) (ready callbackOK : Bool) (pass : Gate → Bool) :
    ∃ events, (Source.run route ready callbackOK pass).2 = events ++ [.released] := by
  cases ready <;> cases callbackOK <;> simp only [Source.run, Bool.not_true, Bool.not_false,
    Bool.false_eq_true, if_false, if_true]
  · exact ⟨[], rfl⟩
  · exact ⟨[], rfl⟩
  · exact ⟨[.refused (Source.plan route).callback], rfl⟩
  · exact ⟨_, rfl⟩

/-- Any visible installed ordinary command or standalone group has this exact
    ordered prefix. In particular, an externally confirmed publication can fail
    installation without swapping the in-memory selection. -/
theorem installed_order (route : Route) (hroute : route = .singleInstalled ∨ route = .groupInstalled)
    (ready callbackOK : Bool) (pass : Gate → Bool)
    (seen : .visible ∈ (Source.run route ready callbackOK pass).2) :
    Source.run route ready callbackOK pass =
      (.ok, [.confirmed .withSelection, .checked .receipt, .checked .capture,
             .checked .resolver, .checked .selection, .visible, .released]) := by
  obtain ⟨r, cb, required⟩ := (visibility_iff ..).mp seen
  rcases hroute with h | h <;> subst route <;>
    obtain ⟨gr, gc, gd, gs⟩ := required <;> simp [Source.run, Source.plan, r, cb, gr, gc, gd, gs]

/-- A failed publisher callback ends before visibility and before post-commit
    selection checks. Installed completion takes ownership of the callback's
    error, so the inner method returns Ok on that path. -/
theorem callback_refusal (route : Route) (pass : Gate → Bool) :
    Source.run route true false pass =
      (match route with
       | .singleDirect | .frozenDirect => .error
       | _ => .ok,
       [.refused (Source.plan route).callback, .released]) := by
  cases route <;> rfl

/-- An accepted candidate without installed application sources crosses the
    ordinary callback, then the pointer swap, then releases its apply owner. -/
theorem direct_order (pass : Gate → Bool) :
    Source.run .singleDirect true true pass = (.ok, [.confirmed .direct, .visible, .released]) := rfl

end Kasumi.Publication
