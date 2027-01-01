import Kasumi.AggregateApiSource

namespace Kasumi.AggregateApi

theorem count_fields (field : Bool) (xs : List Field) (start : Nat) :
    xs.foldl (countStep field) start = start + (if field then xs.count .present else xs.length) := by
  induction xs generalizing start with
  | nil => simp
  | cons v tail ih => cases field <;> cases v <;> simp [countStep,ih] <;> omega

/-- The presence posting contains all nonmissing rows, including explicit
nulls. Subtracting the null posting agrees with the document counter. -/
theorem indexed_count (xs : List Field) :
    (xs.filter (· != .missing)).length - xs.count .null = xs.foldl (countStep true) 0 := by
  have present : (xs.filter (· != .missing)).length = xs.count .present + xs.count .null := by
    induction xs with
    | nil => rfl
    | cons x xs ih => cases x <;> simp [ih] <;> omega
  rw [present, count_fields]
  simp

def countWord (field : Bool) (n : UInt64) (v : Field) : UInt64 :=
  if !field || v == .present then n+1 else n

private theorem word_scan (field : Bool) (xs : List Field) (start : Nat) :
    xs.foldl (countWord field) (UInt64.ofNat start) = UInt64.ofNat (xs.foldl (countStep field) start) := by
  induction xs generalizing start with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.foldl_cons,countWord,countStep]
    split
    · simpa only [UInt64.ofNat_add] using ih (start+1)
    · exact ih _

/-- The normal u64 count agrees with the mathematical result throughout the
scan whenever the initial count and number of scanned rows fit. -/
theorem count_representable (field : Bool) (start : Nat) (xs : List Field)
    (fits : start + xs.length < 2^64) :
    (xs.foldl (countWord field) (UInt64.ofNat start)).toNat =
      start + (if field then xs.count .present else xs.length) := by
  rw [word_scan,count_fields]
  change _ % 2^64 = _
  apply Nat.mod_eq_of_lt
  cases field <;> simp <;> have := List.count_le_length (a := Field.present) (l := xs) <;> omega

def gap (x y : Nat) := (x-y) + (y-x)

/-- The rounded coefficient is as close to the exact rational as every other
integer coefficient. At the midpoint its magnitude is even. Applies to the
BigInt path after decimal rescaling, with both coefficient signs. -/
theorem nearest_even (n d : Nat) (positive : 0 < d) :
    (∀ other, gap n (magnitude n d * d) ≤ gap n (other*d)) ∧
    (2 * (n % d) = d → magnitude n d % 2 = 0) := by
  have decomp := Nat.div_add_mod' n d
  have rem := Nat.mod_lt n positive
  constructor
  · intro other
    by_cases lower : other ≤ n / d
    · have left := Nat.mul_le_mul_right d lower
      simp only [magnitude]
      split
      · rename_i round
        simp only [Bool.or_eq_true,decide_eq_true_eq,Bool.and_eq_true,beq_iff_eq,bne_iff_ne] at round
        simp only [Nat.add_mul,Nat.one_mul,gap]
        omega
      · unfold gap
        omega
    · have upper : n / d + 1 ≤ other := by omega
      have right := Nat.mul_le_mul_right d upper
      rw [Nat.add_mul,Nat.one_mul] at right
      simp only [magnitude]
      split
      · simp only [gap,Nat.add_mul,Nat.one_mul]; omega
      · rename_i round
        simp only [Bool.or_eq_true,decide_eq_true_eq,Bool.and_eq_true,beq_iff_eq,bne_iff_ne,not_or] at round
        unfold gap
        omega
  · intro tie
    simp [magnitude,tie]
    split <;> omega

theorem signed_rounding (n d : Nat) (positive : 0 < d) (sign : Bool) :
    (∀ other, gap n ((rounded sign n d).natAbs*d) ≤ gap n (other*d)) ∧
    (2*(n%d) = d → (rounded sign n d).natAbs % 2 = 0) := by
  cases sign <;> simpa [rounded] using nearest_even n d positive


private theorem at_parts (d q r : Nat) (bound : r < d) :
    magnitude (d*q+r) d = if 2*r > d || (2*r == d && q%2 != 0) then q+1 else q := by
  simp [magnitude,Nat.mul_add_div (by omega : 0 < d),Nat.div_eq_of_lt bound,Nat.mod_eq_of_lt bound]

private theorem exact_parts (d q : Nat) (positive : 0 < d) : magnitude (d*q) d = q := by
  simpa [Nat.ne_of_gt positive,Ne.symm (Nat.ne_of_gt positive)] using at_parts d q 0 positive

/-- Each long-division digit preserves the scaled numerator. Returning early
with an exact quotient and falling back on overflow have the same numerical
effect as the BigInt implementation at the requested scale. -/
theorem fast_agrees (fits : Nat → Bool) (d q r places v : Nat) (bound : r < d)
    (returned : fast fits d q r places = some v) :
    v = magnitude ((d*q+r)*10^places) d := by
  have positive : 0 < d := by omega
  induction places generalizing q r with
  | zero =>
    simp only [fast] at returned
    simp only [Nat.pow_zero,Nat.mul_one,at_parts _ _ _ bound]
    split at returned <;> rename_i cond
    · rw [if_pos cond]
      split at returned <;> cases returned; rfl
    · rw [if_neg cond]; cases returned; rfl
  | succ p ih =>
    simp only [fast] at returned
    split at returned
    · rename_i exactR
      subst r; cases returned
      simp only [Nat.add_zero,Nat.mul_assoc,exact_parts _ _ positive]
    · split at returned
      · have next := ih _ _ (Nat.mod_lt (r*10) positive) returned
        have widen : d*(q*10 + r*10/d) + r*10%d = (d*q+r)*10 := by
          rw [Nat.mul_add,Nat.add_assoc,Nat.div_add_mod,Nat.add_mul,Nat.mul_assoc]
        rw [widen] at next
        simpa [Nat.pow_succ,Nat.mul_assoc,Nat.mul_comm 10] using next
      · contradiction

/-- Selecting the short implementation when it returns, and the BigInt
implementation otherwise, yields the same half-even coefficient. -/
theorem short_or_big (fits : Nat → Bool) (n d places : Nat) (hd : 0 < d) :
    (fast fits d (n/d) (n%d) places).getD (magnitude (n*10^places) d) =
      magnitude (n*10^places) d := by
  cases h : fast fits d (n/d) (n%d) places with
  | none => rfl
  | some v => simpa [Nat.div_add_mod] using fast_agrees fits d (n/d) (n%d) places v (Nat.mod_lt _ hd) h

end Kasumi.AggregateApi
