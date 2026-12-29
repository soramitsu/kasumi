import Kasumi.TextRankSource
import Kasumi.OrderedQueryApi
import Kasumi.ResponseWireCodec

namespace Kasumi.TextRank
open Std
abbrev Word := BitVec 32

def bits (s : ResponseWire.Float32Bits) : Word :=
  s.b3.toBitVec ++ s.b2.toBitVec ++ s.b1.toBitVec ++ s.b0.toBitVec

/-- IEEE total-order key used here. Negative bit patterns reverse the lower
31 bits. The leading sign bit stays in place for signed integer comparison. -/
def key (w : Word) : Word := if w.msb then w ^^^ 0x7fffffff#32 else w

private theorem mask (w : Word) :
    (w.sshiftRight 31 >>> 1) = (if w.msb then 0x7fffffff#32 else 0) := by
  have shift : w.sshiftRight 31 = (if w.msb then BitVec.allOnes 32 else 0) := by
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    have signBit : w.getLsbD 31 = w.msb := (BitVec.msb_eq_getLsbD_last w).symm
    have filled : (w.sshiftRight 31).getLsbD i = w.msb := by
      rw [BitVec.getLsbD_sshiftRight]
      simp only [Nat.not_le_of_lt hi,decide_false,Bool.not_false,Bool.true_and]
      split
      · have index : i = 0 := by omega
        subst i
        exact signBit
      · rfl
    rw [filled]
    cases w.msb
    · change false = (0#32).getLsbD i
      simp
    · exact (BitVec.getLsbD_allOnes.trans (decide_eq_true hi)).symm
  rw [shift]
  cases w.msb <;> decide

/-- The compiler can schedule the two independent keys in either order. -/
theorem compiled_equivalence (left right : Word) :
    Source.makotoBefore left right = Source.before left right := by rfl

theorem compiled_before (left right : Word) :
    Source.before left right = decide ((key right).toInt < (key left).toInt) := by
  dsimp only [Source.before]
  rw [mask,mask]
  cases l : left.msb <;> cases r : right.msb <;> simp [key,l,r,BitVec.slt,BitVec.xor_comm]

private theorem key_sign (a : Word) : (key a).msb = a.msb := by
  have clear : (0x7fffffff#32).msb = false := by decide
  unfold key
  split
  · simp [clear]
  · rfl

theorem key_injective (a b : Word) : key a = key b ↔ a = b := by
  constructor
  · intro eq
    have signs : a.msb = b.msb := by
      simpa only [key_sign] using congrArg BitVec.msb eq
    cases ha : a.msb
    · simpa [key,ha,← signs] using eq
    · have both := congrArg (· ^^^ (0x7fffffff#32)) eq
      simpa [key,ha,← signs,BitVec.xor_assoc] using both
  · exact congrArg key

def score (f : A → Option ResponseWire.Float32Bits) (a : A) : Word := ((f a).map bits).getD 0

/-- The source sort tests rank first and breaks ties on document ID. -/
def before (id : A → String) (f : A → Option ResponseWire.Float32Bits) (a b : A) : Bool :=
  if Source.before (score f a) (score f b) then true
  else if Source.before (score f b) (score f a) then false else compare (id a) (id b) == .lt

def relation (id : A → String) (f : A → Option ResponseWire.Float32Bits) (a b : A) : Prop :=
  (key (score f b)).toInt < (key (score f a)).toInt ∨
    (score f a = score f b ∧ (compare (id a) (id b)).isLE = true)

private theorem ordered_bits (id : A → String) (f : A → Option ResponseWire.Float32Bits)
    (a b : A) : before id f a b = true → relation id f a b := by
  unfold before relation
  simp only [compiled_before,decide_eq_true_eq]
  split <;> rename_i ab
  · exact fun _ => .inl ab
  split <;> rename_i ba
  · simp
  intro less
  have equal : (key (score f a)).toInt = (key (score f b)).toInt := by omega
  refine .inr ⟨(key_injective ..).mp (BitVec.toInt_inj.mp equal), ?_⟩
  exact Ordering.isLE_of_eq_lt (by simpa using less)

private theorem reversed (id : A → String) (f : A → Option ResponseWire.Float32Bits)
    (a b : A) : before id f a b = false → relation id f b a := by
  unfold before relation
  simp only [compiled_before,decide_eq_true_eq]
  split <;> rename_i ab
  · simp
  split <;> rename_i ba
  · exact fun _ => .inl ba
  intro ge
  have equal : (key (score f b)).toInt = (key (score f a)).toInt := by omega
  refine .inr ⟨(key_injective ..).mp (BitVec.toInt_inj.mp equal), ?_⟩
  apply (Std.OrientedCmp.isGE_iff_isLE (cmp := compare)).mp
  cases cmp : compare (id a) (id b) <;> simp_all

theorem rank_order (id : A → String) (f : A → Option ResponseWire.Float32Bits) (rows : List A) :
    let ranked := OrderedQueryApi.Heap.sort (before id f) rows
    ranked.Perm rows ∧ ranked.Pairwise (relation id f) := by
  refine ⟨OrderedQueryApi.Heap.permutation .., OrderedQueryApi.Heap.sorted _ _ _ (ordered_bits id f) (reversed id f) ?_⟩
  intro a b c ab bc
  rcases ab with above | ⟨eq,ids⟩ <;> rcases bc with over | ⟨same,names⟩
  · exact .inl (Int.lt_trans over above)
  · exact .inl (same ▸ above)
  · exact .inl (eq.symm ▸ over)
  · exact .inr ⟨eq.trans same, Std.TransCmp.isLE_trans (cmp := compare) ids names⟩

end Kasumi.TextRank
