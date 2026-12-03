import Kasumi.SnapshotReadApiSource
import Kasumi.Batch
import Kasumi.GetExtracted

/-! One-shot native snapshot reads. The immutable generation is sampled after
the admission barrier. Point sources have been hydrated as in SnapshotWork.
Underlying query page evaluation, measured sizes, I/O and audit are parameters. -/
namespace Kasumi.SnapshotReadApi
open Kasumi
abbrev Key := String × String

structure Query (Q : Type) where
  coll : String
  value : Q
  hasCursor : Bool
  snapshotPaging : Bool
  resultLimit : Option Nat

structure Request (Q : Type) where
  docs : List Key
  queries : List (Query Q)
  time : Option (UInt64 × UInt64)

structure Page (V : Type) where
  output : V
  remaining : Nat

structure Generation (D Q V : Type) where
  revision : UInt64
  incarnation : String
  policy : UInt64
  schema : UInt64
  maxPage : Nat
  epoch : String → UInt64
  point : Key → Get.Point D
  query : Query Q → Page V

structure Result (D V : Type) where
  revision : UInt64
  incarnation : String
  policy : UInt64
  schema : UInt64
  collectionEpochs : List (String × UInt64)
  time : Option UInt64
  documents : List (Key × Option (Get.Doc D))
  queries : List (UInt64 × V)

def selected (p : Get.Point D) : Option (Get.Doc D) :=
  match p with | .live doc => some doc | _ => none

def hydrated (p : Get.Point D) : Bool := match p with | .archived _ => false | _ => true

def content (g : Generation D Q V) (r : Request Q) : Result D V :=
  let collections := ((r.queries.map Query.coll).eraseDups).mergeSort
  ⟨g.revision,g.incarnation,g.policy,g.schema,collections.map (fun c => (c,g.epoch c)),none,
   r.docs.map (fun key => (key,selected (g.point key))),
   r.queries.map (fun q => (g.revision,(g.query q).output))⟩

def rowAssertion (row : Key × Option (Get.Doc D)) : Batch.Assertion :=
  .document row.1.1 row.1.2 (row.2.elim .absent (fun doc => .version doc.version))

def assertions (r : Result D V) : List Batch.Assertion :=
  .snapshot r.incarnation r.policy r.schema ::
    (r.documents.map rowAssertion ++ r.collectionEpochs.map (fun (c,e) => .collection c e))

inductive Leader where | embedded | remote (node : Nat) (initial final_ : Option Nat) (firstTerm lastTerm : UInt64)

def leaderValid : Leader → Bool
  | .embedded => true
  | .remote node a b t u => a == some node && b == some node && t == u

structure Release (D V : Type) where
  effectOK : Bool -- admission, worker/clock/hydration, audits, deadline and both native response fences
  collectionAllowed : String → Bool -- installed collection, read authorization at each required sample
  measuredFits : Result D V → Bool -- intermediate capacities are included in effectOK
  snapshot : Batch.Snapshot -- fresh state sampled under the proposal gate
  wall : UInt64
  leader : Leader

def serve (g : Generation D Q V) (r : Request Q) (x : Release D V) : Option (Result D V) :=
  let base := content g r
  let qOK := fun (q : Query Q) => Get.validName q.coll && x.collectionAllowed q.coll && !q.hasCursor &&
    q.snapshotPaging && q.resultLimit.all (fun n => 0 < n && n ≤ g.maxPage) && (g.query q).remaining == 0
  if x.effectOK && r.docs.length ≤ maxDocuments && r.queries.length ≤ maxQueries &&
      !(r.docs.isEmpty && r.queries.isEmpty) && decide r.docs.Nodup &&
      r.docs.all (fun k => Get.validName k.1 && Get.validName k.2 && x.collectionAllowed k.1 && hydrated (g.point k)) &&
      r.queries.all qOK && x.measuredFits base then
    match r.time with
    | none => some base
    | some (lo,hi) =>
      let timed := {base with time := some x.wall}
      if lo ≤ x.wall && x.wall ≤ hi && leaderValid x.leader &&
          Batch.Source.validate Get.validName x.snapshot 0 (assertions base) (assertions base).length &&
          x.measuredFits timed then some timed else none
  else none

theorem response_rows (g : Generation D Q V) (r : Request Q) (x : Release D V) (out : Result D V)
    (h : serve g r x = some out) :
    out.documents = r.docs.map (fun k => (k,selected (g.point k))) ∧
    out.queries = r.queries.map (fun q => (g.revision,(g.query q).output)) ∧
    (∀ q ∈ r.queries, (g.query q).remaining = 0) ∧
    (∀ k ∈ r.docs, hydrated (g.point k)) ∧ out.revision = g.revision := by
  simp only [serve] at h
  split at h <;> try contradiction
  rename_i gates
  simp only [Bool.and_eq_true,List.all_eq_true,beq_iff_eq] at gates
  have qs := fun q (hq : q ∈ r.queries) => (gates.1.2 q hq).2
  have ds := fun k (hk : k ∈ r.docs) => (gates.1.1.2 k hk).2
  split at h
  · cases h; exact ⟨rfl,rfl,qs,ds,rfl⟩
  · split at h <;> cases h; exact ⟨rfl,rfl,qs,ds,rfl⟩

theorem bounded_witness (g : Generation D Q V) (r : Request Q) (x : Release D V) (out : Result D V)
    (lo hi : UInt64) (bounded : r.time = some (lo,hi)) (h : serve g r x = some out) :
    out.time = some x.wall ∧ lo ≤ x.wall ∧ x.wall ≤ hi ∧ leaderValid x.leader ∧
    (∀ a ∈ assertions out, Batch.Holds Get.validName x.snapshot 0 a) ∧ x.measuredFits out := by
  simp only [serve, bounded] at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  rename_i witness
  cases h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at witness
  have validated := (Batch.validate_correct _ _ _ _ _).mp witness.1.2
  exact ⟨rfl,witness.1.1.1.1,witness.1.1.1.2,witness.1.1.2,validated.2.2,witness.2⟩

theorem point_version_at_witness (g : Generation D Q V) (r : Request Q) (x : Release D V)
    (out : Result D V) (lo hi : UInt64) (bounded : r.time = some (lo,hi)) (h : serve g r x = some out)
    (k : Key) (doc : Option (Get.Doc D)) (member : (k,doc) ∈ out.documents) :
    Batch.Holds Get.validName x.snapshot 0 (rowAssertion (k,doc)) :=
  (bounded_witness g r x out lo hi bounded h).2.2.2.2.1 _ (by
    simp only [assertions, List.mem_cons, List.mem_append]
    exact Or.inr (Or.inl (List.mem_map_of_mem member)))

/-- A later ordinary mutation that retains this read set cannot pass its
preparation gate if the point observation has become false. The revision may
advance without invalidating the observation (for example when an audit lands). -/
theorem changed_point_blocks_later_mutation (g : Generation D Q V) (r : Request Q) (x : Release D V)
    (out : Result D V) (lo hi : UInt64) (bounded : r.time = some (lo,hi)) (h : serve g r x = some out)
    (k : Key) (doc : Option (Get.Doc D)) (row : (k,doc) ∈ out.documents)
    (later : Batch.Snapshot) (atTime : UInt64) (mutationReads : List Batch.Assertion)
    (retained : ∀ a ∈ assertions out, a ∈ mutationReads)
    (changed : ¬ Batch.Holds Get.validName later atTime (rowAssertion (k,doc))) :
    Batch.Holds Get.validName x.snapshot 0 (rowAssertion (k,doc)) ∧
      Batch.Source.validate Get.validName later atTime mutationReads Batch.Source.ordinaryLimit = false := by
  refine ⟨point_version_at_witness g r x out lo hi bounded h k doc row, ?_⟩
  apply Bool.eq_false_iff.mpr
  intro accepted
  have inside : rowAssertion (k,doc) ∈ assertions out :=
    List.mem_cons_of_mem _ (List.mem_append_left _ (List.mem_map_of_mem row))
  exact changed (((Batch.validate_correct _ _ _ _ _).mp accepted).2.2 _ (retained _ inside))

end Kasumi.SnapshotReadApi
