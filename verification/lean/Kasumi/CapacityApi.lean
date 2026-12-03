import Kasumi.CapacityApiSource
import Kasumi.Batch
import Kasumi.MutationTypes
import Kasumi.GetExtracted

/-! Successful AdmitMutationCapacity responses after JSON decoding. Measured
serde lengths, the batch digest, schema validators, permission samples and I/O
outcomes are parameters. Document versions and time assertions are late bound
at dispatch. Admission inspects their identity but does not execute them. -/
namespace Kasumi.CapacityApi
open Kasumi

structure Operation (D : Type) where
  coll : String
  id : String
  expected : Mutation.Expected
  write : Mutation.Write D

structure Request (D : Type) where
  incarnation : String
  key : String
  ops : List (Operation D)
  reads : List Batch.Assertion

structure Collection (D : Type) where
  mode : Mutation.Mode
  live : String → Bool
  archived : String → Bool
  validates : D → Bool
  strict : Bool

structure Generation (D : Type) where
  tenant : String
  incarnation : String
  revision : UInt64
  policy : UInt64
  schema : UInt64
  maxOps : Nat
  maxBatch : Nat
  maxDoc : Nat
  col : String → Option (Collection D)
  strict : Bool

structure Context where
  tenant : String
  principal : String
  write : String → Bool
  read : String → Bool

structure Effects (D : Type) where
  outerBytes : Request D → Nat
  batchBytes : Request D → Nat
  docBytes : D → Nat
  digest : Request D → Option String
  ingress : Bool -- successful native auth, route, fence, access and reservation
  barrier : Bool
  recheckWrite : String → UInt64 → Bool
  releaseEvent : UInt64 → Bool → UInt64 → Bool
  handoff : Bool -- final access, audit, JSON encoding and PendingReply release

def snapshot (g : Generation D) : Batch.Assertion := .snapshot g.incarnation g.policy g.schema

def readCollection : Batch.Assertion → Option String
  | .document coll .. | .collection coll .. => some coll
  | _ => none

def validRead (ctx : Context) (g : Generation D) (r : Batch.Assertion) : Bool :=
  match r with
  | .snapshot .. => r == snapshot g
  | .document c id _ => Get.validName c && Get.validName id && ctx.read c && (g.col c).isSome
  | .collection c _ => Get.validName c && ctx.read c && (g.col c).isSome
  | .before _ | .notBefore _ => true

def allowedOp (ctx : Context) (g : Generation D) (e : Effects D) (o : Operation D) : Bool :=
  Get.validName o.coll && Get.validName o.id && ctx.write o.coll && (g.col o.coll).any fun c =>
    !c.archived o.id &&
    (match c.mode, o.write, o.expected with
     | .mutable, _, _ => true
     | .appendOnly, .put _, .absent => !c.live o.id
     | _, _, _ => false) &&
    (match o.write with
     | .put doc => e.docBytes doc ≤ g.maxDoc && c.validates doc
     | .delete => true
     | .patch _ => false)

def strict (g : Generation D) (r : Request D) : Bool :=
  g.strict || (r.ops.map Operation.coll ++ r.reads.filterMap readCollection).any
    (fun name => (g.col name).any Collection.strict)

/-- Success projection. It preserves every test that can prevent a response.
Rust additionally distinguishes the first error when several tests fail. -/
def admit (ctx : Context) (g : Generation D) (r : Request D) (e : Effects D) : Option Admission :=
  if e.ingress && e.outerBytes r ≤ envelopeLimit && e.barrier &&
      ctx.tenant == g.tenant && r.incarnation == g.incarnation && Get.validName ctx.principal && Get.validName r.key &&
      (0 < r.ops.length && r.ops.length ≤ operationLimit && r.ops.length ≤ g.maxOps &&
       r.reads.length ≤ assertionLimit && e.batchBytes r ≤ g.maxBatch) &&
      (r.reads.contains (snapshot g) && r.reads.all (validRead ctx g) &&
       decide (r.reads.map Batch.Source.key).Nodup) &&
      (decide (r.ops.map (fun o => (o.coll,o.id))).Nodup && r.ops.all (allowedOp ctx g e)) &&
      (r.ops.all (fun o => e.recheckWrite o.coll g.policy) &&
       e.releaseEvent g.revision (strict g r) g.policy && e.handoff)
  then (e.digest r).map (fun hash => ⟨g.tenant,g.incarnation,g.revision,g.policy,g.schema,hash⟩)
  else none

theorem exact_admission (ctx : Context) (g : Generation D) (r : Request D) (e : Effects D) (a : Admission)
    (h : admit ctx g r e = some a) :
    a.tenant = g.tenant ∧ a.incarnation = g.incarnation ∧ a.revision = g.revision ∧
    a.policy_epoch = g.policy ∧ a.schema_epoch = g.schema ∧ e.digest r = some a.batch_digest ∧
    snapshot g ∈ r.reads ∧ (r.reads.map Batch.Source.key).Nodup ∧
    (r.ops.map (fun o => (o.coll,o.id))).Nodup ∧
    (∀ o ∈ r.ops, allowedOp ctx g e o ∧ e.recheckWrite o.coll g.policy) ∧
    e.releaseEvent g.revision (strict g r) g.policy := by
  unfold admit at h
  split at h
  · rename_i gates
    obtain ⟨hash, found, eq⟩ := Option.map_eq_some_iff.mp h
    subst a
    simp only [Bool.and_eq_true, List.contains_eq_mem, decide_eq_true_eq, List.all_eq_true] at gates
    exact ⟨rfl,rfl,rfl,rfl,rfl,found,gates.1.1.2.1.1,gates.1.1.2.2,gates.1.2.1,
      fun o mem => ⟨gates.1.2.2 o mem, gates.2.1.1 o mem⟩, gates.2.1.2⟩
  · contradiction

theorem every_operation_is_complete (ctx : Context) (g : Generation D) (r : Request D) (e : Effects D)
    (a : Admission) (h : admit ctx g r e = some a) (o : Operation D) (mem : o ∈ r.ops) :
    ∃ c, g.col o.coll = some c ∧ c.archived o.id = false ∧
      (match o.write with
       | .put d => e.docBytes d ≤ g.maxDoc ∧ c.validates d
       | .delete => True | .patch _ => False) ∧
      (c.mode = .appendOnly → o.expected = .absent ∧ c.live o.id = false ∧ ∃ d, o.write = .put d) := by
  have ok := ((exact_admission _ _ _ _ _ h).2.2.2.2.2.2.2.2.2.1 o mem).1
  cases selected : g.col o.coll with
  | none => simp [allowedOp, selected] at ok
  | some c =>
    refine ⟨c,rfl,?_⟩
    cases hm : c.mode <;> cases hw : o.write <;> cases hp : o.expected <;>
      simp_all [allowedOp]

end Kasumi.CapacityApi
