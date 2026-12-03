import Kasumi.DurableSource

namespace Kasumi.Durable

/-- A successful ordering barrier for the earlier region intervenes before
    issuing the later write. The program contains each region once. -/
abbrev Ordered (code : List Action) (earlier later : Region) : Prop :=
  code.idxOf (.write earlier) < code.idxOf (.barrier earlier) ∧
  code.idxOf (.barrier earlier) < code.idxOf (.write later) ∧ (.write later) ∈ code

/-- Media contract for a single device. cut counts issued callbacks (the final
    fullSync counts only after it returns). A write in progress may contribute
    prior, partially persisted or complete bytes. An ordered write must be
    complete if any later ordered-after write reached the device. A completed
    full sync makes all earlier writes durable. No assumption chooses a root. -/
structure Crash (code : List Action) (cut : Nat) (media : Region → Image) : Prop where
  issued : ∀ r, media r ≠ .prior → code.idxOf (.write r) < cut
  ordered : ∀ earlier later, Ordered code earlier later →
    media later ≠ .prior → media earlier = .complete
  synced : ∀ r, code.idxOf (.write r) < code.idxOf .fullSync →
    code.idxOf .fullSync < cut → media r = .complete

/-- Under this model, an interrupted append leaves a prefix of the actual
    writer bytes. The special partial-commit check also allows zero holes
    at the positions still unwritten. A checksum collision/another valid
    position-bound header inside torn data lies outside the integrity model. -/
theorem genuine_prefix {α : Type} (bytes : List α) (n : Nat) (j : Fin (bytes.take n).length) :
    (bytes.take n)[j] = bytes[j.val]'(by have := j.isLt; simp at this; omega) := by simp

theorem scan_complete_iff (present : Nat) :
    Source.scanMarker present = .complete ↔ Source.commitBytes ≤ present := by
  unfold Source.scanMarker Source.commitBytes
  split <;> (try split) <;> (try split) <;> simp_all <;> omega

theorem binding_roundtrip (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input) :
    Source.reader hash chain batch = Source.writer hash chain batch := by
  simp [Source.reader, Source.writer, List.append_assoc]

private theorem confirm_self (binding : Source.Binding) : Source.confirms binding binding = true := by
  simp [Source.confirms]

/-- Independent of parity: while the mirror is being replaced the first slot
    is already the new complete root. At least one fully decodable anchor exists. -/
private theorem intact_anchor (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m) :
    ∃ g, Source.anchor (m .first) (m .mirror) = some g := by
  have ordered := h.ordered .first .mirror (by decide)
  cases f : m .first <;> cases s : m .mirror <;>
    simp_all [Source.anchor]

/-- An observed successor slot implies that the complete WAL marker precedes
    it on disk, even when the final mirror sync had not returned. -/
private theorem new_anchor_marker (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m)
    (selected : Source.anchor (m .first) (m .mirror) = some .next) : m .marker = .complete := by
  have first := h.ordered .marker .first (by decide)
  have mirror := h.ordered .marker .mirror (by decide)
  cases f : m .first <;> cases s : m .mirror <;> simp_all [Source.anchor]

/-- Precise old-or-new crash boundary for one existing, nonempty, no-roll
    transaction from a healthy mirrored predecessor. This ranges over every
    cut (including inside any write) and every permitted persistence outcome.
    Input bytes are the canonical encoding of this valid batch; encoded metadata,
    digests, and replay bindings are built from that input, not supplied as a
    premise that the recovered generation is correct. -/
theorem recovery_at_any_cut (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m)
    (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input) :
    Source.reopen m (Source.reader hash chain batch) (Source.writer hash chain batch)
      (Source.writer hash chain batch) =
      some (if m .marker = .complete then .next else .prior) := by
  rw [binding_roundtrip]
  obtain ⟨g, anchor⟩ := intact_anchor cut m h
  cases g with
  | prior =>
    by_cases full : m .marker = .complete
    · have written : m .marker ≠ .prior := by simp [full]
      have ops := h.ordered .ops .marker (by decide) written
      have dir := h.ordered .directory .marker (by decide) written
      simp [Source.reopen, anchor, full, ops, dir, confirm_self]
    · simp [Source.reopen, anchor, full]
  | next => simp [Source.reopen, anchor, new_anchor_marker cut m h anchor]

def prefixMedia (other : Region → Image) (present : Nat) (r : Region) : Image :=
  if r = .marker then Source.scanMarker present else other r

/-- At every byte boundary in the actual 204-byte commit frame the state is
    old until its last byte is present. The evidence is the canonical frame
    prefix on media; its classification is computed from the scanner lengths. -/
theorem recovery_of_commit_prefix (cut : Nat) (other : Region → Image) (present : Nat)
    (bounded : present ≤ Source.commitBytes)
    (h : Crash Source.program cut (prefixMedia other present))
    (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input) :
    Source.reopen (prefixMedia other present) (Source.reader hash chain batch) (Source.writer hash chain batch)
      (Source.writer hash chain batch) =
      some (if present = Source.commitBytes then .next else .prior) := by
  rw [recovery_at_any_cut cut _ h]
  change some (if Source.scanMarker present = .complete then Generation.next else .prior) = _
  simp only [scan_complete_iff]
  by_cases complete : present = Source.commitBytes
  · simp [complete]
  · have lt := Nat.lt_of_le_of_ne bounded complete
    simp [complete, Nat.not_le_of_gt lt]

/-- Any recovered successor has all its operation bytes, directory pages and
    directory descriptor. No unpublished scratch prefix alone can become this
    root merely by reaching media. -/
theorem recovered_data_complete (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m)
    (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input)
    (next : Source.reopen m (Source.reader hash chain batch) (Source.writer hash chain batch)
      (Source.writer hash chain batch) = some .next) :
    m .ops = .complete ∧ m .pages = .complete ∧ m .directory = .complete ∧ m .marker = .complete := by
  rw [recovery_at_any_cut cut m h] at next
  have full : m .marker = .complete := by
    by_cases full : m .marker = .complete
    · exact full
    · simp [full] at next
  have written : m .marker ≠ .prior := by simp [full]
  exact ⟨h.ordered _ _ (by decide) written, h.ordered _ _ (by decide) written,
         h.ordered _ _ (by decide) written, full⟩

/-- Successful final root synchronization implies durable selection of the
    complete new directory. This is stronger than merely permitting it. -/
theorem acknowledged_recovers_new (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m)
    (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input)
    (ack : Source.program.length ≤ cut) :
    Source.reopen m (Source.reader hash chain batch) (Source.writer hash chain batch)
      (Source.writer hash chain batch) = some .next := by
  have last : Source.program.idxOf .fullSync < Source.program.length := by decide
  have full := h.synced .marker (by decide) (Nat.lt_of_lt_of_le last ack)
  simp [recovery_at_any_cut cut m h, full]

/-- Before marker issuance even fully persisted private page edits recover
    the old root. -/
theorem before_marker_recovers_prior (cut : Nat) (m : Region → Image) (h : Crash Source.program cut m)
    (hash : Source.Hash) (chain : Source.Chain) (batch : Source.Input)
    (early : cut ≤ Source.program.idxOf (.write .marker)) :
    Source.reopen m (Source.reader hash chain batch) (Source.writer hash chain batch)
      (Source.writer hash chain batch) = some .prior := by
  have notWritten : ¬ m .marker ≠ .prior := fun w => (Nat.not_lt_of_ge early) (h.issued _ w)
  simp [recovery_at_any_cut cut m h, Classical.not_not.mp notWritten]

end Kasumi.Durable
