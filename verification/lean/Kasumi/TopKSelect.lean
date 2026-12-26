import Kasumi.TopKState

/-! The port makes the checks, reservations and errors of the reference and
keeps the same page, for every way in which the walk splits into batches. -/

namespace Kasumi.TopK.Select
open Source Heap Kernel State

/-! What an accepted offer does to the host. -/

def offerOf (count tie : Nat) : Nat := count * 4294967296 + tie

theorem offer_parts {count tie : Nat} (h : tie < 1048576) :
    offerOf count tie / 4294967296 = count ∧ offerOf count tie % 4294967296 = tie := by
  unfold offerOf; omega

def stepped (m : Mode) (count tie : Nat) (h : Host) : Host :=
  if h.scan.len < m.limit then
    { h with
      scan := pushed m.descending (offerOf count tie) h.scan
      winners := put h.winners h.scan.len tie }
  else if key m.descending count < h.scan.heap 0 / 68719476736 then
    { h with
      scan := replaced m.descending (offerOf count tie) h.scan
      winners := put h.winners (h.scan.heap 0 % 65536) tie }
  else { h with scan := passed m.descending (offerOf count tie) h.scan }

theorem same_later {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) :
    Same m (tie + 1) s h :=
  have ample (c : m.counted = false) : top ≤ h.scan.left + (tie + 1) * 268435456 :=
    Nat.le_trans (same.ample c) (Nat.add_le_add_left (Nat.mul_le_mul_right _ (Nat.le_succ _)) _)
  ⟨same.len, same.slots, same.bound, same.room, same.reserved, same.left, ample, same.heap,
    same.rows.later, same.heaped⟩

theorem same_grown {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) (c : m.counted = true)
    (open_ : s.len < m.limit) (tight : s.len = s.slots) (checked : Nat) :
    Same m tie (grown m s) { h with slots := growth h.slots m.limit, checked } := by
  have g : grown m s = { s with slots := growth s.slots m.limit } := by
    simp [grown, c, tight]
    intro e; omega
  rw [g]
  exact { same with
    slots := by simp only [same.slots]
    room := by simp only [growth]; omega
    reserved := fun d => by simp [c] at d }

theorem best_key {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) (full : s.len = m.limit)
    {count : Nat} (hc : count < 268435456) :
    rank m.descending count < (s.heap 0).1 ↔
      key m.descending count < h.scan.heap 0 / 68719476736 := by
  have small := root_small same full
  rw [same.heap 0 (by have := m.positive; omega)]
  unfold pairOf rank documents key top
  cases m.descending <;> simp <;> omega

theorem pushed_word {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) {count : Nat}
    (hc : count < 268435456) (ht : tie < 1048576) (open_ : s.len < m.limit) :
    let w := word (key m.descending count) tie s.len
    Rows (s.len + 1) (tie + 1) (rise wordLe h.scan.heap s.len w) (put h.winners s.len tie) ∧
      Heaped wordLe (rise wordLe h.scan.heap s.len w) (s.len + 1) ∧
      ∀ i < s.len + 1, rise pairLe s.heap s.len (rank m.descending count, tie) i =
        pairOf m.descending (rise wordLe h.scan.heap s.len w i) := by
  have slot : s.len < 65536 := by have := m.small; omega
  have rows := same.rows.push (key_small m.descending hc) ht slot
  refine ⟨rows.shuffle (rise_shuffle _ _ _ _ _ (by omega)),
    rise_heaped wordTotal _ _ _ _ (by omega) same.heaped fun e => absurd e (by omega), ?_⟩
  intro i hi
  rw [← word_pair m.descending hc ht slot]
  refine rise_map (P := fun a => ∃ j < s.len + 1,
    a = put h.scan.heap s.len (word (key m.descending count) tie s.len) j) ?_ s.len s.len _ _ _
    (by omega) ?_ ?_ ?_ i (by omega)
  · rintro a b ⟨j, hj, rfl⟩ ⟨k, hk, rfl⟩
    exact agree _ (rows.small j hj) (rows.small k hk) fun e => by rw [rows.unique j hj k hk e]
  · intro j hj; exact ⟨j, by omega, by rw [put_ne _ _ (by omega)]⟩
  · exact ⟨s.len, by omega, by rw [put_at]⟩
  · intro j hj ne; exact same.heap j (by omega)

theorem replaced_word {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) {count : Nat}
    (hc : count < 268435456) (ht : tie < 1048576) (full : s.len = m.limit)
    (better : key m.descending count < h.scan.heap 0 / 68719476736) :
    let w := word (key m.descending count) tie (h.scan.heap 0 % 65536)
    Rows s.len (tie + 1) (settle wordLe h.scan.heap s.len 0 w)
        (put h.winners (h.scan.heap 0 % 65536) tie) ∧
      Heaped wordLe (settle wordLe h.scan.heap s.len 0 w) s.len ∧
      settle wordLe h.scan.heap s.len 0 w 0 ≤ h.scan.heap 0 ∧
      ∀ i < s.len, siftDown pairLe s.heap s.len 0 (rank m.descending count, tie) i =
        pairOf m.descending (settle wordLe h.scan.heap s.len 0 w i) := by
  have pos : 0 < s.len := by have := m.positive; omega
  have slot : h.scan.heap 0 % 65536 < 65536 := Nat.mod_lt _ (by omega)
  have rows := same.rows.replace (key_small m.descending hc) ht pos
  have less : word (key m.descending count) tie (h.scan.heap 0 % 65536) ≤ h.scan.heap 0 := by
    unfold word; omega
  have mix := settle_shuffle wordLe h.scan.heap s.len 0
    (word (key m.descending count) tie (h.scan.heap 0 % 65536)) pos
  refine ⟨rows.shuffle mix, settle_heaped wordTotal _ _ _ _ same.heaped (by simpa [wordLe] using less),
    ?_, ?_⟩
  · obtain ⟨σ, inside, _, eq⟩ := mix
    rw [eq 0 pos]
    by_cases e : σ 0 = 0
    · rw [e, put_at]; exact less
    · rw [put_ne _ _ e]
      simpa [wordLe] using same.heaped.top wordTotal (σ 0) (inside 0 pos)
  · intro i hi
    rw [siftDown_eq _ _ _ _ _ pos i hi, ← word_pair m.descending hc ht slot]
    refine settle_map (P := fun a => ∃ j < s.len, a = put h.scan.heap 0
      (word (key m.descending count) tie (h.scan.heap 0 % 65536)) j) ?_ s.len 0 _ _ _ ?_ ?_ ?_ i hi
    · rintro a b ⟨j, hj, rfl⟩ ⟨k, hk, rfl⟩
      exact agree _ (rows.small j hj) (rows.small k hk) fun e => by rw [rows.unique j hj k hk e]
    · intro j hj _; exact ⟨j, hj, by rw [put_ne _ _ (by omega)]⟩
    · exact ⟨0, pos, by rw [put_at]⟩
    · intro j hj _; exact same.heap j hj

theorem documents_mono (descending : Bool) {a b : Nat} (h : a ≤ b)
    (hb : b / 68719476736 < 268435456) :
    if descending then documents true b ≤ documents true a
    else documents false a ≤ documents false b := by
  have := Nat.div_le_div_right (c := 68719476736) h
  cases descending <;> simp only [documents, ↓reduceIte, Bool.false_eq_true] <;> omega

/-- One accepted entry: the states correspond again. An entry that the page
rejected before cannot enter it now, and neither can this count. -/
theorem same_taken {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) {count : Nat}
    (hc : count < 268435456) (ht : tie < 1048576) (yes : ¬ Rejected m s count)
    (room : s.len < m.limit → s.len < s.slots) :
    Same m (tie + 1) (taken m count tie s) (stepped m count tie h) ∧
      (∀ n, Rejected m s n → Rejected m (taken m count tie s) n) ∧
      (m.limit = 1 → m.counted = false ∨ m.descending = true →
        ∀ n, (if m.descending then n ≤ count else count ≤ n) →
          Rejected m (taken m count tie s) n) := by
  have pos := m.positive
  have bound := same.bound
  obtain ⟨count_, place_⟩ := offer_parts (count := count) ht
  by_cases open_ : s.len < m.limit
  · obtain ⟨rows, heaped, heap⟩ := pushed_word same hc ht open_
    have t : taken m count tie s = { s with
        left := if m.counted then s.left - count else s.left
        heap := rise pairLe s.heap s.len (rank m.descending count, tie), len := s.len + 1 } := by
      simp [taken, open_]
    have k : stepped m count tie h = { h with
        scan := ⟨rise wordLe h.scan.heap s.len (word (key m.descending count) tie s.len),
          s.len + 1, h.scan.left - count⟩
        winners := put h.winners s.len tie } := by
      simp [stepped, same.len, open_, pushed, count_, place_]
    rw [t, k]
    refine ⟨?_, ?_, ?_⟩
    · exact {
        len := rfl
        slots := same.slots
        bound := open_
        room := room open_
        reserved := same.reserved
        left := fun c => by simp only [c, ↓reduceIte, same.left c]
        ample := fun c => by
          have := same.ample c
          simp only [Nat.add_mul]; unfold top at *; omega
        heap := heap
        rows := rows
        heaped := heaped }
    · intro n no
      rcases no with zero | ⟨full, _⟩
      · exact .inl zero
      · omega
    · intro one which n worse
      right
      refine ⟨by simp only; omega, ?_⟩
      have zero : s.len = 0 := by omega
      have root : (rise pairLe s.heap s.len (rank m.descending count, tie) 0).1 =
          rank m.descending count := by rw [zero, rise]; simp [put_at]
      simp only [Ref.cutoff, root]
      cases d : m.descending with
      | true =>
        rw [d] at worse
        simp only [↓reduceIte, rank, top] at worse ⊢; omega
      | false =>
        rw [d] at worse which
        simp only [Bool.false_eq_true, ↓reduceIte, rank, or_false] at worse which ⊢
        exact ⟨which, worse⟩
  · have full : s.len = m.limit := by omega
    have better : rank m.descending count < (s.heap 0).1 ∨
        (m.descending = false ∧ m.counted = true) := by
      by_cases c : rank m.descending count < (s.heap 0).1
      · exact .inl c
      · right
        have small := root_small same full
        have cut := cutoff_eq same full
        rw [best_key same full hc] at c
        have no := fun g => yes (.inr ⟨full, g⟩)
        cases d : m.descending with
        | true =>
          rw [d] at no cut c
          refine absurd ?_ no
          simp only [↓reduceIte, cut, documents, key] at c ⊢; omega
        | false =>
          rw [d] at no cut c
          refine ⟨rfl, ?_⟩
          cases e : m.counted with
          | true => rfl
          | false =>
            refine absurd ?_ no
            simp only [Bool.false_eq_true, ↓reduceIte, cut, documents, key] at c ⊢
            exact ⟨e, by omega⟩
    have lenK : ¬ h.scan.len < m.limit := by rw [same.len]; exact open_
    by_cases win : rank m.descending count < (s.heap 0).1
    · have winK := (best_key same full hc).mp win
      obtain ⟨rows, heaped, less, heap⟩ := replaced_word same hc ht full winK
      have t : taken m count tie s = { s with
          left := if m.counted then s.left - count else s.left
          heap := siftDown pairLe s.heap s.len 0 (rank m.descending count, tie) } := by
        simp [taken, open_, win]
      have k : stepped m count tie h = { h with
          scan := ⟨settle wordLe h.scan.heap s.len 0
              (word (key m.descending count) tie (h.scan.heap 0 % 65536)),
            s.len, h.scan.left - count⟩
          winners := put h.winners (h.scan.heap 0 % 65536) tie } := by
        rw [stepped, if_neg lenK, if_pos winK]
        simp only [replaced, count_, place_, same.len]
      rw [t, k]
      have new : Same m (tie + 1) _ _ := {
        len := rfl
        slots := same.slots
        bound := bound
        room := same.room
        reserved := same.reserved
        left := fun c => by simp only [c, ↓reduceIte, same.left c]
        ample := fun c => by
          have := same.ample c
          simp only [Nat.add_mul]; unfold top at *; omega
        heap := heap
        rows := rows
        heaped := heaped
        : Same m (tie + 1) { s with
          left := if m.counted then s.left - count else s.left
          heap := siftDown pairLe s.heap s.len 0 (rank m.descending count, tie) }
          { h with
          scan := ⟨settle wordLe h.scan.heap s.len 0
              (word (key m.descending count) tie (h.scan.heap 0 % 65536)),
            s.len, h.scan.left - count⟩
          winners := put h.winners (h.scan.heap 0 % 65536) tie } }
      have cut := cutoff_eq same full
      have cut' := cutoff_eq new full
      have mono := documents_mono m.descending less (root_small same full)
      refine ⟨new, ?_, ?_⟩
      · intro n no
        rcases no with zero | ⟨_, worse⟩
        · exact .inl zero
        · refine .inr ⟨full, ?_⟩
          cases d : m.descending with
          | true =>
            rw [d] at worse mono cut cut'
            simp only [↓reduceIte] at worse mono ⊢
            rw [cut']; rw [cut] at worse; simp only at mono ⊢; omega
          | false =>
            rw [d] at worse mono cut cut'
            simp only [Bool.false_eq_true, ↓reduceIte] at worse mono ⊢
            rw [cut']; rw [cut] at worse; simp only at mono ⊢; exact ⟨worse.1, by omega⟩
      · intro one which n worse
        refine .inr ⟨full, ?_⟩
        have len : s.len = 1 := by omega
        have root : (siftDown pairLe s.heap s.len 0 (rank m.descending count, tie) 0).1 =
            rank m.descending count := by rw [len, siftDown]; simp [put_at]
        simp only [Ref.cutoff, root]
        cases d : m.descending with
        | true => rw [d] at worse; simp only [↓reduceIte, rank, top] at worse ⊢; omega
        | false =>
          rw [d] at worse which
          simp only [Bool.false_eq_true, ↓reduceIte, rank, or_false] at worse which ⊢
          exact ⟨which, worse⟩
    · obtain ⟨d, c⟩ := better.resolve_left win
      have winK := fun g => win ((best_key same full hc).mpr g)
      have t : taken m count tie s = { s with left := s.left - count } := by
        simp [taken, open_, win, c]
      have k : stepped m count tie h = { h with scan := { h.scan with left := h.scan.left - count } } := by
        rw [stepped, if_neg lenK, if_neg winK]
        simp only [passed, count_, d, Bool.false_eq_true, ↓reduceIte]
      rw [t, k]
      refine ⟨?_, ?_, ?_⟩
      · have later := same_later same
        exact {
          len := later.len, slots := later.slots, bound := later.bound, room := later.room
          reserved := later.reserved
          left := fun c => by simp only [same.left c]
          ample := fun e => by simp [c] at e
          heap := later.heap, rows := later.rows, heaped := later.heaped }
      · intro n no; exact no
      · intro _ which; simp [c, d] at which

/-- An offer that the page rejects changes at most the count of an uncounted page. -/
theorem same_rejected {m : Mode} {s : Ref} {h : Host} (same : Same m tie s h) {count : Nat}
    (hc : count < 268435456) (ht : tie < 1048576) (no : Rejected m s count)
    (some_ : m.counted = true → 0 < count) :
    s.len = m.limit ∧ ¬ key m.descending count < h.scan.heap 0 / 68719476736 ∧
      Same m (tie + 1) s (stepped m count tie h) := by
  obtain ⟨full, worse⟩ : s.len = m.limit ∧ _ := by
    rcases no with ⟨c, zero⟩ | rest
    · have := some_ c; omega
    · exact rest
  have cut := cutoff_eq same full
  have small := root_small same full
  have winK : ¬ key m.descending count < h.scan.heap 0 / 68719476736 := by
    cases d : m.descending with
    | true => rw [d] at worse cut; simp only [↓reduceIte, cut, documents, key] at worse ⊢; omega
    | false =>
      rw [d] at worse cut
      simp only [Bool.false_eq_true, ↓reduceIte, cut, documents, key] at worse ⊢; omega
  refine ⟨full, winK, ?_⟩
  obtain ⟨count_, _⟩ := offer_parts (count := count) ht
  have lenK : ¬ h.scan.len < m.limit := by rw [same.len]; omega
  have later := same_later same
  simp only [stepped, if_neg lenK, if_neg winK, passed, count_]
  exact {
    len := later.len, slots := later.slots, bound := later.bound, room := later.room
    reserved := later.reserved
    left := fun c => by
      cases d : m.descending with
      | true => exact same.left c
      | false => rw [d] at worse; simp [c] at worse
    ample := fun c => by
      have := same.ample c
      simp only [ascending c, Bool.false_eq_true, ↓reduceIte, Nat.add_mul]; unfold top at *; omega
    heap := later.heap, rows := later.rows, heaped := later.heaped }

end Kasumi.TopK.Select
