import Kasumi.PackedMembershipSource

namespace Kasumi.PackedMembership
open Source

/-- Trace one output position through the mask and the right shift. -/
private def origin (m : Word) (s i : Nat) : Nat :=
  if m.getLsbD i then i else s + i

private theorem join_bit (x m : Word) (s i : Nat)
    (h : m.getLsbD i = !m.getLsbD (s+i)) :
    (Source.join x m s).getLsbD i = x.getLsbD (origin m s i) := by
  simp only [Source.join, BitVec.getLsbD_or, BitVec.getLsbD_ushiftRight, BitVec.getLsbD_and, origin]
  rw [h]
  cases m.getLsbD (s+i) <;> simp

-- Each shift merges two disjoint fields. Only the positions of bits
-- need enumeration here. Their actual values remain arbitrary.
private theorem selectors : ∀ j : Fin 32,
    let a := 0x0f0f0f0f0f0f0f0f#64
    let b := 0x00ff00ff00ff00ff#64
    let c := 0x0000ffff0000ffff#64
    let i := j.val
    let k := origin c 16 i
    let l := origin b 8 k
    c.getLsbD i = (!c.getLsbD (16+i)) ∧
    b.getLsbD k = (!b.getLsbD (8+k)) ∧
    a.getLsbD l = (!a.getLsbD (4+l)) ∧
    origin a 4 l = 8*(i/4) + i%4 := by decide

/-- Output nibble j consists exactly of the low four bits of byte j. -/
theorem compact_bit (x : Word) (i : Nat) (hi : i < 32) :
    (compact x).getLsbD i = x.getLsbD (8*(i/4) + i%4) := by
  have ⟨hc,hb,ha,result⟩ := selectors ⟨i,hi⟩
  simp only [compact, BitVec.getLsbD_setWidth, hi, decide_true, Bool.true_and]
  rw [join_bit _ _ _ _ hc, join_bit _ _ _ _ hb, join_bit _ _ _ _ ha, result]

private theorem shape_bits : ∀ i : Fin 64,
    (0xf0f0f0f0f0f0f0f0#64).getLsbD i = decide (i.val % 8 ≥ 4) := by decide

/-- A high-nibble check is essential. Once it succeeds, equal compact
values recover the full suffix, even for arbitrary bytes. -/
theorem compact_injective (x y : Word) (same : high x = high y) :
    compact x = compact y ↔ x = y := by
  refine ⟨fun eq => ?_, congrArg compact⟩
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  by_cases upper : i % 8 ≥ 4
  · have shape := shape_bits ⟨i,hi⟩
    change (0xf0f0f0f0f0f0f0f0#64).getLsbD i = decide (i % 8 ≥ 4) at shape
    simpa only [high, BitVec.getLsbD_and, shape, upper, decide_true, Bool.and_true]
      using congrArg (fun w => w.getLsbD i) same
  · let j := 4*(i/8) + i%8
    have hj : j < 32 := by unfold j; omega
    have source : 8*(j/4) + j%4 = i := by unfold j; omega
    have bit := congrArg (fun w => w.getLsbD j) eq
    simpa only [compact_bit _ _ hj,source] using bit

-- The offset uses a wrapping subtraction. In particular this argument
-- does not need to assume the queried suffix is at least the first one.
theorem position_injective (first : BitVec 32) (x y : Word) (same : high x = high y) :
    position x first = position y first ↔ x = y := by
  refine ⟨fun eq => ?_, fun eq => by rw [eq]⟩
  have offsets := BitVec.eq_of_toNat_eq eq
  apply (compact_injective x y same).mp
  simpa only [BitVec.sub_add_cancel] using congrArg (· + first) offsets

private theorem mask_bit (p i : Nat) :
    (mask p).getLsbD i = decide (i = p%64) := by
  apply Bool.eq_iff_iff.mpr
  simp [mask]
  omega

theorem member_bit (bits : Word) (p : Nat) :
    member bits p = bits.getLsbD (p%64) := by
  unfold member
  cases found : bits.getLsbD (p%64)
  · apply bne_eq_false_iff_eq.mpr
    apply BitVec.eq_of_getLsbD_eq
    intro i _
    by_cases h : i = p%64
    · subst i
      simp [found]
    · simp [mask_bit, h]
  · apply bne_iff_ne.mpr
    intro eq
    have clash := congrArg (fun w => w.getLsbD (p%64)) eq
    simp [mask_bit, found] at clash

/-- Abstract the word array by its contents. The final theorem guards
reads with the allocation bound and assumes each insertion succeeded. -/
abbrev Bitset := Nat → Word

def insert (set : Bitset) (p : Nat) : Bitset :=
  fun i => if i = p/64 then mark (set i) p else set i

def lookup (set : Bitset) (p : Nat) := member (set (p/64)) p

theorem lookup_insert (set : Bitset) (p q : Nat) :
    lookup (insert set p) q = (lookup set q || decide (q = p)) := by
  simp only [lookup, insert, member_bit]
  split <;> rename_i slot
  · have same : q%64 = p%64 ↔ q = p := by omega
    simp only [mark, BitVec.getLsbD_or, mask_bit, same]
  · have different : q ≠ p := by omega
    simp [different]

/-- On equal-width suffixes with a verified common prefix and matching
high nibbles, the arithmetic part of membership is exact. -/
private theorem same_shape (first : BitVec 32) (x : Word) (rows : List Word)
    (same : ∀ y ∈ rows, high x = high y) :
    lookup (rows.foldl (fun set y => insert set (position y first)) (fun _ => 0))
      (position x first) = true ↔ x ∈ rows := by
  suffices general : ∀ (set : Bitset),
      lookup (rows.foldl (fun s y => insert s (position y first)) set) (position x first) = true ↔
        lookup set (position x first) = true ∨ x ∈ rows by
    simpa [lookup, member_bit] using general (fun _ => 0)
  induction rows with
  | nil => simp
  | cons y ys ih =>
    intro set
    have h := same y (by simp)
    have tail : ∀ z ∈ ys, high x = high z := fun z hz => same z (by simp [hz])
    rw [List.foldl_cons, ih tail, lookup_insert, Bool.or_eq_true, decide_eq_true_eq,
      position_injective first x y h, List.mem_cons, or_assoc]

/-- For every successfully built set of suffixes, a query with matching
width and common prefix reports membership exactly. Shape mismatches and
out-of-range positions necessarily miss. -/
theorem membership (first : BitVec 32) (shape x : Word) (capacity : Nat) (rows : List Word)
    (inserted : ∀ y ∈ rows, high y = shape ∧ position y first / 64 < capacity) :
    let set := rows.foldl (fun s y => insert s (position y first)) (fun _ => 0)
    let accepted := high x = shape ∧ position x first / 64 < capacity
    (if accepted then lookup set (position x first) else false) = true ↔ x ∈ rows := by
  dsimp only
  split
  · rename_i h
    exact same_shape first x rows (fun y hy => h.1.trans (inserted y hy).1.symm)
  · rename_i h
    simp [show x ∉ rows from fun hx => h (inserted x hx)]

end Kasumi.PackedMembership
