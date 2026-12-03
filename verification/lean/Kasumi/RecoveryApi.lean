import Kasumi.RecoveryApiSource

namespace Kasumi.RecoveryApi

theorem permanent_start_identity [DecidableEq Req] (requested original : Req) (row : R) :
    replayedStart requested (some (original, row)) =
      (if original = requested then .retained row else .conflict) := rfl

theorem stop_missing (j : Journal A) (op id : Id) (r : UInt64) (valid : Record A → Bool)
    (absent : j.operations op = none) : stop j op id r valid = .missing := by simp [stop, absent]

theorem stop_replay (j : Journal A) (op id : Id) (r : UInt64) (valid : Record A → Bool)
    (row : Record A) (found : j.operations op = some row) (nonzero : id ≠ (0#128))
    (prior : row.stopId = some id) :
    stop j op id r valid = .replay row ∧ store j op (stop j op id r valid) = j.operations := by
  simp [stop, store, found, nonzero, prior]

theorem stop_other_identity (j : Journal A) (op old id : Id) (r : UInt64) (valid : Record A → Bool)
    (row : Record A) (found : j.operations op = some row) (prior : row.stopId = some old)
    (different : old ≠ id) : stop j op id r valid = .conflict := by
  by_cases n : id = (0#128) <;> simp [stop, found, prior, different, n]

theorem unresolved_effect_blocks_stop (j : Journal A) (op id phase : Id) (r : UInt64)
    (valid : Record A → Bool) (row : Record A) (found : j.operations op = some row)
    (first : row.stopId = none) (pending : row.pending = some phase)
    (begun : j.pendingEffects row.operation phase = some true) :
    stop j op id r valid = .conflict := by
  by_cases n : id = (0#128) <;> simp [stop, found, first, pending, begun, n]

theorem stop_update_exact (j : Journal A) (op id : Id) (r : UInt64) (valid : Record A → Bool)
    (row next : Record A) (found : j.operations op = some row) :
    stop j op id r valid = .update next ↔
      id ≠ (0#128) ∧ row.stopId = none ∧
      (∀ p, row.pending = some p → j.pendingEffects row.operation p = some false) ∧
      valid (stopUpdate row id r) = true ∧ next = stopUpdate row id r := by
  by_cases n : id = (0#128)
  · simp [stop, found, n]
  cases old : row.stopId with
  | some prior =>
    by_cases same : prior = id <;> simp [stop, found, n, old, same]
  | none =>
    cases p : row.pending with
    | none => cases v : valid (stopUpdate row id r) <;> simp [stop,found,n,old,p,v,eq_comm]
    | some pending =>
      cases a : j.pendingEffects row.operation pending with
      | none => simp [stop,found,n,old,p,a]
      | some attempted =>
        cases attempted <;> cases v : valid (stopUpdate row id r) <;> simp [stop,found,n,old,p,a,v,eq_comm] <;> grind

theorem stop_before_activation (row : Record A) (id : Id) (revision : UInt64)
    (before : row.activation = none) :
    stopUpdate row id revision =
      {row with stopId := some id, revision := revision, pending := none, phase := if row.activationAttempt.isSome then .StopActivation else .StopTarget} := by simp [stopUpdate, before]

theorem stop_after_activation (row : Record A) (id activation : Id) (revision : UInt64)
    (active : row.activation = some activation) :
    stopUpdate row id revision = {row with stopId := some id, revision} := by simp [stopUpdate, active]

theorem status_after_stop (j : Journal A) (op id : Id) (r : UInt64) (valid : Record A → Bool)
    (next : Record A) (success : stop j op id r valid = .update next) :
    let after := {j with operations := store j op (stop j op id r valid)}
    status after op = some next ∧ ∀ other, other ≠ op → status after other = status j other := by
  simp [status,store,success]
  intro k h
  simp [h]

theorem terminal_resume (p : Phase) : terminal p = true ↔ p = .Finished ∨ p = .Stopped := by
  cases p <;> decide

theorem resume_budget_exact (n : UInt16) : resumeBudget n = true ↔ 1 ≤ n ∧ n ≤ 16 := by simp [resumeBudget]

theorem status_requires_sampled_authority (j : Journal A) (op : Id) (term epoch : UInt64)
    (i a b z : Release) (encode : Record A → Bytes) (bytes : Bytes) :
    statusRead j op term epoch i a b z encode = some bytes ↔
      (∃ row, j.operations op = some row ∧ bytes = encode row) ∧
      ∀ sample ∈ [i,a,b,z], releaseOK term epoch sample = true := by
  rw [← List.all_eq_true]
  cases h : j.operations op <;>
    cases q : [i,a,b,z].all (releaseOK term epoch) <;>
    simp [statusRead, status, h, q, guard, failure, Alternative.failure] <;> grind

theorem release_authority_exact (term epoch : UInt64) (r : Release) :
    releaseOK term epoch r = true ↔ r.term = term ∧ r.epoch = epoch ∧
      r.admin = true ∧ r.live = true ∧ r.accessible = true := by simp [releaseOK, and_assoc]

theorem phase_requires_callback_recheck (r : T) (term epoch : UInt64) (a b : Release)
    (encode : T → Bytes) (callback : Option Bool) (result : Bytes) :
    phaseRead r term epoch a b callback encode = some result ↔
      releaseOK term epoch a = true ∧ releaseOK term epoch b = true ∧
      callback ≠ some false ∧ result = encode r := by
  cases x : releaseOK term epoch a <;> cases y : releaseOK term epoch b <;>
    cases callback with
    | none => simp [phaseRead, x, y, guard, failure, Alternative.failure, eq_comm]
    | some c => cases c <;> simp [phaseRead, x, y, guard, failure, Alternative.failure, eq_comm]

theorem post_proof_failure (m : Method) (e : E) :
    statusReply (Bytes := Bytes) m (.error e) = .unknown ↔
      m = .Start ∨ m = .Stop ∨ m = .Resume := by cases m <;> simp [statusReply]

theorem observation_changed [DecidableEq T] (a b : T) (live : Bool) (encode : T → Bytes)
    (different : a ≠ b) :
    observedRead (E := E) false live encode a b = some .changed ∧
    observedRead (E := E) true live encode a b = some .changed := by simp [observedRead, Ne.symm different]

theorem observations_match [DecidableEq T] (a b : T) (live : Bool)
    (encode : T → Bytes) (result : Bytes) :
    (observedRead (E := E) false live encode a b = some (.ok result) ↔ b = a ∧ result = encode a) ∧
    (observedRead (E := E) true live encode a b = some (.ok result) ↔ b = a ∧ live = true ∧ result = encode a) := by
  by_cases eq : b = a <;> cases live <;> simp [observedRead, eq, guard, failure, Alternative.failure] <;> grind

end Kasumi.RecoveryApi
