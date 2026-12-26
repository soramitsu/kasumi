import Kasumi.GroupPosting
import Kasumi.GroupRefillSource

namespace Kasumi.GroupRefill
open Source

theorem inline_eq (slot capacity : UInt64) (order : UInt8) :
    inlineFull slot capacity = full slot.toNat capacity.toNat ∧
    inlineResume order = (resume order.toNat == 1) := by
  constructor
  · simp [inlineFull, full, UInt64.lt_iff_toNat_lt, ← UInt64.toNat_inj, UInt64.toNat_add]
    by_cases ok : slot.toNat < capacity.toNat
    · have lt := capacity.toNat_lt
      rw [Nat.mod_eq_of_lt (by omega)]
    · simp [ok]
  · rw [Bool.eq_iff_iff]
    simp [inlineResume, resume, ← UInt8.toNat_inj]

theorem full_iff (slot capacity : Nat) :
    makoto.isFull slot capacity ↔ slot + 1 = capacity := by
  simp [makoto, full]
  omega

theorem resume_iff (order : Ordering) :
    makoto.keep order ↔ order = .lt := by
  cases order <;> decide

theorem decisions_eq : makoto = rust := by
  have f : makoto.isFull = rust.isFull := by
    funext slot capacity
    rw [Bool.eq_iff_iff, full_iff]
    simp [rust]
  have k : makoto.keep = rust.keep := by
    funext order
    rw [Bool.eq_iff_iff, resume_iff]
    simp [rust]
  change Decisions.mk makoto.isFull makoto.keep = _
  rw [f, k]

/-- The host enumerates a bounded take. Its unguarded slot increment
cannot wrap even if the whole dictionary would fill a machine word. -/
theorem slot_bound {α : Type} (entries : List α) (slot : Nat)
    (reached : slot ∈ List.range (entries.take width).length) :
    slot < width ∧ slot + 1 < 2^64 ∧ (makoto.isFull slot width ↔ slot = 127) := by
  simp [width] at reached
  rw [full_iff]
  unfold width
  omega

theorem inline_policy (slot capacity : UInt64) (ord : Ordering) :
    (inlineFull slot capacity == 1) = rust.isFull slot.toNat capacity.toNat ∧
    inlineResume (tag ord) = rust.keep ord := by
  obtain ⟨f, r⟩ := inline_eq slot capacity (tag ord)
  rw [← decisions_eq, f, r]
  exact ⟨rfl, rfl⟩

/-- A successful constructor permits an ordinary machine increment
even when the slot is unrelated to the caller's page capacity. -/
theorem checked_slot (slot s : UInt64) (ok : checkedSlot slot = some s) :
    s = slot ∧ s.toNat + 1 < 2^64 ∧ (s + 1).toNat = s.toNat + 1 := by
  unfold checkedSlot at ok
  split at ok
  · rename_i lt
    simp at ok
    subst s
    simp [UInt64.lt_iff_toNat_lt] at lt
    have := slot.toNat_lt
    simp [UInt64.toNat_add]
    omega
  · contradiction

/-- Both native entry points agree with the tagged functions. This
includes a rejected maximum slot and zero capacity. -/
theorem native_eq (slot capacity : UInt64) (ord : Ordering) :
    nativeFull slot capacity = (inlineFull slot capacity == 1) ∧
    nativeResume ord = inlineResume (tag ord) := by
  obtain ⟨f, r⟩ := inline_policy slot capacity ord
  rw [f, r]
  constructor
  · unfold nativeFull
    cases ok : checkedSlot slot with
    | none =>
      simp [checkedSlot, UInt64.lt_iff_toNat_lt] at ok
      have := capacity.toNat_lt
      rw [Bool.eq_iff_iff]
      simp [rust]
      omega
    | some s =>
      obtain ⟨same, _, add⟩ := checked_slot _ _ ok
      rw [Bool.eq_iff_iff]
      simp [rust, ← UInt64.toNat_inj, add]
      rw [same]
  · rfl

/-- A reached index can be advanced even if the array length fills
a machine word. A guarded successor always fits its slot type. -/
theorem increments_fit (n i : Nat) (fits : n < 2^64) (reached : i < n)
    (slot capacity : UInt64) :
    i + 1 < 2^64 ∧ (slot < capacity → (slot + 1).toNat = slot.toNat + 1) := by
  refine ⟨by omega, ?_⟩
  intro guard
  have := capacity.toNat_lt
  rw [UInt64.lt_iff_toNat_lt] at guard
  simp [UInt64.toNat_add]
  omega

/-- A saturated difference of one implies a strict increase, so
neither zero capacity nor a maximum slot can give a false match. -/
theorem fresh_eq (n : Nat) (slot capacity : UInt64) :
    freshFull n slot capacity = (inlineFull slot capacity == 1) := by
  by_cases short : n < 4
  · rw [Bool.eq_iff_iff]
    simp [freshFull, short, inlineFull]
  · rw [(inline_policy slot capacity .eq).1, Bool.eq_iff_iff]
    simp [freshFull, short, rust]
    omega

/-- The initial endpoint is a multiple of the chosen width. -/
theorem block_divides (n : Nat) : blockWidth n ∣ n := by
  unfold blockWidth
  split
  · rename_i small
    rcases small with rfl | rfl <;> decide
  · split
    · rename_i large
      exact Nat.dvd_of_mod_eq_zero large.2
    · exact Nat.dvd_refl n

/-- Each reached endpoint steps back by a full block, preserving
    alignment without saturating the subtraction. -/
theorem block_bounds (n stop : Nat) (live : 0 < stop) (bounded : stop ≤ n)
    (aligned : blockWidth n ∣ stop) :
    stop - blockWidth n < stop ∧ stop - blockWidth n + blockWidth n = stop ∧
    blockWidth n ∣ stop - blockWidth n := by
  refine ⟨?_, Nat.sub_add_cancel (Nat.le_of_dvd live aligned),
    Nat.dvd_sub aligned (Nat.dvd_refl _)⟩
  unfold blockWidth
  split
  · omega
  · split <;> omega

/-- A block writes the answer for each pair in the half-open interval,
    preserving both the unvisited prefix and the completed suffix. -/
theorem check_until_at {n : Nat} (pairs : Vector (UInt64 × UInt64) n)
    (stop : Nat) (bounded : stop ≤ n) (i : Nat) (out : Vector Bool n)
    (j : Nat) (h : j < n) :
    (checkUntil pairs stop bounded i out)[j] =
      if i ≤ j ∧ j < stop then (inlineFull pairs[j].1 pairs[j].2 == 1) else out[j] := by
  fun_induction checkUntil pairs stop bounded i out with
  | case1 i out hi valid ih =>
    rw [ih, Vector.getElem_set valid h]
    by_cases same : i = j
    · subst j
      simp [hi, fresh_eq]
    · simp [same, show i + 1 ≤ j ↔ i ≤ j by omega]
  | case2 i out hi => rw [if_neg (by omega)]

/-- Even from an arbitrary starting endpoint, each lower position
    receives its own result and the suffix remains unchanged. -/
theorem check_from_at {n : Nat} (pairs : Vector (UInt64 × UInt64) n)
    (stop : Nat) (bounded : stop ≤ n) (out : Vector Bool n) (j : Nat) (h : j < n) :
    (checkFrom pairs stop bounded out)[j] =
      if j < stop then (inlineFull pairs[j].1 pairs[j].2 == 1) else out[j] := by
  fun_induction checkFrom pairs stop bounded out with
  | case1 stop bounded out live start ih =>
    rw [ih, check_until_at]
    split
    · rw [if_pos (by omega)]
    · simp [show start ≤ j by omega]
  | case2 stop bounded out live => rw [if_neg (by omega)]

theorem check_at {n : Nat} (pairs : Vector (UInt64 × UInt64) n) (i : Nat) (h : i < n) :
    (check pairs)[i] = (inlineFull pairs[i].1 pairs[i].2 == 1) := by
  simp [check, check_from_at, h]

theorem check_eq {n : Nat} (pairs : Vector (UInt64 × UInt64) n) :
    check pairs = pairs.map (fun (slot, capacity) => nativeFull slot capacity) := by
  apply Vector.ext
  intro i h
  rw [check_at, Vector.getElem_map]
  exact (native_eq _ _ .eq).1.symm

theorem lane_mask (p : UInt64 × UInt64) :
    (byteAt (lane p).toNat 7 >>> 7) = if p.2.toNat - p.1.toNat = 1 then 1 else 0 := by
  unfold lane
  split <;> decide

theorem lane_byte (p : UInt64 × UInt64) :
    ((byteAt (lane p).toNat 7 >>> 7) != 0) = (inlineFull p.1 p.2 == 1) := by
  rw [lane_mask, (inline_policy p.1 p.2 .eq).1]
  simp only [rust]
  split <;> rw [Bool.eq_iff_iff] <;> simp <;> omega

theorem neon_at {n : Nat} (pairs : Vector (UInt64 × UInt64) n) (size : n = 2 ∨ n = 4)
    (i : Nat) (h : i < n) :
    (neon pairs size)[i] = (inlineFull pairs[i].1 pairs[i].2 == 1) := by
  rcases size with rfl | rfl
  · have : i = 0 ∨ i = 1 := by omega
    rcases this with rfl | rfl
    · exact lane_byte pairs[0]
    · exact lane_byte pairs[1]
  · have : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 := by omega
    rcases this with rfl | rfl | rfl | rfl
    · exact lane_byte pairs[0]
    · exact lane_byte pairs[1]
    · exact lane_byte pairs[2]
    · exact lane_byte pairs[3]

/-- All lengths, with the architecture guard enabled or disabled. -/
theorem dispatch_eq {n : Nat} (enabled : Bool) (pairs : Vector (UInt64 × UInt64) n) :
    dispatch enabled pairs = pairs.map (fun (slot, capacity) => nativeFull slot capacity) := by
  unfold dispatch
  split
  · apply Vector.ext
    intro i h
    rw [neon_at, Vector.getElem_map]
    exact (native_eq _ _ .eq).1.symm
  · exact check_eq pairs

/-- No partial page saves a cursor. On a full page the comparison is
strict, so an exact multiple of the page width leaves no phantom tail. -/
theorem save_eq (after last n : Nat) (bounded : n ≤ width) :
    save makoto after last n =
      if n = width ∧ after + n < last then some (after + n, last) else none := by
  induction n with
  | zero => simp [save, width]
  | succ n ih =>
    have h : n ≠ width := by omega
    have prev := ih (by omega)
    simp only [h, false_and, ↓reduceIte] at prev
    unfold save at *
    rw [List.range_succ, List.foldl_append, prev]
    simp only [List.foldl_cons, List.foldl_nil, full_iff, resume_iff, Nat.compare_eq_lt]
    split <;> simp_all

variable {α : Type} {field : List α} {after last : Nat}

private theorem interval_length (h : last ≤ field.length) :
    (interval field after last).length = last - after := by
  simp [interval, Nat.min_eq_left h]

/-- Refill recovers exactly the page and bounds that an initial scan
over the remaining keys would retain, including the last selected key. -/
theorem refill_eq (after : Nat) (h : last ≤ field.length) :
    refill makoto field after last = initial field after last := by
  simp only [refill, initial, List.length_take, interval_length h,
    save_eq _ _ _ (Nat.min_le_left _ _)]
  by_cases more : after + width < last
  · simp [Nat.min_eq_left (show width ≤ last - after by omega), more]
  · have stop : ¬(min width (last - after) = width ∧ after + min width (last - after) < last) := by
      omega
    simp [stop, more]

theorem third_page (h : after + 257 ≤ field.length) :
    (refill makoto field (after + 128) (after + 256)).bounds = none ∧
    (refill makoto field (after + 128) (after + 257)).bounds =
      some (after + 256, after + 257) := by
  rw [refill_eq _ (by omega), refill_eq _ h]
  simp [initial, width, Nat.add_assoc]

/-- Unused slots occur only at the end. A saved cursor denotes a
nonempty range and all buffered slots must be occupied. -/
inductive Valid (field : List α) : Page α → List α → Prop
  | final (xs : List α) (padding : Nat) :
      Valid field ⟨xs.map some ++ List.replicate padding none, none⟩ xs
  | more (xs : List α) (after last : Nat) (lt : after < last) (le : last ≤ field.length) :
      Valid field ⟨xs.map some, some (after, last)⟩ (xs ++ interval field after last)

theorem initial_valid (after : Nat) (h : last ≤ field.length) :
    Valid field (initial field after last) (interval field after last) := by
  unfold initial pad
  split
  next more =>
    have len : ((interval field after last).take width).length = width := by
      rw [List.length_take, interval_length h, Nat.min_eq_left (by omega)]
    rw [len, Nat.sub_self, List.replicate_zero, List.append_nil]
    have valid := Valid.more ((interval field after last).take width) _ _ more h
    unfold interval at *
    rw [← List.drop_drop, List.take_append_drop] at valid
    exact valid
  next stop =>
    rw [List.take_of_length_le (show (interval field after last).length ≤ width by
      rw [interval_length h]; omega)]
    exact .final _ _

private theorem pop_valid {p : Page α} {xs : List α}
    (valid : Valid field p xs) (ready : p.slots = [] → p.bounds = none) :
    (pop p).1 = xs.head? ∧ Valid field (pop p).2 xs.tail := by
  cases valid with
  | final xs n =>
    cases xs with
    | nil =>
      cases n with
      | zero => exact ⟨rfl, .final [] 0⟩
      | succ n => exact ⟨rfl, .final [] n⟩
    | cons x xs => exact ⟨rfl, .final xs n⟩
  | more xs a b lt le =>
    cases xs with
    | nil => simp at ready
    | cons x xs => exact ⟨rfl, .more xs a b lt le⟩

theorem next_valid {p : Page α} {xs : List α} (valid : Valid field p xs) :
    (Source.next makoto field p).1 = xs.head? ∧
    Valid field (Source.next makoto field p).2 xs.tail := by
  cases valid with
  | final xs n =>
    have v : Valid field _ _ := Valid.final xs n
    cases xs with
    | nil =>
      cases n with
      | zero => exact pop_valid v (by simp)
      | succ n => exact pop_valid v (by simp)
    | cons x xs => exact pop_valid v (by simp)
  | more ys a b lt le =>
    cases ys with
    | cons x xs => exact ⟨rfl, .more xs a b lt le⟩
    | nil =>
      change (pop (refill makoto field a b)).1 = _ ∧
        Valid field (pop (refill makoto field a b)).2 _
      rw [refill_eq _ le]
      apply pop_valid (initial_valid a le)
      intro empty
      have n := congrArg List.length empty
      simp [initial, pad, width] at n
      have contra := n.2
      simp [n.1] at contra

/-- State after any number of next calls, including calls past the end. -/
def advance (d : Decisions) (field : List α) (p : Page α) : Nat → Page α
  | 0 => p
  | n + 1 => (Source.next d field (advance d field p n)).2

theorem advance_valid {p : Page α} {xs : List α} (valid : Valid field p xs) (n : Nat) :
    Valid field (advance makoto field p n) (xs.drop n) := by
  induction n with
  | zero => simpa [advance]
  | succ n ih =>
    simpa [advance] using (next_valid ih).2

/-- Both implementations yield the selected postings once and in order,
then return none at every later index. This includes the first entry on
the third page at index 256. -/
theorem posting_at (after n : Nat) (h : last ≤ field.length) :
    let p := initial field after last
    (Source.next makoto field (advance makoto field p n)).1 =
      (interval field after last)[n]? ∧
    (Source.next rust field (advance rust field p n)).1 =
      (interval field after last)[n]? := by
  have nth := (next_valid (advance_valid (initial_valid after h) n)).1
  rw [List.head?_drop] at nth
  rw [← decisions_eq]
  exact ⟨nth, nth⟩

def drain (field : List α) (p : Page α) : Nat → List α
  | 0 => []
  | n + 1 =>
    let (entry, page) := Source.next makoto field p
    match entry with
    | none => []
    | some x => x :: drain field page n

theorem drain_eq {p : Page α} {xs : List α} (n : Nat) (valid : Valid field p xs) :
    drain field p n = xs.take n := by
  induction n generalizing p xs with
  | zero => simp [drain]
  | succ n ih =>
    obtain ⟨head, tail⟩ := next_valid valid
    cases xs <;> simp [drain, head, ih tail]

/-- The iterator preserves the selection proof's ID coverage. The
ordered range must enumerate the very postings whose lengths were checked. -/
theorem iterated_coverage [DecidableEq α] (field : List (List α)) (after last : Nat)
    (h : last ≤ field.length) (entries : List GroupPosting.Source.Entry)
    (candidates : List α) (n : Nat) (enough : last - after ≤ n)
    (sizes : GroupPosting.lengths entries = (interval field after last).map List.length)
    (unique : (interval field after last).flatten.Nodup)
    (subset : (interval field after last).flatten ⊆ candidates)
    (accept : GroupPosting.Source.walk GroupPosting.Source.makoto candidates.length 0 0 entries =
      .accepted) :
    (drain field (initial field after last) n).flatten.Perm candidates := by
  rw [drain_eq _ (initial_valid after h),
      List.take_of_length_le (by rw [interval_length h]; exact enough)]
  exact GroupPosting.range_coverage entries _ candidates sizes unique subset accept

end Kasumi.GroupRefill
