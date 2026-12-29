import Kasumi.PredicateProgram
import Kasumi.PredicateTest

/-! Whole filters over documents. The kernel decides a test by its instruction,
and Rust by `PreparedTest::evaluate`. The port gives the same result. -/

namespace Kasumi.Predicate.Filter
open Program Test

variable {F C : Type}

/-- A test of a filter: one that can have an instruction, or membership in an
array, which stays in Rust. -/
inductive Leaf (F C : Type) where
  | test (field : F) (t : Test)
  | contains (field : F) (c : C)

/-- What a document gives: the value of each field, and for membership in an
array the result and the checks, one and one for each element read. -/
structure Document (F C : Type) where
  value : F → Actual
  member : F → C → Bool
  read : F → C → Nat

/-- Tests that `Code::leaf` leaves to Rust: a number without a word, a range
without a type, or, as `long` says, too many texts. A set always ascends. -/
def stays (long : Test → Prop) (t : Test) : Prop := operands t = none ∨ ¬ t.Fits ∨ long t

open Classical in
/-- The evaluation in Rust. -/
noncomputable def rust (d : Document F C) (long : Test → Prop) : Row (Leaf F C) where
  pass := fun
    | .test f t => decide (t.holds (d.value f))
    | .contains f c => d.member f c
  cost := fun
    | .test _ _ => 1
    | .contains f c => 1 + d.read f c
  direct := fun
    | .test _ t => decide (stays long t)
    | .contains _ _ => true
  known := fun
    | .test f _ => decide (d.value f).Fits
    | .contains _ _ => true

open Classical in
/-- The kernel decides a test that has an instruction by its operands, unless
the value has no word. -/
noncomputable def makoto (d : Document F C) (long : Test → Prop) : Row (Leaf F C) :=
  { rust d long with
    pass := fun
      | .test f t =>
        match operands t with
        | some op =>
          if stays long t ∨ ¬ (d.value f).Fits then decide (t.holds (d.value f))
          else decide (op.holds (d.value f))
        | none => decide (t.holds (d.value f))
      | .contains f c => d.member f c }

theorem rust_sound (d : Document F C) (long : Test → Prop) : (rust d long).Sound where
  one := by
    intro t h
    cases t with
    | test => rfl
    | contains => simp [rust] at h

theorem makoto_rust (d : Document F C) (long : Test → Prop) : makoto d long = rust d long := by
  have pass : (makoto d long).pass = (rust d long).pass := by
    funext t
    cases t with
    | contains => rfl
    | test f t =>
      simp only [makoto, rust]
      split
      · rename_i op e
        split
        · rfl
        · rename_i h
          have inside : t.Fits ∧ (d.value f).Fits := by
            simp only [stays, not_or, Classical.not_not] at h
            exact ⟨h.1.2.1, h.2⟩
          exact decide_eq_decide.mpr (operands_holds e inside.1 inside.2)
      · rfl
  unfold makoto at pass ⊢
  simp only at pass
  rw [pass]

/-- The program of a filter, run by the host and the kernel, gives what the
recursive evaluation in Rust gives, for every number `k` of checks before the
query is cancelled, and leaves the same number. -/
theorem filter_refer (d : Document F C) (long : Test → Prop) (s : Scan (Leaf F C)) (k : Nat) :
    serve (makoto d long) (compile (makoto d long) s).1 (compile (makoto d long) s).2 k =
      refer (rust d long) s k := by
  rw [makoto_rust, port_refer _ (rust_sound d long)]

/-- A run executes each instruction at most once. -/
theorem filter_steps (d : Document F C) (long : Test → Prop) (s : Scan (Leaf F C)) (at_ : Nat) :
    steps (makoto d long) (compile (makoto d long) s).1 at_ ≤ count s := by
  have := steps_le (makoto d long) (compile (makoto d long) s).1 at_
  rw [compile, emit_length] at this
  unfold compile
  omega

end Kasumi.Predicate.Filter
