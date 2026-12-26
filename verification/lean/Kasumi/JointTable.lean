import Kasumi.JointSum

/-! The changes of a joint count table. The structures `Load` to `Shift` are the
contracts of the package. `Counts` is the table that Rust keeps, with counts
instead of words. A port that holds a Rust table holds it after each change. -/

namespace Kasumi.Joint

/-- The words of a table, the totals of the classes and the ranks. -/
structure Table where
  len : Nat
  word : Nat → Nat
  total : Nat → Nat
  rank : Nat → Nat

def has (len row : Nat) : Prop := row < 64 ∧ 9 * row + 9 ≤ len

/-- `table@ == old(table)@`. -/
def Table.words (u t : Table) : Prop := u.len = t.len ∧ ∀ k, k < t.len → u.word k = t.word k

def Table.totals (u t : Table) : Prop := ∀ k, k < 8 → u.total k = t.total k

def Table.ranks (u t : Table) : Prop := ∀ k, k < 8 → u.rank k = t.rank k

/-! Contracts of the package. A result is a number, and a condition is true for 1. -/

structure Load (count : Nat → Nat) (size : Nat) (t u : Table) (result : Prop) : Prop where
  len : u.len = t.len
  done : result ↔ size % 8 = 0 ∧ size ≤ 512 ∧ t.len = 9 * (size / 8)
  cell : result → ∀ k, k < size → u.word (k + k / 8) = count k
  row : result → ∀ r, r < size / 8 → u.word (9 * r + 8) = words count (8 * r) 8

structure Open (t u : Table) (row : Nat) (result : Prop) : Prop where
  len : u.len = t.len
  done : result ↔ has t.len row ∧ t.len ≤ 576
  before : result → ∀ k, k < 9 * row → u.word k = t.word k
  empty : result → ∀ k, k < 9 → u.word (9 * row + k) = 0
  after : result → ∀ k, 9 * row + 9 ≤ k → k < t.len → u.word k = t.word (k - 9)

structure Close (t u : Table) (row : Nat) (result : Prop) : Prop where
  len : u.len = t.len
  done : result ↔ has t.len row
  before : result → ∀ k, k < 9 * row → u.word k = t.word k
  after : result → ∀ k, 9 * row ≤ k → k < t.len - 9 → u.word k = t.word (k + 9)

def addable (t : Table) (row class_ rank : Nat) : Prop :=
  has t.len row ∧ class_ < 8 ∧ (t.total class_ ≠ 0 ∨ rank < 8 ∧ t.rank 7 = 8)

structure Add (t u : Table) (row class_ rank result : Nat) : Prop where
  len : u.len = t.len
  refused : ¬ addable t row class_ rank → result = 0 ∧ u.words t ∧ u.totals t ∧ u.ranks t
  done : addable t row class_ rank → result = if t.total class_ = 0 then 3 else 1
  cell : result ≠ 0 → u.word (9 * row + class_) = plus (t.word (9 * row + class_)) 1
  whole : result ≠ 0 → u.word (9 * row + 8) = plus (t.word (9 * row + 8)) 1
  others : result ≠ 0 → ∀ k, k < t.len → k ≠ 9 * row + class_ → k ≠ 9 * row + 8 → u.word k = t.word k
  total : result ≠ 0 → u.total class_ = plus (t.total class_) 1
  totals : result ≠ 0 → ∀ k, k < 8 → k ≠ class_ → u.total k = t.total k
  same : result = 1 → u.ranks t
  before : result = 3 → ∀ k, k < rank → u.rank k = t.rank k
  at_ : result = 3 → u.rank rank = class_
  after : result = 3 → ∀ k, rank < k → k < 8 → u.rank k = t.rank (k - 1)

/-- `seated` of the package. -/
def seated (rank : Nat → Nat) (class_ : Nat) : Nat → Nat
  | 0 => 0
  | n + 1 =>
    if seated rank class_ n < n then seated rank class_ n
    else if n + 1 ≤ 8 ∧ rank n = class_ then n else n + 1

def removable (t : Table) (row class_ : Nat) : Prop :=
  has t.len row ∧ class_ < 8 ∧ t.word (9 * row + class_) ≠ 0 ∧ t.word (9 * row + 8) ≠ 0 ∧
    t.total class_ ≠ 0

structure Remove (t u : Table) (row class_ result : Nat) : Prop where
  len : u.len = t.len
  refused : ¬ removable t row class_ → result = 0 ∧ u.words t ∧ u.totals t ∧ u.ranks t
  done : removable t row class_ →
    result = 1 + (if t.total class_ = 1 then 2 else 0) + (if t.word (9 * row + 8) = 1 then 4 else 0)
  cell : result ≠ 0 → u.word (9 * row + class_) = t.word (9 * row + class_) - 1
  whole : result ≠ 0 → u.word (9 * row + 8) = t.word (9 * row + 8) - 1
  others : result ≠ 0 → ∀ k, k < t.len → k ≠ 9 * row + class_ → k ≠ 9 * row + 8 → u.word k = t.word k
  total : result ≠ 0 → u.total class_ = t.total class_ - 1
  totals : result ≠ 0 → ∀ k, k < 8 → k ≠ class_ → u.total k = t.total k
  same : result % 4 ≠ 3 → u.ranks t
  before : result % 4 = 3 → ∀ k, k < seated t.rank class_ 8 → u.rank k = t.rank k
  after : result % 4 = 3 → ∀ k, k < 7 → seated t.rank class_ 8 ≤ k → u.rank k = t.rank (k + 1)
  last : result % 4 = 3 → seated t.rank class_ 8 < 8 → u.rank 7 = 8

def movable (t : Table) (row source target : Nat) : Prop :=
  has t.len row ∧ source < 8 ∧ target < 8 ∧ t.word (9 * row + source) ≠ 0 ∧ 2 ≤ t.total source ∧
    t.total target ≠ 0

structure Shift (t u : Table) (row source target : Nat) (result : Prop) : Prop where
  len : u.len = t.len
  ranks : u.ranks t
  done : result ↔ movable t row source target
  kept : ¬ result ∨ source = target → u.words t ∧ u.totals t
  cell : result → source ≠ target → u.word (9 * row + source) = t.word (9 * row + source) - 1
  other : result → source ≠ target → u.word (9 * row + target) = plus (t.word (9 * row + target)) 1
  others : result → ∀ k, k < t.len → k ≠ 9 * row + source → k ≠ 9 * row + target → u.word k = t.word k
  total : result → source ≠ target → u.total source = t.total source - 1
  gained : result → source ≠ target → u.total target = plus (t.total target) 1
  totals : result → ∀ k, k < 8 → k ≠ source → k ≠ target → u.total k = t.total k

/-! The table in Rust: `JointCounts` with its rows and the totals of the columns. -/

structure Counts where
  rows : Nat
  cell : Nat → Nat → Nat
  total : Nat → Nat

/-- One count more at a row and a class. -/
def Counts.insert (s : Counts) (row class_ : Nat) : Counts where
  rows := s.rows
  cell := fun r c => if r = row ∧ c = class_ then s.cell r c + 1 else s.cell r c
  total := fun c => if c = class_ then s.total c + 1 else s.total c

/-- One count less at a row and a class. -/
def Counts.remove (s : Counts) (row class_ : Nat) : Counts where
  rows := s.rows
  cell := fun r c => if r = row ∧ c = class_ then s.cell r c - 1 else s.cell r c
  total := fun c => if c = class_ then s.total c - 1 else s.total c

/-- `rows.insert(row, [0; 8])`. -/
def Counts.open (s : Counts) (row : Nat) : Counts where
  rows := s.rows + 1
  cell := fun r c => if r < row then s.cell r c else if r = row then 0 else s.cell (r - 1) c
  total := s.total

/-- `rows.remove(row)`. -/
def Counts.close (s : Counts) (row : Nat) : Counts where
  rows := s.rows - 1
  cell := fun r c => if r < row then s.cell r c else s.cell (r + 1) c
  total := s.total

/-- The documents of a table. -/
def Counts.documents (s : Counts) : Nat := sum s.total 8

/-- The totals count the rows, and all documents have numbers below 2^64. -/
structure Counts.Valid (s : Counts) : Prop where
  total : ∀ c, c < 8 → s.total c = sum (fun r => s.cell r c) s.rows
  few : s.documents < 18446744073709551616

/-- The words of the port are those of a Rust table, with the total of each row. -/
structure Holds (t : Table) (s : Counts) : Prop where
  len : t.len = 9 * s.rows
  few : s.rows ≤ 64
  cell : ∀ r c, r < s.rows → c < 8 → t.word (9 * r + c) = s.cell r c
  row : ∀ r, r < s.rows → t.word (9 * r + 8) = sum (s.cell r) 8
  total : ∀ c, c < 8 → t.total c = s.total c

/-- The total of a row is the sum of its cells. -/
theorem Holds.row_total {t : Table} {s : Counts} (h : Holds t s) {r : Nat} (hr : r < s.rows) :
    t.word (9 * r + 8) = sum (fun c => t.word (9 * r + c)) 8 := by
  rw [h.row r hr]
  exact sum_congr fun c hc => (h.cell r c hr hc).symm

/-- The total of a class is the sum of its cells. -/
theorem Holds.class_total {t : Table} {s : Counts} (h : Holds t s) (v : s.Valid) {c : Nat} (hc : c < 8) :
    t.total c = sum (fun r => t.word (9 * r + c)) s.rows := by
  rw [h.total c hc, v.total c hc]
  exact sum_congr fun r hr => (h.cell r c hr hc).symm

theorem Counts.Valid.rows {s : Counts} (v : s.Valid) : sum (fun r => sum (s.cell r) 8) s.rows = s.documents := by
  rw [sum_swap]
  exact sum_congr fun c hc => (v.total c hc).symm

theorem Counts.Valid.row_le {s : Counts} (v : s.Valid) {r : Nat} (hr : r < s.rows) :
    sum (s.cell r) 8 ≤ s.documents := by
  rw [← v.rows]
  exact le_sum (fun r => sum (s.cell r) 8) hr

theorem Counts.Valid.cell_le {s : Counts} (v : s.Valid) {r c : Nat} (hr : r < s.rows) (hc : c < 8) :
    s.cell r c ≤ s.total c := by
  rw [v.total c hc]
  exact le_sum (fun r => s.cell r c) hr

theorem Counts.total_le (s : Counts) {c : Nat} (hc : c < 8) : s.total c ≤ s.documents := le_sum s.total hc

theorem Counts.insert_documents (s : Counts) {row class_ : Nat} (hc : class_ < 8) :
    (s.insert row class_).documents = s.documents + 1 := by
  have := sum_one (f := s.total) (g := (s.insert row class_).total) hc (by
    intro k _ hk; simp [Counts.insert, hk])
  simp only [Counts.insert, if_true] at this
  simp only [Counts.documents, Counts.insert]; omega

theorem Counts.remove_documents (s : Counts) {row class_ : Nat} (hc : class_ < 8) (h : s.total class_ ≠ 0) :
    (s.remove row class_).documents + 1 = s.documents := by
  have := sum_one (f := s.total) (g := (s.remove row class_).total) hc (by
    intro k _ hk; simp [Counts.remove, hk])
  simp only [Counts.remove, if_true] at this
  simp only [Counts.documents, Counts.remove]; omega

theorem Counts.Valid.insert {s : Counts} (v : s.Valid) {row class_ : Nat} (hr : row < s.rows) (hc : class_ < 8)
    (room : s.documents + 1 < 18446744073709551616) : (s.insert row class_).Valid where
  few := by rw [s.insert_documents hc]; exact room
  total := by
    intro c h
    by_cases e : c = class_
    · subst e
      have := sum_one (f := fun r => s.cell r c) (g := fun r => (s.insert row c).cell r c) hr (by
        intro k _ hk; simp [Counts.insert, hk])
      simp only [Counts.insert, and_self, if_true, and_true] at this ⊢
      rw [v.total c h]; omega
    · simp only [Counts.insert, e, and_false, if_false]
      exact v.total c h

theorem Counts.Valid.remove {s : Counts} (v : s.Valid) {row class_ : Nat} (hr : row < s.rows) (hc : class_ < 8)
    (h : s.cell row class_ ≠ 0) : (s.remove row class_).Valid where
  few := by
    have := s.remove_documents (row := row) hc (by have := v.cell_le hr hc; omega)
    have := v.few
    omega
  total := by
    intro c hc
    by_cases e : c = class_
    · subst e
      have := sum_one (f := fun r => s.cell r c) (g := fun r => (s.remove row c).cell r c) hr (by
        intro k _ hk; simp [Counts.remove, hk])
      simp only [Counts.remove, and_self, if_true, and_true] at this ⊢
      rw [v.total c hc]; omega
    · simp only [Counts.remove, e, and_false, if_false]
      exact v.total c hc

theorem Counts.Valid.open {s : Counts} (v : s.Valid) {row : Nat} (hr : row ≤ s.rows) : (s.open row).Valid where
  few := v.few
  total := by
    intro c hc
    have := sum_insert (f := fun r => s.cell r c) (g := fun r => (s.open row).cell r c) hr
      (by intro k hk; simp [Counts.open, hk])
      (by intro k hk _; simp [Counts.open, Nat.lt_asymm hk, Nat.ne_of_gt hk])
    simp only [Counts.open, Nat.lt_irrefl, if_false, if_true, Nat.add_zero] at this ⊢
    rw [v.total c hc, this]

theorem Counts.Valid.close {s : Counts} (v : s.Valid) {row : Nat} (hr : row < s.rows)
    (empty : ∀ c, c < 8 → s.cell row c = 0) : (s.close row).Valid where
  few := v.few
  total := by
    intro c hc
    obtain ⟨n, hn⟩ : ∃ n, s.rows = n + 1 := ⟨s.rows - 1, by omega⟩
    have := sum_insert (f := fun r => (s.close row).cell r c) (g := fun r => s.cell r c) (n := n) (r := row)
      (by omega) (by intro k hk; simp [Counts.close, hk]) (by
        intro k hk _
        have : ¬ k - 1 < row := by omega
        have e : k - 1 + 1 = k := by omega
        simp only [Counts.close, this, if_false, e])
    show s.total c = sum _ (s.rows - 1)
    have none : (fun r => s.cell r c) row = 0 := empty c hc
    rw [v.total c hc, hn, this, none]
    rfl

/-! The changes. -/

/-- A new table: the kernel copies the counts of the join and adds the rows. -/
theorem load_holds {s : Counts} {t u : Table} (v : s.Valid) (few : s.rows ≤ 64) (len : t.len = 9 * s.rows)
    {result : Prop} (h : Load (fun k => s.cell (k / 8) (k % 8)) (8 * s.rows) t u result)
    (totals : ∀ c, c < 8 → u.total c = s.total c) : result ∧ Holds u s := by
  have size : 8 * s.rows / 8 = s.rows := by omega
  have done : result := h.done.mpr ⟨by omega, by omega, by rw [size]; exact len⟩
  refine ⟨done, ⟨by rw [h.len, len], few, ?_, ?_, totals⟩⟩
  · intro r c hr hc
    have := h.cell done (8 * r + c) (by omega)
    have a : (8 * r + c) / 8 = r := by omega
    have b : (8 * r + c) % 8 = c := by omega
    simp only [a, b] at this
    rw [← this]; congr 1; omega
  · intro r hr
    rw [h.row done r (by omega)]
    have same : ∀ k, k < 8 → (fun k => s.cell (k / 8) (k % 8)) (8 * r + k) = s.cell r k := by
      intro k hk
      have a : (8 * r + k) / 8 = r := by omega
      have b : (8 * r + k) % 8 = k := by omega
      simp only [a, b]
    have e := sum_congr same
    rw [words_sum (by rw [e]; exact Nat.lt_of_le_of_lt (v.row_le hr) v.few), e]

theorem has_row {t : Table} {s : Counts} (h : Holds t s) {row : Nat} (hr : row < s.rows) : has t.len row := by
  have := h.len
  have := h.few
  constructor <;> omega

/-- One more document. The result names a class that had none, as Rust's test of
the total before the change does. -/
theorem add_holds {s : Counts} {t u : Table} (h : Holds t s) (v : s.Valid)
    (room : s.documents + 1 < 18446744073709551616) {row class_ rank result : Nat} (hr : row < s.rows)
    (hc : class_ < 8) (free : s.total class_ = 0 → rank < 8 ∧ t.rank 7 = 8)
    (a : Add t u row class_ rank result) :
    Holds u (s.insert row class_) ∧ result = if s.total class_ = 0 then 3 else 1 := by
  have can : addable t row class_ rank := by
    refine ⟨has_row h hr, hc, ?_⟩
    rw [h.total class_ hc]
    by_cases z : s.total class_ = 0
    · exact .inr (free z)
    · exact .inl z
  have res := a.done can
  rw [h.total class_ hc] at res
  have ne : result ≠ 0 := by rw [res]; split <;> decide
  have len := h.len
  have row_le := v.row_le hr
  have cell_le := v.cell_le hr hc
  have total_le := s.total_le hc
  refine ⟨⟨by rw [a.len]; exact len, h.few, ?_, ?_, ?_⟩, res⟩
  · intro r c hr' hc'
    have hr' : r < s.rows := hr'
    by_cases e : r = row ∧ c = class_
    · obtain ⟨rfl, rfl⟩ := e
      rw [a.cell ne, h.cell r c hr hc, plus_eq (by omega)]
      simp [Counts.insert]
    · rw [a.others ne _ (by omega) (by omega) (by omega), h.cell r c hr' hc']
      simp only [Counts.insert, e, if_false]
  · intro r hr'
    have hr' : r < s.rows := hr'
    by_cases e : r = row
    · subst e
      rw [a.whole ne, h.row r hr, plus_eq (by omega)]
      have := sum_one (f := s.cell r) (g := (s.insert r class_).cell r) hc (by
        intro k _ hk; simp [Counts.insert, hk])
      simp only [Counts.insert, and_self, if_true] at this ⊢
      omega
    · rw [a.others ne _ (by omega) (by omega) (by omega), h.row r hr']
      exact sum_congr fun c _ => by simp [Counts.insert, e]
  · intro c hc'
    by_cases e : c = class_
    · subst e
      rw [a.total ne, h.total c hc, plus_eq (by omega)]
      simp [Counts.insert]
    · rw [a.totals ne c hc' e, h.total c hc']
      simp [Counts.insert, e]

/-- One document less. Without such a document the kernel does nothing, where
Rust stops at `checked_sub`. The result names a class and a row that have no
document left. -/
theorem remove_holds {s : Counts} {t u : Table} (h : Holds t s) (v : s.Valid) {row class_ result : Nat}
    (hr : row < s.rows) (hc : class_ < 8) (a : Remove t u row class_ result) :
    if s.cell row class_ = 0 then result = 0 ∧ Holds u s
    else Holds u (s.remove row class_) ∧ result % 2 = 1 ∧
      (result / 2 % 2 = 1 ↔ (s.remove row class_).total class_ = 0) ∧
      (result / 4 = 1 ↔ ∀ c, c < 8 → (s.remove row class_).cell row c = 0) := by
  have len := h.len
  have cell := h.cell row class_ hr hc
  have cell_le := v.cell_le hr hc
  have row_le := le_sum (s.cell row) hc
  split
  · rename_i z
    have := a.refused fun can => can.2.2.1 (by rw [cell]; exact z)
    obtain ⟨res, same, totals, _⟩ := this
    refine ⟨res, ⟨by rw [a.len]; exact len, h.few, ?_, ?_, ?_⟩⟩
    · intro r c hr hc; rw [same.2 _ (by omega)]; exact h.cell r c hr hc
    · intro r hr; rw [same.2 _ (by omega)]; exact h.row r hr
    · intro c hc; rw [totals c hc]; exact h.total c hc
  · rename_i z
    have can : removable t row class_ := by
      refine ⟨has_row h hr, hc, ?_, ?_, ?_⟩
      · rw [cell]; exact z
      · rw [h.row row hr]; omega
      · rw [h.total class_ hc]; omega
    have res := a.done can
    rw [h.total class_ hc, h.row row hr] at res
    have ne : result ≠ 0 := by rw [res]; omega
    have after := sum_one (f := s.cell row) (g := (s.remove row class_).cell row) hc (by
      intro k _ hk; simp [Counts.remove, hk])
    have at_row : (s.remove row class_).cell row class_ = s.cell row class_ - 1 := by simp [Counts.remove]
    have at_class : (s.remove row class_).total class_ = s.total class_ - 1 := by simp [Counts.remove]
    rw [at_row] at after
    refine ⟨⟨by rw [a.len]; exact len, h.few, ?_, ?_, ?_⟩, ?_, ?_, ?_⟩
    · intro r c hr' hc'
      have hr' : r < s.rows := hr'
      by_cases e : r = row ∧ c = class_
      · obtain ⟨rfl, rfl⟩ := e
        rw [a.cell ne, cell, at_row]
      · rw [a.others ne _ (by omega) (by omega) (by omega), h.cell r c hr' hc']
        simp only [Counts.remove, e, if_false]
    · intro r hr'
      have hr' : r < s.rows := hr'
      by_cases e : r = row
      · subst e
        rw [a.whole ne, h.row r hr]; omega
      · rw [a.others ne _ (by omega) (by omega) (by omega), h.row r hr']
        exact sum_congr fun c _ => by simp [Counts.remove, e]
    · intro c hc'
      by_cases e : c = class_
      · subst e
        rw [a.total ne, h.total c hc, at_class]
      · rw [a.totals ne c hc' e, h.total c hc']
        simp [Counts.remove, e]
    · rw [res]; split <;> split <;> rfl
    · rw [at_class, res]; split <;> split <;> omega
    · have zero : (∀ c, c < 8 → (s.remove row class_).cell row c = 0) ↔ sum (s.cell row) 8 = 1 := by
        constructor
        · intro all
          have := sum_zero all
          omega
        · intro one c hc'
          have := le_sum ((s.remove row class_).cell row) hc'
          omega
      rw [zero, res]; split <;> split <;> omega

/-- A document changes its class. Rust takes one from the first cell and adds one
to the second. The kernel leaves a change of the classes in use to `Remove` and
`Add`. -/
theorem shift_holds {s : Counts} {t u : Table} (h : Holds t s) (v : s.Valid) {row source target : Nat}
    {result : Prop} (hr : row < s.rows) (hs : source < 8) (ht : target < 8)
    (a : Shift t u row source target result) :
    (result ↔ s.cell row source ≠ 0 ∧ 2 ≤ s.total source ∧ s.total target ≠ 0) ∧
      (¬ result → Holds u s) ∧ (result → Holds u ((s.remove row source).insert row target)) := by
  have len := h.len
  have done : result ↔ s.cell row source ≠ 0 ∧ 2 ≤ s.total source ∧ s.total target ≠ 0 := by
    rw [a.done]
    simp only [movable, h.cell row source hr hs, h.total source hs, h.total target ht]
    exact ⟨fun m => m.2.2.2, fun m => ⟨has_row h hr, hs, ht, m⟩⟩
  have same (k : ¬ result ∨ source = target) : Holds u s := by
    obtain ⟨words, totals⟩ := a.kept k
    refine ⟨by rw [a.len]; exact len, h.few, ?_, ?_, ?_⟩
    · intro r c hr hc; rw [words.2 _ (by omega)]; exact h.cell r c hr hc
    · intro r hr; rw [words.2 _ (by omega)]; exact h.row r hr
    · intro c hc; rw [totals c hc]; exact h.total c hc
  refine ⟨done, fun no => same (.inl no), fun yes => ?_⟩
  have ne := (done.mp yes).1
  have two := (done.mp yes).2.1
  by_cases e : source = target
  · -- The count goes and comes back.
    subst e
    have back := same (.inr rfl)
    refine ⟨back.len, back.few, ?_, ?_, ?_⟩
    · intro r c hr hc
      rw [back.cell r c hr hc]
      by_cases k : r = row ∧ c = source
      · obtain ⟨rfl, rfl⟩ := k
        simp [Counts.insert, Counts.remove]; omega
      · simp only [Counts.insert, Counts.remove, k, if_false]
    · intro r hr
      rw [back.row r hr]
      refine sum_congr fun c _ => ?_
      by_cases k : r = row ∧ c = source
      · obtain ⟨rfl, rfl⟩ := k
        simp [Counts.insert, Counts.remove]; omega
      · simp only [Counts.insert, Counts.remove, k, if_false]
    · intro c hc
      rw [back.total c hc]
      by_cases k : c = source
      · subst k
        simp [Counts.insert, Counts.remove]; omega
      · simp only [Counts.insert, Counts.remove, k, if_false]
  · have small := v.few
    have cell_le := v.cell_le hr ht
    have total_le := s.total_le ht
    refine ⟨by rw [a.len]; exact len, h.few, ?_, ?_, ?_⟩
    · intro r c hr' hc
      have hr' : r < s.rows := hr'
      by_cases k : r = row ∧ c = source
      · obtain ⟨rfl, rfl⟩ := k
        rw [a.cell yes e, h.cell r c hr hc]
        simp [Counts.insert, Counts.remove, e]
      · by_cases m : r = row ∧ c = target
        · obtain ⟨rfl, rfl⟩ := m
          have : s.total source + s.total c ≤ s.documents := by
            have := sum_one (f := s.total) (g := fun i => if i = c then 0 else s.total i) hc (by
              intro k _ hk; simp [hk])
            have two := le_sum (fun i => if i = c then 0 else s.total i) hs
            simp only [e, if_false, if_true] at this two
            simp only [Counts.documents]; omega
          rw [a.other yes e, h.cell r c hr hc, plus_eq (by omega)]
          simp [Counts.insert, Counts.remove, Ne.symm e]
        · rw [a.others yes _ (by omega) (by omega) (by omega), h.cell r c hr' hc]
          simp only [Counts.insert, Counts.remove, k, m, if_false]
    · intro r hr'
      have hr' : r < s.rows := hr'
      rw [a.others yes _ (by omega) (by omega) (by omega), h.row r hr']
      by_cases k : r = row
      · subst k
        have one := sum_one (f := s.cell r) (g := (s.remove r source).cell r) hs (by
          intro k _ hk; simp [Counts.remove, hk])
        have two := sum_one (f := (s.remove r source).cell r)
          (g := ((s.remove r source).insert r target).cell r) ht (by
            intro k _ hk; simp [Counts.insert, hk])
        have x : (s.remove r source).cell r source = s.cell r source - 1 := by simp [Counts.remove]
        have y : ((s.remove r source).insert r target).cell r target = (s.remove r source).cell r target + 1 := by
          simp [Counts.insert]
        omega
      · exact sum_congr fun c _ => by simp [Counts.insert, Counts.remove, k]
    · intro c hc
      by_cases k : c = source
      · subst k
        rw [a.total yes e, h.total c hc]
        simp [Counts.insert, Counts.remove, e]
      · by_cases m : c = target
        · subst m
          have := s.total_le hs
          have both : s.total source + s.total c ≤ s.documents := by
            have := sum_one (f := s.total) (g := fun i => if i = c then 0 else s.total i) hc (by
              intro k _ hk; simp [hk])
            have two := le_sum (fun i => if i = c then 0 else s.total i) hs
            simp only [e, if_false, if_true] at this two
            simp only [Counts.documents]; omega
          rw [a.gained yes e, h.total c hc, plus_eq (by omega)]
          simp [Counts.insert, Counts.remove, k]
        · rw [a.totals yes c hc k m, h.total c hc]
          simp [Counts.insert, Counts.remove, k, m]

/-- `rows.push([0; 9])`. -/
def Table.push (t : Table) : Table :=
  { t with len := t.len + 9, word := fun k => if k < t.len then t.word k else 0 }

/-- `rows.pop()`. -/
def Table.pop (t : Table) : Table := { t with len := t.len - 9 }

/-- A row with a new key. The host adds an empty row at the end first. -/
theorem open_holds {s : Counts} {t u : Table} (h : Holds t s) {row : Nat} {result : Prop} (hr : row ≤ s.rows)
    (few : s.rows < 64) (totals : u.totals t) (a : Open t.push u row result) :
    result ∧ Holds u (s.open row) := by
  have len := h.len
  have pushed : t.push.len = 9 * s.rows + 9 := by show t.len + 9 = _; rw [len]
  have done : result := a.done.mpr ⟨⟨by omega, by omega⟩, by omega⟩
  have old : ∀ k, k < 9 * s.rows → t.push.word k = t.word k := by
    intro k hk
    show (if k < t.len then _ else _) = _
    rw [if_pos (by omega)]
  -- A place of a row, before the new one, in it and behind it.
  have place : ∀ r c, r < s.rows + 1 → c < 9 →
      u.word (9 * r + c) = if r < row then t.word (9 * r + c) else if r = row then 0 else t.word (9 * (r - 1) + c) := by
    intro r c hr' hc
    split
    · rw [a.before done _ (by omega), old _ (by omega)]
    · split
      · subst r; exact a.empty done c hc
      · rw [a.after done _ (by omega) (by omega)]
        have : 9 * r + c - 9 = 9 * (r - 1) + c := by omega
        rw [this, old _ (by omega)]
  refine ⟨done, ⟨by rw [a.len, pushed]; show _ = 9 * (s.rows + 1); omega, few, ?_, ?_, ?_⟩⟩
  · intro r c hr' hc
    have hr' : r < s.rows + 1 := hr'
    rw [place r c hr' (by omega)]
    simp only [Counts.open]
    split
    · exact h.cell r c (by omega) hc
    · split
      · rfl
      · exact h.cell (r - 1) c (by omega) hc
  · intro r hr'
    have hr' : r < s.rows + 1 := hr'
    rw [place r 8 hr' (by omega)]
    simp only [Counts.open]
    split
    · exact h.row r (by omega)
    · split
      · exact (sum_zero fun _ _ => rfl).symm
      · exact h.row (r - 1) (by omega)
  · intro c hc; rw [totals c hc]; exact h.total c hc

/-- A row that has lost its last document. The host drops the last row then. -/
theorem close_holds {s : Counts} {t u : Table} (h : Holds t s) {row : Nat} {result : Prop} (hr : row < s.rows)
    (totals : u.totals t) (a : Close t u row result) : result ∧ Holds u.pop (s.close row) := by
  have len := h.len
  have done : result := a.done.mpr (has_row h hr)
  have place : ∀ r c, r < s.rows - 1 → c < 9 →
      u.word (9 * r + c) = if r < row then t.word (9 * r + c) else t.word (9 * (r + 1) + c) := by
    intro r c hr' hc
    split
    · exact a.before done _ (by omega)
    · rw [a.after done _ (by omega) (by omega)]
      congr 1; omega
  refine ⟨done, ⟨by show u.len - 9 = 9 * (s.rows - 1); rw [a.len]; omega, by
    have := h.few; show s.rows - 1 ≤ 64; omega, ?_, ?_, ?_⟩⟩
  · intro r c hr' hc
    have hr' : r < s.rows - 1 := hr'
    show u.word _ = _
    rw [place r c hr' (by omega)]
    simp only [Counts.close]
    split
    · exact h.cell r c (by omega) hc
    · exact h.cell (r + 1) c (by omega) hc
  · intro r hr'
    have hr' : r < s.rows - 1 := hr'
    show u.word _ = _
    rw [place r 8 hr' (by omega)]
    simp only [Counts.close]
    split
    · exact h.row r (by omega)
    · exact h.row (r + 1) (by omega)
  · intro c hc; show u.total c = _; rw [totals c hc]; exact h.total c hc

/-! Decisions without the table. -/

/-- `rebuild` decides as `should_build` does. -/
theorem rebuild_rust {before after changes : Nat} {result : Prop}
    (h : result ↔ 128 ≤ after ∧ (before < 128 ∨ after ≤ 4 * changes)) :
    result ↔ 128 ≤ after ∧ (before < 128 ∨ (after + 3) / 4 ≤ changes) := by
  rw [h]; constructor <;> rintro ⟨a, b⟩ <;> exact ⟨a, by omega⟩

/-- `place` finds the first class without documents, as `position` does. -/
theorem place_first {total : Nat → Nat} {known result : Nat} (bound : result ≤ 8)
    (known_ : known < 8 → result = known) (free : 8 ≤ known → result < 8 → total result = 0)
    (first : 8 ≤ known → ∀ k, k < result → total k ≠ 0) :
    if known < 8 then result = known
    else (result < 8 ∧ total result = 0 ∧ ∀ k, k < result → total k ≠ 0) ∨
      (result = 8 ∧ ∀ k, k < 8 → total k ≠ 0) := by
  split
  · exact known_ (by assumption)
  · have full : 8 ≤ known := by omega
    by_cases e : result < 8
    · exact .inl ⟨e, free full e, first full⟩
    · have : result = 8 := by omega
      exact .inr ⟨this, fun k hk => first full k (by omega)⟩

end Kasumi.Joint
