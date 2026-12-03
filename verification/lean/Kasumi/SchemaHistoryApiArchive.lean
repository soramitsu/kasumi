import Kasumi.SchemaHistoryApiSource
import Kasumi.AdminWrite

namespace Kasumi.SchemaHistoryApi.Archive

structure Request where
  collection : String
  cutoff : UInt64
  destination : String
  deriving DecidableEq

structure Retained where
  original : Request
  /-- The full manifest, manifest UUID and ciphertext digest are independently
      compared at ordered publication. The digest here denotes manifest identity. -/
  manifest : String
  objectId : String
  ciphertext : String
  revision : UInt64

inductive Decision where | fresh | conflict | replay (revision : UInt64)
  deriving DecidableEq

def service (request : Request) : Option Retained → Decision
  | none => .fresh
  | some r => if request == r.original then .replay r.revision else .conflict

def publishIdentity (manifest obj ciphertext : String) : Option Retained → Decision
  | none => .fresh
  | some r => if r.manifest == manifest && r.objectId == obj && r.ciphertext == ciphertext
              then .replay r.revision else .conflict

theorem service_replay (q : Request) (r : Retained) :
    service q (some r) = .replay r.revision ↔ q.collection = r.original.collection ∧
      q.cutoff = r.original.cutoff ∧ q.destination = r.original.destination := by
  cases q; cases r with
  | mk original manifest objectId ciphertext revision =>
    cases original
    simp [service]

theorem publication_replay (r : Retained) (m o d : String) :
    publishIdentity m o d (some r) = .replay r.revision ↔
      r.manifest = m ∧ r.objectId = o ∧ r.ciphertext = d := by
  simp [publishIdentity, and_assoc]

structure Interval where
  first : String
  last : String

/-- The descriptor validator carries only the preceding upper endpoint. -/
def validIntervals (previous : Option String) : List Interval → Bool
  | [] => true
  | d :: ds => d.first ≤ d.last && previous.all (· < d.first) && validIntervals (some d.last) ds

theorem intervals_ordered (ds : List Interval) (prev : Option String) (valid : validIntervals prev ds = true) :
    ds.Pairwise (fun a b => a.last < b.first) ∧ (∀ p ∈ prev, ∀ d ∈ ds, p < d.first) := by
  induction ds generalizing prev with
  | nil => simp
  | cons d ds ih =>
    simp only [validIntervals, Bool.and_eq_true, decide_eq_true_eq] at valid
    obtain ⟨⟨within, afterP⟩, tail⟩ := valid
    obtain ⟨pairs, afterLast⟩ := ih (some d.last) tail
    have later : ∀ x ∈ ds, d.last < x.first := afterLast _ rfl
    refine ⟨List.pairwise_cons.mpr ⟨later, pairs⟩, ?_⟩
    intro p hp x hx
    have edge : p < d.first := by
      cases prev with
      | none => simp at hp
      | some y => cases hp; simpa using afterP
    rcases List.mem_cons.mp hx with rfl | mem
    · exact edge
    · exact Std.lt_trans (Std.lt_of_lt_of_le edge within) (later _ mem)

def inInterval (d : Interval) (id : String) := Source.closedInterval d.first d.last id

def intervalRows (ids : List String) (d : Interval) := ids.filter (inInterval d)

def moved (ids : List String) (ds : List Interval) := ds.flatMap (intervalRows ids)

private theorem all_moved_eligible (ids : List String) (ds : List Interval) :
    moved ids ds ⊆ ids := by
  intro x h
  obtain ⟨_, _, hx⟩ := List.mem_flatMap.mp h
  exact (List.mem_filter.mp hx).1

private theorem moved_nodup (ids : List String) (ds : List Interval) (unique : ids.Nodup)
    (ordered : ds.Pairwise (fun a b => a.last < b.first)) : (moved ids ds).Nodup := by
  apply List.pairwise_flatMap.mpr
  refine ⟨fun d _ => unique.sublist List.filter_sublist, ordered.imp ?_⟩
  intro a b gap x hx y hy eq
  have left : x ≤ a.last := ((of_decide_eq_true (List.mem_filter.mp hx).2) :
    a.first ≤ x ∧ x ≤ a.last).2
  have right : b.first ≤ y := ((of_decide_eq_true (List.mem_filter.mp hy).2) :
    b.first ≤ y ∧ y ≤ b.last).1
  exact (Std.ne_of_lt (Std.lt_of_le_of_lt left (Std.lt_of_lt_of_le gap right))) eq

private theorem all_of_count (xs ys : List String) (nx : xs.Nodup) (ny : ys.Nodup)
    (subset : xs ⊆ ys) (count : xs.length = ys.length) : xs.Perm ys := by
  induction xs generalizing ys with
  | nil => have h : ys = [] := List.length_eq_zero_iff.mp count.symm; subst ys; exact .nil
  | cons a xs ih =>
    have fresh := List.nodup_cons.mp nx
    have mem : a ∈ ys := subset (by simp)
    have rest : xs ⊆ ys.erase a := by
      intro x hx
      apply (List.Nodup.mem_erase_iff ny).mpr
      exact ⟨fun eq => fresh.1 (eq ▸ hx), subset (by simp [hx])⟩
    have len : xs.length = (ys.erase a).length := by
      rw [List.length_erase_of_mem mem]
      simp at count
      omega
    exact ((ih _ fresh.2 (ny.erase _) rest len).cons a).trans (List.perm_cons_erase mem).symm

/-- The final Rust count check proves coverage because all descriptors select
    only eligible rows and their ordered, disjoint closed intervals exclude
    duplicate IDs. No coverage or completeness oracle is supplied. -/
theorem complete_archive_prefix (ids : List String) (ds : List Interval) (unique : ids.Nodup)
    (ordered : ds.Pairwise (fun a b => a.last < b.first))
    (count : (moved ids ds).length = ids.length) : (moved ids ds).Perm ids :=
  all_of_count _ _ (moved_nodup ids ds unique ordered) unique (all_moved_eligible ..) count

structure Document (B : Type) where
  version : UInt64
  body : B
structure Cold where
  version : UInt64
  archiveId : String
  chunkIndex : Nat
  digest : String
  bytes : Nat
structure Store (B : Type) where
  dataEpoch : UInt64
  hot : String → Option (Document B)
  cold : String → Option Cold

def eligible (s : Store B) (cutoff : UInt64) (keys : List String) :=
  keys.filter fun k => (s.hot k).any (fun d => Source.eligibleAt d.version cutoff)

/-- After checking each measured descriptor and resolving the document body,
    Rust uses that source's version and digest in the retained reference. A
    validated in-memory document has its key as its embedded document ID. -/
def transfer (s : Store B) (ids : List String) (archiveId : String)
    (index : String → Nat) (hash : Document B → String) (size : Document B → Nat) :
    Option (Store B) :=
  if ids.any (fun k => (s.cold k).isSome) then none else
    some {s with
      hot := fun k => if ids.contains k then none else s.hot k
      cold := fun k => if ids.contains k then (s.hot k).map (fun d =>
        ⟨d.version, archiveId, index k, hash d, size d⟩) else s.cold k}

theorem prefix_relocated (s : Store B) (keys : List String) (cutoff : UInt64) (ds : List Interval)
    (unique : keys.Nodup) (ordered : validIntervals none ds = true)
    (count : (moved (eligible s cutoff keys) ds).length = (eligible s cutoff keys).length)
    (archiveId : String) (idx : String → Nat) (hash : Document B → String) (size : Document B → Nat)
    (new_ : ∀ k ∈ eligible s cutoff keys, s.cold k = none) :
    ∃ n, transfer s (moved (eligible s cutoff keys) ds) archiveId idx hash size = some n ∧
      n.dataEpoch = s.dataEpoch ∧
      (∀ k ∈ keys, ∀ d, s.hot k = some d → d.version ≤ cutoff →
        n.hot k = none ∧ n.cold k = some ⟨d.version, archiveId, idx k, hash d, size d⟩) ∧
      (∀ k, k ∉ eligible s cutoff keys → n.hot k = s.hot k ∧ n.cold k = s.cold k) := by
  have cover := complete_archive_prefix (eligible s cutoff keys) ds
    (unique.sublist List.filter_sublist) (intervals_ordered ds none ordered).1 count
  let rows := moved (eligible s cutoff keys) ds
  have clear : rows.any (fun k => (s.cold k).isSome) = false := by
    apply List.any_eq_false.mpr
    intro k hk
    simp [new_ k (cover.mem_iff.mp hk)]
  unfold transfer
  rw [clear]
  simp only [Bool.false_eq_true, ↓reduceIte, Option.some.injEq]
  refine ⟨_, rfl, rfl, ?_, ?_⟩
  · intro k hk d hd age
    have he : k ∈ eligible s cutoff keys := by simp [eligible, Source.eligibleAt, hk, hd, age]
    have hm := cover.mem_iff.mpr he
    simp [hm, hd]
  · intro k hk
    have hm : k ∉ rows := fun h => hk (cover.mem_iff.mp h)
    simp [rows] at hm
    simp [hm]

/-- The readback may authenticate ciphertext produced by a competing exporter.
    The typed observations represent the destination read and decryption,
    key retirement check, plaintext hash and final release check. -/
structure Winner where
  plaintextHash : String
  ciphertextHash : String
  keyFenced : Bool

def adopt (expected : String) (readback : Option Winner) (release : Bool) : Option String :=
  match readback with
  | none => none
  | some winner => if winner.keyFenced || winner.plaintextHash != expected || !release then none
                   else some winner.ciphertextHash

theorem adopted_digest (expected cipher : String) (readback : Option Winner) (release : Bool) :
    adopt expected readback release = some cipher ↔ ∃ w, readback = some w ∧
      w.keyFenced = false ∧ w.plaintextHash = expected ∧ release = true ∧ w.ciphertextHash = cipher := by
  cases readback <;> simp [adopt, and_assoc]

end Kasumi.SchemaHistoryApi.Archive
