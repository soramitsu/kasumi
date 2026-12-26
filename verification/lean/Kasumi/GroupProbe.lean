import Kasumi.GroupProbeSource

namespace Kasumi.GroupProbe
open Source

theorem inline_eq (rows other : UInt64) :
    inlineNonempty rows = (nonempty rows.toNat == 1) ∧
    inlineSmaller other rows = (smaller other.toNat rows.toNat == 1) := by
  constructor <;> rw [Bool.eq_iff_iff]
  · simp [inlineNonempty, nonempty, ← UInt64.toNat_inj]
  · simp [inlineSmaller, smaller, UInt64.le_iff_toNat_le]

theorem decisions_eq : makoto = rust := by
  unfold makoto rust
  congr 1
  · funext n
    rw [Bool.eq_iff_iff]
    simp [nonempty]
  · funext m n
    rw [Bool.eq_iff_iff]
    simp [smaller]

theorem inline_policy (rows other : UInt64) :
    inlineNonempty rows = rust.lookup rows.toNat ∧
    inlineSmaller other rows = rust.decline other.toNat rows.toNat := by
  rw [← decisions_eq]
  exact inline_eq rows other

variable {α : Type}

def polled (poll : Nat → Bool) (start count : Nat) : Prop :=
  ∀ i, start ≤ i → i < start + count → poll i

private theorem polled_cons (poll : Nat → Bool) (start count : Nat) :
    polled poll start (count + 1) ↔ poll start ∧ polled poll (start + 1) count := by
  constructor
  · intro ok
    exact ⟨ok start (by omega) (by omega), fun i h k => ok i (by omega) (by omega)⟩
  · rintro ⟨first, rest⟩ i lo hi
    by_cases h : i = start
    · exact h ▸ first
    · exact rest i (by omega) (by omega)

private theorem polled_nil (poll : Nat → Bool) (start : Nat) : polled poll start 0 := by
  intro i lo hi
  omega

/-- Charge all rows and visited values, even when the second lookup is
absent, invalid or would yield an empty intersection. -/
theorem charge_iff (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (values rows total : Nat) (v : values ≤ cap) (r : rows ≤ cap) :
    charge cap poll values rows ps = .ok total ↔
      total = rows + ps.flatten.length ∧ total ≤ cap ∧
      values + ps.length ≤ cap ∧ polled poll values ps.length := by
  induction ps generalizing values rows with
  | nil => simp [charge, v, polled_nil, eq_comm]; omega
  | cons p ps ih =>
    simp only [charge, List.flatten_cons, List.length_append, List.length_cons, polled_cons]
    by_cases ok : poll values
    · by_cases tooMany : values + 1 > cap
      · simp [ok, tooMany]
        omega
      · by_cases tooLong : rows + p.length > cap
        · simp [ok, tooMany, tooLong]
          omega
        · simp only [ok, tooMany, tooLong, ↓reduceIte, true_and]
          rw [Nat.add_comm ps.length, ← Nat.add_assoc, ← Nat.add_assoc]
          exact ih _ _ (by omega) (by omega)
    · simp [ok]

private theorem charge_append (cap : Nat) (poll : Nat → Bool)
    (before after : List (List α)) (values rows total : Nat)
    (ok : charge cap poll values rows before = .ok total) :
    charge cap poll values rows (before ++ after) =
      charge cap poll (values + before.length) total after := by
  induction before generalizing values rows with
  | nil =>
    simp [charge] at ok
    simp [ok]
  | cons p ps ih =>
    simp only [charge] at ok
    split at ok <;> try contradiction
    split at ok <;> try contradiction
    split at ok <;> try contradiction
    simp only [List.cons_append, List.length_cons, charge]
    rw [if_pos (by assumption), if_neg (by assumption), if_neg (by assumption),
        ih _ _ ok, Nat.add_comm ps.length, ← Nat.add_assoc]

/-- The visited and row counters are machine-safe provided the complete
range consists of nonempty postings with representable total length. -/
theorem counters_fit (size : UInt64) (before after : List (List α)) (p : List α)
    (positive : ∀ x ∈ before ++ p :: after, x ≠ [])
    (bounded : (before ++ p :: after).flatten.length ≤ size.toNat) :
    before.length + 1 < 2^64 ∧ before.flatten.length + p.length < 2^64 := by
  have sizes : ∀ (ps : List (List α)), (∀ x ∈ ps, x ≠ []) → ps.length ≤ ps.flatten.length := by
    intro ps
    induction ps with
    | nil => simp
    | cons x xs ih =>
      intro h
      simp only [List.mem_cons, forall_eq_or_imp] at h
      have := ih h.2
      have := List.length_pos_iff.mpr h.1
      simp only [List.length_cons, List.flatten_cons, List.length_append]
      omega
  have := sizes _ positive
  simp only [List.flatten_append, List.flatten_cons, List.length_append, List.length_cons] at this
  simp only [List.flatten_append, List.flatten_cons, List.length_append] at bounded
  have := size.toNat_lt
  omega

variable [DecidableEq α]

theorem scan_iff (other : List α) (poll : Nat → Bool) (i : Nat) (xs hits : List α) :
    scan other poll i xs = .ok hits ↔
      hits = xs.filter (· ∈ other) ∧ polled poll i xs.length := by
  induction xs generalizing i hits with
  | nil => simp [scan, polled_nil, eq_comm]
  | cons x xs ih =>
    simp only [scan, List.length_cons, polled_cons, List.filter_cons]
    by_cases ok : poll i
    · simp only [ok, ↓reduceIte, true_and]
      cases tail : scan other poll (i + 1) xs with
      | error e =>
        have bad : ¬polled poll (i + 1) xs.length := by
          intro h
          have := (ih _ _).mpr ⟨rfl, h⟩
          simp [tail] at this
        simp [bad]
      | ok rest =>
        obtain ⟨rfl, passed⟩ := (ih _ _).mp tail
        simp [passed, eq_comm]
    · simp [ok]

theorem probe_eq (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (second : Unit → Result α) (merge : Nat → Nat → Bool) :
    probe makoto cap poll ps second merge = probe rust cap poll ps second merge := by
  rw [decisions_eq]

theorem charge_first (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (second : Unit → Result α) (merge : Nat → Nat → Bool) (e : Failure)
    (failed : charge cap poll 0 0 ps = .error e) :
    probe makoto cap poll ps second merge = .error e := by
  simp [probe, failed]

/-- Even a value that would cross the candidate budget is polled first.
No later key lookup or cost comparison can hide this failure. -/
theorem first_stop (cap : Nat) (poll : Nat → Bool)
    (before after : List (List α)) (p : List α) (n : Nat)
    (second : Unit → Result α) (merge : Nat → Nat → Bool)
    (prior : charge cap poll 0 0 before = .ok n)
    (stop : ¬poll before.length ∨ before.length + 1 > cap ∨ n + p.length > cap) :
    probe makoto cap poll (before ++ p :: after) second merge =
      .error (if poll before.length then .budget else .cancelled) := by
  apply charge_first
  rw [charge_append _ _ _ _ _ _ _ prior, Nat.zero_add, charge]
  by_cases ok : poll before.length
  · simp [ok] at stop
    rcases stop with h | h <;> simp [ok, h]
  · simp [ok]

theorem empty (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (second : Unit → Result α) (merge : Nat → Nat → Bool)
    (charged : charge cap poll 0 0 ps = .ok 0) :
    probe makoto cap poll ps second merge = .ok (some []) := by
  simp [probe, charged, decisions_eq, rust]

theorem absent (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (merge : Nat → Nat → Bool) (n : Nat)
    (charged : charge cap poll 0 0 ps = .ok n) :
    probe makoto cap poll ps (fun _ => .ok none) merge = .ok (some []) := by
  simp [probe, charged]

theorem invalid_key (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (merge : Nat → Nat → Bool) (n : Nat) (pos : 0 < n)
    (charged : charge cap poll 0 0 ps = .ok n) :
    probe makoto cap poll ps (fun _ => .error .invalidKey) merge = .error .invalidKey := by
  simp [probe, charged, decisions_eq, rust, Nat.ne_of_gt pos]

theorem fallback_iff (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (other : List α) (merge : Nat → Nat → Bool) (n : Nat)
    (charged : charge cap poll 0 0 ps = .ok n) :
    probe makoto cap poll ps (fun _ => .ok (some other)) merge = .ok none ↔
      0 < n ∧ (other.length ≤ n ∨ merge n other.length) := by
  by_cases zero : n = 0
  · simp [probe, charged, decisions_eq, rust, zero]
  have pos : 0 < n := by omega
  by_cases small : other.length ≤ n
  · simp [probe, charged, decisions_eq, rust, small, zero, pos]
  cases h : scan other poll ps.length ps.flatten <;>
    cases m : merge n other.length <;>
    simp [probe, charged, decisions_eq, rust, small, zero, pos, m, h]

/-- The probe scans only a strictly larger second posting when the
cost estimate declines a merge. A successful scan polls every owner,
including those absent from the second posting. -/
theorem direct_iff (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (other hits : List α) (merge : Nat → Nat → Bool) (n : Nat)
    (charged : charge cap poll 0 0 ps = .ok n) :
    probe makoto cap poll ps (fun _ => .ok (some other)) merge = .ok (some hits) ↔
      hits = ps.flatten.filter (· ∈ other) ∧
        (n = 0 ∨ n < other.length ∧ ¬merge n other.length ∧ polled poll ps.length n) := by
  have total := ((charge_iff cap poll ps 0 0 n (by omega) (by omega)).mp charged).1
  simp only [Nat.zero_add] at total
  by_cases zero : n = 0
  · have h : ps.flatten = [] := List.length_eq_zero_iff.mp (by omega)
    rw [empty _ _ _ _ _ (zero ▸ charged), h]
    simp [zero]
  by_cases small : other.length ≤ n
  · simp [probe, charged, decisions_eq, rust, small, zero, Nat.not_lt.mpr small]
  have gt : n < other.length := Nat.lt_of_not_ge small
  by_cases combine : merge n other.length
  · simp [probe, charged, decisions_eq, rust, small, zero, combine]
  have nonzero : (n != 0) = true := by simp [zero]
  simp only [probe, charged, decisions_eq, rust, nonzero, zero, not_false_eq_true,
    small, gt, combine, decide_false, Bool.false_eq_true, ↓reduceIte, true_and, false_or]
  rw [total, ← scan_iff]
  cases scan other poll ps.length ps.flatten <;> simp

/-- Returning a direct result selects exactly the owners of the range
which also occur in the second posting. Set membership is independent of
the order used to materialize the host's ID set. -/
theorem selected (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (other hits : List α) (merge : Nat → Nat → Bool)
    (ok : probe makoto cap poll ps (fun _ => .ok (some other)) merge = .ok (some hits)) :
    hits = ps.flatten.filter (· ∈ other) ∧ hits.length ≤ cap := by
  cases charged : charge cap poll 0 0 ps with
  | error e => simp [probe, charged] at ok
  | ok n =>
    obtain ⟨total, within, -⟩ := (charge_iff cap poll ps 0 0 n (by omega) (by omega)).mp charged
    simp only [Nat.zero_add] at total
    have hit := ((direct_iff cap poll ps other hits merge n charged).mp ok).1
    exact ⟨hit, by rw [hit]; exact Nat.le_trans (List.length_filter_le _ _) (total ▸ within)⟩

theorem membership (cap : Nat) (poll : Nat → Bool) (ps : List (List α))
    (other hits : List α) (merge : Nat → Nat → Bool)
    (ok : probe makoto cap poll ps (fun _ => .ok (some other)) merge = .ok (some hits))
    (distinct : ps.flatten.Nodup) :
    hits.Nodup ∧ ∀ id, id ∈ hits ↔ id ∈ ps.flatten ∧ id ∈ other := by
  rw [(selected _ _ _ _ _ _ ok).1]
  exact ⟨distinct.filter _, by intro id; rw [List.mem_filter, decide_eq_true_eq]⟩

end Kasumi.GroupProbe
