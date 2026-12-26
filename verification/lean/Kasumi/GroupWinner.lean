import Kasumi.GroupWinnerSource
import Kasumi.GroupBounds

namespace Kasumi.GroupWinner
open Source

/-- Each step is called before the requested number of winners is reached. -/
theorem step_eq (w x best limit : Nat) (live : w < limit) :
    step w x best limit = rustStep w x best limit := by
  by_cases hit : x = best <;> simp [step, rustStep, hit, Nat.not_le.mpr live]

/-- The public entry also accepts a full page or a zero limit. -/
theorem step_idle (w x best limit : Nat) (done : limit ≤ w) :
    step w x best limit = (w, 0) := by
  simp [step, done]

private def addHit (w x best : Nat) := w + if x = best then 1 else 0

private theorem update (w x best limit : Nat) (live : w < limit) :
    rustStep w x best limit =
      (addHit w x best, if addHit w x best = limit then 1 else 0) := by
  by_cases hit : x = best <;> simp [rustStep, hit, addHit, Nat.ne_of_lt live]

private theorem live_bound (w x best limit : Nat) (live : w < limit) :
    addHit w x best ≤ limit := by
  unfold addHit
  split <;> omega

/-- No reached increment can overflow a 64-bit word. -/
theorem step_fits (w x best limit : Nat) (live : w < limit) (fits : limit < 2^64) :
    (step w x best limit).1 < 2^64 := by
  rw [step_eq _ _ _ _ live, update _ _ _ _ live]
  exact Nat.lt_of_le_of_lt (live_bound _ _ _ _ live) fits

/-- The Rust and Makoto probes return the same prefix length, including
when the caller exhausts the probe without enough matching lengths. -/
theorem walk_eq (xs : List Nat) (best limit w : Nat) (live : w < limit) :
    walk step best limit w xs = walk rustStep best limit w xs := by
  induction xs generalizing w with
  | nil => rfl
  | cons x xs ih =>
    simp only [walk, step_eq _ _ _ _ live, update _ _ _ _ live]
    split
    · rfl
    · have := live_bound w x best limit live
      rw [ih _ (by omega)]

/-- The generated constructor checks exactly the live probe invariant. -/
theorem new_counter_iff (w limit : Nat) (s : Counter) :
    newCounter w limit = some s ↔ w < limit ∧ s = (w, limit) := by
  by_cases live : w < limit <;> simp [newCounter, live, eq_comm]

/-- The generated step returns the public count. Its successor exists
exactly when the public step continues, with the same limit and a live
count. A completed page has no successor. -/
theorem active_step_eq (w x best limit : Nat) (live : w < limit) :
    let p := step w x best limit
    activeStep (w, limit) x best =
      (p.1, if p.2 = 1 then none else some (p.1, limit)) ∧
    (p.2 = 1 ↔ p.1 = limit) ∧ (p.2 ≠ 1 → p.1 < limit) := by
  rw [step_eq _ _ _ _ live]
  by_cases hit : x = best
  · by_cases full : w + 1 = limit
    · simp [activeStep, rustStep, hit, full]
    · simp [activeStep, rustStep, hit, full, show w + 1 < limit by omega]
  · simp [activeStep, rustStep, hit, live, Nat.ne_of_lt live]

theorem active_step_fits (w x best limit : Nat) (live : w < limit) (fits : limit < 2^64) :
    (activeStep (w, limit) x best).1 < 2^64 := by
  rw [(active_step_eq w x best limit live).1]
  exact step_fits _ _ _ _ live fits

private theorem active_walk_eq (xs : List Nat) (best limit w : Nat) (live : w < limit) :
    wholeWinners (fun s x => (activeStep s x best).2) (w, limit) xs =
      walk step best limit w xs := by
  induction xs generalizing w with
  | nil => rfl
  | cons x xs ih =>
    obtain ⟨eq, _, fresh⟩ := active_step_eq w x best limit live
    simp only [wholeWinners, eq, walk]
    by_cases stop : (step w x best limit).2 = 1
    · simp only [stop, ↓reduceIte]
    · simp only [if_neg stop, ih _ (fresh stop)]

private theorem rust_walk_eq (xs : List Nat) (best limit w : Nat) :
    wholeWinners (rustAdvance best limit) w xs = walk rustStep best limit w xs := by
  induction xs generalizing w with
  | nil => rfl
  | cons x xs ih =>
    simp only [wholeWinners, walk, rustAdvance]
    by_cases stop : (rustStep w x best limit).2 = 1 <;> simp only [stop, ↓reduceIte, ih]

/-- The shared host loop stops at the same prefix for the generated
counter, the checked source and the Rust reference. -/
theorem active_probe_eq (xs : List Nat) (best limit : Nat) (positive : 0 < limit) :
    activeProbe best limit xs = probe best limit xs ∧
    activeProbe best limit xs =
      wholeWinners (rustAdvance best limit) 0 (xs.take (cap xs.length)) := by
  simp only [activeProbe, newCounter, positive, ↓reduceIte, Option.bind_some,
    active_walk_eq _ _ _ _ positive, probe, rust_walk_eq]
  exact ⟨trivial, walk_eq _ _ _ _ positive⟩

private theorem count_cons (xs : List Nat) (w x best : Nat) :
    w + (x :: xs).count best = addHit w x best + xs.count best := by
  simp only [List.count_cons, beq_iff_eq, addHit]
  omega

private theorem walk_spec (xs : List Nat) (best limit w : Nat) (live : w < limit) :
    match walk step best limit w xs with
    | none => w + xs.count best < limit
    | some n =>
        n ≤ xs.length ∧ w + (xs.take n).count best = limit ∧
          ∀ i < n, w + (xs.take i).count best < limit := by
  induction xs generalizing w with
  | nil => simpa [walk] using live
  | cons x xs ih =>
    simp only [walk, step_eq _ _ _ _ live, update _ _ _ _ live]
    by_cases stop : addHit w x best = limit
    · rw [if_pos stop]
      refine ⟨by simp, ?_, ?_⟩
      · simp [List.take_succ_cons, count_cons, stop]
      · intro i hi
        have : i = 0 := by omega
        simp [this, live]
    rw [if_neg stop]
    have := live_bound w x best limit live
    specialize ih (addHit w x best) (by omega)
    cases h : walk step best limit (addHit w x best) xs with
    | none =>
      rw [h] at ih
      simpa only [Option.map_none, count_cons] using ih
    | some n =>
      rw [h] at ih
      obtain ⟨len, hits, earlier⟩ := ih
      refine ⟨by simpa using len, ?_, ?_⟩
      · rw [List.take_succ_cons, count_cons, hits]
      · intro i hi
        cases i with
        | zero => simp [live]
        | succ i =>
          rw [List.take_succ_cons, count_cons]
          exact earlier i (by omega)

/-- The successful prefix ends at the first point with exactly limit
matching postings. If fewer match, the caller must fall back to a scan. -/
theorem probe_spec (xs : List Nat) (best limit : Nat) (positive : 0 < limit) :
    match probe best limit xs with
    | none => (xs.take (cap xs.length)).count best < limit
    | some n =>
        n ≤ xs.length ∧ n ≤ 64 ∧ n ≤ xs.length / 32 ∧
        (xs.take n).count best = limit ∧
        ∀ i < n, (xs.take i).count best < limit := by
  have spec := walk_spec (xs.take (cap xs.length)) best limit 0 positive
  unfold probe
  cases h : walk step best limit 0 (xs.take (cap xs.length)) with
  | none => rw [h] at spec; simpa using spec
  | some n =>
    rw [h] at spec
    obtain ⟨len, hits, earlier⟩ := spec
    rw [List.length_take] at len
    unfold cap at len
    have trim (i : Nat) (le : i ≤ n) :
        (xs.take (cap xs.length)).take i = xs.take i := by
      rw [List.take_take, Nat.min_eq_left (by unfold cap; omega)]
    refine ⟨by omega, by omega, by omega, ?_, ?_⟩
    · simpa only [trim n (Nat.le_refl _), Nat.zero_add] using hits
    · intro i hi
      simpa only [trim i (Nat.le_of_lt hi), Nat.zero_add] using earlier i hi

/-- A potential winner lying just outside the cap cannot affect the result. -/
theorem miss_iff (xs : List Nat) (best limit : Nat) (positive : 0 < limit) :
    probe best limit xs = none ↔ (xs.take (cap xs.length)).count best < limit := by
  have spec := probe_spec xs best limit positive
  cases h : probe best limit xs with
  | none =>
    rw [h] at spec
    exact iff_of_true rfl spec
  | some n =>
    rw [h] at spec
    obtain ⟨_, small, sample, enough, _⟩ := spec
    have le : n ≤ cap xs.length := by unfold cap; omega
    have mono := List.Sublist.count_le best (List.take_sublist n (xs.take (cap xs.length)))
    rw [List.take_take, Nat.min_eq_left le, enough] at mono
    exact iff_of_false (by simp) (Nat.not_lt.mpr mono)

/-- The final inspected posting is itself a winner, including at the cap. -/
theorem last_winner (xs : List Nat) (best limit : Nat) (positive : 0 < limit)
    (i : Nat) (found : probe best limit xs = some (i + 1)) :
    ∃ h : i < xs.length, xs[i] = best := by
  have spec := probe_spec xs best limit positive
  rw [found] at spec
  obtain ⟨len, _, _, full, earlier⟩ := spec
  have h : i < xs.length := len
  refine ⟨h, ?_⟩
  specialize earlier i (Nat.lt_succ_self i)
  simp only [List.take_succ_eq_append_getElem h, List.count_append, List.count_cons,
    List.count_nil, beq_iff_eq] at full
  split at full <;> omega

/-- The extreme sought by a nonuniform probe. The postings in xs are
in tie order, including when the caller is iterating in reverse. -/
def target (xs : List Nat) (peak : Nat) (descending : Bool) : Nat :=
  let words := GroupBounds.Source.words (xs.map GroupBounds.Source.rustPairs).sum
  let b := GroupBounds.Source.whole xs.sum xs.length peak words.1 words.2
  if descending then b.2 else b.1

/-- The page is full and every selected entry beats every unselected
entry, even when a later posting has the same extreme count. -/
theorem winners_first (xs : List Nat) (peak limit n : Nat) (descending : Bool)
    (fits : xs.sum < 2^64) (p : peak < 2^64) (sizes : ∀ x ∈ xs, 1 ≤ x ∧ x ≤ peak)
    (positive : 0 < limit)
    (found : probe (target xs peak descending) limit xs = some n) :
    let best := target xs peak descending
    (xs.take n).count best = limit ∧
    ∀ (i j : Nat) (hi : i < xs.length) (hj : j < xs.length),
      (i < n ∧ xs[i] = best) → ¬ (j < n ∧ xs[j] = best) →
      (if descending then xs[j] < xs[i] else xs[i] < xs[j]) ∨
        (xs[i] = xs[j] ∧ i < j) := by
  have spec := probe_spec xs (target xs peak descending) limit positive
  rw [found] at spec
  obtain ⟨_, _, _, full, _⟩ := spec
  refine ⟨full, ?_⟩
  intro i j hi hj chosen rejected
  have bound := GroupBounds.contains xs peak fits p sizes xs[j] (List.getElem_mem hj)
  dsimp only at bound
  cases descending <;> simp only [target, Bool.false_eq_true, if_false, if_true] at * <;> omega

end Kasumi.GroupWinner
