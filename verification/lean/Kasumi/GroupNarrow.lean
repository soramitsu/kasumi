import Kasumi.GroupNarrowSource
import Kasumi.GroupSparse

namespace Kasumi.GroupNarrow
open Source

/-- The emitter fuses the rounded cutoff and comparison into a single
strict test with saturating multiplication. -/
theorem inline_eq (n total : UInt64) :
    inlineNarrow n total = narrow n.toNat total.toNat ∧
    GroupSparse.Source.inlineBelow n total = makoto.estimate n.toNat total.toNat := by
  refine ⟨?_, (GroupSparse.inline_eq n total).2.2.1⟩
  have := total.toNat_lt
  simp only [inlineNarrow, narrow, GroupSparse.Source.below, GroupSparse.below_iff]
  split <;> split <;> first | rfl | omega

theorem cutoff_iff (n total : Nat) :
    makoto.cutoff n total ↔ 8 * n < total := by
  simp [makoto, narrow, GroupSparse.Source.below, GroupSparse.below_iff]

theorem estimate_iff (n size : Nat) :
    makoto.estimate n size ↔ n < size := by
  simp [makoto, GroupSparse.Source.below]

/-- Rust saturates the product before comparing. At the maximum
collection size even a saturated value cannot pass a strict test. -/
theorem cutoff_eq (n total : Nat) (fits : total ≤ maxWord) :
    makoto.cutoff n total = rust.cutoff n total := by
  rw [Bool.eq_iff_iff, cutoff_iff]
  simp only [rust, decide_eq_true_eq]
  omega

theorem estimate_eq (n size : Nat) :
    makoto.estimate n size = rust.estimate n size := by
  rw [Bool.eq_iff_iff, estimate_iff]
  simp [rust]

/-- Both generated machine results refine the corresponding Rust tests,
including the saturated product for every pair of unsigned input words. -/
theorem machine_eq (n total size : UInt64) :
    (inlineNarrow n total == 1) = rust.cutoff n.toNat total.toNat ∧
    GroupSparse.Source.inlineBelow n size = rust.estimate n.toNat size.toNat := by
  rw [(inline_eq n total).1, (inline_eq n size).2]
  have fits : total.toNat ≤ maxWord := Nat.le_pred_of_lt total.toNat_lt
  exact ⟨cutoff_eq _ _ fits, estimate_eq _ _⟩

theorem overflow (n total : Nat) (fits : total ≤ maxWord) (large : maxWord < 8 * n) :
    makoto.cutoff n total = false ∧ rust.cutoff n total = false := by
  rw [← cutoff_eq n total fits]
  simp [← Bool.not_eq_true, cutoff_iff]
  omega

def ready (g : Guards) : Prop :=
  g.entryPoll ∧ g.fieldOk ∧ g.allowReads ∧ g.indexed ∧ g.rangeTest ∧ g.sameRoot = false

/-- Both switches are independent. The whole route agrees, including
whether the estimate was requested and any failure it reported. -/
theorem route_eq (c e : Bool) (g : Guards) (n total : Nat)
    (fits : total ≤ maxWord) (lookup : Lookup) :
    route (choose c e) g n total lookup = route rust g n total lookup := by
  cases c <;> cases e <;> cases lookup <;>
    simp [route, choose, cutoff_eq n total fits, estimate_eq]

theorem run_eq (c e : Bool) (g : Guards) (total : Nat) (fits : total ≤ maxWord)
    (lookup : Lookup) (prepared : Bool) (rows : List Row) :
    run (choose c e) g total lookup prepared rows = run rust g total lookup prepared rows := by
  unfold run
  rw [route_eq _ _ _ _ _ fits]

theorem cancelled_entry (d : Policy) (g : Guards) (n total : Nat)
    (lookup : Lookup) (cancelled : g.entryPoll = false) :
    route d g n total lookup = .cancelled := by
  simp [route, cancelled]

theorem field_error (d : Policy) (g : Guards) (n total : Nat)
    (lookup : Lookup) (entry : g.entryPoll) (invalid : g.fieldOk = false) :
    route d g n total lookup = .fieldError := by
  simp [route, entry, invalid]

theorem no_lookup (g : Guards) (n total : Nat) (lookup : Lookup)
    (entry : g.entryPoll) (valid : g.fieldOk) :
    route makoto g n total lookup = .skipped ↔ ¬ready g ∨ total ≤ 8 * n := by
  cases lookup <;>
    simp [route, entry, valid, ready, cutoff_iff] <;> grind

theorem eligible (g : Guards) (n total : Nat) (ok : ready g) (small : 8 * n < total) :
    route makoto g n total .failed = .estimateError ∧
    route makoto g n total .unknown = .fallback ∧
    ∀ size, route makoto g n total (.known size) =
      if n < size then .direct else .fallback := by
  rcases ok with ⟨entry, field, reads, indexed, range, root⟩
  simp [route, entry, field, reads, indexed, range, root, cutoff_iff, small, estimate_iff]

theorem strict_ties (g : Guards) (n total : Nat) (lookup : Lookup)
    (ok : ready g) (small : 8 * n < total) :
    route makoto g n (8 * n) lookup = .skipped ∧
    route makoto g n total (.known n) = .fallback := by
  refine ⟨(no_lookup g n _ lookup ok.1 ok.2.1).mpr (.inr (Nat.le_refl _)), ?_⟩
  rw [(eligible g n total ok small).2.2]
  simp

theorem direct_iff (g : Guards) (n total : Nat) (lookup : Lookup) :
    route makoto g n total lookup = .direct ↔
    ready g ∧ 8 * n < total ∧ ∃ size, lookup = .known size ∧ n < size := by
  cases lookup <;> simp [route, ready, cutoff_iff, estimate_iff] <;>
    grind

theorem direct_result (g : Guards) (total : Nat) (rows : List Row)
    (size : Nat) (ok : ready g) (small : 8 * rows.length < total)
    (broad : rows.length < size) (prepared : Bool) :
    run makoto g total (.known size) prepared rows =
      if prepared then .records (walk rows) else .prepareError := by
  have h := (direct_iff g rows.length total (.known size)).mpr ⟨ok, small, size, rfl, broad⟩
  simp [run, h]

theorem cancelled_callback (row : Row) (read : row.loan ≠ .failed) (stop : row.poll = false) :
    inspect row = .error .cancelled := by
  cases loan : row.loan <;> simp_all [inspect]

theorem live (id actual : Nat) (value : Option Bool) :
    inspect ⟨id, .live actual value, true⟩ =
      if actual = id then evaluate value else .error .identity := by
  by_cases h : actual = id <;> simp [inspect, h]

theorem archived (id : Nat) (indexed : Option Bool) :
    inspect ⟨id, .archived indexed, true⟩ = evaluate indexed := by
  rfl

theorem failed_reads (id : Nat) (poll : Bool) :
    inspect ⟨id, .failed, poll⟩ = .error .source ∧
    inspect ⟨id, .missing, true⟩ = .error .missing := by
  exact ⟨rfl, rfl⟩

def completed (rows : List Row) : Prop :=
  ∀ row ∈ rows, ∃ b, inspect row = .ok b

def matchesRow (row : Row) : Bool :=
  match inspect row with
  | .ok b => b
  | .error _ => false

/-- The failure at the first bad record includes its read. No later ID
is inspected, even when an earlier evaluation already produced a hit. -/
theorem first_failure (prior : List Row) (bad : Row) (later : List Row) (error : Failure)
    (ok : completed prior) (failed : inspect bad = .error error) :
    walk (prior ++ bad :: later) = (prior.map Row.id ++ [bad.id], .error error) := by
  induction prior with
  | nil => simp [walk, failed]
  | cons r rs ih =>
    obtain ⟨b, h⟩ := ok r (by simp)
    have rest : completed rs := fun x hx => ok x (List.mem_cons_of_mem _ hx)
    simp [walk, h, ih rest]

/-- On success reads follow survivor order. The host inserts each
matching ID into the output set and never inserts a rejected ID. -/
theorem walk_success (rows : List Row) (ok : completed rows) :
    walk rows = (rows.map Row.id, .ok ((rows.filter matchesRow).map Row.id)) := by
  induction rows with
  | nil => rfl
  | cons r rs ih =>
    obtain ⟨b, h⟩ := ok r (by simp)
    have rest : completed rs := fun x hx => ok x (List.mem_cons_of_mem _ hx)
    cases b <;> simp [walk, h, ih rest, matchesRow]

end Kasumi.GroupNarrow
