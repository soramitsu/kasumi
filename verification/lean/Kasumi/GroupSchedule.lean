import Kasumi.GroupScheduleSource

namespace Kasumi.GroupSchedule
open Source ClassifierWords ClassifierShort.Source
open GroupCutoff.Source (maxWord)

/-- The zero case matters independently of the initial opportunity. -/
theorem probe_iff (q : Nat) : probe q ≠ 0 ↔ q.isPowerOfTwo := by
  rw [← Nat.ne_zero_and_sub_one_eq_zero_iff_isPowerOfTwo]
  by_cases zero : q = 0 <;> simp [probe, zero]

theorem inline_probe (q : UInt64) : inlineProbe q = probe q.toNat := by
  by_cases h : q = 0
  · subst q; rfl
  have nz : q.toNat ≠ 0 := fun eq => h (UInt64.toNat_inj.mp eq)
  have pos : (1 : UInt64) ≤ q := UInt64.le_iff_toNat_le.mpr (Nat.pos_of_ne_zero nz)
  simp [inlineProbe, probe, ← UInt64.toNat_inj, nz, UInt64.toNat_and, UInt64.toNat_sub_of_le _ _ pos]

theorem inline_seed (n : UInt64) : inlineSeed n = seed n.toNat := by
  simp [inlineSeed, seed, UInt64.toNat_add]

theorem seed_eq (n : Nat) (fits : n < maxWord) : seed n = 1 + n := by
  unfold maxWord at fits
  rw [seed, Nat.mod_eq_of_lt (by omega), Nat.add_comm]

theorem inline_advance (q run : UInt64) : inlineAdvance q run = advance q.toNat run.toNat := by
  have := q.toNat_lt
  simp [inlineAdvance, advance, maxWord, ← UInt64.toNat_inj, UInt64.toNat_add]
  split
  · split <;> omega
  · rfl

theorem advance_eq (q run : Nat) (bound : q ≤ maxWord) :
    advance q run = if run = 1 then min maxWord (q + 1) else 1 := by
  unfold advance
  by_cases singleton : run = 1 <;> simp [singleton]
  split <;> omega

-- Consecutive nonempty tails yielding singleton runs, starting at a reset.
def afterMisses : Nat → Nat
  | 0 => 1
  | k + 1 => advance (afterMisses k) 1

theorem misses (k : Nat) : afterMisses k = min maxWord (k + 1) := by
  induction k with
  | zero => rfl
  | succ k ih =>
    rw [afterMisses, ih, advance_eq _ _ (Nat.min_le_left _ _), if_pos rfl]
    omega

/-- The saturated opportunity has multiple set bits, so it never probes. -/
theorem probe_after (k : Nat) :
    probe (afterMisses k) ≠ 0 ↔ k < maxWord ∧ ∃ e, k + 1 = 2^e := by
  rw [misses]
  by_cases fits : k < maxWord
  · rw [probe_iff, Nat.min_eq_right fits, and_iff_right fits]
    rfl
  · rw [Nat.min_eq_left (by omega), show probe maxWord = 0 by decide]
    simp [fits]

-- Independent Rust specification. Membership is the set of owners
-- of the seed's group. The first miss remains part of the iterator.
def rust (q : Nat) (xs : List Bytes) (group : Option Posting) : Outcome :=
  if xs.isEmpty then ⟨false, 1, xs, q⟩ else
    let lookup := decide q.isPowerOfTwo
    let (hits, rest) := match (if lookup then group else none) with
      | none => (0, xs)
      | some p => ((xs.takeWhile p.owners.contains).length, xs.dropWhile p.owners.contains)
    let run := 1 + hits
    ⟨lookup, run, rest, if run = 1 then min maxWord (q + 1) else 1⟩

/-- Every successful step preserves dictionary access, count, unconsumed
tail and next opportunity. The input bound includes the seed. -/
theorem visit_eq (q : Nat) (tail : Option (List Bytes)) (group : Option Posting)
    (bound : q ≤ maxWord) (fits : (tail.getD []).length + 1 ≤ maxWord) :
    visit q tail group = .ok (rust q (tail.getD []) group) := by
  have test : (probe q != 0) = decide q.isPowerOfTwo := by
    rw [Bool.eq_iff_iff]
    simp [probe_iff]
  unfold visit rust
  simp only [test, advance_eq _ _ bound]
  split
  · rfl
  cases h : (if decide q.isPowerOfTwo then group else none) with
  | none => rfl
  | some p =>
    have lim : (tail.getD []).length < 2^64 := by unfold maxWord at fits; omega
    have small := (List.takeWhile_prefix p.owners.contains (l := tail.getD [])).length_le
    have exactSeed : seed ((tail.getD []).takeWhile p.owners.contains).length =
        1 + ((tail.getD []).takeWhile p.owners.contains).length :=
      seed_eq _ (by omega)
    simp [ClassifierShort.counted_tail _ _ lim, exactSeed]

theorem accounting (q : Nat) (tail : Option (List Bytes)) (group : Option Posting)
    (bound : q ≤ maxWord) (fits : (tail.getD []).length + 1 ≤ maxWord)
    (out : Outcome) (ok : visit q tail group = .ok out) :
    0 < out.run ∧ out.run + out.rest.length = (tail.getD []).length + 1 ∧
      out.next ≤ maxWord ∧ (out.run > 1 → out.next = 1) := by
  have top : 1 ≤ maxWord := by decide
  rw [visit_eq _ _ _ bound fits, Except.ok.injEq] at ok
  subst out
  unfold rust
  simp only
  split
  · simp; omega
  cases h : (if decide q.isPowerOfTwo then group else none) with
  | none => simp; omega
  | some p =>
    have eq := congrArg List.length (List.takeWhile_append_dropWhile
      (p := p.owners.contains) (l := tail.getD []))
    rw [List.length_append] at eq
    simp only
    split <;> omega

end Kasumi.GroupSchedule
