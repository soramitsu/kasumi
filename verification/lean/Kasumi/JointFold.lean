import Kasumi.JointTable

/-! The classes in use in the order of their keys, and the sums over the rows or
classes that a mask selects, with a check before each of them. -/

namespace Kasumi.Joint

/-! Ranks. -/

/-- A total order of keys. -/
structure Order {K : Type} (lt : K → K → Prop) : Prop where
  irrefl : ∀ a, ¬ lt a a
  trans : ∀ a b c, lt a b → lt b c → lt a c
  total : ∀ a b, a = b ∨ lt a b ∨ lt b a

/-- The ranks list the classes in use in the order of their keys, and then 8. -/
structure Ranked {K : Type} (lt : K → K → Prop) (key : Nat → K) (total rank : Nat → Nat) (l : List Nat) :
    Prop where
  rank : ∀ k, k < 8 → rank k = l.getD k 8
  sorted : l.Pairwise fun a b => lt (key a) (key b)
  used : ∀ c, c ∈ l ↔ c < 8 ∧ total c ≠ 0

variable {K : Type} {lt : K → K → Prop} {key : Nat → K} {total rank : Nat → Nat} {l : List Nat}

theorem Ranked.once (o : Order lt) (h : Ranked lt key total rank l) : l.Nodup :=
  h.sorted.imp fun {a b} less (e : a = b) => o.irrefl (key a) (by subst e; exact less)

theorem Ranked.short (o : Order lt) (h : Ranked lt key total rank l) : l.length ≤ 8 := by
  rw [← pick_one]
  exact pick_le _ (h.once o) fun i hi => ((h.used i).mp hi).1

theorem getD_mem {l : List Nat} {k d : Nat} (h : k < l.length) : l.getD k d ∈ l := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem h]
  exact List.getElem_mem h

theorem getD_out {l : List Nat} {k d : Nat} (h : l.length ≤ k) : l.getD k d = d := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_eq_none h]; rfl

/-- A class that is not in use leaves the last rank free. -/
theorem Ranked.free (o : Order lt) (h : Ranked lt key total rank l) {c : Nat} (hc : c < 8) (z : total c = 0) :
    l.length < 8 ∧ rank 7 = 8 := by
  have out : c ∉ l := fun m => ((h.used c).mp m).2 z
  have : (c :: l).length ≤ 8 := by
    rw [← pick_one]
    show _ ≤ sum (fun _ => 1) 8
    refine pick_le _ (List.nodup_cons.mpr ⟨out, h.once o⟩) fun i hi => ?_
    rcases List.mem_cons.mp hi with e | m
    · omega
    · exact ((h.used i).mp m).1
  simp only [List.length_cons] at this
  exact ⟨by omega, by rw [h.rank 7 (by omega), getD_out (by omega)]⟩

/-- The place that the host finds: how many classes in use have a smaller key. -/
def place (lt : K → K → Prop) [DecidableRel lt] (key : Nat → K) (class_ : Nat) : List Nat → Nat
  | [] => 0
  | c :: l => if lt (key c) (key class_) then place lt key class_ l + 1 else 0

/-- The list with the class at its place. -/
def enter (lt : K → K → Prop) [DecidableRel lt] (key : Nat → K) (class_ : Nat) : List Nat → List Nat
  | [] => [class_]
  | c :: l => if lt (key c) (key class_) then c :: enter lt key class_ l else class_ :: c :: l

variable [DecidableRel lt]

theorem place_le (class_ : Nat) (l : List Nat) : place lt key class_ l ≤ l.length := by
  induction l with
  | nil => exact Nat.le_refl _
  | cons c l ih => simp only [place]; split <;> simp only [List.length_cons] <;> omega

theorem enter_mem (class_ c : Nat) (l : List Nat) : c ∈ enter lt key class_ l ↔ c = class_ ∨ c ∈ l := by
  induction l with
  | nil => simp [enter]
  | cons d l ih =>
    simp only [enter]; split
    · simp only [List.mem_cons, ih]
      constructor <;> rintro (a | a | a) <;> simp [a]
    · simp only [List.mem_cons]

theorem enter_sorted (o : Order lt) {class_ : Nat} {l : List Nat} (new : ∀ c ∈ l, key c ≠ key class_)
    (h : l.Pairwise fun a b => lt (key a) (key b)) :
    (enter lt key class_ l).Pairwise fun a b => lt (key a) (key b) := by
  induction l with
  | nil => simp [enter]
  | cons c l ih =>
    have h' := List.pairwise_cons.mp h
    simp only [enter]; split
    · rename_i less
      refine List.pairwise_cons.mpr ⟨fun d hd => ?_, ih (fun d hd => new d (List.mem_cons_of_mem _ hd)) h'.2⟩
      rcases (enter_mem class_ d l).mp hd with e | m
      · subst e; exact less
      · exact h'.1 d m
    · rename_i not
      have less : lt (key class_) (key c) := by
        rcases o.total (key class_) (key c) with e | a | a
        · exact absurd e.symm (new c List.mem_cons_self)
        · exact a
        · exact absurd a not
      refine List.pairwise_cons.mpr ⟨fun d hd => ?_, h⟩
      rcases List.mem_cons.mp hd with e | m
      · subst e; exact less
      · exact o.trans _ _ _ less (h'.1 d m)

/-- What `Add` does to the ranks. -/
theorem enter_get (class_ : Nat) (l : List Nat) (k : Nat) :
    (enter lt key class_ l).getD k 8 =
      if k < place lt key class_ l then l.getD k 8
      else if k = place lt key class_ l then class_ else l.getD (k - 1) 8 := by
  induction l generalizing k with
  | nil => cases k <;> simp [enter, place]
  | cons c l ih =>
    simp only [enter, place]
    split
    · cases k with
      | zero => simp
      | succ k =>
        simp only [List.getD_cons_succ, ih, Nat.add_lt_add_iff_right, Nat.add_right_cancel_iff, Nat.add_sub_cancel]
        split
        · rfl
        · split
          · rfl
          · obtain ⟨j, rfl⟩ : ∃ j, k = j + 1 := ⟨k - 1, by omega⟩
            simp
    · cases k with
      | zero => simp
      | succ k => simp

/-- A class with a first document takes the place that the host finds. Its key
is new, also where the class had another key before. -/
theorem add_ranked (o : Order lt) {t u : Table} {class_ row result : Nat} {old : Nat → K}
    (h : Ranked lt old t.total t.rank l) (hc : class_ < 8) (small : t.total class_ + 1 < 18446744073709551616)
    (keys : ∀ c, c ≠ class_ → key c = old c) (new : ∀ c ∈ l, key c ≠ key class_)
    (hr : has t.len row) (a : Add t u row class_ (place lt key class_ l) result) (z : t.total class_ = 0) :
    result = 3 ∧ Ranked lt key u.total u.rank (enter lt key class_ l) := by
  have out : class_ ∉ l := fun m => ((h.used class_).mp m).2 z
  have free := h.free o hc z
  have at_ := place_le (lt := lt) (key := key) class_ l
  have res : result = 3 := by rw [a.done ⟨hr, hc, .inr ⟨by omega, free.2⟩⟩, if_pos z]
  have ne : result ≠ 0 := by omega
  refine ⟨res, ⟨fun k hk => ?_, enter_sorted o new ?_, fun c => ?_⟩⟩
  · rw [enter_get]
    split
    · rw [a.before res k (by assumption)]; exact h.rank k hk
    · split
      · subst k; exact a.at_ res
      · rw [a.after res k (by omega) hk]; exact h.rank (k - 1) (by omega)
  · refine h.sorted.imp_of_mem fun {a b} ha hb less => ?_
    rw [keys a fun e => out (e ▸ ha), keys b fun e => out (e ▸ hb)]; exact less
  · rw [enter_mem, h.used]
    by_cases e : c = class_
    · subst e
      rw [a.total ne, plus_eq small]
      exact ⟨fun _ => ⟨hc, by omega⟩, fun _ => .inl rfl⟩
    · constructor
      · rintro (x | ⟨x, y⟩)
        · exact absurd x e
        · exact ⟨x, by rw [a.totals ne c x e]; exact y⟩
      · rintro ⟨x, y⟩
        exact .inr ⟨x, by rw [a.totals ne c x e] at y; exact y⟩

omit [DecidableRel lt] in
/-- A document of a class in use leaves the ranks alone. -/
theorem add_same {t u : Table} {class_ row at_ result : Nat} (h : Ranked lt key t.total t.rank l) (hc : class_ < 8)
    (small : t.total class_ + 1 < 18446744073709551616) (hr : has t.len row)
    (a : Add t u row class_ at_ result) (nz : t.total class_ ≠ 0) :
    result = 1 ∧ Ranked lt key u.total u.rank l := by
  have res : result = 1 := by rw [a.done ⟨hr, hc, .inl nz⟩, if_neg nz]
  have ne : result ≠ 0 := by omega
  refine ⟨res, ⟨fun k hk => by rw [a.same res k hk]; exact h.rank k hk, h.sorted, fun c => ?_⟩⟩
  rw [h.used]
  by_cases e : c = class_
  · subst e; rw [a.total ne, plus_eq small]; omega
  · constructor <;> rintro ⟨x, y⟩ <;> refine ⟨x, ?_⟩
    · rw [a.totals ne c x e]; exact y
    · rw [a.totals ne c x e] at y; exact y

theorem seated_first {rank : Nat → Nat} {class_ at_ : Nat} (n : Nat) (hn : n ≤ 8)
    (before : ∀ k, k < at_ → k < n → rank k ≠ class_) (here : at_ < n → rank at_ = class_) :
    seated rank class_ n = if at_ < n then at_ else n := by
  induction n with
  | zero => simp [seated]
  | succ n ih =>
    have ih := ih (by omega) (fun k a b => before k a (by omega))
    by_cases e : at_ < n
    · have ih := ih fun _ => here (by omega)
      simp only [seated, ih, if_pos e, if_pos (show at_ < n + 1 by omega)]
    · have ih := ih fun a => absurd a e
      simp only [seated, ih, if_neg e, Nat.lt_irrefl, if_false]
      by_cases f : at_ = n
      · subst f
        rw [if_pos ⟨hn, here (by omega)⟩, if_pos (by omega)]
      · rw [if_neg (fun x => before n (by omega) (by omega) x.2), if_neg (by omega)]

theorem erase_get (class_ : Nat) (l : List Nat) (k : Nat) :
    (l.erase class_).getD k 8 = if k < l.idxOf class_ then l.getD k 8 else l.getD (k + 1) 8 := by
  induction l generalizing k with
  | nil => simp
  | cons c l ih =>
    by_cases e : c = class_
    · subst e; simp
    · have b : (c == class_) = false := by simpa using e
      rw [List.erase_cons_tail (by simp [b]), List.idxOf_cons, b, cond_false]
      cases k with
      | zero => simp
      | succ k => simp only [List.getD_cons_succ, ih, Nat.add_lt_add_iff_right]

omit [DecidableRel lt] in
/-- A class that loses its last document leaves the ranks, and only then. -/
theorem remove_ranked (o : Order lt) {t u : Table} {class_ row result : Nat}
    (h : Ranked lt key t.total t.rank l) (hc : class_ < 8) (can : removable t row class_)
    (a : Remove t u row class_ result) :
    Ranked lt key u.total u.rank (if t.total class_ = 1 then l.erase class_ else l) := by
  have nz : t.total class_ ≠ 0 := can.2.2.2.2
  have ne : result ≠ 0 := by rw [a.done can]; omega
  have once := h.once o
  have used : ∀ c, c < 8 → c ≠ class_ → (u.total c ≠ 0 ↔ t.total c ≠ 0) := fun c x e => by
    rw [a.totals ne c x e]
  split
  · rename_i one
    have res : result % 4 = 3 := by rw [a.done can, if_pos one]; split <;> rfl
    have mem : class_ ∈ l := (h.used class_).mpr ⟨hc, nz⟩
    have inside : l.idxOf class_ < l.length := List.idxOf_lt_length_iff.mpr mem
    have short := h.short o
    have get : ∀ k (hk : k < l.length), l.getD k 8 = l[k] := fun k hk => by
      rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hk]; rfl
    have seat : seated t.rank class_ 8 = l.idxOf class_ := by
      rw [seated_first (at_ := l.idxOf class_) 8 (by omega), if_pos (by omega)]
      · intro k hk _ e
        rw [h.rank k (by omega), get k (by omega)] at e
        have := List.not_of_lt_findIdx (p := (· == class_)) (xs := l) (i := k) hk
        simp at this
        exact this e
      · intro hk
        rw [h.rank _ hk, get _ inside]
        have := List.findIdx_getElem (w := inside)
        simpa using this
    refine ⟨fun k hk => ?_, h.sorted.erase _, fun c => ?_⟩
    · rw [erase_get]
      split
      · rw [a.before res k (by rw [seat]; assumption)]; exact h.rank k hk
      · by_cases e : k = 7
        · subst e
          rw [a.last res (by rw [seat]; omega), getD_out (by omega)]
        · rw [a.after res k (by omega) (by rw [seat]; omega)]
          exact h.rank (k + 1) (by omega)
    · rw [once.mem_erase_iff, h.used]
      by_cases e : c = class_
      · subst e
        rw [a.total ne, one]; simp
      · constructor
        · rintro ⟨_, x, y⟩; exact ⟨x, (used c x e).mpr y⟩
        · rintro ⟨x, y⟩; exact ⟨e, x, (used c x e).mp y⟩
  · rename_i many
    have res : result % 4 ≠ 3 := by rw [a.done can, if_neg many]; split <;> decide
    refine ⟨fun k hk => by rw [a.same res k hk]; exact h.rank k hk, h.sorted, fun c => ?_⟩
    rw [h.used]
    by_cases e : c = class_
    · subst e; rw [a.total ne]; omega
    · constructor
      · rintro ⟨x, y⟩; exact ⟨x, (used c x e).mpr y⟩
      · rintro ⟨x, y⟩; exact ⟨x, (used c x e).mp y⟩

omit [DecidableRel lt] in
/-- Two sorted lists with the same members are the same. Rust looks up the
classes of the published dictionary, which has the keys in use in their order. -/
theorem sorted_unique (o : Order lt) {l m : List Nat} (hl : l.Pairwise fun a b => lt (key a) (key b))
    (hm : m.Pairwise fun a b => lt (key a) (key b)) (same : ∀ c, c ∈ l ↔ c ∈ m) : l = m := by
  have asym : ∀ a b, lt a b → ¬ lt b a := fun a b x y => o.irrefl a (o.trans _ _ _ x y)
  induction l generalizing m with
  | nil =>
    cases m with
    | nil => rfl
    | cons b m => exact absurd ((same b).mpr List.mem_cons_self) (by simp)
  | cons a l ih =>
    cases m with
    | nil => exact absurd ((same a).mp List.mem_cons_self) (by simp)
    | cons b m =>
      have hl := List.pairwise_cons.mp hl
      have hm := List.pairwise_cons.mp hm
      have e : a = b := by
        rcases List.mem_cons.mp ((same a).mp List.mem_cons_self) with e | x
        · exact e
        · rcases List.mem_cons.mp ((same b).mpr List.mem_cons_self) with e | y
          · exact e.symm
          · exact absurd (hl.1 b y) (asym _ _ (hm.1 a x))
      subst e
      congr 1
      refine ih hl.2 hm.2 fun c => ⟨fun x => ?_, fun x => ?_⟩
      · rcases List.mem_cons.mp ((same c).mp (List.mem_cons_of_mem _ x)) with e | y
        · subst e; exact absurd (hl.1 c x) (o.irrefl _)
        · exact y
      · rcases List.mem_cons.mp ((same c).mpr (List.mem_cons_of_mem _ x)) with e | y
        · subst e; exact absurd (hm.1 c x) (o.irrefl _)
        · exact y

/-! Masks. -/

/-- `digits` of the package. -/
def digits (x : Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => if x = 0 then 0 else 1 + digits (x / 2) n

/-- `highest` of the package: `chosen(mask)`, or 64 for none. -/
def highest (mask : Nat) : Nat := if digits mask 64 = 0 then 64 else digits mask 64 - 1

/-- `without` of the package. -/
def without (mask : Nat) : Nat := if digits mask 64 = 0 then 0 else mask ^^^ 2 ^ (digits mask 64 - 1)

theorem digits_le (n x : Nat) : digits x n ≤ n := by
  induction n generalizing x with
  | zero => exact Nat.le_refl _
  | succ n ih => simp only [digits]; split; omega; have := ih (x / 2); omega

theorem digits_bounds (n x : Nat) (h : x < 2 ^ n) (hx : x ≠ 0) :
    0 < digits x n ∧ 2 ^ (digits x n - 1) ≤ x ∧ x < 2 ^ digits x n := by
  induction n generalizing x with
  | zero => simp at h; exact absurd h hx
  | succ n ih =>
    simp only [digits, if_neg hx]
    by_cases z : x / 2 = 0
    · have one : x = 1 := by omega
      subst one
      cases n <;> simp [digits]
    · have := ih (x / 2) (by rw [Nat.pow_succ] at h; omega) z
      obtain ⟨a, b, c⟩ := this
      obtain ⟨m, hm⟩ : ∃ m, digits (x / 2) n = m + 1 := ⟨digits (x / 2) n - 1, by omega⟩
      rw [hm] at b c ⊢
      have e : 1 + (m + 1) - 1 = m + 1 := by omega
      have f : 1 + (m + 1) = m + 1 + 1 := by omega
      rw [e, f, Nat.pow_succ 2 (m + 1), Nat.pow_succ 2 m]
      rw [Nat.pow_succ] at c
      simp only [Nat.add_sub_cancel] at b
      omega

/-- The highest member and the others. -/
theorem highest_spec {mask : Nat} (h : mask < 2 ^ 64) (hx : mask ≠ 0) :
    highest mask < 64 ∧ mask.testBit (highest mask) = true ∧ without mask < 2 ^ highest mask ∧
      ∀ i, (without mask).testBit i = (mask.testBit i && decide (i ≠ highest mask)) := by
  obtain ⟨pos, low, high⟩ := digits_bounds 64 mask h hx
  have le := digits_le 64 mask
  have e : highest mask = digits mask 64 - 1 := by unfold highest; rw [if_neg (by omega)]
  have w : without mask = mask ^^^ 2 ^ highest mask := by unfold without; rw [if_neg (by omega), e]
  have top : mask.testBit (highest mask) = true := by
    have next : digits mask 64 = highest mask + 1 := by omega
    rw [next, Nat.pow_succ] at high
    rw [← e] at low
    rw [Nat.testBit_eq_decide_div_mod_eq, decide_eq_true_eq]
    have : mask / 2 ^ highest mask = 1 := by
      apply Nat.div_eq_of_lt_le <;> omega
    rw [this]
  have bits : ∀ i, (without mask).testBit i = (mask.testBit i && decide (i ≠ highest mask)) := by
    intro i
    rw [w, Nat.testBit_xor, Nat.testBit_two_pow]
    by_cases k : i = highest mask
    · subst k; simp [top]
    · simp [k, Ne.symm k]
  refine ⟨by omega, top, ?_, bits⟩
  apply Nat.lt_pow_two_of_testBit
  intro i hi
  rw [bits i]
  by_cases k : i = highest mask
  · simp [k]
  · have : mask.testBit i = false := by
      apply Nat.testBit_lt_two_pow
      exact Nat.lt_of_lt_of_le high (Nat.pow_le_pow_right (by omega) (by omega))
    simp [this]

/-- The members that the loop of the host visits: `highest`, then the mask that
the kernel returns. -/
def visits : Nat → Nat → List Nat
  | 0, _ => []
  | n + 1, mask => if mask = 0 then [] else highest mask :: visits n (without mask)

theorem visits_spec (n mask : Nat) (hn : n ≤ 64) (h : mask < 2 ^ n) :
    (visits n mask).Nodup ∧ ∀ i, i ∈ visits n mask ↔ mask.testBit i = true := by
  induction n generalizing mask with
  | zero => simp at h; subst h; simp [visits]
  | succ n ih =>
    simp only [visits]
    split
    · rename_i z; subst z; simp
    · rename_i nz
      have wide : mask < 2 ^ 64 := Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by omega) hn)
      obtain ⟨_, top, less, bits⟩ := highest_spec wide nz
      have le : highest mask ≤ n := by
        have : ¬ n < highest mask := fun k => by
          have := Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by omega) (show n + 1 ≤ highest mask by omega)))
          rw [top] at this; exact absurd this (by decide)
        omega
      obtain ⟨once, members⟩ := ih (without mask) (by omega)
        (Nat.lt_of_lt_of_le less (Nat.pow_le_pow_right (by omega) le))
      refine ⟨List.nodup_cons.mpr ⟨fun m => ?_, once⟩, fun i => ?_⟩
      · have := (members _).mp m
        rw [bits] at this; simp at this
      · rw [List.mem_cons, members, bits]
        by_cases k : i = highest mask
        · subst k; simp [top]
        · simp [k]

/-- What `others` of the package and the complement in Rust give for a mask of
`size` places: the members that it leaves out. -/
theorem others_spec {mask size result : Nat} (hs : size ≤ 64) (h : mask < 2 ^ size)
    (wide : 64 ≤ size → result = mask ^^^ 18446744073709551615)
    (narrow : size < 64 → result = mask ^^^ (2 ^ size - 1)) :
    result < 2 ^ size ∧ ∀ i, result.testBit i = (decide (i < size) && !mask.testBit i) := by
  have e : result = mask ^^^ (2 ^ size - 1) := by
    by_cases k : size < 64
    · exact narrow k
    · have : size = 64 := by omega
      subst this; exact wide (by omega)
  have bits : ∀ i, result.testBit i = (decide (i < size) && !mask.testBit i) := by
    intro i
    rw [e, Nat.testBit_xor, Nat.testBit_two_pow_sub_one]
    by_cases k : i < size
    · simp [k]
    · have : mask.testBit i = false :=
        Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by omega) (by omega)))
      simp [k, this]
  refine ⟨Nat.lt_pow_two_of_testBit _ fun i hi => ?_, bits⟩
  rw [bits]
  have : ¬ i < size := by omega
  simp [this]

/-! Folds. Each side reads the flag before each member. The query is cancelled
when the flag was read `checks` times. -/

def fold {S : Type} (step : S → Nat → S) : List Nat → Nat → S → Option S
  | [], _, s => some s
  | _ :: _, 0, _ => none
  | i :: l, checks + 1, s => fold step l checks (step s i)

theorem fold_eq {S : Type} (step : S → Nat → S) (l : List Nat) (checks : Nat) (s : S) :
    fold step l checks s = if checks < l.length then none else some (l.foldl step s) := by
  induction l generalizing checks s with
  | nil => simp [fold]
  | cons i l ih =>
    cases checks with
    | zero => simp [fold]
    | succ n => simp only [fold, ih, List.length_cons, Nat.add_lt_add_iff_right, List.foldl_cons]

/-- One step of the port with the contract of `fold_row`: `mask` and nine sums. -/
def rowStep (t : Table) (s : Nat → Nat) (row : Nat) : Nat → Nat :=
  fun c => if c < 9 then plus (s c) (t.word (9 * row + c)) else s c

/-- `settle` with empty bins, and its result. -/
def settle (rank : Nat → Nat) (used : Nat) (s : Nat → Nat) : (Nat → Nat) × Nat :=
  (fun k => if k < 8 ∧ k < used ∧ rank k < 8 then s (rank k) else 0, s 8)

/-- One step of the port with the contract of `fold_class`: the bins and the
documents that match. -/
def classStep (t : Table) (s : (Nat → Nat) × Nat) (class_ : Nat) : (Nat → Nat) × Nat :=
  (fun r => if r < t.len / 9 then plus (s.1 r) (t.word (9 * r + class_)) else s.1 r,
    plus s.2 (t.total class_))

/-- The step in Rust for a row: `*bin += self.rows[i][slot]` for each entry. -/
def rustRow (s : Counts) (order : Nat → Nat) (used : Nat) (bins : Nat → Nat) (row : Nat) : Nat → Nat :=
  fun k => if k < used ∧ k < 8 then bins k + s.cell row (order k) else bins k

/-- The step in Rust for a class: `*bin += row[i]` for each row. -/
def rustClass (s : Counts) (bins : Nat → Nat) (class_ : Nat) : Nat → Nat :=
  fun r => if r < s.rows then bins r + s.cell r class_ else bins r

/-- `bins.iter().sum()`. -/
def summed (bins : Nat → Nat) : (Nat → Nat) × Nat := (bins, sum bins 64)

theorem rowStep_fold (t : Table) (l : List Nat) (s : Nat → Nat) (c : Nat) (hc : c < 9)
    (small : s c + pick (fun r => t.word (9 * r + c)) l < 18446744073709551616) :
    l.foldl (rowStep t) s c = s c + pick (fun r => t.word (9 * r + c)) l := by
  induction l generalizing s with
  | nil => rfl
  | cons r l ih =>
    simp only [pick] at small
    have e : rowStep t s r c = s c + t.word (9 * r + c) := by
      simp only [rowStep, if_pos hc]; exact plus_eq (by omega)
    rw [List.foldl_cons, ih _ (by rw [e]; omega), e]
    simp only [pick]; omega

theorem rustRow_fold (s : Counts) (order : Nat → Nat) (used : Nat) (l : List Nat) (bins : Nat → Nat) (k : Nat) :
    l.foldl (rustRow s order used) bins k =
      if k < used ∧ k < 8 then bins k + pick (fun r => s.cell r (order k)) l else bins k := by
  induction l generalizing bins with
  | nil => simp [pick]
  | cons r l ih =>
    rw [List.foldl_cons, ih]
    simp only [rustRow, pick]
    split <;> omega

theorem classStep_fold (t : Table) (l : List Nat) (s : (Nat → Nat) × Nat)
    (cells : ∀ r, r < t.len / 9 → s.1 r + pick (fun c => t.word (9 * r + c)) l < 18446744073709551616)
    (small : s.2 + pick t.total l < 18446744073709551616) :
    (∀ r, (l.foldl (classStep t) s).1 r =
      if r < t.len / 9 then s.1 r + pick (fun c => t.word (9 * r + c)) l else s.1 r) ∧
      (l.foldl (classStep t) s).2 = s.2 + pick t.total l := by
  induction l generalizing s with
  | nil => simp [pick]
  | cons c l ih =>
    simp only [pick] at small cells
    have a : ∀ r, r < t.len / 9 → (classStep t s c).1 r = s.1 r + t.word (9 * r + c) := by
      intro r hr
      have := cells r hr
      simp only [classStep, if_pos hr]; exact plus_eq (by omega)
    have b : (classStep t s c).2 = s.2 + t.total c := plus_eq (by omega)
    have := ih (classStep t s c) (fun r hr => by have := cells r hr; rw [a r hr]; omega) (by rw [b]; omega)
    refine ⟨fun r => ?_, ?_⟩
    · rw [List.foldl_cons, this.1 r]
      split
      · rw [a r (by assumption)]; simp only [pick]; omega
      · simp only [classStep, if_neg (by assumption : ¬ r < t.len / 9)]
    · rw [List.foldl_cons, this.2, b]; simp only [pick]; omega

theorem rustClass_fold (s : Counts) (l : List Nat) (bins : Nat → Nat) (r : Nat) :
    l.foldl (rustClass s) bins r = if r < s.rows then bins r + pick (s.cell r) l else bins r := by
  induction l generalizing bins with
  | nil => simp [pick]
  | cons c l ih =>
    rw [List.foldl_cons, ih]
    simp only [rustClass, pick]
    split <;> omega

/-- The members of a mask that Rust visits: each once, the lowest first. -/
structure Members (l : List Nat) (mask : Nat) : Prop where
  once : l.Nodup
  all : ∀ i, i ∈ l ↔ mask.testBit i = true

theorem visits_members {l : List Nat} {mask size : Nat} (hs : size ≤ 64) (h : mask < 2 ^ size) (m : Members l mask) :
    (visits 64 mask).Nodup ∧ (∀ i, i ∈ visits 64 mask ↔ i ∈ l) ∧ (∀ i ∈ visits 64 mask, i < size) ∧
      (visits 64 mask).length = l.length := by
  obtain ⟨once, all⟩ := visits_spec 64 mask (Nat.le_refl _)
    (Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by omega) hs))
  have same : ∀ i, i ∈ visits 64 mask ↔ i ∈ l := fun i => by rw [all, m.all]
  have bound : ∀ i ∈ visits 64 mask, i < size := fun i hi => by
    have bit := (all i).mp hi
    have : ¬ size ≤ i := fun k => by
      rw [Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by omega) k))] at bit
      exact absurd bit (by decide)
    omega
  exact ⟨once, same, bound, length_same once m.once bound same⟩

omit [DecidableRel lt] in
/-- Groups by class of the rows in a mask. For every number of checks, the port
gives the bins and the sum that Rust gives, or is cancelled like Rust. The order
of the bins is that of the published dictionary. -/
theorem rows_rust (o : Order lt) {t : Table} {s : Counts} (h : Holds t s) (v : s.Valid)
    (ranked : Ranked lt key t.total t.rank l) {order : Nat → Nat} (bound : ∀ k, k < l.length → order k = l.getD k 8)
    {mask : Nat} (hm : mask < 2 ^ s.rows) {members : List Nat} (m : Members members mask) (checks : Nat) :
    (fold (rowStep t) (visits 64 mask) checks fun _ => 0).map (settle t.rank l.length) =
      (fold (rustRow s order l.length) members checks fun _ => 0).map summed := by
  obtain ⟨once, same, inside, len⟩ := visits_members h.few hm m
  rw [fold_eq, fold_eq, len]
  split
  · rfl
  · simp only [Option.map_some, Option.some.injEq]
    have few := v.few
    have short := ranked.short o
    -- One class over the selected rows, and all of them.
    have cell : ∀ c, c < 8 → pick (fun r => t.word (9 * r + c)) (visits 64 mask) = pick (fun r => s.cell r c) members := by
      intro c hc
      rw [pick_congr (g := fun r => s.cell r c) fun r hr => h.cell r c (inside r hr) hc]
      exact pick_same _ once m.once inside same
    have row : pick (fun r => t.word (9 * r + 8)) (visits 64 mask) = pick (fun r => sum (s.cell r) 8) members := by
      rw [pick_congr (g := fun r => sum (s.cell r) 8) fun r hr => h.row r (inside r hr)]
      exact pick_same _ once m.once inside same
    have inside' : ∀ i ∈ members, i < s.rows := fun i hi => inside i ((same i).mpr hi)
    have all_le : pick (fun r => sum (s.cell r) 8) members ≤ s.documents := by
      rw [← v.rows]; exact pick_le _ m.once inside'
    have cell_le : ∀ c, c < 8 → pick (fun r => s.cell r c) members ≤ s.documents := by
      intro c hc
      have := pick_le (fun r => s.cell r c) m.once inside'
      rw [← v.total c hc] at this
      exact Nat.le_trans this (s.total_le hc)
    have sums : ∀ c, c < 9 → (visits 64 mask).foldl (rowStep t) (fun _ => 0) c =
        pick (fun r => t.word (9 * r + c)) (visits 64 mask) := by
      intro c hc
      rw [rowStep_fold t _ _ c hc, Nat.zero_add]
      by_cases e : c = 8
      · subst e; rw [row]; omega
      · have := cell_le c (by omega); rw [cell c (by omega)]; omega
    -- The bins of the classes in use.
    have bins : (settle t.rank l.length ((visits 64 mask).foldl (rowStep t) fun _ => 0)).1 =
        members.foldl (rustRow s order l.length) fun _ => 0 := by
      funext k
      rw [rustRow_fold]
      simp only [settle, Nat.zero_add]
      by_cases a : k < l.length
      · have b : k < 8 := by omega
        have c : l.getD k 8 < 8 := ((ranked.used _).mp (getD_mem a)).1
        rw [ranked.rank k b, bound k a, if_pos ⟨b, a, c⟩, if_pos ⟨a, b⟩, sums _ (by omega), cell _ c]
      · rw [if_neg (fun x => a x.2.1), if_neg (fun x => a x.1)]
    refine Prod.ext bins ?_
    show (visits 64 mask).foldl (rowStep t) (fun _ => 0) 8 = sum (members.foldl (rustRow s order l.length) fun _ => 0) 64
    rw [sums 8 (by omega), row, pick_swap]
    -- A class without documents adds nothing, and the others have one bin each.
    have unused : ∀ c, c < 8 → c ∉ l → pick (fun r => s.cell r c) members = 0 := by
      intro c hc out
      have z : s.total c = 0 := by
        rw [← h.total c hc]
        exact Classical.byContradiction fun nz => out ((ranked.used c).mpr ⟨hc, nz⟩)
      have := pick_le (fun r => s.cell r c) m.once inside'
      rw [← v.total c hc] at this
      omega
    have classes : sum (fun c => pick (fun r => s.cell r c) members) 8 =
        pick (fun c => pick (fun r => s.cell r c) members) l := by
      rw [pick_sum _ (ranked.once o) fun i hi => ((ranked.used i).mp hi).1]
      refine sum_congr fun c hc => ?_
      split
      · rfl
      · exact unused c hc (by assumption)
    rw [classes, ← sum_get _ l 8]
    obtain ⟨rest, hrest⟩ : ∃ rest, 64 = l.length + rest := ⟨64 - l.length, by omega⟩
    have split_ : ∀ (f : Nat → Nat) n rest, (∀ k, n ≤ k → f k = 0) → sum f (n + rest) = sum f n := by
      intro f n rest z
      induction rest with
      | zero => rfl
      | succ rest ih => rw [← Nat.add_assoc]; simp only [sum]; rw [ih, z _ (by omega), Nat.add_zero]
    rw [hrest, split_ _ l.length rest]
    · refine sum_congr fun k hk => ?_
      rw [rustRow_fold, if_pos ⟨hk, by omega⟩, bound k hk, Nat.zero_add]
    · intro k hk
      rw [rustRow_fold, if_neg fun x => by omega]

/-- Groups by row of the classes in a mask, likewise. -/
theorem classes_rust {t : Table} {s : Counts} (h : Holds t s) (v : s.Valid) {mask : Nat} (hm : mask < 2 ^ 8)
    {members : List Nat} (m : Members members mask) (checks : Nat) :
    fold (classStep t) (visits 64 mask) checks (fun _ => 0, 0) =
      (fold (rustClass s) members checks fun _ => 0).map summed := by
  obtain ⟨once, same, inside, len⟩ := visits_members (by omega) hm m
  rw [fold_eq, fold_eq, len]
  split
  · rfl
  · simp only [Option.map_some, Option.some.injEq]
    have few := v.few
    have rows : t.len / 9 = s.rows := by rw [h.len]; omega
    have inside' : ∀ i ∈ members, i < 8 := fun i hi => inside i ((same i).mpr hi)
    have cell : ∀ r, r < s.rows → pick (fun c => t.word (9 * r + c)) (visits 64 mask) = pick (s.cell r) members := by
      intro r hr
      rw [pick_congr (g := s.cell r) fun c hc => h.cell r c hr (inside c hc)]
      exact pick_same _ once m.once inside same
    have total : pick t.total (visits 64 mask) = pick s.total members := by
      rw [pick_congr (g := s.total) fun c hc => h.total c (inside c hc)]
      exact pick_same _ once m.once inside same
    have total_le : pick s.total members ≤ s.documents := pick_le _ m.once inside'
    have cell_le : ∀ r, r < s.rows → pick (s.cell r) members ≤ s.documents := fun r hr =>
      Nat.le_trans (pick_le _ m.once inside') (v.row_le hr)
    obtain ⟨bins, matched⟩ := classStep_fold t (visits 64 mask) (fun _ => 0, 0)
      (fun r hr => by rw [rows] at hr; have := cell_le r hr; rw [cell r hr]; simp only; omega)
      (by rw [total]; simp only; omega)
    refine Prod.ext (funext fun r => ?_) ?_
    · rw [bins r, rows]
      show _ = members.foldl (rustClass s) (fun _ => 0) r
      rw [rustClass_fold]
      split
      · rw [cell r (by assumption)]
      · rfl
    · rw [matched, total]
      show 0 + _ = sum (members.foldl (rustClass s) fun _ => 0) 64
      have values : pick s.total members = sum (fun r => pick (s.cell r) members) s.rows := by
        rw [pick_congr (g := fun c => sum (fun r => s.cell r c) s.rows) fun c hc => v.total c (inside' c hc)]
        exact pick_swap (fun c r => s.cell r c) members s.rows
      obtain ⟨rest, hrest⟩ : ∃ rest, 64 = s.rows + rest := ⟨64 - s.rows, by have := h.few; omega⟩
      have tail : ∀ n, sum (members.foldl (rustClass s) fun _ => 0) (s.rows + n) =
          sum (members.foldl (rustClass s) fun _ => 0) s.rows := by
        intro n
        induction n with
        | zero => rfl
        | succ n ih =>
          rw [← Nat.add_assoc]; simp only [sum]
          rw [ih, rustClass_fold, if_neg (by omega), Nat.add_zero]
      rw [hrest, tail, values, Nat.zero_add]
      refine sum_congr fun r hr => ?_
      rw [rustClass_fold, if_pos hr, Nat.zero_add]

end Kasumi.Joint
