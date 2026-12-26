import Kasumi.PredicateNumber

/-! One test: the Rust code compares scalars, and the program words and texts. -/

namespace Kasumi.Predicate.Test
open Number

/-- Rust `Scalar`, for the values that a program compares. A number is `n` over
`10 ^ scale`, and a text its bytes. -/
inductive Scalar where
  | null
  | boolean (value : Bool)
  | number (n scale : Nat) (negative : Bool)
  | text (bytes : List Nat)

namespace Scalar

/-- A number has a word. -/
def Fits : Scalar → Prop
  | number n scale _ => n < 100000000000000000 ∧ scale ≤ 16
  | _ => True

/-- The discriminant, which orders first. -/
def rank : Scalar → Nat
  | null => 0
  | boolean _ => 1
  | number .. => 2
  | text _ => 3

/-- The derived order: types first, then values. Numbers compare as numbers. -/
def less : Scalar → Scalar → Prop
  | boolean a, boolean b => a.toNat < b.toNat
  | number n s g, number n' s' g' => value n s g < value n' s' g'
  | text a, text b => a < b
  | a, b => a.rank < b.rank

def same : Scalar → Scalar → Prop
  | null, null => True
  | boolean a, boolean b => a = b
  | number n s g, number n' s' g' => value n s g = value n' s' g'
  | text a, text b => a = b
  | _, _ => False

/-- Rust `key`. Texts have no word, which 3 stands for. -/
def word : Scalar → Nat
  | null => 0
  | boolean b => 1 + b.toNat
  | number n s g => pack n s g
  | text _ => 3

def isText : Scalar → Bool
  | text _ => true
  | _ => false

/-- Where the words of the types lie. -/
theorem word_range {a : Scalar} (h : a.Fits) :
    (a.rank = 0 ∧ a.word = 0) ∨ (a.rank = 1 ∧ 1 ≤ a.word ∧ a.word ≤ 2) ∨
      (a.rank = 2 ∧ 4 ≤ a.word ∧ a.word < 18446744073709551615) ∨
      (a.rank = 3 ∧ a.word = 3) := by
  cases a with
  | null => simp [rank, word]
  | boolean b => cases b <;> simp [rank, word]
  | number n s g => simpa [rank, word] using pack_range (s := s) (g := g) h.1
  | text => simp [rank, word]

theorem text_rank {a : Scalar} : a.isText = false ↔ a.rank ≠ 3 := by
  cases a <;> simp [isText, rank]

theorem same_rank {a b : Scalar} (h : a.same b) : a.rank = b.rank := by
  cases a <;> cases b <;> simp_all [same, rank]

theorem less_rank {a b : Scalar} (h : a.rank ≠ b.rank) : a.less b ↔ a.rank < b.rank := by
  cases a <;> cases b <;> simp_all [less, rank]

theorem word_same {a b : Scalar} (ha : a.Fits) (hb : b.Fits) (t : b.isText = false) :
    a.word = b.word ↔ a.same b := by
  by_cases h : a.rank = b.rank
  · cases a <;> cases b <;> simp [rank, isText] at h t
    · simp [word, same]
    · rename_i x y; cases x <;> cases y <;> simp [word, same]
    · exact pack_eq ha.1 ha.2 hb.1 hb.2
  · have := word_range ha; have := word_range hb; have := text_rank.mp t
    constructor
    · intro e; omega
    · intro e; exact absurd (same_rank e) h

/-- Words order as the scalars that have one. -/
theorem word_less {a b : Scalar} (ha : a.Fits) (hb : b.Fits) (s : a.isText = false)
    (t : b.isText = false) : a.word < b.word ↔ a.less b := by
  by_cases h : a.rank = b.rank
  · cases a <;> cases b <;> simp [rank, isText] at h s t
    · simp [word, less, rank]
    · rename_i x y; cases x <;> cases y <;> simp [word, less]
    · exact pack_lt ha.1 ha.2 hb.1 hb.2
  · have := word_range ha; have := word_range hb
    have := text_rank.mp s; have := text_rank.mp t
    rw [less_rank h]; omega

end Scalar

/-- What a document has in a field. `other` stands for arrays, objects and
values of another type than the field declares. -/
inductive Actual where
  | absent
  | other
  | scalar (value : Scalar)

inductive Limit where
  | unbounded
  | included (value : Scalar)
  | excluded (value : Scalar)

/-- Rust `PreparedTest`, but for membership in an array. -/
inductive Test where
  | present (expected : Bool)
  | eq (value : Scalar)
  | among (set : List Scalar)
  | range (lower upper : Limit)

/-- Whether a bound has the type of the value, or there is none. -/
def Limit.typed (l : Limit) (s : Scalar) : Prop :=
  match l with
  | unbounded => True
  | included k | excluded k => k.rank = s.rank

def Limit.below (l : Limit) (s : Scalar) : Prop :=
  match l with
  | unbounded => True
  | included k => ¬ s.less k
  | excluded k => k.less s

def Limit.above (l : Limit) (s : Scalar) : Prop :=
  match l with
  | unbounded => True
  | included k => ¬ k.less s
  | excluded k => s.less k

/-- Rust `PreparedTest::evaluate`. -/
def Test.holds : Test → Actual → Prop
  | present expected, .absent => expected = false
  | present expected, _ => expected = true
  | _, .absent => False
  | _, .other => False
  | eq k, .scalar s => s.same k
  | among set, .scalar s => ∃ k ∈ set, s.same k
  | range lower upper, .scalar s =>
    s.rank ≠ 0 ∧ lower.typed s ∧ upper.typed s ∧ lower.below s ∧ upper.above s

/-! Texts. -/

/-- The loop of Makoto `order` over the common length. -/
def loop : List Nat → List Nat → Nat → Nat
  | x :: a, y :: b, tie => if x ≠ y then (if x < y then 0 else 2) else loop a b tie
  | _, _, tie => tie

/-- Makoto `order`. -/
def order (a b : List Nat) : Nat :=
  loop a b (if a.length < b.length then 0 else if a.length = b.length then 1 else 2)

theorem order_cons (x y : Nat) (a b : List Nat) :
    order (x :: a) (y :: b) = if x ≠ y then (if x < y then 0 else 2) else order a b := by
  simp [order, loop]

theorem order_spec (a b : List Nat) :
    (order a b = 0 ∧ a < b) ∨ (order a b = 1 ∧ a = b) ∨ (order a b = 2 ∧ b < a) := by
  induction a generalizing b with
  | nil => cases b <;> simp [order, loop]
  | cons x a ih =>
    cases b with
    | nil => simp [order, loop]
    | cons y b =>
      rw [order_cons]
      rcases Nat.lt_trichotomy x y with h | h | h
      · left; simp [Nat.ne_of_lt h, h, List.cons_lt_cons_iff]
      · subst h; simpa [List.cons_lt_cons_iff] using ih b
      · right; right
        simp [Nat.ne_of_gt h, Nat.lt_asymm h, h, List.cons_lt_cons_iff]

theorem order_le (a b : List Nat) : order a b ≤ 2 := by
  rcases order_spec a b with h | h | h <;> omega

theorem text_irrefl (a : List Nat) : ¬ a < a := List.lt_irrefl a
theorem text_trans {a b c : List Nat} (h : a < b) (g : b < c) : a < c := List.lt_trans h g

theorem order_zero {a b : List Nat} : order a b = 0 ↔ a < b := by
  rcases order_spec a b with ⟨h, g⟩ | ⟨h, g⟩ | ⟨h, g⟩
  · simp [h, g]
  · subst g; simp only [h]; constructor
    · omega
    · intro l; exact absurd l (text_irrefl a)
  · simp only [h]; constructor
    · omega
    · intro l; exact absurd (text_trans l g) (text_irrefl a)

theorem order_one {a b : List Nat} : order a b = 1 ↔ a = b := by
  rcases order_spec a b with ⟨h, g⟩ | ⟨h, g⟩ | ⟨h, g⟩
  · simp only [h]; constructor
    · omega
    · intro e; subst e; exact absurd g (text_irrefl a)
  · subst g; simp [h]
  · simp only [h]; constructor
    · omega
    · intro e; subst e; exact absurd g (text_irrefl a)

theorem order_two {a b : List Nat} : order a b = 2 ↔ b < a := by
  rcases order_spec a b with ⟨h, g⟩ | ⟨h, g⟩ | ⟨h, g⟩
  · simp only [h]; constructor
    · omega
    · intro l; exact absurd (text_trans l g) (text_irrefl b)
  · subst g; simp only [h]; constructor
    · omega
    · intro l; exact absurd l (text_irrefl a)
  · simp [h, g]

/-! Lists. -/

/-- The loop of Makoto `listed`. -/
def search (keys : Nat → Nat) (key low high : Nat) : Nat :=
  if low < high then
    if keys (low + (high - low) / 2) < key then search keys key (low + (high - low) / 2 + 1) high
    else search keys key low (low + (high - low) / 2)
  else low
termination_by high - low

/-- Makoto `listed` for `keys[start..stop]`. -/
def listed (keys : Nat → Nat) (start stop key : Nat) : Prop :=
  start < stop ∧ search keys key start stop < stop ∧ keys (search keys key start stop) = key

theorem search_spec (keys : Nat → Nat) (key start stop low high : Nat)
    (sorted : ∀ i j, start ≤ i → i < j → j < stop → keys i < keys j)
    (l : start ≤ low) (m : low ≤ high) (h : high ≤ stop)
    (left : ∀ i, start ≤ i → i < low → keys i < key)
    (right : ∀ i, high ≤ i → i < stop → key ≤ keys i) :
    start ≤ search keys key low high ∧ search keys key low high ≤ stop ∧
      (∀ i, start ≤ i → i < search keys key low high → keys i < key) ∧
      (∀ i, search keys key low high ≤ i → i < stop → key ≤ keys i) := by
  fun_induction search keys key low high with
  | case1 low high open_ small ih =>
    refine ih (by omega) (by omega) h (fun i a b => ?_) right
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ b) with c | c
    · exact Nat.lt_trans (sorted i _ a c (by omega)) small
    · rw [c]; exact small
  | case2 low high open_ large ih =>
    refine ih l (by omega) (by omega) left (fun i a b => ?_)
    rcases Nat.lt_or_eq_of_le a with c | c
    · exact Nat.le_of_lt (Nat.lt_of_le_of_lt (Nat.le_of_not_lt large) (sorted _ i (by omega) c b))
    · rw [← c]; exact Nat.le_of_not_lt large
  | case3 low high closed =>
    exact ⟨l, by omega, left, fun i a b => right i (by omega) b⟩

/-- The binary search finds a word exactly when it is in the list. -/
theorem listed_spec {keys : Nat → Nat} {start stop key : Nat}
    (sorted : ∀ i j, start ≤ i → i < j → j < stop → keys i < keys j) :
    listed keys start stop key ↔ ∃ i, start ≤ i ∧ i < stop ∧ keys i = key := by
  unfold listed
  constructor
  · intro ⟨a, b, c⟩
    have := search_spec keys key start stop start stop sorted (Nat.le_refl _) (Nat.le_of_lt a)
      (Nat.le_refl _) (by omega) (by omega)
    exact ⟨_, this.1, b, c⟩
  · intro ⟨i, a, b, c⟩
    have ⟨p, q, left, right⟩ := search_spec keys key start stop start stop sorted
      (Nat.le_refl _) (by omega) (Nat.le_refl _) (by omega) (by omega)
    have here : search keys key start stop = i := by
      rcases Nat.lt_trichotomy (search keys key start stop) i with h | h | h
      · have := right _ (Nat.le_refl _) (by omega); have := sorted _ i p h b; omega
      · exact h
      · have := left i a h; omega
    rw [here]; exact ⟨by omega, b, c⟩

/-- Makoto `named`. `side` compares the value with a text of the list. -/
def named (side : Nat → Nat) (low high : Nat) : Prop :=
  if low < high then
    if side (low + (high - low) / 2) = 1 then True
    else if side (low + (high - low) / 2) = 0 then named side low (low + (high - low) / 2)
    else named side (low + (high - low) / 2 + 1) high
  else False
termination_by high - low

theorem named_spec {side : Nat → Nat} {start stop : Nat} (small : ∀ i, side i ≤ 2)
    (up : ∀ i j, start ≤ i → i < j → j < stop → side i = 0 → side j = 0)
    (down : ∀ i j, start ≤ i → i < j → j < stop → side j = 2 → side i = 2)
    {low high : Nat} (l : start ≤ low) (h : high ≤ stop) :
    named side low high ↔ ∃ i, low ≤ i ∧ i < high ∧ side i = 1 := by
  fun_induction named side low high with
  | case1 low high open_ found =>
    simp only [true_iff]; exact ⟨_, by omega, by omega, found⟩
  | case2 low high open_ other below ih =>
    rw [ih l (by omega)]
    constructor
    · intro ⟨i, a, b, c⟩; exact ⟨i, a, by omega, c⟩
    · intro ⟨i, a, b, c⟩
      refine ⟨i, a, ?_, c⟩
      rcases Nat.lt_trichotomy i (low + (high - low) / 2) with g | g | g
      · exact g
      · subst g; omega
      · have := up _ i (by omega) g (by omega) below; omega
  | case3 low high open_ other above ih =>
    rw [ih (by omega) h]
    have two : side (low + (high - low) / 2) = 2 := by
      have := small (low + (high - low) / 2); omega
    constructor
    · intro ⟨i, a, b, c⟩; exact ⟨i, by omega, b, c⟩
    · intro ⟨i, a, b, c⟩
      refine ⟨i, ?_, b, c⟩
      rcases Nat.lt_trichotomy i (low + (high - low) / 2) with g | g | g
      · have := down i _ (by omega) g (by omega) two; omega
      · subst g; omega
      · omega
  | case4 => simp only [false_iff]; omega

/-! The program. -/

/-- An instruction and the constants that it refers to. Modes 0, 1 and 2 are
an open, an included and an excluded bound. -/
inductive Op where
  | present (expected : Nat)
  | between (low high : Nat)
  | equal (bytes : List Nat)
  | ordered (lower upper : Nat) (low high : List Nat)
  | listed (words : List Nat) (texts : List (List Nat))

/-- The kind that Rust `lend` gives a value. -/
def Actual.kind : Actual → Nat
  | absent => 0
  | scalar .null => 1
  | scalar (.boolean b) => 2 + b.toNat
  | scalar (.number ..) => 4
  | scalar (.text _) => 5
  | other => 6

/-- The word of a value in Makoto `resume`. -/
def Actual.key : Actual → Nat
  | scalar s => s.word
  | _ => 3

def Actual.bytes : Actual → List Nat
  | scalar (.text t) => t
  | _ => []

/-- Makoto `holds`. -/
def Op.holds (op : Op) (v : Actual) : Prop :=
  match op with
  | present expected => v.kind ≠ 0 ↔ expected ≠ 0
  | between low high => low ≤ v.key ∧ v.key ≤ high
  | equal bytes => v.kind = 5 ∧ v.bytes = bytes
  | ordered lower upper low high => v.kind = 5 ∧
      (lower ≠ 0 → order v.bytes low = 2 ∨ order v.bytes low = 1 ∧ lower = 1) ∧
      (upper ≠ 0 → order v.bytes high = 0 ∨ order v.bytes high = 1 ∧ upper = 1)
  | listed words texts =>
    if v.kind = 5 then named (fun i => order v.bytes (texts.getD i [])) 0 texts.length
    else Test.listed (words.getD · 0) 0 words.length v.key

def Scalar.key? (s : Scalar) : Option Nat := if s.isText then none else some s.word

def Scalar.text? : Scalar → Option (List Nat)
  | text t => some t
  | _ => none

def Limit.mode : Limit → Nat
  | unbounded => 0
  | included _ => 1
  | excluded _ => 2

def Limit.scalar? : Limit → Option Scalar
  | unbounded => none
  | included s | excluded s => some s

/-- The first word that a lower bound admits, or `least` without one. -/
def Limit.first (l : Limit) (least : Nat) : Nat :=
  match l with
  | unbounded => least
  | included s => s.word
  | excluded s => s.word + 1

/-- The last word that an upper bound admits, or `greatest` without one. -/
def Limit.last (l : Limit) (greatest : Nat) : Nat :=
  match l with
  | unbounded => greatest
  | included s => s.word
  | excluded s => s.word - 1

def Limit.text (l : Limit) : List Nat :=
  match l.scalar? with
  | some (.text t) => t
  | _ => []

/-- The type of a range, unless its bounds differ or there are none. -/
def rangeRank (lower upper : Limit) : Option Nat :=
  match lower.scalar?, upper.scalar? with
  | some a, some b => if a.rank = b.rank then some a.rank else none
  | some a, none => some a.rank
  | none, some b => some b.rank
  | none, none => none

/-- Rust `Code::operands`. -/
def operands : Test → Option Op
  | .present expected => some (.present expected.toNat)
  | .eq (.text t) => some (.equal t)
  | .eq s => some (.between s.word s.word)
  | .among set => some (.listed (set.filterMap Scalar.key?) (set.filterMap Scalar.text?))
  | .range lower upper =>
    match rangeRank lower upper with
    | some 1 => some (.between (lower.first 1) (upper.last 2))
    | some 2 => some (.between (lower.first 4) (upper.last 18446744073709551615))
    | some 3 => some (.ordered lower.mode upper.mode lower.text upper.text)
    | _ => none

def Actual.Fits : Actual → Prop
  | scalar s => s.Fits
  | _ => True

def Limit.Fits (l : Limit) : Prop := ∀ s, l.scalar? = some s → s.Fits

/-- Every number has a word, and the constants of a list ascend. -/
def Test.Fits : Test → Prop
  | present _ => True
  | eq s => s.Fits
  | among set => (∀ s ∈ set, s.Fits) ∧ set.Pairwise Scalar.less
  | range lower upper => lower.Fits ∧ upper.Fits

theorem kind_text {s : Scalar} : (Actual.scalar s).kind = 5 ↔ s.isText = true := by
  cases s <;> simp [Actual.kind, Scalar.isText]
  rename_i b; cases b <;> simp

theorem present_holds (expected : Bool) (v : Actual) :
    (Op.present expected.toNat).holds v ↔ (Test.present expected).holds v := by
  cases v with
  | absent => cases expected <;> simp [Op.holds, Test.holds, Actual.kind]
  | other => cases expected <;> simp [Op.holds, Test.holds, Actual.kind]
  | scalar s =>
    have : (Actual.scalar s).kind ≠ 0 := by cases s <;> simp [Actual.kind]
    cases expected <;> simp [Op.holds, Test.holds, this]

theorem eq_holds {k : Scalar} (h : k.Fits) {v : Actual} (g : v.Fits) (t : k.isText = false) :
    (Op.between k.word k.word).holds v ↔ (Test.eq k).holds v := by
  have := Scalar.word_range h; have := Scalar.text_rank.mp t
  cases v with
  | absent => simp only [Op.holds, Test.holds, Actual.key, iff_false]; omega
  | other => simp only [Op.holds, Test.holds, Actual.key, iff_false]; omega
  | scalar s =>
    simp only [Op.holds, Test.holds, Actual.key]
    rw [← Scalar.word_same g h t]; omega

theorem equal_holds (t : List Nat) (v : Actual) :
    (Op.equal t).holds v ↔ (Test.eq (.text t)).holds v := by
  cases v with
  | absent => simp [Op.holds, Test.holds, Actual.kind]
  | other => simp [Op.holds, Test.holds, Actual.kind]
  | scalar s =>
    cases s <;> simp [Op.holds, Test.holds, Actual.kind, Actual.bytes, Scalar.same]
    rename_i b; cases b <;> simp

theorem getD_sorted {α : Type} {less : α → α → Prop} (d : α) :
    ∀ {l : List α}, l.Pairwise less → ∀ i j, i < j → j < l.length →
      less (l.getD i d) (l.getD j d) := by
  intro l h i j a b
  have := List.pairwise_iff_getElem.mp h i j (by omega) b a
  simpa [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem b,
    List.getElem?_eq_getElem (Nat.lt_trans a b)] using this

theorem mem_getD {α : Type} (d : α) (l : List α) (p : α → Prop) :
    (∃ i, 0 ≤ i ∧ i < l.length ∧ p (l.getD i d)) ↔ ∃ x ∈ l, p x := by
  constructor
  · intro ⟨i, _, h, g⟩
    refine ⟨_, List.getElem_mem h, ?_⟩
    simpa [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h] using g
  · intro ⟨x, m, g⟩
    obtain ⟨i, h, e⟩ := List.getElem_of_mem m
    refine ⟨i, by omega, h, ?_⟩
    simpa [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h, e] using g

theorem among_holds {set : List Scalar} (h : (Test.among set).Fits) {v : Actual} (g : v.Fits) :
    (Op.listed (set.filterMap Scalar.key?) (set.filterMap Scalar.text?)).holds v ↔
      (Test.among set).holds v := by
  obtain ⟨fits, sorted⟩ := h
  have words : (set.filterMap Scalar.key?).Pairwise (· < ·) := by
    rw [List.pairwise_filterMap]
    refine sorted.imp_of_mem fun {a b} ma mb l x hx y hy => ?_
    unfold Scalar.key? at hx hy
    split at hx <;> simp at hx
    split at hy <;> simp at hy
    subst hx; subst hy
    exact (Scalar.word_less (fits _ ma) (fits _ mb) (by simp_all) (by simp_all)).mpr l
  have texts : (set.filterMap Scalar.text?).Pairwise (· < ·) := by
    rw [List.pairwise_filterMap]
    refine sorted.imp fun {a b} l x hx y hy => ?_
    cases a <;> cases b <;> simp_all [Scalar.text?, Scalar.less]
  have number : ∀ key, Test.listed ((set.filterMap Scalar.key?).getD · 0) 0
      (set.filterMap Scalar.key?).length key ↔ ∃ k ∈ set, k.isText = false ∧ k.word = key := by
    intro key
    rw [listed_spec (fun i j _ a b => getD_sorted 0 words i j a b),
      mem_getD 0 (set.filterMap Scalar.key?) (· = key)]
    simp only [List.mem_filterMap, Scalar.key?]
    constructor
    · intro ⟨x, ⟨k, m, e⟩, eq⟩
      split at e <;> simp at e
      exact ⟨k, m, by simp_all, by omega⟩
    · intro ⟨k, m, t, e⟩
      exact ⟨k.word, ⟨k, m, by simp [t]⟩, e⟩
  cases v with
  | absent =>
    simp only [Op.holds, Actual.kind, Actual.key, Test.holds, iff_false]
    rw [if_neg (by omega), number]
    intro ⟨k, m, t, e⟩
    have := Scalar.word_range (fits k m); have := Scalar.text_rank.mp t
    omega
  | other =>
    simp only [Op.holds, Actual.kind, Actual.key, Test.holds, iff_false]
    rw [if_neg (by omega), number]
    intro ⟨k, m, t, e⟩
    have := Scalar.word_range (fits k m); have := Scalar.text_rank.mp t
    omega
  | scalar s =>
    simp only [Op.holds, Test.holds]
    by_cases t : s.isText = true
    · rw [if_pos (kind_text.mpr t)]
      cases s <;> simp [Scalar.isText] at t
      rename_i bytes
      simp only [Actual.bytes]
      rw [named_spec (start := 0) (stop := (set.filterMap Scalar.text?).length)
        (fun i => by rcases order_spec bytes ((set.filterMap Scalar.text?).getD i []) with h | h | h <;> omega)
        (fun i j _ a b z => order_zero.mpr
          (text_trans (order_zero.mp z) (getD_sorted [] texts i j a b)))
        (fun i j _ a b z => order_two.mpr
          (text_trans (getD_sorted [] texts i j a b) (order_two.mp z)))
        (Nat.le_refl _) (Nat.le_refl _),
        mem_getD [] (set.filterMap Scalar.text?) (fun x => order bytes x = 1)]
      simp only [List.mem_filterMap, order_one]
      constructor
      · intro ⟨x, ⟨k, m, e⟩, eq⟩
        cases k <;> simp [Scalar.text?] at e
        exact ⟨_, m, by simp [Scalar.same, eq, e]⟩
      · intro ⟨k, m, e⟩
        cases k <;> simp [Scalar.same] at e
        exact ⟨_, ⟨_, m, rfl⟩, e⟩
    · rw [if_neg (fun h => t (kind_text.mp h)), number]
      simp only [Actual.key]
      constructor
      · intro ⟨k, m, u, e⟩
        exact ⟨k, m, (Scalar.word_same g (fits k m) u).mp e.symm⟩
      · intro ⟨k, m, e⟩
        have r := Scalar.same_rank e
        have u : k.isText = false := by
          rw [Scalar.text_rank, ← r]; exact Scalar.text_rank.mp (by simpa using t)
        exact ⟨k, m, u, ((Scalar.word_same g (fits k m) u).mpr e).symm⟩

theorem rank_text {s : Scalar} (h : s.rank = 3) : ∃ t, s = .text t := by
  cases s <;> simp [Scalar.rank] at h; exact ⟨_, rfl⟩

/-- A range of words holds the values of its type between the bounds. -/
theorem words_holds {lower upper : Limit} {type least greatest : Nat} (h : lower.Fits)
    (h' : upper.Fits) (typed : ∀ s, lower.scalar? = some s ∨ upper.scalar? = some s → s.rank = type)
    (any : ∀ s : Scalar, s.Fits → (s.rank = type ↔ least ≤ s.word ∧ s.word ≤ greatest))
    (zero : 0 < least) (three : ¬ (least ≤ 3 ∧ 3 ≤ greatest)) (notText : type ≠ 3)
    (some_ : type ≠ 0) (one : lower.scalar? ≠ none ∨ upper.scalar? ≠ none) {v : Actual} (g : v.Fits) :
    (Op.between (lower.first least) (upper.last greatest)).holds v ↔ (Test.range lower upper).holds v := by
  have bound : ∀ {l : Limit} {k : Scalar}, l.Fits → l.scalar? = some k →
      (lower.scalar? = some k ∨ upper.scalar? = some k) →
      k.Fits ∧ k.rank = type ∧ k.isText = false ∧ least ≤ k.word ∧ k.word ≤ greatest := by
    intro l k f e m
    have r := typed k m
    exact ⟨f k e, r, Scalar.text_rank.mpr (by omega), (any k (f k e)).mp r⟩
  have low3 : lower.first least ≤ 3 → least ≤ 3 := by
    cases lower with
    | unbounded => exact id
    | included k => have := bound h rfl (.inl rfl); simp only [Limit.first]; omega
    | excluded k => have := bound h rfl (.inl rfl); simp only [Limit.first]; omega
  have high3 : 3 ≤ upper.last greatest → 3 ≤ greatest := by
    cases upper with
    | unbounded => exact id
    | included k => have := bound h' rfl (.inr rfl); simp only [Limit.last]; omega
    | excluded k => have := bound h' rfl (.inr rfl); simp only [Limit.last]; omega
  have wordless : ¬ (lower.first least ≤ 3 ∧ 3 ≤ upper.last greatest) :=
    fun w => three ⟨low3 w.1, high3 w.2⟩
  cases v with
  | absent => simpa only [Op.holds, Actual.key, Test.holds, iff_false] using wordless
  | other => simpa only [Op.holds, Actual.key, Test.holds, iff_false] using wordless
  | scalar s =>
    simp only [Op.holds, Test.holds, Actual.key]
    have f : s.Fits := g
    by_cases r : s.rank = type
    · have t : s.isText = false := Scalar.text_rank.mpr (by omega)
      have inside := (any s f).mp r
      have low : lower.first least ≤ s.word ↔ lower.below s := by
        cases lower with
        | unbounded => exact ⟨fun _ => trivial, fun _ => inside.1⟩
        | included k =>
          have b := bound h rfl (.inl rfl)
          have := Scalar.word_less f b.1 t b.2.2.1
          simp only [Limit.first, Limit.below, ← this]; omega
        | excluded k =>
          have b := bound h rfl (.inl rfl)
          have := Scalar.word_less b.1 f b.2.2.1 t
          simp only [Limit.first, Limit.below, ← this]; omega
      have high : s.word ≤ upper.last greatest ↔ upper.above s := by
        cases upper with
        | unbounded => exact ⟨fun _ => trivial, fun _ => inside.2⟩
        | included k =>
          have b := bound h' rfl (.inr rfl)
          have := Scalar.word_less b.1 f b.2.2.1 t
          simp only [Limit.last, Limit.above, ← this]; omega
        | excluded k =>
          have b := bound h' rfl (.inr rfl)
          have := Scalar.word_less f b.1 t b.2.2.1
          simp only [Limit.last, Limit.above, ← this]; omega
      rw [low, high]
      have lt : lower.typed s := by
        cases lower <;> simp only [Limit.typed] <;> rw [r] <;> exact typed _ (.inl rfl)
      have ut : upper.typed s := by
        cases upper <;> simp only [Limit.typed] <;> rw [r] <;> exact typed _ (.inr rfl)
      simp [lt, ut, r, some_]
    · have out := (not_congr (any s f)).mp r
      constructor
      · intro ⟨a, b⟩
        exfalso; apply out
        constructor
        · cases lower with
          | unbounded => exact a
          | included k => have := bound h rfl (.inl rfl); simp only [Limit.first] at a; omega
          | excluded k => have := bound h rfl (.inl rfl); simp only [Limit.first] at a; omega
        · cases upper with
          | unbounded => exact b
          | included k => have := bound h' rfl (.inr rfl); simp only [Limit.last] at b; omega
          | excluded k => have := bound h' rfl (.inr rfl); simp only [Limit.last] at b; omega
      · intro ⟨_, lt, ut, _⟩
        exfalso
        cases lower with
        | included k => exact r (lt ▸ typed k (.inl rfl))
        | excluded k => exact r (lt ▸ typed k (.inl rfl))
        | unbounded =>
          cases upper with
          | included k => exact r (ut ▸ typed k (.inr rfl))
          | excluded k => exact r (ut ▸ typed k (.inr rfl))
          | unbounded => simp [Limit.scalar?] at one

theorem type_words {s : Scalar} (h : s.Fits) :
    (s.rank = 1 ↔ 1 ≤ s.word ∧ s.word ≤ 2) ∧
      (s.rank = 2 ↔ 4 ≤ s.word ∧ s.word ≤ 18446744073709551615) := by
  have := Scalar.word_range h; omega

/-- Both bounds of a ported range have its type, and one of them exists. -/
theorem rangeRank_spec {lower upper : Limit} {type : Nat} (h : rangeRank lower upper = some type) :
    (∀ s, lower.scalar? = some s ∨ upper.scalar? = some s → s.rank = type) ∧
      (lower.scalar? ≠ none ∨ upper.scalar? ≠ none) := by
  unfold rangeRank at h
  cases a : lower.scalar? <;> cases b : upper.scalar? <;> simp only [a, b] at h
  · simp at h
  · simp only [Option.some.injEq] at h; simp [h]
  · simp only [Option.some.injEq] at h; simp [h]
  · split at h
    case isTrue e =>
      simp only [Option.some.injEq] at h
      refine ⟨?_, by simp⟩
      intro s m; simp only [Option.some.injEq] at m
      rcases m with m | m <;> subst m <;> omega
    case isFalse => simp at h

theorem texts_holds {lower upper : Limit}
    (typed : ∀ s, lower.scalar? = some s ∨ upper.scalar? = some s → s.rank = 3)
    (one : lower.scalar? ≠ none ∨ upper.scalar? ≠ none) (v : Actual) :
    (Op.ordered lower.mode upper.mode lower.text upper.text).holds v ↔
      (Test.range lower upper).holds v := by
  cases v with
  | absent => simp [Op.holds, Test.holds, Actual.kind]
  | other => simp [Op.holds, Test.holds, Actual.kind]
  | scalar s =>
    by_cases t : s.isText = true
    · cases s <;> simp [Scalar.isText] at t
      rename_i bytes
      simp only [Op.holds, Test.holds, Actual.kind, Actual.bytes, true_and]
      have low : (lower.mode ≠ 0 → order bytes lower.text = 2 ∨
          order bytes lower.text = 1 ∧ lower.mode = 1) ↔ lower.below (.text bytes) := by
        cases lower with
        | unbounded => simp [Limit.mode, Limit.below]
        | included k =>
          obtain ⟨k, rfl⟩ := rank_text (typed k (.inl rfl))
          have := order_le bytes k
          show (1 ≠ 0 → order bytes k = 2 ∨ order bytes k = 1 ∧ 1 = 1) ↔ ¬ bytes < k
          rw [← order_zero]; omega
        | excluded k =>
          obtain ⟨k, rfl⟩ := rank_text (typed k (.inl rfl))
          show (2 ≠ 0 → order bytes k = 2 ∨ order bytes k = 1 ∧ 2 = 1) ↔ k < bytes
          rw [← order_two]; omega
      have high : (upper.mode ≠ 0 → order bytes upper.text = 0 ∨
          order bytes upper.text = 1 ∧ upper.mode = 1) ↔ upper.above (.text bytes) := by
        cases upper with
        | unbounded => simp [Limit.mode, Limit.above]
        | included k =>
          obtain ⟨k, rfl⟩ := rank_text (typed k (.inr rfl))
          have := order_le bytes k
          show (1 ≠ 0 → order bytes k = 0 ∨ order bytes k = 1 ∧ 1 = 1) ↔ ¬ k < bytes
          rw [← order_two]; omega
        | excluded k =>
          obtain ⟨k, rfl⟩ := rank_text (typed k (.inr rfl))
          show (2 ≠ 0 → order bytes k = 0 ∨ order bytes k = 1 ∧ 2 = 1) ↔ bytes < k
          rw [← order_zero]; omega
      rw [low, high]
      have lt : lower.typed (.text bytes) := by
        cases lower <;> simp only [Limit.typed] <;> exact typed _ (.inl rfl)
      have ut : upper.typed (.text bytes) := by
        cases upper <;> simp only [Limit.typed] <;> exact typed _ (.inr rfl)
      simp [lt, ut, Scalar.rank]
    · have other : s.rank ≠ 3 := Scalar.text_rank.mp (by simpa using t)
      simp only [Op.holds, Test.holds]
      refine ⟨fun h => absurd (kind_text.mp h.1) t, ?_⟩
      intro ⟨_, lt, ut, _⟩
      exfalso
      cases lower with
      | included k => exact other (lt ▸ typed k (.inl rfl))
      | excluded k => exact other (lt ▸ typed k (.inl rfl))
      | unbounded =>
        cases upper with
        | included k => exact other (ut ▸ typed k (.inr rfl))
        | excluded k => exact other (ut ▸ typed k (.inr rfl))
        | unbounded => simp [Limit.scalar?] at one

/-- The instruction for a test gives its result for every value. -/
theorem operands_holds {t : Test} {op : Op} (e : operands t = some op) (h : t.Fits) {v : Actual}
    (g : v.Fits) : op.holds v ↔ t.holds v := by
  cases t with
  | present expected =>
    simp only [operands, Option.some.injEq] at e; subst e; exact present_holds expected v
  | eq k =>
    cases k <;> simp only [operands, Option.some.injEq] at e <;> subst e
    case text t => exact equal_holds t v
    all_goals exact eq_holds (by exact h) g rfl
  | among set =>
    simp only [operands, Option.some.injEq] at e; subst e; exact among_holds h g
  | range lower upper =>
    simp only [operands] at e
    split at e
    case h_1 r =>
      simp only [Option.some.injEq] at e; subst e
      have ⟨typed, one⟩ := rangeRank_spec r
      exact words_holds h.1 h.2 typed (fun s f => (type_words f).1) (by omega) (by omega)
        (by omega) (by omega) one g
    case h_2 r =>
      simp only [Option.some.injEq] at e; subst e
      have ⟨typed, one⟩ := rangeRank_spec r
      exact words_holds h.1 h.2 typed (fun s f => (type_words f).2) (by omega) (by omega)
        (by omega) (by omega) one g
    case h_3 r =>
      simp only [Option.some.injEq] at e; subst e
      have ⟨typed, one⟩ := rangeRank_spec r
      exact texts_holds typed one v
    case h_4 => simp at e

end Kasumi.Predicate.Test
