import Kasumi.GroupRunPageSource

namespace Kasumi.GroupRunPage
open Source ClassifierWords GroupRequest.Source GroupCutoff.Source

theorem inline_eq (cost allowance ids : UInt64) :
    inlineWithin cost allowance = (within cost.toNat allowance.toNat == 1) ∧
    inlineSmallPage ids = (smallPage ids.toNat == 1) := by
  refine ⟨(GroupRequest.inline_eq 0 cost allowance).2.2.1, ?_⟩
  rw [Bool.eq_iff_iff]
  simp [inlineSmallPage, smallPage, UInt64.le_iff_toNat_le]

theorem rounding (n : Nat) :
    (rounded n).isPowerOfTwo ∧ n ≤ rounded n ∧ ∀ k, n ≤ 2^k → rounded n ≤ 2^k := by
  by_cases low : n ≤ 1
  · rw [rounded, if_pos low]
    exact ⟨Nat.isPowerOfTwo_one, low, fun _ _ => Nat.pow_pos (by decide)⟩
  rw [rounded, if_neg low]
  refine ⟨⟨_, rfl⟩, ?_, ?_⟩
  · have := Nat.lt_log2_self (n := n - 1)
    omega
  · intro k bound
    have pos : n - 1 ≠ 0 := by omega
    exact Nat.pow_le_pow_right (by decide) ((Nat.log2_lt pos).mpr (show n - 1 < 2^k by omega))

def charge (matched : Nat) : Nat :=
  if matched = 0 then 0 else rounded (matched * 8) + 64

/-- This bound concerns the byte quote, independent of whether such
a vector can be allocated by the host. -/
theorem vec_bytes_eq (matched : Nat) :
    vecBytes matched = if matched ≤ 2^60 then some (charge matched) else none := by
  have ⟨power, lo, hi⟩ := rounding (matched * 8)
  by_cases fits : matched ≤ 2^60
  · have cap := hi 63 (by omega)
    have a : ¬ matched * 8 > maxWord := by unfold maxWord; omega
    have b : ¬ rounded (matched * 8) > maxWord := by unfold maxWord; omega
    have c : ¬ rounded (matched * 8) + 64 > maxWord := by unfold maxWord; omega
    by_cases zero : matched = 0
    · subst matched
      simp [vecBytes, charge]
    · simp [vecBytes, charge, fits, zero, a, b, c]
      omega
  · have high : rounded (matched * 8) > maxWord := by
      obtain ⟨k, h⟩ := power
      have e : 64 ≤ k := by
        apply Classical.byContradiction; intro ne
        have := Nat.pow_le_pow_right (show 0 < 2 by decide) (show k ≤ 63 by omega)
        omega
      have := Nat.pow_le_pow_right (show 0 < 2 by decide) e
      unfold maxWord
      omega
    have pos : matched * 8 ≠ 0 := by omega
    simp [vecBytes, pos, high, fits]

theorem quote_bound (matched : Nat) (fits : matched ≤ 2^60) : charge matched ≤ maxWord := by
  have hi := (rounding (matched * 8)).2.2 63 (by omega)
  unfold charge maxWord
  split <;> omega

theorem admission (matched prepaid : Nat) (postings : List Ids) (host : Host) :
    fromPage matched prepaid postings host =
      if matched > 2^60 then .overflow else
      if prepaid < charge matched then .fallback else gather host [] postings.flatten := by
  by_cases fits : matched ≤ 2^60
  · by_cases paid : charge matched ≤ prepaid
    · simp [fromPage, vec_bytes_eq, fits, within, paid, Nat.not_lt.mpr fits, Nat.not_lt.mpr paid]
    · simp [fromPage, vec_bytes_eq, fits, within, paid, Nat.not_lt.mpr fits, Nat.lt_of_not_le paid]
  · simp [fromPage, vec_bytes_eq, fits, Nat.lt_of_not_le fits]

private theorem gathered (host : Host) (ids rest : Ids) :
    gather host ids rest ≠ .overflow ∧ gather host ids rest ≠ .fallback := by
  induction rest generalizing ids with
  | nil =>
    cases sort : host.large ids <;> cases check : host.check ids.length <;>
      cases size : smallPage ids.length == 1 <;> simp [gather, finish, sort, check, size]
  | cons id rest ih =>
    by_cases ok : host.check ids.length <;> simp [gather, ok, ih]

/-- Neither cancellation nor overflow can request the original union. -/
theorem fallback_iff (matched prepaid : Nat) (postings : List Ids) (host : Host) :
    fromPage matched prepaid postings host = .fallback ↔
      matched ≤ 2^60 ∧ prepaid < charge matched := by
  rw [admission]
  split
  · simp; omega
  · split <;> simp_all [(gathered host [] postings.flatten).2] <;> omega

theorem exact_budget (matched : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) :
    fromPage matched (charge matched) postings host = gather host [] postings.flatten := by
  simp [admission, Nat.not_lt.mpr fits]

theorem one_short (matched : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) (nonempty : matched ≠ 0) :
    fromPage matched (charge matched - 1) postings host = .fallback := by
  have lt : charge matched - 1 < charge matched := by simp [charge, nonempty]
  simp [admission, Nat.not_lt.mpr fits, lt]

theorem overflow_iff (matched prepaid : Nat) (postings : List Ids) (host : Host) :
    fromPage matched prepaid postings host = .overflow ↔ 2^60 < matched := by
  rw [admission]
  split
  · simp_all
  · split <;> simp_all [(gathered host [] postings.flatten).1]

/-- The first failing check stops collection before the corresponding
push. Successful checks preserve the ID order across posting boundaries. -/
theorem gather_prefix (host : Host) (ids before after : Ids)
    (ok : ∀ i, ids.length ≤ i → i < ids.length + before.length → host.check i) :
    gather host ids (before ++ after) = gather host (ids ++ before) after := by
  induction before generalizing ids with
  | nil => simp
  | cons x xs ih =>
    have first := ok ids.length (by omega) (by simp)
    have more : ∀ i, (ids ++ [x]).length ≤ i →
        i < (ids ++ [x]).length + xs.length → host.check i := by
      intro i lower upper
      simp at lower upper
      apply ok i (by omega)
      simp only [List.length_cons]
      omega
    simp [gather, first, ih _ more]

theorem cancelled_at (matched prepaid : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) (paid : charge matched ≤ prepaid)
    (before after : Ids) (id : Bytes) (order : postings.flatten = before ++ id :: after)
    (prior : ∀ i, i < before.length → host.check i) (stop : host.check before.length = false) :
    fromPage matched prepaid postings host = .cancelledAt before.length := by
  rw [admission, if_neg (Nat.not_lt.mpr fits), if_neg (Nat.not_lt.mpr paid), order,
      gather_prefix host [] before _ (by simpa using prior)]
  simp [gather, stop]

/-- Only the byte quote uses the reported match count. The actual
number of pushes determines both the sort and the final small check. -/
theorem sort_after (matched prepaid : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) (paid : charge matched ≤ prepaid)
    (ok : ∀ i, i < postings.flatten.length → host.check i) :
    fromPage matched prepaid postings host =
      let ids := postings.flatten
      if ids.length ≤ 1024 then
        if host.check ids.length then .page (host.small ids) else .cancelledSmall
      else
        match host.large ids with
        | none => .cancelledLarge
        | some ordered => .page ordered := by
  have prefixOk := gather_prefix host [] postings.flatten [] (by simpa using ok)
  simp only [List.append_nil, List.nil_append, gather] at prefixOk
  rw [admission, if_neg (Nat.not_lt.mpr fits), if_neg (Nat.not_lt.mpr paid), prefixOk]
  by_cases small : postings.flatten.length ≤ 1024
  · simp [finish, smallPage, small, -List.length_flatten]
  · simp [finish, smallPage, small, -List.length_flatten]
    cases host.large postings.flatten <;> rfl

theorem empty (host : Host) :
    vecBytes 0 = some 0 ∧ fromPage 0 0 [] host =
      if host.check 0 then .page (host.small []) else .cancelledSmall := by
  simp [vecBytes, admission, charge, gather, finish, smallPage]

theorem boundaries :
    smallPage 1024 = 1 ∧ smallPage 1025 = 0 ∧ charge 1 = 72 ∧ charge 1024 = 8256 ∧
      charge 1025 = 16448 := by decide

theorem fallback_visit (matched prepaid : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) (short : prepaid < charge matched) (union : Unit → Option Ids) :
    visit union (fromPage matched prepaid postings host) = union () := by
  simp [admission, Nat.not_lt.mpr fits, short, visit]

def sorted (raw ids : Ids) : Prop := ids.Perm raw ∧ ids.Pairwise (· ≤ ·)

/-- A successful sort and the ordered union enumerate the same IDs if
both are ordered permutations of the disjoint filter postings. -/
theorem page_eq_union (matched prepaid : Nat) (postings : List Ids) (host : Host)
    (fits : matched ≤ 2^60) (paid : charge matched ≤ prepaid)
    (ok : ∀ i, i < postings.flatten.length → host.check i)
    (union ids : Ids) (fallback : sorted postings.flatten union)
    (small : postings.flatten.length ≤ 1024 → sorted postings.flatten (host.small postings.flatten))
    (large : 1024 < postings.flatten.length → host.large postings.flatten = some ids →
      sorted postings.flatten ids)
    (ready : fromPage matched prepaid postings host = .page ids) :
    ids = union ∧ visit (fun _ => some union) (fromPage matched prepaid postings host) = some union := by
  have ordered : sorted postings.flatten ids := by
    rw [sort_after _ _ _ _ fits paid ok] at ready
    by_cases size : postings.flatten.length ≤ 1024
    · simp only [size, ↓reduceIte] at ready
      split at ready
      · cases ready
        exact small size
      · contradiction
    · cases result : host.large postings.flatten with
      | none => simp [size, result, -List.length_flatten] at ready
      | some out =>
        simp [size, result, -List.length_flatten] at ready
        subst out
        exact large (Nat.lt_of_not_le size) result
  have eq := List.Perm.eq_of_pairwise (fun _ _ _ _ => List.le_antisymm) ordered.2 fallback.2
    (ordered.1.trans fallback.1.symm)
  exact ⟨eq, by simp [ready, visit, eq]⟩

end Kasumi.GroupRunPage
