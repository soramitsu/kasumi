import Kasumi.GroupRemainingSource

namespace Kasumi.GroupRemaining
open Source

/-- The generated word subtraction is reached only where it is exact. -/
theorem inline_eq (left count : UInt64) :
    inlineEmpty left = makoto.empty left.toNat ∧
    inlineConsume left count = consumeTag left.toNat count.toNat := by
  constructor
  · rw [Bool.eq_iff_iff]
    simp [inlineEmpty, makoto, emptyTag, ← UInt64.toNat_inj]
  · unfold inlineConsume consumeTag
    by_cases h : count.toNat ≤ left.toNat
    · have le := UInt64.le_iff_toNat_le.mpr h
      rw [if_neg (UInt64.not_lt.mpr le), if_neg (Nat.not_lt_of_ge h), UInt64.toNat_sub_of_le _ _ le]
    · rw [if_pos (UInt64.lt_iff_toNat_lt.mpr (Nat.lt_of_not_ge h)), if_pos (Nat.lt_of_not_ge h)]

theorem decisions_eq : makoto = rust := by
  unfold makoto rust
  congr 1
  · funext left
    rw [Bool.eq_iff_iff]
    simp [emptyTag]
  · funext left count
    by_cases ok : count ≤ left
    · simp [consumeTag, ok, Nat.not_lt_of_ge ok]
    · simp [consumeTag, ok, Nat.lt_of_not_ge ok]

theorem walk_eq (left : Nat) (xs : List Visit) :
    walk makoto left xs = walk rust left xs := by rw [decisions_eq]

theorem rejected (left n : Nat) (xs : List Visit) (active : left ≠ 0) (bad : left < n) :
    consumeTag left n = (0, left) ∧ walk makoto left ((.count, n) :: xs) = none := by
  simp [walk, decisions_eq, rust, consumeTag, active, bad, Nat.not_le_of_gt bad]

def total (xs : List Visit) := (xs.map Prod.snd).sum

/-- Every unseen intersection is empty when the upper bound reaches zero. -/
theorem exhausted (left : Nat) (xs : List Visit) (bound : total xs ≤ left)
    (done : makoto.empty left) : ∀ x ∈ xs, x.2 = 0 := by
  simp [decisions_eq, rust] at done
  unfold total at bound
  intro x hx
  exact List.sum_eq_zero_iff_forall_eq_nat.mp (by omega : (xs.map Prod.snd).sum = 0)
    x.2 (List.mem_map_of_mem hx)

theorem skip_bound (left n : Nat) (xs : List Visit)
    (bound : total ((.skip, n) :: xs) ≤ left) :
    total xs ≤ left ∧ walk makoto left ((.skip, n) :: xs) = walk makoto left xs := by
  simp only [total, List.map_cons, List.sum_cons] at bound
  refine ⟨by unfold total; omega, ?_⟩
  by_cases done : makoto.empty left
  · cases xs with
    | nil => simp [walk, done]
    | cons x xs => cases x; simp [walk, done]
  · simp [walk, done]

theorem count_bound (left n : Nat) (xs : List Visit)
    (bound : total ((.count, n) :: xs) ≤ left) :
    makoto.consume left n = some (left - n) ∧
    (left - n) + n = left ∧ total xs ≤ left - n := by
  simp only [total, List.map_cons, List.sum_cons] at bound
  simp [decisions_eq, rust, total]
  omega

-- Intersection sizes that would be subtracted if the host never
-- checked for exhaustion. The frontier can still skip or stop.
def charged : List Visit → Nat
  | [] => 0
  | (.stop, _) :: _ => 0
  | (.skip, _) :: xs => charged xs
  | (.count, n) :: xs => n + charged xs

private theorem charged_le (xs : List Visit) : charged xs ≤ total xs := by
  induction xs with
  | nil => simp [charged, total]
  | cons x xs ih =>
    obtain ⟨a, n⟩ := x
    cases a <;> simp [charged, total] at * <;> omega

/-- For any sequence of frontier decisions the early exit preserves
the residual of the same sequence without the exhaustion check. -/
theorem accounting (left : Nat) (xs : List Visit) (bound : total xs ≤ left) :
    ∃ final, walk makoto left xs = some final ∧ final + charged xs = left := by
  induction xs generalizing left with
  | nil => exact ⟨left, rfl, rfl⟩
  | cons x xs ih =>
    obtain ⟨a, n⟩ := x
    by_cases done : makoto.empty left
    · have := charged_le ((a, n) :: xs)
      refine ⟨left, by simp [walk, done], ?_⟩
      simp [decisions_eq, rust] at done
      omega
    cases a with
    | stop => exact ⟨left, by simp [walk, done], rfl⟩
    | skip =>
      obtain ⟨valid, eq⟩ := skip_bound _ _ _ bound
      rw [eq, charged]
      exact ih left valid
    | count =>
      obtain ⟨eq, exactSub, valid⟩ := count_bound _ _ _ bound
      obtain ⟨final, ok, sum⟩ := ih _ valid
      exact ⟨final, by simp [walk, done, eq, ok], by rw [charged]; omega⟩

-- A candidate has one scalar group key. It can add a match to at
-- most one of the distinct keys visited, including in a partial scan.
private theorem one_row {Key : Type} [DecidableEq Key] (k : Key) (rows keys : List Key)
    (unique : keys.Nodup) :
    (keys.map (fun x => (k :: rows).count x)).sum =
      (keys.map (fun x => rows.count x)).sum + if k ∈ keys then 1 else 0 := by
  induction keys with
  | nil => simp
  | cons a keys ih =>
    obtain ⟨fresh, tail⟩ := List.nodup_cons.mp unique
    by_cases same : k = a
    · subst a
      simp [ih tail, fresh]
      omega
    · simp [List.count_cons_of_ne same, ih tail, same]
      omega

theorem disjoint_bound {Key : Type} [DecidableEq Key] (rows keys : List Key)
    (unique : keys.Nodup) :
    (keys.map (fun x => rows.count x)).sum ≤ rows.length := by
  induction rows with
  | nil => simp [List.sum_eq_zero_iff_forall_eq_nat]
  | cons k rows ih =>
    rw [one_row k rows keys unique, List.length_cons]
    split <;> omega

/-- Exact scalar intersections in any traversal of distinct keys never
underflow. Unvisited and skipped matches may leave a positive balance. -/
theorem top_counts {Key : Type} [DecidableEq Key] (rows : List Key)
    (plan : List (Action × Key)) (unique : (plan.map Prod.snd).Nodup) :
    let xs := plan.map (fun p => (p.1, rows.count p.2))
    ∃ final, walk makoto rows.length xs = some final ∧ final + charged xs = rows.length := by
  apply accounting
  simpa [total, Function.comp_def] using disjoint_bound rows _ unique

end Kasumi.GroupRemaining
