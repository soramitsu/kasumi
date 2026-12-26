import Kasumi.PageDecodeSource

namespace Kasumi.PageDecode
open Source

/-! Reads. -/

theorem byte_lt (s : Bytes) (i : Nat) : byte s i < 256 := UInt8.toNat_lt _

theorem slice_succ (s : Bytes) (start n : Nat) (fits : start < s.length) :
    slice s start (n + 1) = s.getD start 0 :: slice s (start + 1) n := by
  rw [slice, List.drop_eq_getElem_cons fits, List.take_succ_cons, slice, List.getD,
    List.getElem?_eq_getElem fits, Option.getD_some]

theorem slice_zero (s : Bytes) (start : Nat) : slice s start 0 = [] := by simp [slice]

theorem number_byte (s : Bytes) (i : Nat) (fits : i + 1 ≤ s.length) :
    number (slice s i 1) = byte s i := by
  rw [slice_succ _ _ _ (by omega), slice_zero]
  simp [number, byte]

theorem number_half (s : Bytes) (i : Nat) (fits : i + 2 ≤ s.length) :
    number (slice s i 2) = half s i := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_zero]
  simp [number, half, byte]

theorem number_four (s : Bytes) (i : Nat) (fits : i + 4 ≤ s.length) :
    number (slice s i 4) = four s i := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
    slice_succ _ _ _ (by omega), slice_zero]
  simp only [number, four, byte, List.foldl, Nat.add_assoc, Nat.reduceAdd]
  omega

theorem slice_append (s : Bytes) (start m n : Nat) :
    slice s start (m + n) = slice s start m ++ slice s (start + m) n := by
  simp [slice, List.take_add]

theorem number_append (xs ys : Bytes) :
    number (xs ++ ys) = number xs * 256 ^ ys.length + number ys := by
  have go (n : Nat) : ys.foldl (fun n x => 256 * n + x.toNat) n = n * 256 ^ ys.length + number ys := by
    induction ys generalizing n with
    | nil => simp [number]
    | cons y ys ih =>
      simp only [number, List.foldl, List.length_cons, Nat.pow_succ] at ih ⊢
      rw [ih, ih (256 * 0 + y.toNat), Nat.add_mul, ← Nat.mul_assoc, Nat.mul_comm 256 n]
      grind
  rw [number, List.foldl_append, go]
  rfl

theorem slice_length (s : Bytes) (start n : Nat) (fits : start + n ≤ s.length) :
    (slice s start n).length = n := by simp [slice]; omega

theorem number_word (s : Bytes) (i : Nat) (fits : i + 8 ≤ s.length) :
    number (slice s i 8) = word s i := by
  rw [show 8 = 4 + 4 from rfl, slice_append, number_append, slice_length _ _ _ (by omega),
    number_four _ _ (by omega), number_four _ _ (by omega), word, Nat.mul_comm]

/-! Key order. `less` is the bytewise order that both comparisons implement. -/

def less (s : Bytes) (a b : Nat) : Nat → Bool → Bool
  | 0, tie => tie
  | n + 1, tie =>
    if byte s a ≠ byte s b then byte s a < byte s b else less s (a + 1) (b + 1) n tie

theorem less_eq (s : Bytes) (an bn a b : Nat) (ha : a + an ≤ s.length) (hb : b + bn ≤ s.length) :
    less s a b (if an < bn then an else bn) (an < bn) = decide (slice s a an < slice s b bn) := by
  induction an generalizing a b bn with
  | zero =>
    cases bn with
    | zero => simp [less, slice_zero]
    | succ bn => simp [less, slice_zero, slice_succ s b bn (by omega)]
  | succ an ih =>
    cases bn with
    | zero => simp [less, slice_zero]
    | succ bn =>
      have next := ih bn (a + 1) (b + 1) (by omega) (by omega)
      rw [slice_succ s a an (by omega), slice_succ s b bn (by omega)]
      have size : (if an + 1 < bn + 1 then an + 1 else bn + 1) = (if an < bn then an else bn) + 1 := by
        split <;> split <;> omega
      rw [size, less, Bool.eq_iff_iff, decide_eq_true_iff, List.cons_lt_cons_iff]
      simp only [Nat.add_lt_add_iff_right, next, byte, ne_eq, UInt8.toNat_inj]
      split
      · rename_i differ
        simp only [differ, decide_eq_true_iff, false_and, or_false,
          UInt8.lt_iff_toNat_lt]
      · rename_i equal
        simp only [Decidable.not_not] at equal
        rw [equal]
        simp

theorem orderFrom_eq (s : Bytes) (a b n : Nat) (tie : Bool) (i : Nat) :
    orderFrom s a b n tie i = less s (a + i) (b + i) (n - i) tie := by
  fun_induction orderFrom s a b n tie i with
  | case1 i more differ =>
    rw [show n - i = (n - (i + 1)) + 1 by omega, less, if_pos differ]
  | case2 i more same ih =>
    rw [ih, show n - i = (n - (i + 1)) + 1 by omega, less, if_neg same]
    rfl
  | case3 i done => rw [show n - i = 0 by omega, less]

/-- The byte loop is the order that Rust gives byte slices. -/
theorem order_eq (s : Bytes) (a an b bn : Nat) (ha : a + an ≤ s.length) (hb : b + bn ≤ s.length) :
    order s a an b bn = decide (slice s a an < slice s b bn) := by
  rw [← less_eq s an bn a b ha hb, order, if_neg (by split <;> omega), orderFrom_eq]
  rfl

/-! The entry loops. -/

theorem take_in {s : Bytes} {cursor n : Nat} (fits : cursor + n ≤ s.length) :
    take s cursor n = .ok (slice s cursor n, cursor + n) := by simp [take, fits]

theorem take_out {s : Bytes} {cursor n : Nat} (short : ¬cursor + n ≤ s.length) :
    take s cursor n = .error .truncated := by simp [take, short]

/-- The checks after the last entry, and the number of a refusal. -/
def finish (s : Bytes) (count bytes : Nat) : Read (List Nat × Nat × Nat × Nat) → Status
  | .ok (offsets, cursor, entries, logical) =>
    if cursor ≠ s.length then .error 214
    else if entries ≠ count ∨ logical ≠ bytes then .error 215
    else .ok offsets
  | .error e => .error (code e)

theorem finish_cons (s : Bytes) (count bytes start : Nat) (r : Read (List Nat × Nat × Nat × Nat)) :
    finish s count bytes (r.bind fun (offsets, last) => .ok (start :: offsets, last)) =
      (finish s count bytes r).mark start := by
  cases r with
  | error e => rfl
  | ok last =>
    simp only [Except.bind, finish]
    split
    · rfl
    · split <;> rfl

/-- The key that the Makoto loop refers to by position. -/
def prev (s : Bytes) (prior width : Nat) : Option Bytes :=
  if prior = 0 then none else some (slice s prior width)

/-- The key fields of one entry. Either both decoders accept them or they
refuse them alike, whatever would follow. -/
theorem key_cases (s : Bytes) (pos prior width : Nat) (kept : prior + width ≤ s.length) :
    (key s pos prior width = 0 ∧ pos + 2 ≤ s.length ∧ half s pos ≤ 1024 ∧
      pos + 2 + half s pos ≤ s.length ∧
      (prev s prior width).all (· < slice s (pos + 2) (half s pos)) = true) ∨
    ∃ e, key s pos prior width = code e ∧ code e ≠ 0 ∧
      ∀ (rest : Bytes → Bytes → Nat → Read (List Nat × Nat × Nat × Nat)),
        ((take s pos 2).bind fun len =>
          if number len.1 ≤ 1024 then
            (take s len.2 (number len.1)).bind fun key =>
              if (prev s prior width).all (· < key.1) then rest len.1 key.1 key.2
              else .error .keyOrder
          else .error .keyLength) = .error e := by
  by_cases h2 : pos + 2 ≤ s.length
  · by_cases hn : half s pos ≤ 1024
    · by_cases hk : pos + 2 + half s pos ≤ s.length
      · by_cases ho : (prev s prior width).all (· < slice s (pos + 2) (half s pos)) = true
        · left
          refine ⟨?_, h2, hn, hk, ho⟩
          simp only [key]
          rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_neg]
          rintro ⟨some, refuse⟩
          rw [order_eq _ _ _ _ _ kept hk] at refuse
          simp [prev, some] at ho refuse
          exact refuse ho
        · right
          refine ⟨.keyOrder, ?_, by decide, fun rest => ?_⟩
          · simp only [key]
            rw [if_neg (by omega), if_neg (by omega), if_neg (by omega), if_pos]
            · rfl
            have some : prior ≠ 0 := by rintro rfl; simp [prev] at ho
            refine ⟨some, ?_⟩
            rw [order_eq _ _ _ _ _ kept hk]
            simp [prev, some] at ho ⊢
            exact ho
          · simp [take_in h2, Except.bind, number_half _ _ h2, hn, take_in hk, ho]
      · right
        refine ⟨.truncated, ?_, by decide, fun rest => ?_⟩
        · simp only [key]
          rw [if_neg (by omega), if_neg (by omega), if_pos (by omega)]; rfl
        · simp [take_in h2, Except.bind, number_half _ _ h2, hn, take_out hk]
    · right
      refine ⟨.keyLength, ?_, by decide, fun rest => ?_⟩
      · simp only [key]
        rw [if_neg (by omega), if_pos (by omega)]; rfl
      · simp [take_in h2, Except.bind, number_half _ _ h2, hn]
  · right
    refine ⟨.truncated, ?_, by decide, fun rest => ?_⟩
    · simp only [key]
      rw [if_pos (by omega)]; rfl
    · simp [take_out h2, Except.bind]

theorem value_bounds {s : Bytes} {r len next : Nat} (ok : value s r = .ok (len, next)) :
    len ≤ 33554432 ∧ next ≤ s.length ∧
      ((byte s r = 0 ∧ len = four s (r + 1) ∧ len ≤ 2048 ∧ next = r + 5 + len ∧ r < next) ∨
        (byte s r = 1 ∧ len = word s (r + 17) ∧ 2048 < len ∧ next = r + 57 ∧ r < next)) := by
  by_cases h1 : r + 1 ≤ s.length
  · simp only [value, bind, take_in h1, Except.bind, number_byte _ _ h1] at ok
    by_cases t0 : byte s r = 0
    · by_cases h4 : r + 1 + 4 ≤ s.length
      · simp only [t0, if_true, take_in h4, number_four _ _ h4] at ok
        by_cases long : four s (r + 1) ≤ 2048
        · by_cases hv : r + 1 + 4 + four s (r + 1) ≤ s.length
          · simp only [long, if_true, take_in hv, Except.ok.injEq, Prod.mk.injEq] at ok
            exact ⟨by omega, by omega, .inl ⟨t0, by omega, by omega, by omega, by omega⟩⟩
          · simp [long, take_out hv] at ok
        · simp [long] at ok
      · simp [t0, take_out h4] at ok
    · by_cases t1 : byte s r = 1
      · simp only [t1, Nat.one_ne_zero, if_false, if_true] at ok
        by_cases h16 : r + 1 + 16 ≤ s.length
        · by_cases h8 : r + 1 + 16 + 8 ≤ s.length
          · by_cases h32 : r + 1 + 16 + 8 + 32 ≤ s.length
            · simp only [take_in h16, take_in h8, take_in h32, number_word _ _ h8,
                Nat.add_assoc, Nat.reduceAdd] at ok
              split at ok
              · rename_i bound
                simp only [Except.ok.injEq, Prod.mk.injEq] at ok
                exact ⟨by omega, by omega, .inr ⟨t1, by omega, by omega, by omega, by omega⟩⟩
              · cases ok
            · simp [take_in h16, take_in h8, take_out h32] at ok
          · simp [take_in h16, take_out h8] at ok
        · simp [take_out h16] at ok
      · simp [t0, t1] at ok
  · simp [value, bind, take_out h1, Except.bind] at ok

/-- Once the key is accepted, a leaf entry depends on its value alone. -/
theorem leaf_step (s : Bytes) (entries count bytes left pos prior width logical : Nat)
    (accepted : key s pos prior width = 0) :
    leaf s entries count bytes (left + 1) pos prior width logical =
      match value s (pos + 2 + half s pos) with
      | .ok (len, next) => .mark pos
          (leaf s entries count bytes left next (pos + 2) (half s pos) (logical + half s pos + len))
      | .error e => .error (code e) := by
  simp only [leaf, accepted]
  generalize pos + 2 + half s pos = r
  rw [if_neg (by simp)]
  by_cases h1 : r + 1 ≤ s.length
  · rw [if_neg (by omega)]
    simp only [value, bind, take_in h1, Except.bind, number_byte _ _ h1]
    by_cases t0 : byte s r = 0
    · simp only [t0, if_true]
      by_cases h5 : r + 5 ≤ s.length
      · have h4 : r + 1 + 4 ≤ s.length := by omega
        rw [if_neg (by omega), take_in h4]
        simp only [number_four _ _ h4]
        by_cases long : four s (r + 1) ≤ 2048
        · rw [if_neg (by omega), if_pos long]
          by_cases hv : r + 5 + four s (r + 1) ≤ s.length
          · rw [if_neg (by omega), take_in (by omega)]
          · rw [if_pos (by omega), take_out (by omega)]; rfl
        · rw [if_pos (by omega), if_neg long]; rfl
      · rw [if_pos (by omega), take_out (by omega)]; rfl
    · by_cases t1 : byte s r = 1
      · simp only [t1, if_true, ne_eq, not_true_eq_false, if_false, Nat.one_ne_zero]
        by_cases h57 : r + 57 ≤ s.length
        · rw [if_neg (by omega), take_in (by omega)]
          simp only
          rw [take_in (by omega)]
          simp only
          rw [take_in (by omega)]
          simp only [number_word s (r + 1 + 16) (by omega)]
          rw [show r + 1 + 16 = r + 17 by omega]
          by_cases bound : word s (r + 17) > 2048 ∧ word s (r + 17) ≤ 33554432
          · rw [if_neg (by omega), if_pos bound]
          · rw [if_pos (by omega), if_neg bound]; rfl
        · rw [if_pos (by omega)]
          by_cases h16 : r + 1 + 16 ≤ s.length
          · rw [take_in h16]
            simp only
            by_cases h8 : r + 1 + 16 + 8 ≤ s.length
            · rw [take_in h8]
              simp only
              rw [take_out (by omega)]; rfl
            · rw [take_out h8]; rfl
          · rw [take_out h16]; rfl
      · simp only [t0, t1, if_false, ne_eq, not_false_eq_true, if_true]; rfl
  · rw [if_pos (by omega)]
    simp only [value, bind, take_out h1, Except.bind]; rfl

theorem leaf_eq (s : Bytes) (entries count bytes : Nat) (left pos prior width e logical : Nat)
    (kept : prior + width ≤ s.length) (size : logical + left * 33555456 < 2 ^ 64)
    (all : e + left = entries) (small : entries < 2 ^ 64) :
    finish s count bytes (walk s true left pos (prev s prior width) e logical) =
      leaf s entries count bytes left pos prior width logical := by
  induction left generalizing pos prior width e logical with
  | zero => simp only [walk, leaf, finish]; rw [show e = entries by omega]
  | succ left ih =>
    simp only [walk, bind]
    rcases key_cases s pos prior width kept with ⟨zero, h2, hn, hk, ho⟩ | ⟨err, named, nonzero, stop⟩
    · rw [leaf_step _ _ _ _ _ _ _ _ _ zero]
      simp only [take_in h2, Except.bind, number_half _ _ h2, hn, take_in hk, ho, if_true, payload, bind]
      cases read : value s (pos + 2 + half s pos) with
      | error e => rfl
      | ok found =>
        obtain ⟨len, next⟩ := found
        have bound := (value_bounds read).1
        simp only [add]
        rw [if_pos (by omega), if_pos (by omega)]
        simp only
        rw [show some (slice s (pos + 2) (half s pos)) = prev s (pos + 2) (half s pos) by simp [prev]]
        have next := ih next (pos + 2) (half s pos) (e + 1) (logical + (half s pos + len)) hk
          (by omega) (by omega)
        rw [Nat.add_assoc logical, ← next]
        exact finish_cons s count bytes pos _
    · rw [stop fun len key cursor => (payload s true cursor (number len) e logical).bind fun p =>
        (walk s true left p.1 (some key) p.2.1 p.2.2).bind fun last => .ok (pos :: last.1, last.2)]
      simp only [leaf, finish, named, ne_eq, nonzero, not_false_eq_true, if_true]

theorem child_step (s : Bytes) (count bytes left pos prior width below logical : Nat)
    (accepted : key s pos prior width = 0) (hb : below < 2 ^ 64) (hl : logical < 2 ^ 64) :
    branch s count bytes (left + 1) pos prior width below logical =
      match payload s false (pos + 2 + half s pos) (half s pos) below logical with
      | .ok (next, below, logical) => .mark pos
          (branch s count bytes left next (pos + 2) (half s pos) below logical)
      | .error e => .error (code e) := by
  simp only [branch, accepted]
  generalize pos + 2 + half s pos = r
  rw [if_neg (by simp)]
  simp only [payload, bind, child, Bool.false_eq_true, if_false]
  by_cases h64 : r + 64 ≤ s.length
  · rw [if_neg (show ¬r + 64 > s.length by omega), take_in (by omega)]
    simp only [Except.bind]
    rw [take_in (by omega)]
    simp only
    rw [take_in (by omega)]
    simp only
    rw [take_in (by omega)]
    simp only [number_word s (r + 16 + 32) (by omega), number_word s (r + 16 + 32 + 8) (by omega)]
    rw [show r + 16 + 32 = r + 48 by omega, show r + 48 + 8 = r + 56 by omega]
    by_cases empty : word s (r + 48) = 0
    · simp [empty, code]
    · have positive : word s (r + 48) > 0 := by omega
      rw [if_neg empty, if_pos positive]
      by_cases hc : below + word s (r + 48) < 2 ^ 64
      · rw [if_neg (show ¬word s (r + 48) > 2 ^ 64 - 1 - below by omega)]
        simp only [add, if_pos hc]
        by_cases ht : logical + word s (r + 56) < 2 ^ 64
        · rw [if_neg (show ¬word s (r + 56) > 2 ^ 64 - 1 - logical by omega), if_pos ht]
          simp
        · rw [if_pos (show word s (r + 56) > 2 ^ 64 - 1 - logical by omega), if_neg ht]
          simp [code]
      · rw [if_pos (show word s (r + 48) > 2 ^ 64 - 1 - below by omega)]
        simp only [add, if_neg hc]
        simp [code]
  · rw [if_pos (show r + 64 > s.length by omega)]
    simp only [Except.bind]
    by_cases h16 : r + 16 ≤ s.length
    · rw [take_in h16]
      simp only
      by_cases h32 : r + 16 + 32 ≤ s.length
      · rw [take_in h32]
        simp only
        by_cases h8 : r + 16 + 32 + 8 ≤ s.length
        · rw [take_in h8]
          simp only
          rw [take_out (by omega)]; rfl
        · rw [take_out h8]; rfl
      · rw [take_out h32]; rfl
    · rw [take_out h16]; rfl

theorem payload_bounds {s : Bytes} {r size below logical next rows total : Nat}
    (ok : payload s false r size below logical = .ok (next, rows, total)) :
    next = r + 64 ∧ next ≤ s.length ∧ 0 < word s (r + 48) ∧
      rows = below + word s (r + 48) ∧ rows < 2 ^ 64 ∧
      total = logical + word s (r + 56) ∧ total < 2 ^ 64 := by
  simp only [payload, bind, Bool.false_eq_true, if_false] at ok
  by_cases h16 : r + 16 ≤ s.length
  · by_cases h32 : r + 16 + 32 ≤ s.length
    · by_cases h8 : r + 16 + 32 + 8 ≤ s.length
      · by_cases h64 : r + 16 + 32 + 8 + 8 ≤ s.length
        · simp only [take_in h16, take_in h32, take_in h8, take_in h64, Except.bind,
            number_word _ _ h8, number_word _ _ h64] at ok
          simp only [Nat.add_assoc, Nat.reduceAdd] at ok h64
          by_cases some : word s (r + 48) > 0
          · by_cases hc : below + word s (r + 48) < 2 ^ 64
            · by_cases ht : logical + word s (r + 56) < 2 ^ 64
              · simp only [add, some, hc, ht, if_true, Except.ok.injEq, Prod.mk.injEq] at ok
                omega
              · simp [add, some, hc, ht] at ok
            · simp [add, some, hc] at ok
          · simp [some] at ok
        · simp [take_in h16, take_in h32, take_in h8, take_out h64, Except.bind] at ok
      · simp [take_in h16, take_in h32, take_out h8, Except.bind] at ok
    · simp [take_in h16, take_out h32, Except.bind] at ok
  · simp [take_out h16, Except.bind] at ok

theorem branch_eq (s : Bytes) (count bytes : Nat) (left pos prior width below logical : Nat)
    (kept : prior + width ≤ s.length) (hb : below < 2 ^ 64) (hl : logical < 2 ^ 64) :
    finish s count bytes (walk s false left pos (prev s prior width) below logical) =
      branch s count bytes left pos prior width below logical := by
  induction left generalizing pos prior width below logical with
  | zero => rfl
  | succ left ih =>
    simp only [walk, bind]
    rcases key_cases s pos prior width kept with ⟨zero, h2, hn, hk, ho⟩ | ⟨err, named, nonzero, stop⟩
    · rw [child_step _ _ _ _ _ _ _ _ _ zero hb hl]
      simp only [take_in h2, Except.bind, number_half _ _ h2, hn, take_in hk, ho, if_true]
      cases read : payload s false (pos + 2 + half s pos) (half s pos) below logical with
      | error e => rfl
      | ok found =>
        obtain ⟨next, rows, total⟩ := found
        have bound := payload_bounds read
        simp only
        rw [show some (slice s (pos + 2) (half s pos)) = prev s (pos + 2) (half s pos) by simp [prev],
          ← ih next (pos + 2) (half s pos) rows total hk (by omega) (by omega)]
        exact finish_cons s count bytes pos _
    · rw [stop fun len key cursor => (payload s false cursor (number len) below logical).bind fun p =>
        (walk s false left p.1 (some key) p.2.1 p.2.2).bind fun last => .ok (pos :: last.1, last.2)]
      simp only [branch, finish, named, ne_eq, nonzero, not_false_eq_true, if_true]

/-! The complete decoders. -/

theorem named_iff (s tree : Bytes) (fits : 20 ≤ s.length) (size : tree.length = 16) :
    named s tree = true ↔ slice s 4 16 = tree := by
  have same : slice s 4 16 = tree ↔ ∀ i < 16, byte s (4 + i) = byte tree i := by
    constructor
    · rintro rfl i h
      simp [byte, slice, List.getD_eq_getElem?_getD, h]
    · intro all
      apply List.ext_getElem
      · rw [slice_length _ _ _ (by omega), size]
      · intro i h1 h2
        have here := all i (by omega)
        simp only [byte, UInt8.toNat_inj, List.getD_eq_getElem?_getD] at here
        rw [List.getElem?_eq_getElem (by omega), List.getElem?_eq_getElem h2] at here
        simpa [slice] using here
  rw [same]
  simp [named]

theorem magic_iff (s : Bytes) (fits : 4 ≤ s.length) :
    slice s 0 4 = [75, 79, 80, 49] ↔
      byte s 0 = 75 ∧ byte s 1 = 79 ∧ byte s 2 = 80 ∧ byte s 3 = 49 := by
  rw [slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega), slice_succ _ _ _ (by omega),
    slice_succ _ _ _ (by omega), slice_zero]
  simp [byte, ← UInt8.toNat_inj]

/-- A refusal by its number, which selects the message of the Rust decoder. -/
def status : Read (List Nat) → Status
  | .ok offsets => .ok offsets
  | .error e => .error (code e)

/-- For every byte string and reference the two decoders accept the same pages
with the same offsets, and otherwise report the same first failure. -/
theorem decoders_agree (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16) :
    status (rust s tree level count bytes) = makoto s tree level count bytes := by
  have refuse {n : Nat} (found : header s tree level = n) (h : 128 < n) :
      makoto s tree level count bytes = .error n := by
    simp only [makoto, found]
    rw [if_neg (by omega)]
  simp only [rust, bind]
  by_cases fits : s.length ≤ 32768
  case neg =>
    rw [if_neg fits, refuse (n := 200) (by rw [header, if_pos (by omega)]) (by omega)]; rfl
  have p0 : ¬s.length > 32768 := by omega
  rw [if_pos fits]
  by_cases h4 : s.length < 4
  · rw [take_out (by omega), refuse (n := 201) (by rw [header, if_neg p0, if_pos h4]) (by omega)]; rfl
  rw [take_in (by omega)]
  simp only [Except.bind, Nat.zero_add]
  have magic := magic_iff s (by omega)
  by_cases hm : slice s 0 4 = [75, 79, 80, 49]
  case neg =>
    have := mt magic.mpr hm
    rw [if_neg hm, refuse (n := 202)
      (by rw [header, if_neg p0, if_neg h4, if_pos (by omega)]) (by omega)]; rfl
  have := magic.mp hm
  have p2 : ¬(byte s 0 ≠ 75 ∨ byte s 1 ≠ 79 ∨ byte s 2 ≠ 80 ∨ byte s 3 ≠ 49) := by omega
  rw [if_pos hm]
  by_cases h20 : s.length < 20
  · rw [take_out (by omega), refuse (n := 201)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_pos h20]) (by omega)]; rfl
  rw [take_in (by omega)]
  simp only [Nat.reduceAdd]
  have name := named_iff s tree (by omega) size
  by_cases ht : slice s 4 16 = tree
  case neg =>
    have p4 : (!named s tree) = true := by simpa [← name] using ht
    rw [if_neg ht, refuse (n := 203)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_pos p4]) (by omega)]; rfl
  have p4 : ¬(!named s tree) = true := by simpa [← name] using ht
  rw [if_pos ht]
  by_cases h21 : s.length < 21
  · rw [take_out (by omega), refuse (n := 201)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_neg p4, if_pos h21])
      (by omega)]; rfl
  rw [take_in (by omega)]
  simp only [Nat.reduceAdd, number_byte s 20 (by omega)]
  by_cases hl : byte s 20 = level ∧ byte s 20 < 16
  case neg =>
    rw [if_neg hl, refuse (n := 204)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_neg p4, if_neg h21,
        if_pos (by omega)]) (by omega)]; rfl
  have p6 : ¬(byte s 20 ≠ level ∨ level ≥ 16) := by omega
  rw [if_pos hl]
  by_cases h23 : s.length < 23
  · rw [take_out (by omega), refuse (n := 201)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_neg p4, if_neg h21,
        if_neg p6, if_pos h23]) (by omega)]; rfl
  rw [take_in (by omega)]
  simp only [Nat.reduceAdd, number_half s 21 (by omega)]
  by_cases hn : 1 ≤ half s 21 ∧ half s 21 ≤ 128
  case neg =>
    rw [if_neg hn, refuse (n := 205)
      (by rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_neg p4, if_neg h21,
        if_neg p6, if_neg h23, if_pos (by omega)]) (by omega)]; rfl
  have count_ok : header s tree level = half s 21 := by
    rw [header, if_neg p0, if_neg h4, if_neg p2, if_neg h20, if_neg p4, if_neg h21,
      if_neg p6, if_neg h23, if_neg (by omega)]
  simp only [makoto, count_ok]
  rw [if_pos hn, if_pos hn, hl.1, entries]
  have closed (r : Read (List Nat × Nat × Nat × Nat)) :
      status (r.bind fun last =>
        if last.2.1 = s.length then
          if last.2.2.1 = count ∧ last.2.2.2 = bytes then .ok last.1 else .error .aggregates
        else .error .trailing) = finish s count bytes r := by
    cases r with
    | error e => rfl
    | ok last =>
      simp only [Except.bind, finish]
      by_cases stop : last.2.1 = s.length
      · by_cases rows : last.2.2.1 = count
        · by_cases total : last.2.2.2 = bytes
          · simp [stop, rows, total, status]
          · simp [stop, rows, total, status, code]
        · simp [stop, rows, status, code]
      · simp [stop, status, code]
  refine (closed _).trans ?_
  by_cases zero : level = 0
  · subst zero
    exact leaf_eq s _ count bytes _ 23 0 0 0 0 (by omega) (by omega) (by omega) (by omega)
  · rw [if_neg zero, show (level == 0) = false by simpa using zero]
    exact branch_eq s count bytes _ 23 0 0 0 0 (by omega) (by omega) (by omega)

/-! What an accepted page holds. -/

def keyAt (s : Bytes) (start : Nat) : Bytes := slice s (start + 2) (half s start)

/-- The value or child fields of the entry at `start`. -/
def fields (s : Bytes) (start : Nat) : Nat := start + 2 + half s start

def valueLen (s : Bytes) (start : Nat) : Nat :=
  if byte s (fields s start) = 0 then four s (fields s start + 1) else word s (fields s start + 17)

/-- Entries and logical bytes that one entry adds to its page. -/
def adds (s : Bytes) (leaf : Bool) (start : Nat) : Nat × Nat :=
  if leaf then (1, half s start + valueLen s start)
  else (word s (fields s start + 48), word s (fields s start + 56))

/-- A complete entry from `start` up to `next`, with every field in bounds. -/
structure Entry (s : Bytes) (leaf : Bool) (start next : Nat) : Prop where
  within : next ≤ s.length
  key : half s start ≤ 1024
  form : if leaf then
      (byte s (fields s start) = 0 ∧ valueLen s start ≤ 2048 ∧
        next = fields s start + 5 + valueLen s start) ∨
      (byte s (fields s start) = 1 ∧ 2048 < valueLen s start ∧ valueLen s start ≤ 33554432 ∧
        next = fields s start + 57)
    else 0 < (adds s false start).1 ∧ next = fields s start + 64

/-- Entries that follow each other without a gap up to `stop`. -/
def Chain (s : Bytes) (leaf : Bool) (stop : Nat) : Nat → List Nat → Prop
  | start, [] => start = stop
  | start, offset :: rest => offset = start ∧ ∃ next, Entry s leaf start next ∧ Chain s leaf stop next rest

theorem bind_ok {α β : Type} {x : Read α} {f : α → Read β} {y : β} (ok : x.bind f = .ok y) :
    ∃ a, x = .ok a ∧ f a = .ok y := by
  cases x with
  | error e => cases ok
  | ok a => exact ⟨a, rfl, ok⟩

theorem payload_entry {s : Bytes} {leaf : Bool} {start entries logical next rows total : Nat}
    (key : half s start ≤ 1024)
    (ok : payload s leaf (fields s start) (half s start) entries logical = .ok (next, rows, total)) :
    Entry s leaf start next ∧ rows = entries + (adds s leaf start).1 ∧
      total = logical + (adds s leaf start).2 := by
  cases leaf with
  | false =>
    have bound := payload_bounds ok
    refine ⟨⟨by omega, key, ?_⟩, ?_, ?_⟩ <;> simp [adds] <;> omega
  | true =>
    simp only [payload, bind, if_true] at ok
    obtain ⟨⟨len, stop⟩, read, ok⟩ := bind_ok ok
    obtain ⟨rows', count, ok⟩ := bind_ok ok
    obtain ⟨total', sum, ok⟩ := bind_ok ok
    simp only [Except.ok.injEq, Prod.mk.injEq] at ok
    simp only [add] at count sum
    split at count <;> cases count
    split at sum <;> cases sum
    have ⟨size, within, form⟩ := value_bounds read
    have len_eq : len = valueLen s start := by
      rcases form with ⟨tag, same, _⟩ | ⟨tag, same, _⟩ <;> simp [valueLen, tag, same]
    subst len_eq
    refine ⟨⟨by omega, key, ?_⟩, ?_, ?_⟩
    · simp only [if_true]; omega
    · simp only [adds, if_true]; omega
    · simp only [adds, if_true]; omega

theorem walk_ok {s : Bytes} {leaf : Bool} {left start entries logical : Nat} {previous : Option Bytes}
    {offsets : List Nat} {stop rows total : Nat}
    (ok : walk s leaf left start previous entries logical = .ok (offsets, stop, rows, total)) :
    offsets.length = left ∧ Chain s leaf stop start offsets ∧
      (previous.toList ++ offsets.map (keyAt s)).Pairwise (· < ·) ∧
      rows = entries + (offsets.map fun o => (adds s leaf o).1).sum ∧
      total = logical + (offsets.map fun o => (adds s leaf o).2).sum := by
  induction left generalizing start previous entries logical offsets with
  | zero =>
    simp only [walk, Except.ok.injEq, Prod.mk.injEq] at ok
    obtain ⟨rfl, rfl, rfl, rfl⟩ := ok
    cases previous <;> simp [Chain]
  | succ left ih =>
    simp only [walk, bind] at ok
    obtain ⟨⟨len, cursor⟩, read, ok⟩ := bind_ok ok
    simp only [take] at read
    split at read <;> cases read
    rename_i h2
    rw [number_half _ _ h2] at ok
    split at ok
    case isFalse => cases ok
    rename_i hk
    obtain ⟨⟨key, cursor⟩, read, ok⟩ := bind_ok ok
    simp only [take] at read
    split at read <;> cases read
    split at ok
    case isFalse => cases ok
    rename_i rising
    obtain ⟨⟨next, rows', total'⟩, body, ok⟩ := bind_ok ok
    obtain ⟨⟨tail, stop', last⟩, rest, ok⟩ := bind_ok ok
    simp only [Except.ok.injEq, Prod.mk.injEq] at ok
    obtain ⟨rfl, rfl, rfl⟩ := ok
    obtain ⟨entry, hr, ht⟩ := payload_entry hk body
    obtain ⟨length, chain, keys, sr, st⟩ := ih rest
    simp only at hr ht sr st
    refine ⟨by simp [length], ⟨rfl, next, entry, chain⟩, ?_, ?_, ?_⟩
    · cases previous with
      | none => simpa [keyAt] using keys
      | some p =>
        simp only [Option.toList_some, List.cons_append, List.nil_append, List.map_cons] at keys ⊢
        have first : p < keyAt s start := by simpa [keyAt] using rising
        refine List.pairwise_cons.mpr ⟨fun k h => ?_, keys⟩
        rcases List.mem_cons.mp h with rfl | h
        · exact first
        · exact List.lt_trans first ((List.pairwise_cons.mp keys).1 k h)
    · simp only [List.map_cons, List.sum_cons]; omega
    · simp only [List.map_cons, List.sum_cons]; omega

theorem Entry.advances {s : Bytes} {leaf : Bool} {start next : Nat} (entry : Entry s leaf start next) :
    start < next := by
  have form := entry.form
  simp only [fields] at form
  split at form <;> omega

theorem Chain.bounds {s : Bytes} {leaf : Bool} {stop start : Nat} {offsets : List Nat}
    (chain : Chain s leaf stop start offsets) :
    start ≤ stop ∧ (∀ o ∈ offsets, start ≤ o ∧ o < stop) ∧ offsets.Pairwise (· < ·) := by
  induction offsets generalizing start with
  | nil => cases chain; simp
  | cons o rest ih =>
    obtain ⟨rfl, next, entry, chain⟩ := chain
    obtain ⟨low, all, pairs⟩ := ih chain
    have step := entry.advances
    refine ⟨by omega, ?_, ?_⟩
    · intro o' h
      rcases List.mem_cons.mp h with rfl | h
      · omega
      · have := all o' h; omega
    · exact List.pairwise_cons.mpr ⟨fun o' h => by have := all o' h; omega, pairs⟩

/-- An accepted page is a header for this tree and level followed by exactly
the entries that the offsets name. Their keys increase strictly, and their
totals are those of the reference. -/
theorem accepted (s tree : Bytes) (level count bytes : Nat) (offsets : List Nat)
    (size : tree.length = 16) (ok : makoto s tree level count bytes = .ok offsets) :
    s.length ≤ 32768 ∧ slice s 0 4 = [75, 79, 80, 49] ∧ slice s 4 16 = tree ∧
      byte s 20 = level ∧ level < 16 ∧
      offsets.length = half s 21 ∧ 1 ≤ offsets.length ∧ offsets.length ≤ 128 ∧
      Chain s (level == 0) s.length 23 offsets ∧
      (offsets.map (keyAt s)).Pairwise (· < ·) ∧
      count = (offsets.map fun o => (adds s (level == 0) o).1).sum ∧
      bytes = (offsets.map fun o => (adds s (level == 0) o).2).sum := by
  rw [← decoders_agree s tree level count bytes size] at ok
  cases read : rust s tree level count bytes with
  | error e => rw [read] at ok; cases ok
  | ok found =>
    rw [read] at ok
    cases ok
    simp only [rust, bind] at read
    split at read
    case isFalse => cases read
    rename_i fits
    obtain ⟨⟨magic, cursor⟩, part, read⟩ := bind_ok read
    simp only [take] at part
    split at part <;> cases part
    split at read
    case isFalse => cases read
    rename_i hm
    obtain ⟨⟨id, cursor⟩, part, read⟩ := bind_ok read
    simp only [take] at part
    split at part <;> cases part
    split at read
    case isFalse => cases read
    rename_i ht
    obtain ⟨⟨found, cursor⟩, part, read⟩ := bind_ok read
    simp only [take] at part
    split at part <;> cases part
    rename_i h21
    rw [number_byte _ _ h21] at read
    split at read
    case isFalse => cases read
    rename_i hl
    obtain ⟨⟨n, cursor⟩, part, read⟩ := bind_ok read
    simp only [take] at part
    split at part <;> cases part
    rename_i h23
    rw [number_half _ _ h23] at read
    split at read
    case isFalse => cases read
    rename_i hn
    obtain ⟨⟨found, stop, rows, total⟩, all, read⟩ := bind_ok read
    split at read
    case isFalse => cases read
    split at read
    case isFalse => cases read
    rename_i whole totals
    cases read
    obtain ⟨length, chain, keys, hr, hs⟩ := walk_ok all
    simp only [Nat.zero_add, Nat.reduceAdd] at *
    obtain ⟨rfl, below⟩ := hl
    subst whole
    exact ⟨fits, hm, ht, rfl, below, length, by omega, by omega, chain,
      by simpa using keys, by omega, by omega⟩

/-- The offsets start after the header, increase strictly and stay in the page. -/
theorem accepted_offsets (s tree : Bytes) (level count bytes : Nat) (offsets : List Nat)
    (size : tree.length = 16) (ok : makoto s tree level count bytes = .ok offsets) :
    offsets.head? = some 23 ∧ offsets.Pairwise (· < ·) ∧ ∀ o ∈ offsets, 23 ≤ o ∧ o < s.length := by
  obtain ⟨-, -, -, -, -, -, some, -, chain, -⟩ := accepted s tree level count bytes offsets size ok
  obtain ⟨-, all, pairs⟩ := chain.bounds
  refine ⟨?_, pairs, all⟩
  cases offsets with
  | nil => simp at some
  | cons o rest => rw [chain.1]; rfl

end Kasumi.PageDecode
