import Kasumi.GroupAdmissionSource
import Kasumi.GroupLowest

namespace Kasumi.GroupAdmission
open Source
open Kasumi.GroupLowest (Before RootLast MaxHeap Selected Beats)
open Kasumi.GroupLowest.Source (Entry)

theorem tag_valid (n used limit : Nat) : tag n used limit ≤ 2 := by
  unfold tag
  split
  · omega
  · split <;> omega

theorem admit_eq (n used limit : Nat) :
    makoto.admit n used limit = rust.admit n used limit := by
  by_cases h : n = 0 <;> by_cases t : used < limit <;> simp [makoto, rust, tag, h, t]

theorem grow_eq (slots limit : Nat) (fits : limit ≤ wordMax) :
    makoto.grow slots limit = rust.grow slots limit := by
  simp only [makoto, rust, wordMax] at *
  split
  · omega
  · split
    · omega
    · split <;> omega

/-- The only branch executing a multiplication fits both the limit and
the unsigned carrier. -/
theorem double_fits (slots limit : Nat) (fits : limit ≤ wordMax)
    (doubles : slots ≤ limit / 2) :
    slots * 2 ≤ limit ∧ slots * 2 ≤ wordMax := by omega

/-- A reallocation fits the arriving entry, stays within the page limit
and reserves precisely the additional slots needed to reach the target. -/
theorem growth (slots limit : Nat) (space : slots < limit) (fits : limit ≤ wordMax) :
    let next := makoto.grow slots limit
    slots + 1 ≤ next ∧ next ≤ limit ∧ slots + (next - slots) = next := by
  rw [grow_eq _ _ fits]
  simp only [rust]
  omega

theorem step_eq (heapify : List Entry → List Entry) (desc : Bool) (limit : Nat)
    (fits : limit ≤ wordMax) (s : State) (x : Entry) :
    step makoto heapify desc limit s x = step rust heapify desc limit s x := by
  have replace : makoto.replace = rust.replace := by
    simp only [makoto, rust, GroupLowest.decisions_eq]
  simp only [step, admit_eq, grow_eq _ _ fits, replace]

theorem page_eq (heapify : List Entry → List Entry) (desc : Bool) (limit : Nat)
    (fits : limit ≤ wordMax) (xs : List Entry) :
    page makoto heapify desc limit xs = page rust heapify desc limit xs := by
  have eq : step makoto heapify desc limit = step rust heapify desc limit := by
    funext s x
    exact step_eq _ _ _ fits _ _
  simp only [page, eq]

/-- Rust complements a 64-bit count to reverse its heap priority. -/
theorem rank_word (desc : Bool) (count : UInt64) :
    rank desc count.toNat = (if desc then ~~~count else count).toNat := by
  cases desc <;> simp [rank, wordMax, UInt64.size]

theorem rank_inverse (desc : Bool) (count : Nat) (fits : count ≤ wordMax) :
    rank desc (rank desc count) = count := by
  cases desc <;> simp [rank] <;> omega

theorem rank_before (desc : Bool) (x y : Entry) (a : x.1 ≤ wordMax) (b : y.1 ≤ wordMax) :
    Before (ranked desc x) (ranked desc y) ↔
      (if desc then y.1 < x.1 else x.1 < y.1) ∨ (x.1 = y.1 ∧ x.2 < y.2) := by
  cases desc <;> simp [Before, ranked, rank] <;> omega

-- The seen entries have already been converted to priorities.
private def Valid (limit : Nat) (seen : List Entry) (s : State) : Prop :=
  s.kept.length ≤ s.slots ∧ s.slots ≤ limit ∧ s.kept.Nodup ∧ RootLast s.kept ∧
  Selected seen (min seen.length limit) s.kept

private theorem insert_valid {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    {limit : Nat} (fits : limit ≤ wordMax) {seen : List Entry} {s : State}
    (valid : Valid limit seen s) (space : s.kept.length < limit)
    (x : Entry) (later : ∀ a ∈ seen, a.2 < x.2) :
    Valid limit (x :: seen) ⟨heapify (x :: s.kept),
      if s.kept.length = s.slots then makoto.grow s.slots limit else s.slots⟩ := by
  obtain ⟨room, cap, unique, _, len, lost, perm, _⟩ := valid
  have all_kept : s.kept.Perm seen := by
    have p := perm.length_eq
    rw [List.length_append] at p
    have : lost = [] := List.length_eq_zero_iff.mp (by omega)
    simpa [this] using perm
  have fresh : (x :: s.kept).Nodup := by
    refine List.nodup_cons.mpr ⟨?_, unique⟩
    intro h
    exact Nat.lt_irrefl _ (later x (all_kept.mem_iff.mp h))
  have p := heap.perm (x :: s.kept)
  have bounds : s.kept.length + 1 ≤
      (if s.kept.length = s.slots then makoto.grow s.slots limit else s.slots) ∧
      (if s.kept.length = s.slots then makoto.grow s.slots limit else s.slots) ≤ limit := by
    split
    · have := growth s.slots limit (by omega) fits
      omega
    · omega
  refine ⟨?_, bounds.2, p.nodup_iff.mpr fresh, heap.root _ fresh, ?_, [], ?_, by simp [Beats]⟩
  · simpa only [p.length_eq, List.length_cons] using bounds.1
  · simp only [p.length_eq, List.length_cons]
    omega
  · simpa using p.trans (List.Perm.cons x all_kept)

private theorem trans {a b c : Entry} (ab : Before a b) (bc : Before b c) :
    Before a c := by unfold Before at *; omega

private theorem replace_valid {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    {limit slots : Nat} {seen : List Entry} {w : Entry} {ws : List Entry}
    (valid : Valid limit seen ⟨w :: ws, slots⟩) (full : limit ≤ (w :: ws).length)
    (x : Entry) (later : ∀ a ∈ seen, a.2 < x.2) :
    Valid limit (x :: seen)
      (if makoto.replace x.1 w.1 then ⟨heapify (x :: ws), slots⟩ else ⟨w :: ws, slots⟩) := by
  obtain ⟨room, cap, unique, root, len, lost, perm, ahead⟩ := valid
  have prev : ∀ a ∈ w :: ws, a.2 < x.2 :=
    fun a h => later a (perm.mem_iff.mp (List.mem_append_left _ h))
  have time := prev w (by simp)
  have change : makoto.replace x.1 w.1 = true ↔ Before x w := GroupLowest.replace_before _ _ time
  have size : (w :: ws).length = min (x :: seen).length limit := by
    simp only [List.length_cons] at *
    omega
  split
  next take =>
    have fresh : (x :: ws).Nodup := by
      refine List.nodup_cons.mpr ⟨?_, (List.nodup_cons.mp unique).2⟩
      intro h
      exact Nat.lt_irrefl _ (prev x (by simp [h]))
    have p := heap.perm (x :: ws)
    have n : (heapify (x :: ws)).length = (w :: ws).length := p.length_eq
    refine ⟨Nat.le_trans (Nat.le_of_eq n) room, cap, p.nodup_iff.mpr fresh, heap.root _ fresh, n.trans size,
      w :: lost, ?_, ?_⟩
    · apply (p.append_right (w :: lost)).trans
      apply List.Perm.cons x
      apply List.Perm.trans List.perm_middle
      exact perm
    · intro a ha b hb
      have aw : Before a w := by
        rcases List.mem_cons.mp (p.mem_iff.mp ha) with rfl | h
        · exact change.mp take
        · exact root a h
      rcases List.mem_cons.mp hb with rfl | h
      · exact aw
      · exact trans aw (ahead w (by simp) b h)
  next skip =>
    refine ⟨room, cap, unique, root, size, x :: lost, ?_, ?_⟩
    · exact List.perm_middle.trans (List.Perm.cons x perm)
    · intro a ha b hb
      rcases List.mem_cons.mp hb with rfl | h
      · have wx : Before w b := by
          have := mt change.mpr skip
          unfold Before at *
          omega
        rcases List.mem_cons.mp ha with rfl | h
        · exact wx
        · exact trans (root a h) wx
      · exact ahead a ha b h

-- An empty count never enters either the heap or the comparison pool.
private def remember (desc : Bool) (seen : List Entry) (x : Entry) :=
  if x.1 = 0 then seen else ranked desc x :: seen

private theorem step_valid {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    {limit : Nat} (positive : 0 < limit) (fits : limit ≤ wordMax) (desc : Bool)
    {seen : List Entry} {s : State} (valid : Valid limit seen s)
    (x : Entry) (later : ∀ a ∈ seen, a.2 < x.2) :
    Valid limit (remember desc seen x) (step makoto heapify desc limit s x) := by
  simp only [step, admit_eq, remember]
  by_cases zero : x.1 = 0
  · simpa [rust, zero] using valid
  by_cases space : s.kept.length < limit
  · simpa [rust, zero, space] using insert_valid heap fits valid space (ranked desc x) later
  cases s with
  | mk kept slots =>
    cases kept with
    | nil => simp [positive] at space
    | cons w ws =>
      have large : ¬ ws.length + 1 < limit := space
      simpa [rust, zero, large, ranked] using
        replace_valid heap valid (Nat.le_of_not_lt space) (ranked desc x) later

private theorem fold_valid {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    {limit : Nat} (positive : 0 < limit) (fits : limit ≤ wordMax) (desc : Bool)
    (xs : List Entry) (ordered : xs.Pairwise fun a b => a.2 < b.2)
    {seen : List Entry} {s : State} (valid : Valid limit seen s)
    (later : ∀ a ∈ seen, ∀ b ∈ xs, a.2 < b.2) :
    Valid limit (xs.foldl (remember desc) seen)
      (xs.foldl (step makoto heapify desc limit) s) := by
  induction xs generalizing seen s with
  | nil => exact valid
  | cons x xs ih =>
    obtain ⟨first, tail⟩ := List.pairwise_cons.mp ordered
    apply ih tail (step_valid heap positive fits desc valid x (fun a h => later a h x (by simp)))
    intro a ha b hb
    have old : a ∈ seen → a.2 < b.2 := fun h => later a h b (by simp [hb])
    unfold remember at ha
    split at ha
    · exact old ha
    rcases List.mem_cons.mp ha with rfl | h
    · exact first b hb
    · exact old h

/-- Successful admission of any ordered stream of computed counts picks
the requested number of best positive counts or all of them on a sparse
page. Every intermediate page has enough space within the same limit. -/
theorem top_counts {heapify : List Entry → List Entry} (heap : MaxHeap heapify)
    {limit : Nat} (positive : 0 < limit) (fits : limit ≤ wordMax) (desc : Bool)
    (xs : List Entry) (ordered : xs.Pairwise fun a b => a.2 < b.2) :
    let winners := page makoto heapify desc limit xs
    let entries := (xs.filter (fun x => x.1 != 0)).map (ranked desc)
    winners.kept.length ≤ winners.slots ∧ winners.slots ≤ limit ∧
    Selected entries (min entries.length limit) winners.kept := by
  have initial : Valid limit [] ⟨[], 0⟩ := by
    simp [Valid, RootLast, Selected, Beats]
  obtain ⟨room, cap, _, _, len, rest, p, better⟩ :=
    fold_valid heap positive fits desc xs ordered initial (by simp)
  have rev (ys acc : List Entry) :
      ys.foldl (remember desc) acc = ((ys.filter (fun x => x.1 != 0)).map (ranked desc)).reverse ++ acc := by
    induction ys generalizing acc with
    | nil => simp
    | cons y ys ih =>
      by_cases zero : y.1 = 0 <;> simp [remember, zero, ih]
  rw [rev, List.append_nil] at len p
  rw [List.length_reverse] at len
  exact ⟨room, cap, len, rest, p.trans (List.reverse_perm _), better⟩

end Kasumi.GroupAdmission
