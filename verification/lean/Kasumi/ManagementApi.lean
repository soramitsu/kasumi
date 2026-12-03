import Kasumi.ManagementApiSource

namespace Kasumi.ManagementApi

/-- The business target uniquely determines both the operation and all
    request operands, including previous voters versus proposed voters. -/
theorem preserved_payloads (a b : Request) : dispatch a = dispatch b ↔ a = b := by
  cases a <;> cases b <;> simp [dispatch]

theorem successful_manage (r : Request) (passes : Management.Check → Bool)
    (execute : Task → Option Observed) (encode : Object → Except E Bytes)
    (release : Except E Unit) (bytes : Bytes) :
    invoke r passes execute encode release = some (.ok bytes) ↔
      (∀ c ∈ Management.requiredChecks (command r), passes c = true) ∧
      ∃ o, execute (dispatch r) = some o ∧ encode (response r o) = .ok bytes ∧ release = .ok () := by
  simp only [invoke, Management.prepare_is_exact]
  rw [← List.all_eq_true]
  cases p : (Management.requiredChecks (command r)).all passes <;>
    simp [guard, failure, Alternative.failure]
  cases execute (dispatch r) <;> simp [Management.acknowledgement_exact]

theorem status_membership_index (s : Status) (n : UInt64) :
    appliedMembership s = some n ↔ s.membershipIndex = some n ∧ ∃ a, s.appliedIndex = some a ∧ n ≤ a := by
  cases m : s.membershipIndex <;> cases a : s.appliedIndex <;> simp [appliedMembership, m, a]

theorem three_failure_domains (lookup : UInt64 → Option String) (v : Voters) :
    validateVoters lookup v = true ↔ v.ids.length = 3 ∧ ∃ ds,
      v.ids.mapM lookup = some ds ∧ ds.Nodup := by
  cases h : v.ids.mapM lookup <;> simp [validateVoters, h]

theorem activate_exact [DecidableEq R] (expected current : UInt64) (route : R) (old : Option R) :
    (activate expected current route old = .compareAndSwap ↔ old = none ∧ current = expected) ∧
    (activate expected current route old = .alreadyActive ↔ old = some route) := by
  cases old with
  | none => by_cases eq : current = expected <;> simp [activate, eq]
  | some val => by_cases eq : val = route <;> simp [activate, eq]

theorem publish_missing (f : String → String) (t log : String) (v : Voters) :
    publishVoters f t log v none = .missing := rfl

theorem publish_unchanged (f : String → String) (t log : String) (old : Route) (v : Voters) :
    publishVoters f t log v (some old) = .unchanged ↔ v = old.voters := by
  by_cases eq : old.voters = v
  · simp [publishVoters, eq]
  · simp [publishVoters, eq, Ne.symm eq]

/-- The proposed replacement for a changed route keeps its original
    incarnation and fences the idempotency key to this tenant and membership. -/
theorem publish_changed (f : String → String) (t log : String) (old : Route) (v : Voters)
    (changed : v ≠ old.voters) :
    publishVoters f t log v (some old) =
      .replace ("membership-" ++ f (t ++ "/" ++ old.incarnation ++ "/" ++ log))
        ⟨old.incarnation, v⟩ := by simp [publishVoters, Ne.symm changed]

/-- The selected replica installed both versions of the new key after its
    catalog save succeeded. A later release error can still withhold the
    acknowledgement. Other catalog and unwrapped-key entries are preserved. -/
theorem rotation_changes_only_selected_id (old : Keys W P) (id : String) (w : W) (p : P) :
    let next := installRotation old id w p
    next.active = id ∧ next.wrapped id = some w ∧ next.plain id = some p ∧
      (∀ k, k ≠ id → next.wrapped k = old.wrapped k ∧ next.plain k = old.plain k) := by
  simp [installRotation, put]
  intro k h
  simp [h]

/-- The observable state and acknowledgement at the point immediately after
    catalog publication. The final access check and release may still fail. The post error is the already classified handler failure.
    This makes the committed change explicit on all post-publication paths. -/
def finishRotation (old : Keys W P) (id : String) (w : W) (p : P)
    (post : Except (Management.Failure E) Unit) (encode : Object → Except E Bytes) (release : Except E Unit)
    (obs : Observed) : Keys W P × Except (Management.Failure E) Bytes :=
  (installRotation old id w p, match post with
   | .error e => .error e
   | .ok () => Management.acknowledge .RotateDataKey (encode (response .RotateDataKey obs)) release)

theorem rotation_withheld (old : Keys W P) (id : String) (w : W) (p : P)
    (value : Bytes) (e : E) (obs : Observed) :
    finishRotation old id w p (.ok ()) (fun _ => .ok value) (.error e) obs =
      (installRotation old id w p, .error .unknownOutcome) := by rfl

theorem rotation_accepted (old : Keys W P) (id : String) (w : W) (p : P)
    (encode : Object → Except E Bytes) (value : Bytes) (obs : Observed)
    (serialized : encode [("completed", .boolean true), ("scope", .text "this_replica")] = .ok value) :
    finishRotation old id w p (.ok ()) encode (.ok ()) obs =
      (installRotation old id w p, .ok value) := by
  simp only [finishRotation, response, serialized]
  rfl

end Kasumi.ManagementApi
