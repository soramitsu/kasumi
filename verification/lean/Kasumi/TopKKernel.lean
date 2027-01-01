import Kasumi.TopKHeap

/-! One offer at a time: how the calls of the Makoto selection unfold, and
how its words correspond to the entries of the Rust heap. -/

namespace Kasumi.TopK.Kernel
open Source Heap

def placeOf (w : Nat) : Nat := w / 65536 % 1048576

/-- The entry of the Rust heap that a word stands for. -/
def pairOf (descending : Bool) (w : Nat) : Nat × Nat :=
  (rank descending (documents descending w), placeOf w)

theorem word_parts {key place slot : Nat} (p : place < 1048576) (s : slot < 65536) :
    word key place slot / 68719476736 = key ∧ placeOf (word key place slot) = place ∧
      word key place slot % 65536 = slot := by
  unfold word placeOf; omega

theorem key_small {count : Nat} (descending : Bool) (h : count < 268435456) :
    key descending count < 268435456 := by
  unfold key; split <;> omega

theorem word_documents {count place slot : Nat} (descending : Bool) (c : count < 268435456)
    (p : place < 1048576) (s : slot < 65536) :
    documents descending (word (key descending count) place slot) = count := by
  unfold documents; rw [(word_parts p s).1]; unfold key; cases descending <;> simp; omega

theorem word_pair {count place slot : Nat} (descending : Bool) (c : count < 268435456)
    (p : place < 1048576) (s : slot < 65536) :
    pairOf descending (word (key descending count) place slot) = (rank descending count, place) := by
  simp [pairOf, word_documents descending c p s, (word_parts p s).2.1]

/-- Words with different places compare as the entries that they stand for. -/
theorem agree (descending : Bool) {a b : Nat} (ha : a / 68719476736 < 268435456)
    (hb : b / 68719476736 < 268435456) (same : placeOf a = placeOf b → a = b) :
    pairLe (pairOf descending a) (pairOf descending b) = wordLe a b := by
  unfold placeOf at same
  rw [Bool.eq_iff_iff]
  cases descending <;>
    simp only [pairLe, pairOf, wordLe, rank, documents, top, placeOf, Bool.or_eq_true,
      Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq, ↓reduceIte, Bool.false_eq_true]
  · constructor <;> intro h <;> by_cases e : a / 65536 % 1048576 = b / 65536 % 1048576 <;>
      first | (have := same e; subst this; omega) | omega
  · constructor <;> intro h <;> by_cases e : a / 65536 % 1048576 = b / 65536 % 1048576 <;>
      first | (have := same e; subst this; omega) | omega

theorem wordTotal : Total wordLe :=
  ⟨fun a b => by simp only [wordLe, decide_eq_true_eq]; omega,
   fun h g => by simp only [wordLe, decide_eq_true_eq] at *; omega⟩

/-! The kernel. -/

/-- No later offer can change the result. -/
def finished (limit : Nat) (descending : Bool) (s : Scan) : Bool :=
  if s.len < limit then s.left == 0 else closed (s.heap 0) s.left descending

def pushed (descending : Bool) (offer : Nat) (s : Scan) : Scan :=
  { heap := rise wordLe s.heap s.len
      (word (key descending (offer / 4294967296)) (offer % 4294967296) s.len)
    len := s.len + 1
    left := s.left - offer / 4294967296 }

def replaced (descending : Bool) (offer : Nat) (s : Scan) : Scan :=
  { s with
    heap := settle wordLe s.heap s.len 0
      (word (key descending (offer / 4294967296)) (offer % 4294967296) (s.heap 0 % 65536))
    left := s.left - offer / 4294967296 }

def passed (descending : Bool) (offer : Nat) (s : Scan) : Scan :=
  { s with left := if descending then s.left else s.left - offer / 4294967296 }

theorem offer_finished {limit : Nat} (offers : List Nat) (i : Nat) {s : Scan}
    (h : finished limit descending s) : offer limit cap descending offers i s = ⟨1, s, [], i⟩ := by
  unfold finished at h
  unfold offer
  split at h
  case isTrue open_ =>
    have zero : s.left = 0 := by simpa using h
    cases offers <;> simp [fill, filling, open_, zero]
  case isFalse full =>
    rw [if_neg full]
    cases offers <;> simp [replace, replacing, h]

theorem offer_nil {s : Scan} (h : ¬ finished limit descending s) :
    offer limit cap descending [] i s = ⟨0, s, [], i⟩ := by
  unfold finished at h
  unfold offer
  split at h
  case isTrue open_ =>
    have pos : ¬ s.left = 0 := by simpa using h
    simp [fill, filling, open_, pos]
  case isFalse full =>
    rw [if_neg full]; simp [replace, replacing, h]

theorem offer_corrupt {s : Scan} (h : ¬ finished limit descending s)
    (more : s.left < o / 4294967296) :
    offer limit cap descending (o :: rest) i s = ⟨3, s, [], i⟩ := by
  unfold finished at h
  unfold offer
  split at h
  case isTrue open_ =>
    have pos : ¬ s.left = 0 := by simpa using h
    simp [fill, filling, open_, pos, more]
  case isFalse full =>
    rw [if_neg full]; simp [replace, replacing, h, more]

theorem offer_grow {s : Scan} (h : ¬ finished limit descending s) (open_ : s.len < limit)
    (enough : ¬ s.left < o / 4294967296) (count : o / 4294967296 < 268435456)
    (place : o % 4294967296 < 1048576) (room : cap ≤ s.len) :
    offer limit cap descending (o :: rest) i s = ⟨2, s, [], i⟩ := by
  unfold finished at h
  rw [if_pos open_] at h
  have pos : ¬ s.left = 0 := by simpa using h
  unfold offer
  rw [if_pos open_]
  simp [fill, filling, open_, pos, enough, room, show ¬ 268435456 ≤ o / 4294967296 by omega,
    show ¬ 1048576 ≤ o % 4294967296 by omega]

theorem filling_full {s : Scan} (full : ¬ s.len < limit) (offers : List Nat) :
    filling limit cap descending offers i s = ⟨0, s, [], i⟩ := by
  cases offers <;> simp [filling, full]

theorem filling_used (offers : List Nat) (i : Nat) (s : Scan) :
    i ≤ (filling limit cap descending offers i s).used := by
  induction offers generalizing i s with
  | nil => simp [filling]
  | cons o rest ih =>
    simp only [filling]
    repeat' split
    all_goals first | exact Nat.le_refl _ | exact Nat.le_of_succ_le (ih (i + 1) _)

theorem offer_push {s : Scan} (h : ¬ finished limit descending s) (open_ : s.len < limit)
    (enough : ¬ s.left < o / 4294967296) (count : o / 4294967296 < 268435456)
    (place : o % 4294967296 < 1048576) (room : ¬ cap ≤ s.len) :
    offer limit cap descending (o :: rest) i s =
      (offer limit cap descending rest (i + 1) (pushed descending o s)).note
        (i * 65536 + s.len) := by
  unfold finished at h
  rw [if_pos open_] at h
  have pos : ¬ s.left = 0 := by simpa using h
  have step : filling limit cap descending (o :: rest) i s =
      (filling limit cap descending rest (i + 1) (pushed descending o s)).note
        (i * 65536 + s.len) := by
    simp [filling, open_, pos, enough, room, show ¬ 268435456 ≤ o / 4294967296 by omega,
      show ¬ 1048576 ≤ o % 4294967296 by omega, pushed]
  by_cases more : (pushed descending o s).len < limit
  · have tail := filling_used (limit := limit) (cap := cap) (descending := descending) rest (i + 1)
      (pushed descending o s)
    unfold offer
    rw [if_pos open_, if_pos more]
    unfold fill
    rw [step]
    generalize filling limit cap descending rest (i + 1) (pushed descending o s) = out at tail
    simp only [Out.note]
    by_cases zero : out.scan.left = 0 ∧ out.scan.len < limit
    · simp [zero]
    · simp only [zero, ↓reduceIte]
      by_cases quit : out.code ≠ 0 ∨ out.scan.len < limit
      · simp [quit]
      · simp only [quit, ↓reduceIte, List.cons_append]
        rw [show out.used - i = (out.used - (i + 1)) + 1 by omega, List.drop_succ_cons]
  · have full := filling_full (cap := cap) (descending := descending) (i := i + 1) more rest
    unfold offer
    rw [if_pos open_, if_neg more]
    unfold fill
    rw [step, full]
    simp [Out.note, more]

theorem offer_replace {s : Scan} (h : ¬ finished limit descending s) (full : ¬ s.len < limit)
    (enough : ¬ s.left < o / 4294967296) (count : o / 4294967296 < 268435456)
    (place : o % 4294967296 < 1048576)
    (better : key descending (o / 4294967296) < s.heap 0 / 68719476736) :
    offer limit cap descending (o :: rest) i s =
      (offer limit cap descending rest (i + 1) (replaced descending o s)).note
        (i * 65536 + s.heap 0 % 65536) := by
  unfold finished at h
  rw [if_neg full] at h
  unfold offer
  rw [if_neg full, if_neg (show ¬ (replaced descending o s).len < limit from full)]
  simp only [replace, replacing, h, enough, better, ↓reduceIte, Bool.false_eq_true,
    show ¬ (268435456 ≤ o / 4294967296 ∨ 1048576 ≤ o % 4294967296) by omega, Out.note, replaced]
  split <;> rfl

theorem offer_pass {s : Scan} (h : ¬ finished limit descending s) (full : ¬ s.len < limit)
    (enough : ¬ s.left < o / 4294967296) (count : o / 4294967296 < 268435456)
    (place : o % 4294967296 < 1048576)
    (worse : ¬ key descending (o / 4294967296) < s.heap 0 / 68719476736) :
    offer limit cap descending (o :: rest) i s =
      offer limit cap descending rest (i + 1) (passed descending o s) := by
  unfold finished at h
  rw [if_neg full] at h
  unfold offer
  rw [if_neg full, if_neg (show ¬ (passed descending o s).len < limit from full)]
  simp only [replace, replacing, h, enough, worse, ↓reduceIte, Bool.false_eq_true,
    show ¬ (268435456 ≤ o / 4294967296 ∨ 1048576 ≤ o % 4294967296) by omega, passed]

end Kasumi.TopK.Kernel
