import Kasumi.BatchWriteApi
import Kasumi.StagedApi
import Kasumi.StagedFinalizeSource

/-! Finalize on a complete, authorized stage after expiry processing and point
lookup. The writer operates on the same document/epoch maps as the ordinary
batch proof. Chunks enumerate the manifest domain in ascending index order;
the stage invariant excludes keys outside that domain. The applied revision,
serialized byte sizes and digests are those of the selected engine generation.
This module ends at staging::apply, on successful terminal-record accounting. -/
namespace Kasumi.StagedFinalize
open BatchWriteApi
open StagedApi (Stage Operation Error)

/-- The Rust flattening collects references to the original Mutation objects. -/
def operation (o : Operation B) : Op B := ⟨(o.collection, o.id), o.value, o.expected⟩

def operations (s : Stage B) := (StagedApi.ops (StagedApi.chunks s)).map operation

/-- Membership in changes(&stage), projected from its collection-to-ID sets. -/
def changed (ops : List (Op B)) (k : Target) : Bool := (ops.map Op.target).contains k

/-- Observations supplied by external Rust helpers. Expansion uses the staged
transaction byte limit. A row observation covers physical access, successful
merge interpretation, schema, encoded size and accounting. The unique-index
pass gets the original and computed generations and the exact set of changed
IDs. Each admitted target occurs once, so its observed row result is unambiguous. -/
structure Checks (B : Type) where
  expansion : Store B → List (Op B) → Except Error Unit
  row : Op B → Except Error Unit
  indexes : Store B → Store B → (Target → Bool) → Except Error Unit

def rowError : Mutation.Rejection → Error
  | .conflict => .conflict | .forbidden => .denied | .notFound => .notFound

def fault : Error → StagedApi.Attempt D
  | .source => .sourceFault | .corrupt => .corrupt | e => .deterministic e

/-- Staged execution keeps the duplicate-target set separately from the
versions map. A suppressed receipt entry never affects conflict detection. -/
def runRows (c : Checks B) (env : Rules B) (rev : UInt64) (s : Store B)
    (seen versions : List Target) : List (Op B) → Except Error (Store B × Receipt)
  | [] => if env.finalQuota s then .ok (s, ⟨rev,versions⟩) else .error .quota
  | op :: rest =>
    if !Get.validName op.target.2 || seen.contains op.target then .error .invalid
    else match env.mode op.target.1 with
    | none => .error .notFound
    | some mode =>
      match Mutation.Source.execute env.merge (env.archived op.target).isSome mode op.write op.expected
          (s.slot op.target) (s.epoch op.target.1) rev Source.stagedVersions with
      | .error e => .error (rowError e)
      | .ok v => match c.row op with
        | .error e => .error e
        | .ok _ => runRows c env rev (update s op.target v) (op.target :: seen)
            (if v.receiptEntry.isSome then op.target :: versions else versions) rest

theorem switches_receipt_only (merge : B → B → B) (arch : Bool) (mode : Mutation.Mode)
    (op : Mutation.Write B) (ex : Mutation.Expected) (old : Option (Mutation.Document B))
    (epoch rev : UInt64) :
    Mutation.Source.execute merge arch mode op ex old epoch rev Source.stagedVersions =
      (Mutation.Source.execute merge arch mode op ex old epoch rev Source.ordinaryVersions).map
        (fun v => {v with receiptEntry := none}) := by
  simp only [Mutation.Source.execute]
  split <;> try rfl
  split <;> try rfl
  split <;> try rfl
  cases h : Mutation.Source.replacement merge op old with
  | error => rfl
  | ok value => cases value <;> rfl

/-- Any successful ordinary row loop has exactly the same installed documents
and epochs in staged mode. The staged loop emits no new receipt entries. -/
theorem ordinary_to_staged (c : Checks B) (env : Rules B) (rev : UInt64) (os : List (Op B))
    (s after : Store B) (seen versions : List Target) (r : Receipt)
    (rows : ∀ o ∈ os, c.row o = .ok ())
    (h : loop env rev s seen os = .complete after r) :
    runRows c env rev s seen versions os = .ok (after, ⟨rev,versions⟩) := by
  induction os generalizing s seen with
  | nil =>
    simp only [loop] at h
    split at h
    next quota => cases h; simp [runRows,quota]
    · contradiction
  | cons op rest ih =>
    simp only [loop] at h
    split at h
    · contradiction
    next guard =>
      split at h
      · contradiction
      next mode found =>
        split at h
        · contradiction
        next eff step =>
          have staged := switches_receipt_only env.merge (env.archived op.target).isSome mode
            op.write op.expected (s.slot op.target) (s.epoch op.target.1) rev
          rw [show Source.ordinaryVersions = true from rfl,step] at staged
          have continue_ := ih _ _ (fun o ho => rows o (List.mem_cons_of_mem _ ho)) h
          simp only [runRows,if_neg guard,found,staged,Except.map,rows op (List.mem_cons_self ..)]
          exact continue_

/-- The callback used by StagedApi.finalize. The extra index validation is
specific to this staged call site; a failed check discards the scratch store. -/
def writer (c : Checks B) (env : Rules B) (rev : UInt64) (os : List (Operation B)) (s : Store B) :
    StagedApi.Attempt (Store B) :=
  let xs := os.map operation
  match c.expansion s xs with
  | .error e => fault e
  | .ok _ =>
    match runRows c env rev s [] [] xs with
    | .error e => fault e
    | .ok (after,r) =>
      match c.indexes s after (changed xs) with
      | .error e => fault e
      | .ok _ => .accepted after r.revision

/-- The staged assertion limit and staged patch byte limit apply to the
flattened transaction. The ordinary envelope's operation/byte caps apply only
at its own call site and are unnecessary here. -/
structure Admitted (s : Stage B) (old : Store B) (env : Rules B) (c : Checks B)
    (ctx : Context) (limit : Nat) (rev : UInt64) : Prop where
  uploading : s.phase = .uploading
  full : (StagedApi.received s).length = s.manifest.digests.length
  hashes : StagedApi.hashesMatch s = true
  totals : StagedApi.totalsMatch s = true
  reads : let rs := StagedApi.assertions (StagedApi.chunks s)
          rs.length ≤ limit ∧ (rs.map Batch.address).Nodup ∧
            ∀ a ∈ rs, Batch.Holds Get.validName (snapshot env old ctx) ctx.evaluatedAt a
  targets : ((operations s).map Op.target).Nodup
  legal : ∀ o ∈ operations s, Legal env (old.slot o.target) o
  quota : env.finalQuota ((operations s).foldl (applySpec env.merge rev) old)
  expansion : c.expansion old (operations s) = .ok ()
  rows : ∀ o ∈ operations s, c.row o = .ok ()

/-- For any number of chunks and operations, derive the complete candidate
from the independent ordinary batch specification. It is submitted to the
index checker with the original store and exactly the staged target set.
Successful index validation selects the candidate and clears the payload.
A deterministic unique conflict selects the old store and a failed permanent
terminal. Corruption or loss of a document source returns an outer failure. -/
theorem finalize_batch (s : Stage B) (old : Store B) (env : Rules B) (c : Checks B)
    (ctx : Context) (limit : Nat) (rev : UInt64) (a : Admitted s old env c ctx limit rev) :
    let xs := operations s
    let after := xs.foldl (applySpec env.merge rev) old
    StagedApi.finalize s old Get.validName (snapshot env old ctx) ctx.evaluatedAt limit (writer c env rev) =
      match c.indexes old after (changed xs) with
      | .ok _ => .selected (StagedApi.clear s (.finished (.ok rev))) after (.ok rev) true
      | .error .source => .outer .source
      | .error .corrupt => .outer .corrupt
      | .error e => .selected (StagedApi.clear s (.finished (.error e))) old (.error e) false := by
  dsimp only
  have normal := legal_batch_executes env rev (operations s) old a.targets a.legal a.quota
  have staged := ordinary_to_staged c env rev (operations s) old _ [] [] _ a.rows normal
  rw [StagedApi.final_selection _ _ _ _ _ _ _ a.uploading a.full a.hashes a.totals a.reads]
  have flattened : (StagedApi.ops (StagedApi.chunks s)).map operation = operations s := rfl
  simp only [writer,flattened,a.expansion,staged]
  cases hc : c.indexes old ((operations s).foldl (applySpec env.merge rev) old) (changed (operations s)) with
  | ok u => cases u; rfl
  | error e => cases e <;> rfl

/-- An admitted, index-valid Finalize installs the exact distinct edits. Every
unaffected key keeps its old value. A patch reads that key's original body,
including when it shares its collection with edits from other chunks. -/
theorem finalized_documents (s : Stage B) (old : Store B) (env : Rules B) (c : Checks B)
    (ctx : Context) (limit : Nat) (rev : UInt64) (a : Admitted s old env c ctx limit rev)
    (indexValid : c.indexes old ((operations s).foldl (applySpec env.merge rev) old)
      (changed (operations s)) = .ok ()) :
    let xs := operations s
    let after := xs.foldl (applySpec env.merge rev) old
    StagedApi.finalize s old Get.validName (snapshot env old ctx) ctx.evaluatedAt limit (writer c env rev) =
      .selected (StagedApi.clear s (.finished (.ok rev))) after (.ok rev) true ∧
    (∀ k, k ∉ xs.map Op.target → after.slot k = old.slot k) ∧
    (∀ o ∈ xs, after.slot o.target = desired env.merge rev o.write (old.slot o.target)) := by
  have normal := legal_batch_executes env rev (operations s) old a.targets a.legal a.quota
  have result := complete_batch env rev (operations s) old _ _ normal
  exact ⟨by simpa only [indexValid] using finalize_batch s old env c ctx limit rev a,
         result.2.2.2⟩

/-- Exact index-delta membership, including operations from every staged chunk. -/
theorem changed_exact (s : Stage B) (k : Target) :
    changed (operations s) k = true ↔
      ∃ i < s.manifest.digests.length, ∃ chunk, s.slot i = some chunk ∧
        ∃ o ∈ chunk.operations, (o.collection, o.id) = k := by
  simp only [changed,List.contains_iff_mem,operations,List.mem_map,StagedApi.ops,
    List.mem_flatMap,StagedApi.chunks,List.mem_filterMap,List.mem_range]
  constructor
  · rintro ⟨op, ⟨o, ⟨chunk, ⟨i, bound, slot⟩, inChunk⟩, rfl⟩, rfl⟩
    exact ⟨i,bound,chunk,slot,o,inChunk,rfl⟩
  · rintro ⟨i,bound,chunk,slot,o,inChunk,rfl⟩
    exact ⟨operation o,⟨o,⟨chunk,⟨i,bound,slot⟩,inChunk⟩,rfl⟩,rfl⟩

end Kasumi.StagedFinalize
