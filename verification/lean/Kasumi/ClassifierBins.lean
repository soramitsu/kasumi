import Kasumi.ClassifierBinsSource

namespace Kasumi.ClassifierBins
open Source GroupHistogram.Source
open GroupCutoff.Source (maxWord)

theorem shared_bound (xs : List (Except Nat Bool)) (n : Nat) (ok : shared xs = .ok n) :
    n ≤ xs.length := by
  induction xs generalizing n with
  | nil => simp [shared] at ok; omega
  | cons x xs ih =>
    cases x with
    | error => simp [shared] at ok
    | ok b =>
      cases b with
      | false => simp [shared] at ok; omega
      | true =>
        cases h : shared xs with
        | error => simp [shared, h, Except.map] at ok
        | ok k =>
          have := ih k h
          simp [shared, h, Except.map] at ok
          simp; omega

theorem shared_cancel (e : Nat) (xs : List (Except Nat Bool)) :
    shared (.error e :: xs) = .error e := rfl

/-- Each increment is reached with a candidate still present. The generated
low word therefore agrees with the exact count and its carry is clear. -/
theorem matched_eq {α : Type} (probe : α → Except Nat Bool) (xs : List α) (count : Nat)
    (fits : count + xs.length ≤ maxWord) :
    matched probe fastIncrement count xs = matched probe Nat.succ count xs := by
  induction xs generalizing count with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.length_cons] at fits
    have step := GroupHistogram.overflow_eq count 1 (by omega)
    have eq : fastIncrement count = count.succ := congrArg Prod.fst step
    cases h : probe x with
    | error => simp only [matched, h]
    | ok b =>
      cases b with
      | false => simp only [matched, h]
      | true => simpa only [matched, h, eq] using ih count.succ (by omega)

/-- The recursive prefix specification and the forward counter stop at the
same failure. A cancellation and a miss both leave that candidate pending. -/
theorem shared_trace (xs : List (Except Nat Bool)) (count : Nat) :
    matched id Nat.succ count xs =
      ((shared xs).map (count + ·), xs.dropWhile (fun x => x.toOption.getD false)) := by
  induction xs generalizing count with
  | nil => rfl
  | cons x xs ih =>
    cases x with
    | error => rfl
    | ok b =>
      cases b with
      | false => rfl
      | true =>
        simp only [matched, id_eq, ih, shared, List.dropWhile_cons]
        cases shared xs <;> simp [Except.map, Except.toOption, Nat.succ_add, Nat.add_assoc]

theorem shared_prefix (xs : List (Except Nat Bool)) (fits : xs.length ≤ maxWord) :
    matched id fastIncrement 0 xs =
      (shared xs, xs.dropWhile (fun x => x.toOption.getD false)) := by
  rw [matched_eq _ _ _ (by omega), shared_trace]
  cases shared xs <;> simp [Except.map]

theorem shared_rest (xs : List (Except Nat Bool)) (n : Nat) (ok : shared xs = .ok n)
    (fits : xs.length ≤ maxWord) :
    matched id fastIncrement 0 xs = (.ok n, xs.drop n) := by
  rw [shared_prefix xs fits, ok]
  congr 1
  clear fits
  induction xs generalizing n with
  | nil => simp
  | cons x xs ih =>
    cases x with
    | error => simp [shared] at ok
    | ok b =>
      cases b with
      | false =>
        simp [shared] at ok
        subst n
        rfl
      | true =>
        cases h : shared xs with
        | error => simp [shared, h, Except.map] at ok
        | ok k =>
          simp [shared, h, Except.map] at ok
          subst n
          exact ih k h

theorem remaining_cancel (op : Arithmetic) (last : Option Slot) (ord : Order) (bins : Bins)
    (e : Nat) (xs : List Probe) :
    remaining op last ord bins (.error e :: xs) = .error e := rfl

theorem swap_front (ord : Order) (i : Slot) :
    swap ord i 0 = ord i ∧ swap ord i i = ord 0 := by
  by_cases h : i = 0 <;> simp [swap, h]

theorem residual_hit (op : Arithmetic) (ord : Order) (bins : Bins) (i : Slot)
    (probe : Order → Option Slot) (miss : probe ord = none) (xs : List Probe) :
    remaining op (some i) ord bins (.ok probe :: xs) =
      remaining op (some i) (swap ord i) (write op bins (ord i) 1) xs := by
  simp [remaining, miss, Option.or]

theorem no_hit (op : Arithmetic) (ord : Order) (bins : Bins)
    (probe : Order → Option Slot) (miss : probe ord = none) (xs : List Probe) :
    remaining op none ord bins (.ok probe :: xs) = remaining op none ord bins xs := by
  simp [remaining, miss, Option.or]

def Bounded (bins : Bins) (n : Nat) := ∀ i, bins i ≤ n

theorem write_eq (bins : Bins) (i : Slot) (used n : Nat)
    (h : Bounded bins used) (fits : used + n ≤ maxWord) :
    write fastMerge bins i n = write Nat.add bins i n ∧
    Bounded (write Nat.add bins i n) (used + n) := by
  constructor
  · funext j
    have := h j
    simp [write, GroupHistogram.fast_eq (bins j) n (by omega)]
  · intro j
    have := h j
    unfold write
    split
    · exact Nat.add_le_add_right this _
    · omega

/-- Equality includes the first cancellation. A miss need not consume a bin
increment, but it still consumes a candidate from the tail. -/
theorem remaining_eq (last : Option Slot) (ord : Order) (bins : Bins) (xs : List Probe)
    (used : Nat) (h : Bounded bins used) (fits : used + xs.length ≤ maxWord) :
    remaining fastMerge last ord bins xs = remaining Nat.add last ord bins xs ∧
    GroupHistogram.Valid (.many (used + xs.length) (remaining Nat.add last ord bins xs)) := by
  induction xs generalizing used ord bins with
  | nil => exact ⟨rfl, h⟩
  | cons x xs ih =>
    cases x with
    | error => exact ⟨rfl, trivial⟩
    | ok probe =>
      simp only [List.length_cons] at fits ⊢
      simp only [remaining]
      cases (probe ord).or last with
      | none =>
        have more : Bounded bins (used + 1) := fun j => Nat.le.step (h j)
        simpa only [Nat.add_assoc, Nat.add_comm 1] using ih ord bins (used + 1) more (by omega)
      | some i =>
        obtain ⟨eq, bound⟩ := write_eq bins (ord i) used 1 h (by omega)
        simp only [eq]
        simpa only [Nat.add_assoc, Nat.add_comm 1] using
          ih (swap ord i) _ (used + 1) bound (by omega)

/-- Also applies to the general selective planner, where candidates need
not be resident and no half-collection assumption is required. -/
theorem single_eq (i : Slot) (n total : Nat) (last : Option Slot) (xs : List Probe)
    (account : n + xs.length = total) (fits : total ≤ maxWord) :
    single fastMerge i n last xs = single Nat.add i n last xs ∧
    GroupHistogram.Valid (.many total (single Nat.add i n last xs)) := by
  subst total
  obtain ⟨eq, h⟩ := write_eq (fun _ => 0) i 0 n (fun _ => Nat.le_refl _) (by omega)
  simp only [Nat.zero_add] at h
  unfold single
  rw [eq]
  exact remaining_eq last id _ xs n h fits

/-- Both prefixes may target the same dictionary slot. The merged tail
consumes the remaining candidates from both iterators exactly once. -/
theorem paired_eq (a b : Slot) (m n left right : Nat) (last : Option Slot)
    (xs : List Probe) (account : m + n + xs.length = left + right)
    (fits : left + right ≤ maxWord) :
    paired fastMerge a b m n last xs = paired Nat.add a b m n last xs ∧
    GroupHistogram.Valid (.many (left + right) (paired Nat.add a b m n last xs)) := by
  obtain ⟨eq, h⟩ := write_eq (fun _ => 0) a 0 m (fun _ => Nat.le_refl _) (by omega)
  simp only [Nat.zero_add] at h
  obtain ⟨eq', h'⟩ := write_eq _ b m n h (by omega)
  unfold paired
  rw [eq, eq', ← account]
  exact remaining_eq last id _ xs (m+n) h' (by omega)

/-- The only production pair caller has already tested the saturated tally. -/
theorem pair_fits (left right rows : Nat) (width : rows ≤ maxWord)
    (admit : GroupCutoff.Source.eligible 2 (min maxWord (left + right)) rows = 1) :
    left + right ≤ maxWord := by
  simp [GroupCutoff.Source.eligible] at admit
  unfold maxWord at *
  omega

/-- Count the unconsumed candidates, including the first unsuccessful
lookahead. A missing cursor or a declined reservation consumes zero. -/
theorem single_account (xs : List (Except Nat Bool)) (n : Nat) (ok : shared xs = .ok n) :
    n + (xs.drop n).length = xs.length := by
  have := shared_bound xs n ok
  rw [List.length_drop]
  omega

theorem pair_account (xs ys : List (Except Nat Bool)) (m n : Nat)
    (left : shared xs = .ok m) (right : shared ys = .ok n)
    (before : Except Nat Bool → Except Nat Bool → Bool) :
    m + n + (List.merge (xs.drop m) (ys.drop n) before).length = xs.length + ys.length := by
  rw [List.length_merge]
  have := single_account xs m left
  have := single_account ys n right
  omega

end Kasumi.ClassifierBins
