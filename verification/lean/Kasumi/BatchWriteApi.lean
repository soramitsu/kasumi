import Kasumi.MutateApi
import Kasumi.Get

/-! Ordinary `apply_batch` and the `apply_mutations` loop. The collection and
document maps are observed by lookup. Receipt keys here are logical target
pairs. Schema validation, accounting, physical loads and fallible merge calls
are external effects on the successful paths modeled here. The source checker
in scripts/mutation.py recognizes the complete Rust loop. -/
namespace Kasumi.BatchWriteApi
open Kasumi.Mutation

abbrev Target := String × String
structure Op (B : Type) where
  target : Target
  write : Write B
  expected : Expected

structure Store (B : Type) where
  slot : Target → Option (Document B)
  epoch : String → UInt64

structure Rules (B : Type) where
  merge : B → B → B
  mode : String → Option Mode
  archived : Target → Option UInt64
  finalQuota : Store B → Bool

def replaceAt [DecidableEq K] (f : K → V) (key : K) (v : V) (k : K) : V :=
  if k = key then v else f k

def update (s : Store B) (k : Target) (v : Effect B) : Store B :=
  ⟨replaceAt s.slot k v.slot, replaceAt s.epoch k.1 v.collectionEpoch⟩

/-- Membership, rather than insertion order, represents a BTreeMap key. -/
structure Receipt where
  revision : UInt64
  keys : List Target

def lookupVersion (r : Receipt) (k : Target) : Option UInt64 :=
  if k ∈ r.keys then some r.revision else none

/-- Scratch writes may precede a deterministic failure. They stay private. -/
def loop (env : Rules B) (rev : UInt64) (s : Store B) (seen : List Target) :
    List (Op B) → Atomic.Attempt (Store B) Receipt String
  | [] => if env.finalQuota s then .complete s ⟨rev,seen⟩ else .query s "tenant quota"
  | op :: rest =>
    if !Get.validName op.target.2 || seen.contains op.target then .query s "invalid target"
    else match env.mode op.target.1 with
    | none => .query s "missing collection"
    | some mode =>
      match Mutation.Source.execute env.merge (env.archived op.target).isSome mode op.write op.expected
        (s.slot op.target) (s.epoch op.target.1) rev true with
      | .error _ => .query s "document rejected"
      | .ok v => loop env rev (update s op.target v) (op.target :: seen) rest

/-- Independent document specification at a single key. -/
def desired (merge : B → B → B) (rev : UInt64) (op : Write B) (prior : Option (Document B)) : Option (Document B) :=
  match op with
  | .put b => some ⟨rev,b⟩
  | .patch p => prior.map fun d => ⟨rev, merge d.body p⟩
  | .delete => none

private theorem resulting_slot (merge : B → B → B) (arch : Bool) (mode : Mode) (op : Write B)
    (expected : Expected) (old : Option (Document B)) (epoch rev : UInt64) (v : Effect B)
    (h : Mutation.Source.execute merge arch mode op expected old epoch rev true = .ok v) :
    v.slot = desired merge rev op old := by
  have spec := ((execute_correct ..).1 h).2.2.2.2
  cases op with
  | put b => exact spec.1
  | patch p => obtain ⟨d, prior, installed, _⟩ := spec; simp [desired, prior, installed]
  | delete => exact spec.1

private theorem successful_loop (env : Rules B) (rev : UInt64) (ops : List (Op B))
    (s out : Store B) (seen : List Target) (r : Receipt)
    (h : loop env rev s seen ops = .complete out r) :
    r.revision = rev ∧ (∀ k, k ∈ r.keys ↔ k ∈ seen ∨ k ∈ ops.map Op.target) ∧
    (∀ k ∈ seen, k ∉ ops.map Op.target) ∧ (ops.map Op.target).Nodup ∧
    (∀ k, k ∉ ops.map Op.target → out.slot k = s.slot k) ∧
    (∀ op ∈ ops, out.slot op.target = desired env.merge rev op.write (s.slot op.target)) := by
  induction ops generalizing s seen with
  | nil =>
    simp only [loop] at h
    split at h <;> cases h
    simp
  | cons op tail ih =>
    simp only [loop] at h
    split at h
    · contradiction
    next guard =>
      have fresh : op.target ∉ seen := by simpa using (Bool.or_eq_false_iff.mp (Bool.eq_false_iff.mpr guard)).2
      split at h
      · contradiction
      next mode found =>
        split at h
        · contradiction
        next eff step =>
          obtain ⟨revEq,keys,disjoint,unique,frame,modified⟩ := ih _ _ h
          have headFresh := disjoint op.target (List.mem_cons_self ..)
          have slot := resulting_slot _ _ _ _ _ _ _ _ _ step
          refine ⟨revEq, ?_, ?_, ?_, ?_, ?_⟩
          · intro k
            simp [keys, or_assoc, or_left_comm]
          · intro k member
            simp only [List.map_cons,List.mem_cons,not_or]
            exact ⟨fun heq => fresh (heq ▸ member),disjoint k (List.mem_cons_of_mem _ member)⟩
          · simpa using And.intro headFresh unique
          · intro k away
            simp only [List.map_cons,List.mem_cons,not_or] at away
            simpa [update,replaceAt,away.1] using frame k away.2
          · intro operation member
            rcases List.mem_cons.mp member with eq | later
            · subst operation
              simpa [update,replaceAt,slot] using frame op.target headFresh
            · have differs : operation.target ≠ op.target := fun eq =>
                headFresh (eq ▸ List.mem_map.mpr ⟨operation,later,rfl⟩)
              simpa [update,replaceAt,differs] using modified operation later

/-- For any number of operations, a successful batch writes precisely its
distinct targets. Each patch uses the pre-batch body, each surviving document
has the applying revision, and even a delete of an absent row gets a receipt
entry. Outside the target set the old document is preserved. -/
theorem complete_batch (env : Rules B) (rev : UInt64) (ops : List (Op B))
    (prior out : Store B) (r : Receipt) (h : loop env rev prior [] ops = .complete out r) :
    (ops.map Op.target).Nodup ∧ r.revision = rev ∧
    (∀ k, lookupVersion r k = if k ∈ ops.map Op.target then some rev else none) ∧
    (∀ k, k ∉ ops.map Op.target → out.slot k = prior.slot k) ∧
    (∀ op ∈ ops, out.slot op.target = desired env.merge rev op.write (prior.slot op.target)) := by
  obtain ⟨revision,keys,_,unique,frame,changed⟩ := successful_loop env rev ops prior out [] r h
  exact ⟨unique,revision,fun k => by simp [lookupVersion,keys,revision],frame,changed⟩


/-- Required document conditions measured on the original generation. -/
def Legal (env : Rules B) (old : Option (Document B)) (op : Op B) : Prop :=
  Get.validName op.target.2 ∧ (env.archived op.target).isSome = false ∧
  (∃ mode, env.mode op.target.1 = some mode ∧ ModeAllows mode op.write op.expected) ∧
  PreconditionHolds old op.expected ∧ (∀ delta, op.write = .patch delta → old.isSome)

def specification (merge : B → B → B) (rev epoch : UInt64) (op : Write B)
    (old : Option (Document B)) : Effect B :=
  ⟨desired merge rev op old, match op with
    | .delete => if old.isSome then rev else epoch
    | _ => rev, some rev⟩

def applySpec (merge : B → B → B) (rev : UInt64) (s : Store B) (op : Op B) : Store B :=
  update s op.target (specification merge rev (s.epoch op.target.1) op.write (s.slot op.target))

private theorem spec_post (merge : B → B → B) (rev epoch : UInt64) (op : Write B)
    (old : Option (Document B)) (patch : ∀ delta, op = .patch delta → old.isSome) :
    Post merge op old epoch rev true (specification merge rev epoch op old) := by
  cases op <;> cases old <;> simp_all [Post,specification,desired]

private theorem run_legal (env : Rules B) (rev : UInt64) (ops : List (Op B))
    (prior : Store B) (seen : List Target) (unique : (ops.map Op.target).Nodup)
    (fresh : ∀ k ∈ seen, k ∉ ops.map Op.target)
    (legal : ∀ op ∈ ops, Legal env (prior.slot op.target) op)
    (quota : env.finalQuota (ops.foldl (applySpec env.merge rev) prior)) :
    loop env rev prior seen ops =
      .complete (ops.foldl (applySpec env.merge rev) prior) ⟨rev,(ops.map Op.target).reverse ++ seen⟩ := by
  induction ops generalizing prior seen with
  | nil => simpa [loop] using quota
  | cons op rest ih =>
    obtain ⟨absent,restUnique⟩ := List.nodup_cons.mp unique
    obtain ⟨valid,arch,⟨mode,found,allowed⟩,pre,patch⟩ := legal op (List.mem_cons_self ..)
    have newTarget : op.target ∉ seen := fun h => fresh op.target h (List.mem_cons_self ..)
    have computed := (execute_correct env.merge (env.archived op.target).isSome mode op.write op.expected
        (prior.slot op.target) (prior.epoch op.target.1) rev true _).2
      ⟨arch,allowed,pre,spec_post _ _ _ _ _ patch⟩
    have allowedTail : ∀ other ∈ rest, Legal env ((applySpec env.merge rev prior op).slot other.target) other := by
      intro other member
      have diff : other.target ≠ op.target := fun eq => absent (eq ▸ List.mem_map.mpr ⟨other,member,rfl⟩)
      simpa [applySpec,update,replaceAt,diff] using legal other (List.mem_cons_of_mem _ member)
    have freeTail : ∀ k ∈ op.target :: seen, k ∉ rest.map Op.target := by
      intro k member
      rcases List.mem_cons.mp member with eq | old
      · exact eq ▸ absent
      · exact fun later => fresh k old (List.mem_cons_of_mem _ later)
    have tail := ih _ _ restUnique freeTail allowedTail quota
    simpa [loop, valid, newTarget, found, computed, applySpec, List.append_assoc] using tail

/-- A complete positive result without assuming a successful writer. Guards
are on the pre-batch keys. Quota is checked on the independently specified
final generation, including all collection epoch changes. -/
theorem legal_batch_executes (env : Rules B) (rev : UInt64) (ops : List (Op B))
    (prior : Store B) (unique : (ops.map Op.target).Nodup)
    (legal : ∀ op ∈ ops, Legal env (prior.slot op.target) op)
    (quota : env.finalQuota (ops.foldl (applySpec env.merge rev) prior)) :
    loop env rev prior [] ops =
      .complete (ops.foldl (applySpec env.merge rev) prior) ⟨rev,(ops.map Op.target).reverse⟩ := by
  simpa using run_legal env rev ops prior [] unique (by simp) legal quota


structure Request (B : Type) where
  ops : List (Op B)
  reads : List Batch.Assertion
  encodedSize : Nat

structure Context where
  incarnation : String
  policy : UInt64
  schema : UInt64
  evaluatedAt : UInt64
  maxOps : Nat
  maxBytes : Nat

def snapshot (env : Rules B) (s : Store B) (ctx : Context) : Batch.Snapshot :=
  ⟨ctx.incarnation,ctx.policy,ctx.schema,fun coll => (env.mode coll).map fun _ =>
    ⟨s.epoch coll,fun id => (s.slot (coll,id)).map Document.version,fun id => env.archived (coll,id)⟩⟩

/-- The read assertions and the private writer both observe the same documents
and epochs. Encoded length and successful external checks are inputs. -/
def ordinary (env : Rules B) (rev : UInt64) (prior : Store B) (ctx : Context) (req : Request B) :
    Atomic.Attempt (Store B) Receipt String :=
  if req.ops.length > ctx.maxOps || req.encodedSize > ctx.maxBytes then .query prior "batch limit"
  else if Batch.Source.validate Get.validName (snapshot env prior ctx) ctx.evaluatedAt req.reads
            Batch.Source.ordinaryLimit then loop env rev prior [] req.ops
  else .query prior "read assertion rejected"

structure Admissible (env : Rules B) (rev : UInt64) (prior : Store B) (ctx : Context) (req : Request B) : Prop where
  count : req.ops.length ≤ ctx.maxOps
  bytes : req.encodedSize ≤ ctx.maxBytes
  reads : req.reads.length ≤ 512 ∧ (req.reads.map Batch.address).Nodup ∧
    ∀ r ∈ req.reads, Batch.Holds Get.validName (snapshot env prior ctx) ctx.evaluatedAt r
  targets : (req.ops.map Op.target).Nodup
  legal : ∀ op ∈ req.ops, Legal env (prior.slot op.target) op
  quota : env.finalQuota (req.ops.foldl (applySpec env.merge rev) prior)

theorem published_batch (a : MutateApi.Adapter) (e : MutateApi.Entry) (env : Rules B)
    (ctx : Context) (req : Request B) (c : MutateApi.Command (Store B) Receipt) (h : MutateApi.Handoff)
    (entered : MutateApi.Source.entersDatabase a e = true) (admit : e.servicePreflight = true)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (valid : Admissible env c.revision c.previous ctx req) (budgets : MutateApi.AdmittedFresh c.budgets)
    (ready : h.ready = true) (confirmed : h.confirmed = true)
    (post : Publication.Requirements h.post (MutateApi.candidateRoute h)) :
    let docs := req.ops.foldl (applySpec env.merge c.revision) c.previous
    let receipt : Receipt := ⟨c.revision,(req.ops.map Op.target).reverse⟩
    MutateApi.invoke a e .active {c with work := ordinary env c.revision c.previous ctx req} h =
      ⟨.fresh,docs,if h.observed && h.effectRelease && h.adapterRelease then .receipt receipt else .unknown⟩ := by
  apply MutateApi.complete_api_result a e {c with work := ordinary env c.revision c.previous ctx req} h _ _ entered admit authorized absent _ budgets ready confirmed post
  have gate := (Batch.ordinary_read_gate ..).mpr valid.reads
  simpa [ordinary,Nat.not_lt.mpr valid.count,Nat.not_lt.mpr valid.bytes,gate] using
    legal_batch_executes env c.revision req.ops c.previous valid.targets valid.legal valid.quota

/-- Discard any partially written scratch state when a document or final quota
check rejects. The statement also covers failed publication or lost replies. -/
theorem rejected_batch (a : MutateApi.Adapter) (e : MutateApi.Entry) (env : Rules B)
    (ctx : Context) (req : Request B) (c : MutateApi.Command (Store B) Receipt) (h : MutateApi.Handoff)
    (scratch : Store B) (reason : String)
    (failed : ordinary env c.revision c.previous ctx req = .query scratch reason)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (permit : c.budgets.permit = .granted) (began : c.budgets.beginAttempt)
    (reserve reject : Replay.Capacity) (reserved : c.budgets.reserve = some reserve) (f1 : Replay.Source.fits reserve)
    (rejection : c.budgets.rejected = some reject) (f2 : Replay.Source.fits reject) (finished : c.budgets.finishRejected) :
    (MutateApi.invoke a e .active {c with work := ordinary env c.revision c.previous ctx req} h).visible =
      c.previous := by
  apply MutateApi.rejected_retains_prior a e {c with work := ordinary env c.revision c.previous ctx req} h c.previous [] .rejected (.query reason) authorized absent
  simpa [Atomic.Source.fresh,permit,began,reserved,f1,failed] using
    Atomic.query_rollback (Receipt := Receipt) c.previous scratch c.changed reason c.budgets reject rejection f2 finished

end Kasumi.BatchWriteApi
