import Kasumi.GroupPrimarySource

namespace Kasumi.GroupPrimary
open Source
open GroupCutoff.Source (maxWord)
open GroupLeaf.Source (Bytes idTag order)
open GroupStored.Source (Failure)

/-- A tag other than zero means that the predecessor does not come first. -/
theorem resume_zero (a b : Bytes) :
    GroupRefill.Source.resume (idTag a b).toNat = 0 ↔ ¬ a < b := by
  rw [← GroupLeaf.compare_lt, GroupLeaf.id_tag]
  cases compare a b <;> decide

theorem order_iff (a b : Bytes) :
    (order a b 0 a.length = 0 ↔ a < b) ∧ (order a b 0 a.length = 1 ↔ a = b) ∧
    (order a b 0 a.length = 2 ↔ b < a) := by
  obtain ⟨lt, eq, gt⟩ := GroupLeaf.id_cases a b
  rw [← lt, ← eq, ← gt, ← (GroupLeaf.id_spec a b).1]
  simp only [← UInt8.toNat_inj]
  simp only [UInt8.toNat_ofNat, Nat.reducePow, Nat.reduceMod]
  omega

section Admission

variable (last id : Bytes) (count slots cap : Nat)

/-- The exact result of a step in lexicographic byte order. -/
theorem admit_eq : admit last id count slots cap =
    if 0 < count ∧ ¬ last < id then 0 else if cap ≤ count then 1
    else if count = slots then 2 else 3 := by
  simp only [admit, resume_zero, GroupRange.Source.admit, Nat.pos_iff_ne_zero]
  by_cases room : count < cap
  · simp [room, Nat.not_le.mpr room]
  · simp [room, Nat.not_lt.mp room]

theorem admit_unordered :
    admit last id count slots cap = 0 ↔ 0 < count ∧ ¬ last < id := by
  rw [admit_eq]; grind

theorem admit_full :
    admit last id count slots cap = 1 ↔ (count = 0 ∨ last < id) ∧ cap ≤ count := by
  rw [admit_eq]; grind

theorem admit_grow :
    admit last id count slots cap = 2 ↔
      (count = 0 ∨ last < id) ∧ count < cap ∧ count = slots := by
  rw [admit_eq]; grind

theorem admit_append :
    admit last id count slots cap = 3 ↔
      (count = 0 ∨ last < id) ∧ count < cap ∧ count ≠ slots := by
  rw [admit_eq]; grind

theorem admit_first (other : Bytes) :
    admit last id 0 slots cap = admit other id 0 slots cap := by simp [admit]

/-- Every postcondition published by the Makoto step. The last one needs
the limit to fit the machine word. -/
theorem admit_contract :
    admit last id count slots cap ≤ 3 ∧
    (admit last id count slots cap = 0 ↔ count > 0 ∧ order last id 0 last.length ≠ 0) ∧
    (count > 0 ∧ last.length = 0 ∧ id.length = 0 → admit last id count slots cap = 0) ∧
    (admit last id count slots cap = 1 ↔
      (count = 0 ∨ order last id 0 last.length = 0) ∧ count ≥ cap) ∧
    (admit last id count slots cap = 2 ↔
      (count = 0 ∨ order last id 0 last.length = 0) ∧ count < cap ∧ count = slots) ∧
    (cap ≤ maxWord → slots = maxWord → admit last id count slots cap ≠ 2) := by
  rw [Ne, (order_iff last id).1, admit_unordered, admit_full, admit_grow]
  refine ⟨?_, Iff.rfl, ?_, Iff.rfl, Iff.rfl, ?_⟩
  · rw [admit_eq]
    grind
  · rintro ⟨pos, a, b⟩
    rw [List.length_eq_zero_iff.mp a, List.length_eq_zero_iff.mp b]
    exact ⟨pos, List.lt_irrefl _⟩
  · rw [Ne, admit_grow]
    exact fun fits word ⟨_, lt, eq⟩ => by omega

end Admission

theorem inline_id (a b : Bytes) : inlineId a b = idTag a b := by
  rw [GroupLeaf.id_tag, inlineId]
  cases compare a b <;> decide

theorem inline_admit (last id : Bytes) (count slots cap : UInt64) :
    inlineAdmit last id count slots cap =
      admit last id count.toNat slots.toNat cap.toNat := by
  have r : ∀ t : UInt8,
      (inlineResume t == 0) = decide (GroupRefill.Source.resume t.toNat = 0) := by
    intro t
    have z : t = 0 ↔ t.toNat = 0 := UInt8.toNat_inj.symm
    by_cases h : t.toNat = 0 <;> simp [inlineResume, GroupRefill.Source.resume, z, h]
  have v : (inlineVisit count cap == 0) =
      decide (GroupRange.Source.admit count.toNat cap.toNat = 0) := by
    by_cases h : count.toNat < cap.toNat <;>
      simp [inlineVisit, GroupRange.Source.admit, UInt64.lt_iff_toNat_lt, h]
  have z : count = 0 ↔ count.toNat = 0 := UInt64.toNat_inj.symm
  simp only [inlineAdmit, admit, inline_id, r, v]
  by_cases h : count.toNat = 0 <;> simp [z, h, ← UInt64.toNat_inj]

section Growth

variable (slots cap : Nat)

/-- No product reaches the machine limit, so the unsigned multiplication
computes the saturated Rust expression for every pair of words. -/
theorem grow_eq (fits : cap ≤ maxWord) :
    grow slots cap = min (max (min (slots * 2) maxWord) 32) cap := by
  simp only [grow]
  split <;> split <;> omega

theorem grow_le : grow slots cap ≤ cap := by
  simp only [grow]
  split <;> split <;> omega

theorem grow_exceeds (room : slots < cap) : slots < grow slots cap := by
  simp only [grow]
  split <;> split <;> omega

theorem grow_contract :
    (cap < 32 ∨ 2 * slots > cap → grow slots cap = cap) ∧
    (cap ≥ 32 ∧ slots ≤ 16 → grow slots cap = 32) ∧
    (slots ≥ 16 ∧ 2 * slots ≤ cap → grow slots cap = 2 * slots) := by
  simp only [grow]
  refine ⟨fun _ => ?_, fun _ => ?_, fun _ => ?_⟩ <;> split <;> split <;> omega

theorem inline_grow (slots cap : UInt64) :
    (inlineGrow slots cap).toNat = grow slots.toNat cap.toNat := by
  have lt := cap.toNat_lt
  have half : (cap / 2).toNat = cap.toNat / 2 := UInt64.toNat_div _ _
  have double (n : UInt64) (h : ¬ cap.toNat / 2 < n.toNat) : (n * 2).toNat = n.toNat * 2 := by
    rw [UInt64.toNat_mul, show (2 : UInt64).toNat = 2 from rfl]
    exact Nat.mod_eq_of_lt (by omega)
  have base : (if slots < 16 then 16 else slots).toNat =
      if slots.toNat < 16 then 16 else slots.toNat := by
    by_cases h : slots.toNat < 16
    · rw [if_pos (UInt64.lt_iff_toNat_lt.mpr h), if_pos h]; rfl
    · rw [if_neg (fun k => h (UInt64.lt_iff_toNat_lt.mp k)), if_neg h]
  simp only [inlineGrow, grow, gt_iff_lt, UInt64.lt_iff_toNat_lt (a := cap / 2), half, base]
  rw [← base]
  by_cases h : cap.toNat / 2 < (if slots < 16 then 16 else slots).toNat
  · rw [if_pos h, if_pos h]
  · rw [if_neg h, if_neg h, double _ h]

end Growth

section Policies

theorem wrapper_eq (last : Option Bytes) (id : Bytes) (count slots cap : Nat)
    (absent : last = none ↔ count = 0) :
    wrapper last id count slots cap =
      if last.any fun prior => decide (prior ≥ id) then some .unordered
      else if count ≥ cap then some .full
      else if count = slots then some .grow else some .append := by
  have cases : (0 < count ∧ ¬ last.getD [] < id) ↔
      (last.any fun prior => decide (prior ≥ id)) = true := by
    cases last with
    | none => simp [absent.mp rfl]
    | some prior =>
      have : count ≠ 0 := fun h => nomatch absent.mpr h
      simp [Nat.pos_iff_ne_zero, this]
  simp only [wrapper, admit_eq, cases]
  split
  · rfl
  · split
    · rfl
    · split <;> rfl

/-- The wrapper never reaches its panic arm, whatever count and predecessor
the host supplies. -/
theorem wrapper_total (last : Option Bytes) (id : Bytes) (count slots cap : Nat) :
    (wrapper last id count slots cap).isSome := by
  simp only [wrapper, admit_eq]
  split
  · rfl
  · split
    · rfl
    · split <;> rfl

/-- Machine words reach the generated step and predicate unchanged. -/
theorem inline_policy (last : Option Bytes) (id : Bytes) (count slots cap : UInt64)
    (shared : Bool) :
    step (inlineAdmit (last.getD []) id count slots cap) =
      wrapper last id count.toNat slots.toNat cap.toNat ∧
    (shared && GroupProbe.Source.inlineNonempty count) = makoto.resident shared count.toNat := by
  constructor
  · rw [inline_admit]; rfl
  · rw [(GroupProbe.inline_eq count cap).1]; rfl

/-- Decisions of a policy that agree with Rust below a representable limit.
Rust reads the predecessor and the count from the same collection. -/
structure Exact (d : Policy) (cap : Nat) : Prop where
  insert : ∀ last id count, (last = none ↔ count = 0) →
    d.insert last id count cap = rust.insert last id count cap
  append : ∀ ids id slots, d.append ids id slots cap = rust.append ids id slots cap
  grow : ∀ slots, d.grow slots cap = rust.grow slots cap
  finish : ∀ a v, d.finish a v = rust.finish a v
  domain : ∀ r l, d.domain r l = rust.domain r l
  resident : ∀ s n, d.resident s n = rust.resident s n

theorem last_absent (ids : List Bytes) : ids.getLast? = none ↔ ids.length = 0 := by
  rw [List.getLast?_eq_none_iff, List.length_eq_zero_iff]

/-- The largest slot count never equals an admissible one, so the set
policy cannot ask for a buffer. -/
theorem insert_eq (last : Option Bytes) (id : Bytes) (count cap : Nat) (fits : cap ≤ maxWord)
    (absent : last = none ↔ count = 0) :
    makoto.insert last id count cap = rust.insert last id count cap ∧
    makoto.insert last id count cap ≠ some .grow := by
  have e : makoto.insert last id count cap = rust.insert last id count cap := by
    change wrapper last id count maxWord cap = _
    rw [wrapper_eq _ _ _ _ _ absent]
    simp only [rust]
    split
    · rfl
    · split
      · rfl
      · rw [if_neg (by omega)]
  refine ⟨e, ?_⟩
  rw [e]
  simp only [rust]
  split
  · simp
  · split <;> simp

theorem append_eq (ids : List Bytes) (id : Bytes) (slots cap : Nat) :
    makoto.append ids id slots cap = rust.append ids id slots cap :=
  wrapper_eq _ _ _ _ _ (last_absent ids)

theorem finish_eq (a v : Bool) : makoto.finish a v = rust.finish a v := by
  cases a <;> cases v <;> rfl

theorem domain_eq (r l : Bool) : makoto.domain r l = rust.domain r l := by
  cases r <;> cases l <;> rfl

/-- Tag 1 completes the directory and selects a restriction. Tag 2 reports
a partial directory and selects the installed one. -/
theorem route_tags (a b : Bool) :
    (GroupRow.Source.route a.toUInt8 b.toUInt8 = 0 ↔ a = false ∧ b = false) ∧
    (GroupRow.Source.route a.toUInt8 b.toUInt8 = 1 ↔ a = true) ∧
    (GroupRow.Source.route a.toUInt8 b.toUInt8 = 2 ↔ a = false ∧ b = true) := by
  cases a <;> cases b <;> decide

theorem resident_iff (shared : Bool) (n : Nat) :
    makoto.resident shared n = true ↔ shared = true ∧ n ≠ 0 := by
  by_cases h : n = 0 <;> simp [makoto, GroupProbe.Source.nonempty, h]

theorem resident_eq (shared : Bool) (n : Nat) :
    makoto.resident shared n = rust.resident shared n := by
  rw [Bool.eq_iff_iff, resident_iff]
  simp [rust]

theorem exact_rust (cap : Nat) : Exact rust cap := by constructor <;> intros <;> rfl

theorem exact_makoto (cap : Nat) (fits : cap ≤ maxWord) : Exact makoto cap where
  insert _ _ _ h := (insert_eq _ _ _ _ fits h).1
  append _ _ _ := append_eq _ _ _ _
  grow _ := grow_eq _ _ fits
  finish := finish_eq
  domain := domain_eq
  resident := resident_eq

/-- All 64 selector masks make the same decisions. -/
theorem exact_choose (mask : UInt8) (cap : Nat) (fits : cap ≤ maxWord) :
    Exact (choose mask) cap := by
  have m := exact_makoto cap fits
  constructor
  · intro last id count h
    simp only [choose]
    split
    · exact m.insert _ _ _ h
    · rfl
  · intro ids id slots
    simp only [choose]
    split
    · exact m.append _ _ _
    · rfl
  · intro slots
    simp only [choose]
    split
    · exact m.grow _
    · rfl
  · intro a v
    simp only [choose]
    split
    · exact m.finish _ _
    · rfl
  · intro r l
    simp only [choose]
    split
    · exact m.domain _ _
    · rfl
  · intro s n
    simp only [choose]
    split
    · exact m.resident _ _
    · rfl

end Policies

/-- The strict order test on the last retained ID. -/
def follows (ids : List Bytes) (x : Bytes) : Bool := ids.getLast?.all fun p => decide (p < x)

/-- A nonempty run is strictly increasing exactly when no step after the
first finds a predecessor out of order. Slots and limits are irrelevant. -/
theorem run_ascending (rows : List Bytes) (slots : Nat → Nat) (cap : Nat) :
    rows.Pairwise (· < ·) ↔
      ∀ k (next : k + 1 < rows.length), admit rows[k] rows[k + 1] (k + 1) (slots k) cap ≠ 0 := by
  simp only [Ne, admit_unordered, Nat.succ_pos, true_and, Decidable.not_not,
    List.pairwise_iff_getElem]
  refine ⟨fun all k next => all k (k + 1) _ next (by omega), fun chain i j _ hj lt => ?_⟩
  induction j with
  | zero => omega
  | succ j ih =>
    rcases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ lt) with before | rfl
    · exact List.lt_trans (ih (by omega) before) (chain j hj)
    · exact chain i hj

theorem follows_all {ids : List Bytes} {x : Bytes} (ordered : ids.Pairwise (· < ·))
    (last : follows ids x = true) : ∀ y ∈ ids, y < x := by
  intro y mem
  cases e : ids.getLast? with
  | none => simp [List.getLast?_eq_none_iff.mp e] at mem
  | some p =>
    obtain ⟨front, rfl⟩ := List.getLast?_eq_some_iff.mp e
    have lt : p < x := by simpa [follows] using last
    rcases List.mem_append.mp mem with inner | tail
    · exact List.lt_trans ((List.pairwise_append.mp ordered).2.2 y inner p (by simp)) lt
    · rw [List.mem_singleton.mp tail]; exact lt

theorem extended {ids : List Bytes} {x : Bytes} (ordered : ids.Pairwise (· < ·))
    (last : follows ids x = true) : (ids ++ [x]).Pairwise (· < ·) := by
  refine List.pairwise_append.mpr ⟨ordered, by simp, fun y mem z hz => ?_⟩
  rw [List.mem_singleton.mp hz]
  exact follows_all ordered last y mem

section Sets

/-- Ascending members model a persistent set. Its last member is the
largest and insertion adds exactly the new ID. -/
theorem last_largest (ids : List Bytes) (p : Bytes) (ordered : ids.Pairwise (· < ·))
    (last : ids.getLast? = some p) : p ∈ ids ∧ ∀ y ∈ ids, y = p ∨ y < p := by
  obtain ⟨front, rfl⟩ := List.getLast?_eq_some_iff.mp last
  refine ⟨by simp, fun y mem => ?_⟩
  rcases List.mem_append.mp mem with inner | tail
  · exact .inr ((List.pairwise_append.mp ordered).2.2 y inner p (by simp))
  · exact .inl (List.mem_singleton.mp tail)

theorem place_mem (x y : Bytes) (ids : List Bytes) : y ∈ place x ids ↔ y = x ∨ y ∈ ids := by
  induction ids with
  | nil => simp [place]
  | cons z zs ih =>
    rw [place]
    cases c : compare x z with
    | lt => simp
    | eq => simp [(GroupLeaf.compare_eq x z).mp c]
    | gt => simp [ih, or_left_comm]

theorem place_ordered (x : Bytes) (ids : List Bytes) (ordered : ids.Pairwise (· < ·)) :
    (place x ids).Pairwise (· < ·) := by
  induction ids with
  | nil => simp [place]
  | cons z zs ih =>
    obtain ⟨low, rest⟩ := List.pairwise_cons.mp ordered
    rw [place]
    cases c : compare x z with
    | lt =>
      have lt := (GroupLeaf.compare_lt x z).mp c
      refine List.pairwise_cons.mpr ⟨fun y mem => ?_, ordered⟩
      rcases List.mem_cons.mp mem with rfl | inner
      · exact lt
      · exact List.lt_trans lt (low y inner)
    | eq => exact ordered
    | gt =>
      have lt : z < x := by
        rw [← GroupLeaf.compare_lt, Std.OrientedOrd.eq_swap (a := z), c]; rfl
      refine List.pairwise_cons.mpr ⟨fun y mem => ?_, ih rest⟩
      rcases (place_mem x y zs).mp mem with rfl | inner
      · exact lt
      · exact low y inner

theorem place_last (x : Bytes) (ids : List Bytes) (above : ∀ y ∈ ids, y < x) :
    place x ids = ids ++ [x] := by
  induction ids with
  | nil => rfl
  | cons z zs ih =>
    have gt : compare x z = .gt := by
      rw [Std.OrientedOrd.eq_swap (a := x), (GroupLeaf.compare_lt z x).mpr (above z (by simp))]; rfl
    rw [place, gt]
    simp [ih fun y mem => above y (by simp [mem])]

end Sets

section Steps

variable {d : Policy} {cap : Nat} (h : Host) (i : Nat) (s : State) (x : Bytes)

theorem perform_append (before after : List Action) :
    perform h i s (before ++ after) =
      match perform h i s before with
      | .error e => .error e
      | .ok t => perform h i t after := by
  induction before generalizing s with
  | nil => rfl
  | cons a as ih =>
    simp only [List.cons_append, perform]
    cases act h i s a with
    | error => rfl
    | ok t => exact ih t

theorem cancelled (f : Callback) (stop : h.poll i = false) :
    lend h f i s x = .error .cancelled := by simp [lend, stop]

/-- The complete order of decisions and workspace actions for one ID of a
result vector. Later checks do not run after an earlier one fails. -/
theorem list_order (exact : Exact d cap) :
    lend h (list d h cap) i s x =
      if h.poll i = false then .error .cancelled
      else if follows s.ids x = false then .error .unordered
      else if cap ≤ s.ids.length then .error .budget
      else perform h i s ((if s.ids.length = s.slots
        then growth h s.slots (d.grow s.slots cap) else []) ++ [.reserve (h.text x), .push x]) := by
  have f : (s.ids.getLast?.any fun p => decide (p ≥ x)) = !follows s.ids x := by
    unfold follows
    cases s.ids.getLast? with
    | none => rfl
    | some p => by_cases k : p < x <;> simp [k, ← List.not_lt]
  unfold lend list
  rw [exact.append]
  simp only [rust, f]
  cases h.poll i <;> cases follows s.ids x <;> simp
  by_cases full : cap ≤ s.ids.length <;> simp [full]
  by_cases grown : s.ids.length = s.slots <;> simp [grown]

/-- A set has the same decision order and a single reservation before the
insertion. -/
theorem set_order (exact : Exact d cap) :
    lend h (collect d h cap) i s x =
      if h.poll i = false then .error .cancelled
      else if follows s.ids x = false then .error .unordered
      else if cap ≤ s.ids.length then .error .budget
      else perform h i s [.reserve (h.node x), .insert x] := by
  have f : (s.ids.getLast?.any fun p => decide (p ≥ x)) = !follows s.ids x := by
    unfold follows
    cases s.ids.getLast? with
    | none => rfl
    | some p => by_cases k : p < x <;> simp [k, ← List.not_lt]
  unfold lend collect
  rw [exact.insert _ _ _ (last_absent s.ids)]
  simp only [rust, f]
  cases h.poll i <;> cases follows s.ids x <;> simp
  by_cases full : cap ≤ s.ids.length <;> simp [full]

theorem unordered (exact : Exact d cap) (poll : h.poll i = true)
    (bad : follows s.ids x = false) :
    lend h (list d h cap) i s x = .error .unordered ∧
    lend h (collect d h cap) i s x = .error .unordered := by
  simp [list_order h i s x exact, set_order h i s x exact, poll, bad]

theorem at_capacity (exact : Exact d cap) (poll : h.poll i = true)
    (good : follows s.ids x = true) (full : cap ≤ s.ids.length) :
    lend h (list d h cap) i s x = .error .budget ∧
    lend h (collect d h cap) i s x = .error .budget := by
  simp [list_order h i s x exact, set_order h i s x exact, poll, good, full]

/-- With one retained ID, no free slot and the same ID again, a stored
leaf reports its limit. The primary directory reports corruption. -/
theorem leaf_contrast (exact : Exact d 1) (poll : h.poll i = true) (b : Fin 256)
    (leaf : GroupLeaf.Source.Stream) (alive : leaf.poll i = true) (n base live peak : Nat) :
    GroupLeaf.Source.walk GroupLeaf.Source.makoto leaf false none 1 base i ⟨[b.val], n⟩ [b.val] =
      .error .budget ∧
    lend h (list d h 1) i ⟨[[b]], 1, 1, live, peak⟩ [b] = .error .unordered := by
  constructor
  · exact GroupLeaf.at_capacity _ _ _ _ _ _ _ _ _ alive rfl (Nat.le_refl 1)
  · exact (unordered h i _ _ exact poll (by simp [follows, List.lt_irrefl])).1

theorem reserve_ok {n : Nat} {t : State} (ok : reserve h i s n = .ok t) :
    t = { s with live := s.live + n, peak := max s.peak (s.live + n) } := by
  unfold reserve at ok
  split at ok
  · contradiction
  · split at ok
    · rename_i above
      split at ok
      · contradiction
      · injection ok with ok
        rw [← ok, Nat.max_eq_right (Nat.le_of_lt above)]
    · rename_i below
      injection ok with ok
      rw [← ok, Nat.max_eq_left (Nat.le_of_not_lt below)]

theorem priced {cost : Except Failure Nat} {t : State} (ok : act h i s (.reserve cost) = .ok t) :
    ∃ n, cost = .ok n ∧ t = { s with live := s.live + n, peak := max s.peak (s.live + n) } := by
  cases cost with
  | error => simp [act] at ok
  | ok n => exact ⟨n, rfl, reserve_ok h i s ok⟩

end Steps

section Ledger

def charge : Except Failure Nat → Nat
  | .ok n => n
  | .error _ => 0

def total (cost : Bytes → Except Failure Nat) (ids : List Bytes) : Nat :=
  (ids.map fun x => charge (cost x)).sum

theorem total_append (cost : Bytes → Except Failure Nat) (ids : List Bytes) (x : Bytes) :
    total cost (ids ++ [x]) = total cost ids + charge (cost x) := by
  simp [total]

/-- Accounted contents of a result vector between two callbacks. -/
structure Held (h : Host) (cap base : Nat) (s : State) : Prop where
  ordered : s.ids.Pairwise (· < ·)
  size : s.ids.length ≤ s.slots
  slots : s.slots ≤ cap
  capacity : s.capacity = s.slots
  buffer : ∃ n, h.buffer s.slots = .ok n
  live : s.live = base + charge (h.buffer s.slots) + total h.text s.ids
  peak : s.live ≤ s.peak

/-- Accounted contents of a candidate set between two callbacks. -/
structure Kept (h : Host) (cap base : Nat) (s : State) : Prop where
  ordered : s.ids.Pairwise (· < ·)
  size : s.ids.length ≤ cap
  live : s.live = base + total h.node s.ids
  peak : s.live ≤ s.peak

variable {d : Policy} {cap base : Nat} (h : Host) (i : Nat) (s : State) (x : Bytes)

/-- Growth can fail only when pricing or reserving the new buffer. The
request is exactly the next size, releasing the old buffer cannot fail and
the recorded peak covers both buffers with all retained strings. -/
theorem growth_exact (next : Nat) (held : Held h cap base s) (floor : h.floor ≤ base)
    (full : s.ids.length = s.slots) (room : s.slots < next) :
    perform h i s (growth h s.slots next) =
      match act h i s (.reserve (h.buffer next)) with
      | .error e => .error e
      | .ok t => .ok { t with
          slots := next, capacity := next, live := t.live - charge (h.buffer s.slots) } := by
  obtain ⟨old, price⟩ := held.buffer
  have live := held.live
  simp only [growth, perform]
  cases r : act h i s (.reserve (h.buffer next)) with
  | error => rfl
  | ok t =>
    obtain ⟨n, _, rfl⟩ := priced h i s r
    rw [price] at live ⊢
    simp only [charge] at live
    have size : max s.capacity (s.ids.length + (next - s.slots)) = next := by
      rw [held.capacity, full]; omega
    simp only [act, release, charge, size]
    rw [if_pos (by omega)]

theorem growth_peak (next : Nat) (t : State) (held : Held h cap base s) (floor : h.floor ≤ base)
    (full : s.ids.length = s.slots) (room : s.slots < next)
    (ok : perform h i s (growth h s.slots next) = .ok t) :
    ∃ n, h.buffer next = .ok n ∧ t.slots = next ∧ t.capacity = next ∧ t.ids = s.ids ∧
      base + charge (h.buffer s.slots) + n + total h.text s.ids ≤ t.peak ∧
      s.peak ≤ t.peak ∧ t.live = base + n + total h.text s.ids := by
  rw [growth_exact h i s next held floor full room] at ok
  cases r : act h i s (.reserve (h.buffer next)) with
  | error => simp [r] at ok
  | ok u =>
    obtain ⟨n, price, rfl⟩ := priced h i s r
    rw [r] at ok
    injection ok with ok
    subst t
    have live := held.live
    exact ⟨n, price, rfl, rfl, rfl, by simp only; omega, by simp only; omega, by simp only; omega⟩

/-- State in which a result vector reserves its next string. -/
def ready (d : Policy) (h : Host) (cap i : Nat) (s : State) : Except Failure State :=
  if s.ids.length = s.slots then perform h i s (growth h s.slots (d.grow s.slots cap)) else .ok s

theorem grown (exact : Exact d cap) (fits : cap ≤ maxWord) :
    d.grow s.slots cap = grow s.slots cap := by
  rw [exact.grow]
  exact (grow_eq _ _ fits).symm

/-- After any growth there is an unused slot for the push. -/
theorem ready_held {t : State} (exact : Exact d cap) (fits : cap ≤ maxWord)
    (held : Held h cap base s) (floor : h.floor ≤ base) (room : s.ids.length < cap)
    (ok : ready d h cap i s = .ok t) :
    Held h cap base t ∧ t.ids = s.ids ∧ t.ids.length < t.capacity ∧ s.peak ≤ t.peak := by
  unfold ready at ok
  split at ok
  · rename_i full
    rw [grown s exact fits] at ok
    have above := grow_exceeds s.slots cap (by omega)
    obtain ⟨n, price, slots, capacity, ids, both, peak, live⟩ :=
      growth_peak h i s _ t held floor full above ok
    refine ⟨⟨ids ▸ held.ordered, ?_, ?_, ?_, ⟨n, slots ▸ price⟩, ?_, by omega⟩, ids, ?_, peak⟩
    · rw [ids, slots]; omega
    · rw [slots]; exact grow_le _ _
    · rw [capacity, slots]
    · rw [slots, price, ids]; exact live
    · rw [ids, capacity]; omega
  · injection ok with ok
    subst t
    have := held.size
    exact ⟨held, rfl, by rw [held.capacity]; omega, Nat.le_refl _⟩

/-- The same step written as its successive fallible stages. -/
theorem list_stages (exact : Exact d cap) (poll : h.poll i = true)
    (good : follows s.ids x = true) (room : s.ids.length < cap) :
    lend h (list d h cap) i s x =
      match ready d h cap i s with
      | .error e => .error e
      | .ok t =>
        match act h i t (.reserve (h.text x)) with
        | .error e => .error e
        | .ok u => .ok { u with ids := u.ids ++ [x] } := by
  rw [list_order h i s x exact, if_neg (by simp [poll]), if_neg (by simp [good]),
    if_neg (Nat.not_le.mpr room), perform_append]
  have r : perform h i s (if s.ids.length = s.slots then
      growth h s.slots (d.grow s.slots cap) else []) = ready d h cap i s := by
    unfold ready
    split <;> rfl
  rw [r]
  cases ready d h cap i s with
  | error => rfl
  | ok t =>
    simp only [perform]
    cases act h i t (.reserve (h.text x)) <;> rfl

theorem list_step {t : State} (exact : Exact d cap) (fits : cap ≤ maxWord)
    (held : Held h cap base s) (floor : h.floor ≤ base)
    (ok : lend h (list d h cap) i s x = .ok t) :
    Held h cap base t ∧ t.ids = s.ids ++ [x] := by
  have order := list_order h i s x exact
  rw [ok] at order
  cases poll : h.poll i with
  | false => simp [poll] at order
  | true =>
    cases good : follows s.ids x with
    | false => simp [poll, good] at order
    | true =>
      by_cases full : cap ≤ s.ids.length
      · simp [poll, good, full] at order
      have room := Nat.lt_of_not_le full
      rw [list_stages h i s x exact poll good room] at ok
      cases r : ready d h cap i s with
      | error => simp [r] at ok
      | ok u =>
        obtain ⟨inv, ids, free, _⟩ := ready_held h i s exact fits held floor room r
        cases c : act h i u (.reserve (h.text x)) with
        | error => simp [r, c] at ok
        | ok v =>
          obtain ⟨n, price, rfl⟩ := priced h i u c
          simp only [r, c, Except.ok.injEq] at ok
          subst t
          have live := inv.live
          have cap := inv.capacity
          refine ⟨⟨?_, ?_, inv.slots, inv.capacity, inv.buffer, ?_, ?_⟩, by simp [ids]⟩
          · exact extended inv.ordered (ids ▸ good)
          · simp only [List.length_append, List.length_singleton]; omega
          · simp only [total_append, price, show charge (.ok n) = n from rfl]; omega
          · simp only; omega

theorem set_step {t : State} (exact : Exact d cap) (held : Kept h cap base s)
    (ok : lend h (collect d h cap) i s x = .ok t) :
    Kept h cap base t ∧ t.ids = s.ids ++ [x] := by
  rw [set_order h i s x exact] at ok
  cases poll : h.poll i with
  | false => simp [poll] at ok
  | true =>
    cases good : follows s.ids x with
    | false => simp [poll, good] at ok
    | true =>
      by_cases full : cap ≤ s.ids.length
      · simp [poll, good, full] at ok
      rw [if_neg (by simp [poll]), if_neg (by simp [good]), if_neg full] at ok
      simp only [perform] at ok
      cases c : act h i s (.reserve (h.node x)) with
      | error => simp [c] at ok
      | ok u =>
        obtain ⟨n, price, rfl⟩ := priced h i s c
        rw [c] at ok
        simp only [act, Except.ok.injEq] at ok
        subst t
        have live := held.live
        have ids := place_last x s.ids (follows_all held.ordered good)
        refine ⟨⟨?_, ?_, ?_, ?_⟩, ids⟩
        · simp only [ids]; exact extended held.ordered good
        · simp only [ids, List.length_append, List.length_singleton]; omega
        · simp only [ids, total_append, price, show charge (.ok n) = n from rfl]; omega
        · simp only; omega

/-- A failed step reports its earliest cause. The release of the old
buffer and the panic arms never appear. -/
theorem list_failure (e : Failure) (exact : Exact d cap)
    (failed : lend h (list d h cap) i s x = .error e) :
    (h.poll i = false ∧ e = .cancelled) ∨
    (h.poll i = true ∧ follows s.ids x = false ∧ e = .unordered) ∨
    (h.poll i = true ∧ follows s.ids x = true ∧ cap ≤ s.ids.length ∧ e = .budget) ∨
    (h.poll i = true ∧ follows s.ids x = true ∧ s.ids.length < cap ∧
      (ready d h cap i s = .error e ∨
        ∃ t, ready d h cap i s = .ok t ∧ act h i t (.reserve (h.text x)) = .error e)) := by
  have order := list_order h i s x exact
  rw [failed] at order
  cases poll : h.poll i with
  | false => simp [poll] at order; exact .inl ⟨rfl, order⟩
  | true =>
    cases good : follows s.ids x with
    | false => simp [poll, good] at order; exact .inr (.inl ⟨rfl, rfl, order⟩)
    | true =>
      by_cases full : cap ≤ s.ids.length
      · simp [poll, good, full] at order
        exact .inr (.inr (.inl ⟨rfl, rfl, full, order⟩))
      have room := Nat.lt_of_not_le full
      refine .inr (.inr (.inr ⟨rfl, rfl, room, ?_⟩))
      rw [list_stages h i s x exact poll good room] at failed
      cases r : ready d h cap i s with
      | error =>
        simp only [r, Except.error.injEq] at failed
        exact .inl (congrArg _ failed)
      | ok t =>
        refine .inr ⟨t, rfl, ?_⟩
        cases c : act h i t (.reserve (h.text x)) with
        | error => simp only [r, c, Except.error.injEq] at failed; rw [failed]
        | ok => simp [r, c] at failed

/-- With accounted contents, growth fails only on the new buffer. -/
theorem ready_failure (e : Failure) (exact : Exact d cap) (fits : cap ≤ maxWord)
    (held : Held h cap base s) (floor : h.floor ≤ base) (room : s.ids.length < cap)
    (failed : ready d h cap i s = .error e) :
    s.ids.length = s.slots ∧ act h i s (.reserve (h.buffer (grow s.slots cap))) = .error e := by
  unfold ready at failed
  split at failed
  · rename_i full
    rw [grown s exact fits,
      growth_exact h i s _ held floor full (grow_exceeds _ _ (by omega))] at failed
    refine ⟨full, ?_⟩
    cases r : act h i s (.reserve (h.buffer (grow s.slots cap))) with
    | error => simp only [r, Except.error.injEq] at failed; rw [failed]
    | ok => simp [r] at failed
  · contradiction

/-- A refused candidate set step has no buffer stage. -/
theorem set_failure (e : Failure) (exact : Exact d cap)
    (failed : lend h (collect d h cap) i s x = .error e) :
    (h.poll i = false ∧ e = .cancelled) ∨
    (h.poll i = true ∧ follows s.ids x = false ∧ e = .unordered) ∨
    (h.poll i = true ∧ follows s.ids x = true ∧ cap ≤ s.ids.length ∧ e = .budget) ∨
    (h.poll i = true ∧ follows s.ids x = true ∧ s.ids.length < cap ∧
      act h i s (.reserve (h.node x)) = .error e) := by
  rw [set_order h i s x exact] at failed
  cases poll : h.poll i with
  | false => simp [poll] at failed; exact .inl ⟨rfl, failed.symm⟩
  | true =>
    cases good : follows s.ids x with
    | false => simp [poll, good] at failed; exact .inr (.inl ⟨rfl, rfl, failed.symm⟩)
    | true =>
      by_cases full : cap ≤ s.ids.length
      · simp [poll, good, full] at failed
        exact .inr (.inr (.inl ⟨rfl, rfl, full, failed.symm⟩))
      refine .inr (.inr (.inr ⟨rfl, rfl, Nat.lt_of_not_le full, ?_⟩))
      rw [if_neg (by simp [poll]), if_neg (by simp [good]), if_neg full] at failed
      simp only [perform] at failed
      cases c : act h i s (.reserve (h.node x)) with
      | error => rw [c] at failed; exact failed
      | ok => rw [c] at failed; simp [act] at failed

end Ledger

section Directories

variable {d : Policy} {cap base : Nat} (h : Host)

/-- Every successful callback keeps its accounting and appends its ID. -/
def Keeps (h : Host) (f : Callback) (good : State → Prop) : Prop :=
  ∀ i s x t, good s → lend h f i s x = .ok t → good t ∧ t.ids = s.ids ++ [x]

theorem list_keeps (exact : Exact d cap) (fits : cap ≤ maxWord) (floor : h.floor ≤ base) :
    Keeps h (list d h cap) (Held h cap base) :=
  fun i s x _ held ok => list_step h i s x exact fits held floor ok

theorem set_keeps (exact : Exact d cap) : Keeps h (collect d h cap) (Kept h cap base) :=
  fun i s x _ held ok => set_step h i s x exact held ok

variable {f : Callback} {good : State → Prop}

/-- A completed walk retains precisely the lent IDs in their order. -/
theorem walk_success (keeps : Keeps h f good) (xs : List Bytes) (i : Nat) (s t : State)
    (held : good s) (ok : walk h f i s xs = .ok t) : good t ∧ t.ids = s.ids ++ xs := by
  induction xs generalizing i s with
  | nil =>
    injection ok with ok
    subst t
    exact ⟨held, by simp⟩
  | cons x xs ih =>
    rw [walk] at ok
    cases step : lend h f i s x with
    | error => simp [step] at ok
    | ok u =>
      obtain ⟨next, ids⟩ := keeps _ _ _ _ held step
      rw [step] at ok
      obtain ⟨last, all⟩ := ih _ _ next ok
      exact ⟨last, by simp [all, ids]⟩

theorem selected_success (exact : Exact d cap) (keeps : Keeps h f good) (s t : State)
    (primary : Rows Bool) (logical : Rows Unit) (held : good s)
    (ok : selected d h f s primary logical = .ok t) :
    good t ∧ ((primary.status = .ok true ∧ t.ids = s.ids ++ primary.ids) ∨
      (primary.ids = [] ∧ primary.status = .ok false ∧ logical.status = .ok () ∧
        t.ids = s.ids ++ logical.ids)) := by
  unfold selected at ok
  cases first : walk h f 0 s primary.ids with
  | error => simp [first] at ok
  | ok u =>
    obtain ⟨next, ids⟩ := walk_success h keeps _ _ _ _ held first
    cases status : primary.status with
    | error => simp [first, status] at ok
    | ok available =>
      simp only [first, status, exact.finish, rust] at ok
      cases available with
      | true =>
        simp only [↓reduceIte, Except.ok.injEq] at ok
        subst u
        exact ⟨next, .inl ⟨rfl, ids⟩⟩
      | false =>
        cases rows : primary.ids with
        | cons => simp [rows] at ok
        | nil =>
          simp only [rows, List.isEmpty_nil, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
            List.length_nil] at ok
          cases second : walk h f 0 u logical.ids with
          | error => simp [second] at ok
          | ok v =>
            obtain ⟨done, more⟩ := walk_success h keeps _ _ _ _ next second
            cases last : logical.status with
            | error => simp [second, last] at ok
            | ok =>
              simp only [second, last, Except.ok.injEq] at ok
              subst v
              exact ⟨done, .inr ⟨rfl, rfl, rfl, by simp [more, ids, rows]⟩⟩

/-- Declining after any accepted ID is corruption. -/
theorem selected_partial (exact : Exact d cap) (s t : State) (primary : Rows Bool)
    (logical : Rows Unit) (seen : primary.ids ≠ []) (done : walk h f 0 s primary.ids = .ok t)
    (declined : primary.status = .ok false) :
    selected d h f s primary logical = .error .incomplete := by
  simp [selected, done, declined, exact.finish, rust, seen]

/-- Declining before the first ID gives the logical rows the same callback
and an untouched state. -/
theorem selected_fallback (exact : Exact d cap) (s : State) (primary : Rows Bool)
    (logical : Rows Unit) (empty : primary.ids = []) (declined : primary.status = .ok false) :
    selected d h f s primary logical =
      match walk h f 0 s logical.ids with
      | .error e => .error e
      | .ok t =>
        match logical.status with
        | .error e => .error e
        | .ok () => .ok t := by
  simp only [selected, empty, walk, declined, exact.finish, rust]
  rfl

theorem selected_error (s : State) (primary : Rows Bool) (logical : Rows Unit) (e : Failure)
    (failed : walk h f 0 s primary.ids = .error e ∨
      (∃ t, walk h f 0 s primary.ids = .ok t) ∧ primary.status = .error e) :
    selected d h f s primary logical = .error e := by
  rcases failed with walked | ⟨⟨t, walked⟩, ended⟩
  · simp [selected, walked]
  · simp [selected, walked, ended]

theorem start_held (peak : Nat) (empty : h.buffer 0 = .ok 0) (above : base ≤ peak) :
    Held h cap base (start base peak) :=
  ⟨.nil, Nat.le_refl _, Nat.zero_le _, rfl, ⟨0, empty⟩,
    by simp [start, empty, charge, total], above⟩

theorem start_kept (peak : Nat) (above : base ≤ peak) : Kept h cap base (start base peak) :=
  ⟨.nil, Nat.zero_le _, by simp [start, total], above⟩

/-- Selected IDs of a successful unfiltered request. They are strictly
increasing, distinct and within the limit. The retained bytes are one
buffer and one string per ID. -/
theorem all_success (exact : Exact d cap) (fits : cap ≤ maxWord) (floor : h.floor ≤ base)
    (empty : h.buffer 0 = .ok 0) (peak : Nat) (above : base ≤ peak) (primary : Rows Bool)
    (logical : Option (Rows Unit)) (ids : List Bytes) (bytes : Nat)
    (ok : all d h cap base peak primary logical = .ok (some (ids, bytes))) :
    ids.Pairwise (· < ·) ∧ ids.Nodup ∧ ids.length ≤ cap ∧
    (∃ slots, ids.length ≤ slots ∧ slots ≤ cap ∧
      bytes = charge (h.buffer slots) + total h.text ids) ∧
    ((primary.status = .ok true ∧ ids = primary.ids) ∨
      ∃ rows, logical = some rows ∧ primary.ids = [] ∧ primary.status = .ok false ∧
        rows.status = .ok () ∧ ids = rows.ids) := by
  have keeps := list_keeps h exact fits floor
  have init := start_held (cap := cap) h peak empty above
  have close (t : State) (held : Held h cap base t) : t.ids.Pairwise (· < ·) ∧ t.ids.Nodup ∧
      t.ids.length ≤ cap ∧ ∃ slots, t.ids.length ≤ slots ∧ slots ≤ cap ∧
        t.live - base = charge (h.buffer slots) + total h.text t.ids := by
    refine ⟨held.ordered, held.ordered.imp fun lt eq => ?_, Nat.le_trans held.size held.slots,
      t.slots, held.size, held.slots, by have := held.live; omega⟩
    subst eq
    exact List.lt_irrefl _ lt
  unfold all at ok
  cases logical with
  | some rows =>
    cases run : selected d h (list d h cap) (start base peak) primary rows with
    | error => simp [run] at ok
    | ok t =>
      obtain ⟨held, source⟩ := selected_success h exact keeps _ _ _ _ init run
      simp only [run, Except.ok.injEq, Option.some.injEq, Prod.mk.injEq] at ok
      obtain ⟨rfl, rfl⟩ := ok
      obtain ⟨a, b, c, e⟩ := close t held
      refine ⟨a, b, c, e, ?_⟩
      rcases source with ⟨status, same⟩ | ⟨none, status, last, same⟩
      · exact .inl ⟨status, same⟩
      · exact .inr ⟨rows, rfl, none, status, last, same⟩
  | none =>
    cases run : walk h (list d h cap) 0 (start base peak) primary.ids with
    | error => simp [run] at ok
    | ok t =>
      obtain ⟨held, same⟩ := walk_success h keeps _ _ _ _ init run
      cases status : primary.status with
      | error => simp [run, status] at ok
      | ok available =>
        simp only [run, status, exact.finish, rust] at ok
        cases available with
        | false => cases kept : t.ids <;> simp [kept] at ok
        | true =>
          simp only [↓reduceIte, Except.ok.injEq, Option.some.injEq, Prod.mk.injEq] at ok
          obtain ⟨rfl, rfl⟩ := ok
          obtain ⟨a, b, c, e⟩ := close t held
          exact ⟨a, b, c, e, .inl ⟨rfl, same⟩⟩

/-- Only a source that declines before lending anything continues with the
stored postings, and only without logical row roots. -/
theorem all_declined (exact : Exact d cap) (fits : cap ≤ maxWord) (floor : h.floor ≤ base)
    (empty : h.buffer 0 = .ok 0) (peak : Nat) (above : base ≤ peak) (primary : Rows Bool)
    (logical : Option (Rows Unit)) :
    all d h cap base peak primary logical = .ok none ↔
      logical = none ∧ primary.ids = [] ∧ primary.status = .ok false := by
  have keeps := list_keeps h exact fits floor
  have init := start_held (cap := cap) h peak empty above
  unfold all
  cases logical with
  | some rows =>
    cases run : selected d h (list d h cap) (start base peak) primary rows <;> simp [run]
  | none =>
    cases run : walk h (list d h cap) 0 (start base peak) primary.ids with
    | error =>
      simp only [reduceCtorEq, true_and, false_iff, not_and]
      intro none
      simp [none, walk] at run
    | ok t =>
      have same : t.ids = primary.ids := (walk_success h keeps _ _ _ _ init run).2
      cases status : primary.status with
      | error => simp
      | ok available =>
        simp only [exact.finish, rust, same]
        cases available <;> cases primary.ids <;> simp

theorem all_partial (exact : Exact d cap) (fits : cap ≤ maxWord) (floor : h.floor ≤ base)
    (empty : h.buffer 0 = .ok 0) (peak : Nat) (above : base ≤ peak) (primary : Rows Bool)
    (logical : Option (Rows Unit)) (t : State) (seen : primary.ids ≠ [])
    (done : walk h (list d h cap) 0 (start base peak) primary.ids = .ok t)
    (declined : primary.status = .ok false) :
    all d h cap base peak primary logical = .error .incomplete := by
  unfold all
  cases logical with
  | some rows => simp [selected_partial h exact _ _ _ rows seen done declined]
  | none =>
    have same : t.ids = primary.ids :=
      (walk_success h (list_keeps h exact fits floor) _ _ _ _ (start_held h peak empty above) done).2
    simp [done, declined, exact.finish, rust, same, seen]

/-- The restriction comes first, then the installed directory, then the
collection's own IDs. No combination reaches the panic arm. -/
theorem fallback_domain (exact : Exact d cap) (peak : Nat) (own : List Bytes)
    (constant : Except Failure Bool) (primary : Rows Bool) :
    (∀ ids logical, fallback d h cap base peak (some ids) own constant primary logical =
      .ok (some ids)) ∧
    fallback d h cap base peak none own constant primary none = .ok (some own) ∧
    ∀ rows, fallback d h cap base peak none own constant primary (some rows) =
      match constant with
      | .error e => .error e
      | .ok true => .ok none
      | .ok false =>
        match selected d h (collect d h cap) (start base peak) primary rows with
        | .error e => .error e
        | .ok t => .ok (some t.ids) := by
  refine ⟨fun ids logical => ?_, ?_, fun rows => ?_⟩ <;>
    simp only [fallback, exact.domain] <;> rfl

theorem directory_success (exact : Exact d cap) (peak : Nat) (above : base ≤ peak)
    (own ids : List Bytes) (primary : Rows Bool) (rows : Rows Unit)
    (ok : fallback d h cap base peak none own (.ok false) primary (some rows) = .ok (some ids)) :
    ids.Pairwise (· < ·) ∧ ids.length ≤ cap ∧
    ((primary.status = .ok true ∧ ids = primary.ids) ∨
      (primary.ids = [] ∧ primary.status = .ok false ∧ rows.status = .ok () ∧ ids = rows.ids)) := by
  rw [(fallback_domain h exact peak own _ primary).2.2 rows] at ok
  cases run : selected d h (collect d h cap) (start base peak) primary rows with
  | error => simp [run] at ok
  | ok t =>
    obtain ⟨held, source⟩ :=
      selected_success h exact (set_keeps h exact) _ _ _ _ (start_kept h peak above) run
    simp only [run, Except.ok.injEq, Option.some.injEq] at ok
    subst ids
    exact ⟨held.ordered, held.size, source⟩

end Directories

section Selection

variable (mask : UInt8) (h : Host) (cap base peak : Nat) (fits : cap ≤ maxWord)
include fits

theorem list_eq : list (choose mask) h cap = list rust h cap := by
  have exact := exact_choose mask cap fits
  funext s x
  simp only [list, exact.append, exact.grow]

theorem set_eq : collect (choose mask) h cap = collect rust h cap := by
  have exact := exact_choose mask cap fits
  funext s x
  simp only [collect, exact.insert _ _ _ (last_absent s.ids)]

theorem selected_eq (f : Callback) (s : State) (primary : Rows Bool) (logical : Rows Unit) :
    selected (choose mask) h f s primary logical = selected rust h f s primary logical := by
  simp only [selected, (exact_choose mask cap fits).finish]

/-- Every selector mask returns the same IDs, retained bytes and errors as
the Rust policy in both callers. -/
theorem results_eq (primary : Rows Bool) (logical : Option (Rows Unit))
    (restricted : Option (List Bytes)) (own : List Bytes) (constant : Except Failure Bool) :
    all (choose mask) h cap base peak primary logical =
      all rust h cap base peak primary logical ∧
    fallback (choose mask) h cap base peak restricted own constant primary logical =
      fallback rust h cap base peak restricted own constant primary logical := by
  have exact := exact_choose mask cap fits
  constructor
  · simp only [all, list_eq mask h cap fits, selected_eq mask h cap fits, exact.finish]
  · simp only [fallback, set_eq mask h cap fits, selected_eq mask h cap fits, exact.domain]

end Selection

end Kasumi.GroupPrimary
