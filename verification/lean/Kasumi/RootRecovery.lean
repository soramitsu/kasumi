import Kasumi.Durable

/-! One native transaction can begin with a damaged copy of the predecessor.
Writing the successor over the sole good copy first requires a synchronized
restoration of its mirror. The progress of writing a slot is distinct from the
image already in it. Invalid torn slots are supplied by the slot decoder. -/
namespace Kasumi.RootRecovery
open Durable (Image Region Action Crash Ordered)
open Durable.Source (program)
inductive Start where | mirrored | soleFirst | soleMirror deriving DecidableEq, Repr
inductive Slot where | a | b deriving DecidableEq, Repr
def firstSlot (generation : UInt64) : Slot := if generation.toNat % 2 = 0 then .a else .b

structure Selection (Root : Type) where
  root : Root
  slot : Slot
  mirrored : Bool

inductive Plan where | fresh | existing (initial : Start) deriving DecidableEq, Repr

/-- The current root selection is read after checking is_successor and
encoding the successor. A mismatch exits before any root-slot write.
Earlier writes to private pages or the commit log may already have happened. -/
def publicationPlan [DecidableEq Root] (generation : Root → UInt64) (previous next : Root) :
    Option (Selection Root) → Option Plan
  | none => if generation previous = 0 then some .fresh else none
  | some s =>
    if s.root = previous then
      some (.existing (if s.mirrored then .mirrored else
        if s.slot = firstSlot (generation next) then .soleFirst else .soleMirror))
    else none

theorem stale_predecessor [DecidableEq Root] (generation : Root → UInt64) (previous next : Root) (s : Selection Root)
    (stale : s.root ≠ previous) :
    publicationPlan generation previous next (some s) = none := by simp [publicationPlan,stale]

theorem restoration_required_iff [DecidableEq Root] (generation : Root → UInt64) (previous next : Root) (s : Selection Root) :
    publicationPlan generation previous next (some s) = some (.existing .soleFirst) ↔
      s.root = previous ∧ s.mirrored = false ∧ s.slot = firstSlot (generation next) := by
  cases s with
  | mk root slot mirrored =>
    cases mirrored <;> by_cases equal : root = previous <;> by_cases first : slot = firstSlot (generation next) <;>
      simp [publicationPlan,equal,first]

inductive Event where | main (action : Action) | restore | syncRestored deriving DecidableEq, Repr

def trace (start : Start) : List Event :=
  program.flatMap fun a =>
    if start == .soleFirst && a == .write .first then [.restore,.syncRestored,.main a] else [.main a]

private def repairPoint := program.idxOf (.write .first)

def mainCut (start : Start) (cut : Nat) : Nat :=
  if start = .soleFirst then min cut repairPoint + (cut-(repairPoint+2)) else cut

private theorem event_index (s : Start) (a : Action) :
    (trace s).idxOf (.main a) = if s = .soleFirst ∧ repairPoint ≤ program.idxOf a then program.idxOf a + 2 else program.idxOf a := by
  cases s <;> cases a with
  | write r | barrier r => cases r <;> decide
  | fullSync => decide

private theorem before_main (s : Start) (a : Action) (cut : Nat) :
    (trace s).idxOf (.main a) < cut ↔ program.idxOf a < mainCut s cut := by
  by_cases first : s = .soleFirst <;> by_cases later : repairPoint ≤ program.idxOf a <;>
    simp [event_index, mainCut, first, later] <;> omega

def ordered (s : Start) (a b : Region) : Prop :=
  (trace s).idxOf (.main (.write a)) < (trace s).idxOf (.main (.barrier a)) ∧
  (trace s).idxOf (.main (.barrier a)) < (trace s).idxOf (.main (.write b)) ∧ .main (.write b) ∈ trace s

private theorem preserves_order (s : Start) (a b : Region) :
    Ordered program a b → ordered s a b := by unfold ordered Ordered; cases s <;> cases a <;> cases b <;> decide

/-- Ordered persistence and successful synchronization on this device. An
issued write can be absent, torn or complete at a crash. The restoration
barrier constrains the earlier copy when any byte of the first successor slot
reaches media. The marker and root selection are conclusions of the proof. -/
structure Media (start : Start) (cut : Nat) (progress : Region → Image) (repair : Image) : Prop where
  issued : ∀ r, progress r ≠ .prior → (trace start).idxOf (.main (.write r)) < cut
  barrier : ∀ a b, ordered start a b → progress b ≠ .prior → progress a = .complete
  synced : (trace start).idxOf (.main .fullSync) < cut → ∀ r, progress r = .complete
  repairBarrier : start = .soleFirst →
    (trace start).idxOf .syncRestored < (trace start).idxOf (.main (.write .first)) →
    progress .first ≠ .prior → repair = .complete

private theorem erase_repair (start : Start) (cut : Nat) (p : Region → Image) (repair : Image)
    (h : Media start cut p repair) : Crash program (mainCut start cut) p where
  issued r written := (before_main start _ cut).mp (h.issued r written)
  ordered a b order := h.barrier a b (preserves_order start a b order)
  synced r _ after := h.synced ((before_main start _ cut).mpr after) r

def overwritten (before progress : Image) := if progress = .prior then before else progress

def slots (s : Start) (repair first mirror : Image) : Image × Image :=
  match s with
  | .mirrored => (first,mirror)
  | .soleFirst => (first,overwritten (if repair = .complete then .prior else .torn) mirror)
  | .soleMirror => (overwritten .torn first,mirror)

def physical (s : Start) (repair : Image) (p : Region → Image) : Region → Image
  | .first => (slots s repair (p .first) (p .mirror)).1
  | .mirror => (slots s repair (p .first) (p .mirror)).2
  | r => p r

private theorem anchor_agrees (s : Start) (cut : Nat) (p : Region → Image) (repair : Image)
    (h : Media s cut p repair) :
    Durable.Source.anchor (physical s repair p .first) (physical s repair p .mirror) =
      Durable.Source.anchor (p .first) (p .mirror) := by
  have orderedCopies := (erase_repair s cut p repair h).ordered .first .mirror (by decide)
  have restore : s = .soleFirst → p .first ≠ .prior → repair = .complete := by
    intro eq
    subst s
    exact h.repairBarrier rfl (by decide)
  cases s <;> cases repair <;> cases f : p .first <;> cases m : p .mirror <;>
    simp_all [physical,slots,overwritten,Durable.Source.anchor]

theorem torn_first (repair : Image) :
    let pair := slots .soleFirst repair .torn .prior
    Durable.Source.anchor pair.1 pair.2 = if repair = .complete then some .prior else none := by
  cases repair <;> rfl

theorem recover (s : Start) (cut : Nat) (p : Region → Image) (repair : Image)
    (h : Media s cut p repair) (hash : Durable.Source.Hash) (chain : Durable.Source.Chain)
    (batch : Durable.Source.Input) :
    Durable.Source.reopen (physical s repair p) (Durable.Source.reader hash chain batch)
      (Durable.Source.writer hash chain batch) (Durable.Source.writer hash chain batch) =
      some (if p .marker = .complete then .next else .prior) := by
  have normal := Durable.recovery_at_any_cut _ p (erase_repair s cut p repair h) hash chain batch
  unfold Durable.Source.reopen at normal ⊢
  rw [anchor_agrees s cut p repair h]
  exact normal

theorem acknowledged (s : Start) (cut : Nat) (p : Region → Image) (repair : Image)
    (h : Media s cut p repair) (hash : Durable.Source.Hash) (chain : Durable.Source.Chain)
    (batch : Durable.Source.Input) (ack : (trace s).length ≤ cut) :
    Durable.Source.reopen (physical s repair p) (Durable.Source.reader hash chain batch)
      (Durable.Source.writer hash chain batch) (Durable.Source.writer hash chain batch) = some .next := by
  have last : (trace s).idxOf (.main .fullSync) < (trace s).length := by cases s <;> decide
  simp [recover s cut p repair h, h.synced (Nat.lt_of_lt_of_le last ack) .marker]

/-- Acknowledgement restores both copies to the same successor even if the
transaction began with a single valid copy. This is a starting condition
for the next sequential transaction on that group. -/
theorem acknowledged_copies (s : Start) (cut : Nat) (p : Region → Image) (repair : Image)
    (h : Media s cut p repair) (ack : (trace s).length ≤ cut) :
    physical s repair p .first = .complete ∧ physical s repair p .mirror = .complete := by
  have last : (trace s).idxOf (.main .fullSync) < (trace s).length := by cases s <;> decide
  have all := h.synced (Nat.lt_of_lt_of_le last ack)
  cases s <;> simp [physical,slots,overwritten,all]

end Kasumi.RootRecovery
