import Kasumi.UniqueKeys

namespace Kasumi.UniqueLogical
open UniqueRelease UniqueKeys

private def kept (key : Delta → Option String) (xs : List Delta) :=
  xs.filterMap fun d => if d.unchanged then key d else none

private def changed (key : Delta → Option String) (xs : List Delta) :=
  xs.filterMap fun d => if d.unchanged then none else key d

private theorem partition_keys (key : Delta → Option String) (xs : List Delta) :
    (kept key xs ++ changed key xs).Perm (xs.filterMap key) := by
  induction xs with
  | nil => exact .nil
  | cons d xs ih =>
    cases value : key d with
    | none =>
      cases flag : d.unchanged <;> simpa [kept, changed, flag, value] using ih
    | some k =>
      cases flag : d.unchanged with
      | true => simpa [kept, changed, flag, value] using ih.cons k
      | false =>
        have middle : (kept key xs ++ k :: changed key xs).Perm (k :: xs.filterMap key) :=
          List.perm_middle.trans (ih.cons k)
        simpa [kept, changed, flag, value] using middle

private theorem kept_eq (xs : List Delta)
    (stable : ∀ d ∈ xs, d.unchanged = true → d.old = d.newKey) :
    kept Delta.old xs = kept Delta.newKey xs := by
  induction xs with
  | nil => rfl
  | cons d xs ih =>
    have tail := ih (fun e mem => stable e (List.mem_cons_of_mem _ mem))
    cases flag : d.unchanged with
    | false => simpa [kept, flag] using tail
    | true =>
      have eq := stable d (by simp) flag
      cases val : d.newKey <;> simpa [kept, flag, eq, val] using tail

/-- Index survivors and claims have precisely the multiplicities obtained by
    reading final keys from every unaffected document and every changed row. -/
theorem final_keys_perm (unaffected : List String) (xs : List Delta)
    (priorUnique : (unaffected ++ oldKeys xs).Nodup)
    (stable : ∀ d ∈ xs, d.unchanged = true → d.old = d.newKey) :
    (((unaffected ++ oldKeys xs).filter (fun k => !(freed xs).contains k)) ++ claims xs).Perm
      (unaffected ++ xs.filterMap Delta.newKey) := by
  let survivors := unaffected ++ kept Delta.old xs
  have oldPartition : (unaffected ++ oldKeys xs).Perm (survivors ++ freed xs) := by
    simpa only [survivors, List.append_assoc] using
      (partition_keys Delta.old xs).symm.append_left unaffected
  have disjoint := (List.nodup_append.mp (oldPartition.nodup priorUnique)).2.2
  let retained := fun k => !(freed xs).contains k
  have keepAll : survivors.filter retained = survivors := by
    apply List.filter_eq_self.mpr
    intro k mem
    have no : k ∉ freed xs := fun released => disjoint k mem k released rfl
    simp [retained, no]
  have dropAll : (freed xs).filter retained = [] := by
    apply List.filter_eq_nil_iff.mpr
    intro k mem
    simp [retained, mem]
  have removed : ((unaffected ++ oldKeys xs).filter retained).Perm survivors := by
    simpa only [List.filter_append, keepAll, dropAll, List.append_nil] using
      oldPartition.filter retained
  apply (removed.append_right (claims xs)).trans
  simpa only [survivors, List.append_assoc, kept_eq xs stable] using
    (partition_keys Delta.newKey xs).append_left unaffected

end Kasumi.UniqueLogical
