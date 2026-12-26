import Kasumi.GroupSampleSource

namespace Kasumi.GroupSample
open Source

theorem inline_eq (matched len run : UInt64) :
    inlineStart matched = (start matched.toNat != 0) ∧
    (inlineRecord len run).toNat = record len.toNat run.toNat ∧
    inlineFull len = (full len.toNat != 0) := by
  refine ⟨?_, ?_, ?_⟩
  · rw [Bool.eq_iff_iff]
    simp [inlineStart, start, UInt64.lt_iff_toNat_lt]
  · simp [inlineRecord, record, UInt64.lt_iff_toNat_lt, UInt64.le_iff_toNat_le]
    split <;> simp <;> omega
  · rw [Bool.eq_iff_iff]
    simp [inlineFull, full, ← UInt64.toNat_inj]

/-- Inside the loop the length is below capacity. This gives the
original Rust transition, including the retained partial length. -/
theorem step_eq (active : Bool) (len run : Nat) (room : len < 8) :
    step active len run =
      if active ∧ run ≤ 1 then (true, len + 1, some len) else (false, len, none) := by
  cases active <;> by_cases hit : run > 1 <;>
    simp [step, record, hit, Nat.not_le.mpr room] <;> omega

theorem slot_safe (active : Bool) (len run i : Nat)
    (write : (step active len run).2.2 = some i) :
    i = len ∧ i < 8 ∧ (step active len run).2.1 = i + 1 := by
  by_cases room : len < 8
  · rw [step_eq _ _ _ room] at write ⊢
    split at write <;> simp_all
  · have bound : len ≥ 8 := by omega
    cases active <;> simp [step, record, bound] at write

theorem inactive (len : Nat) (xs : List Entry) :
    walk false len xs = ⟨len, [], []⟩ := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [walk, step, ih]

def single (x : Entry) : Bool := x.2 ≤ 1

/-- Write the initial sequence of singleton seeds up to the available
capacity. Only filling the last slot leaves later runs unread. -/
theorem walk_eq (len : Nat) (xs : List Entry) (room : len < 8) :
    walk true len xs =
      let chosen := (xs.take (8 - len)).takeWhile single
      let size := len + chosen.length
      ⟨size, chosen.map Prod.fst, if size = 8 then xs.drop (8 - len) else []⟩ := by
  induction xs generalizing len with
  | nil => simp [walk]
  | cons x xs ih =>
    obtain ⟨id, run⟩ := x
    have cap : 8 - len = (8 - (len + 1)) + 1 := by omega
    by_cases hit : run ≤ 1
    · by_cases last : len + 1 = 8
      · simp [walk, cap, step_eq _ _ _ room, hit, full, last, single]
      · have more : len + 1 < 8 := by omega
        simp [walk, cap, step_eq _ _ _ room, hit, full, last, single, ih _ more,
          Nat.add_assoc, Nat.add_comm 1]
    · simp [walk, cap, step_eq _ _ _ room, hit, inactive, single, Nat.ne_of_lt room]

theorem sample_eq (matched : Nat) (xs : List Entry) :
    sample matched xs =
      let chosen := if matched > 8 then (xs.take 8).takeWhile single else []
      ⟨chosen.length, chosen.map Prod.fst, if chosen.length = 8 then xs.drop 8 else []⟩ := by
  by_cases large : matched > 8
  · simp [sample, start, large, walk_eq 0 _ (by decide)]
  · simp [sample, start, large, inactive]

private theorem singles (xs : List Entry) :
    (xs.takeWhile single).length = xs.length ↔ ∀ x ∈ xs, x.2 ≤ 1 := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    by_cases ok : x.2 ≤ 1 <;> simp [single, ok, ih]

/-- A valid run always includes its seed. Thus exactly eight initial
singleton runs force the fallback when there are more than eight IDs. -/
theorem fallback_iff (matched : Nat) (xs : List Entry) (positive : ∀ x ∈ xs, 0 < x.2) :
    fallback matched xs = true ↔
      8 < matched ∧ 8 ≤ xs.length ∧ ∀ x ∈ xs.take 8, x.2 = 1 := by
  by_cases large : matched > 8
  · simp [fallback, sample_eq, large, full, -Prod.forall]
    have len := (List.takeWhile_prefix single (l := xs.take 8)).length_le
    constructor
    · intro enough
      have eq : ((xs.take 8).takeWhile single).length = (xs.take 8).length := by
        rw [List.length_take] at len ⊢
        omega
      refine ⟨by rw [List.length_take] at len; omega, ?_⟩
      intro x hx
      have := positive x (List.mem_of_mem_take hx)
      have := (singles _).mp eq x hx
      omega
    · rintro ⟨enough, ok⟩
      rw [(singles _).mpr (fun x hx => Nat.le_of_eq (ok x hx)), List.length_take]
      omega
  · simp [fallback, sample_eq, large, full]

theorem fallback_ids (matched : Nat) (xs : List Entry) (stop : fallback matched xs) :
    (sample matched xs).written = (xs.take 8).map Prod.fst ∧
    (sample matched xs).unread = xs.drop 8 ∧
    0 < matched - 8 ∧ matched - 8 + 8 = matched := by
  by_cases large : matched > 8
  · simp [fallback, sample_eq, large, full] at stop
    have pre := List.takeWhile_prefix single (l := xs.take 8)
    have len := pre.length_le
    rw [List.length_take] at len
    have eq := pre.eq_of_length (by rw [List.length_take]; omega)
    simp [sample_eq, large, eq, List.length_take]
    omega
  · simp [fallback, sample_eq, large, full] at stop

end Kasumi.GroupSample
