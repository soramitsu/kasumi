import Kasumi.CompoundUniqueWidth

namespace Kasumi.CompoundUnique
open UniqueRelease

def Owners (fits : Key → Bool) (t : Roots) (ds : List Change) : Prop :=
  ∀ d ∈ ds, ∀ k, d.old = some k → t.get fits k = some d.id

private theorem nodup_names (ks : List Key) : (ks.map name).Nodup ↔ ks.Nodup := by
  change List.Pairwise _ _ ↔ List.Pairwise _ _
  rw [List.pairwise_map]
  exact ⟨fun h => h.imp (fun dif eq => dif (congrArg name eq)),
         fun h => h.imp (fun dif eq => dif (name_injective _ _ eq))⟩

private theorem old_names (ds : List Change) :
    oldKeys (ds.map Change.project) = (ds.filterMap Change.old).map name := by
  rw [oldKeys,List.filterMap_map,List.map_filterMap]
  rfl

private theorem new_names (ds : List Change) :
    (ds.map Change.project).filterMap Delta.newKey = (ds.filterMap Change.next).map name := by
  rw [List.filterMap_map,List.map_filterMap]
  rfl

private theorem faithful_names (f : Key → Bool) (t : Roots) (resident : List Key)
    (h : ∀ k, k ∈ resident ↔ (t.get f k).isSome = true) (s : String) :
    s ∈ resident.map name ↔ (posting f t s).isSome = true := by
  by_cases rep : ∃ k, name k = s
  · obtain ⟨k,rfl⟩ := rep
    rw [represents_posting f t k,Option.isSome_map,← h k,List.mem_map]
    exact ⟨fun ⟨x,mem,same⟩ => name_injective x k same ▸ mem, fun mem => ⟨k,mem,rfl⟩⟩
  · simp only [posting,dif_neg rep,Option.isSome_none,Bool.false_eq_true,List.mem_map]
    apply iff_false_intro
    rintro ⟨k,_,eq⟩
    exact rep ⟨k,eq⟩

/-- An arbitrary number of changed tuples can cross between the two maps in
either direction. The result depends only on uniqueness of the final keys,
including keys of unaffected documents. The full tuple remains the key even
when its bounded byte encoding cannot fit in the directory. -/
theorem final_keys (f : Key → Bool) (t : Roots) (ds : List Change) (unaffected : List Key)
    (stable : ∀ d ∈ ds, d.unchanged = true → d.old = d.next)
    (owners : Owners f t ds) (unique : (unaffected ++ ds.filterMap Change.old).Nodup)
    (faithful : ∀ k, k ∈ unaffected ++ ds.filterMap Change.old ↔ (t.get f k).isSome = true) :
    check f t ds = if (unaffected ++ ds.filterMap Change.next).Nodup then .ok () else .error .Conflict := by
  let xs := ds.map Change.project
  let p := posting f t
  have owns : Owns p xs := by
    intro d mem k hit
    obtain ⟨e,inside,rfl⟩ := List.mem_map.mp mem
    obtain ⟨z,old,rfl⟩ := Option.map_eq_some_iff.mp hit
    change posting f t (name z) = some [e.id]
    rw [represents_posting f t z,owners e inside z old]
    rfl
  have prior : (unaffected.map name ++ oldKeys xs).Nodup := by
    simpa only [xs,old_names,← List.map_append,nodup_names] using unique
  have occ : ∀ k, k ∈ unaffected.map name ++ oldKeys xs ↔ (p k).isSome = true := by
    simpa only [xs,old_names,← List.map_append] using faithful_names f t _ faithful
  have fixed : ∀ d ∈ xs, d.unchanged = true → d.old = d.newKey := by
    intro d mem h
    obtain ⟨e,inside,rfl⟩ := List.mem_map.mp mem
    exact congrArg (Option.map name) (stable e inside h)
  have perm := UniqueLogical.final_keys_perm (unaffected.map name) xs prior fixed
  have outcome := UniqueIndex.final_unique p xs _ (List.nodup_append.mp prior).2.1 owns prior occ
  rw [check_refines f ds t p (represents_posting f t)]
  change UniqueIndex.validate p xs = _
  rw [outcome]
  have eq : (UniqueIndex.finalKeys (unaffected.map name ++ oldKeys xs) xs).Nodup ↔
      (unaffected ++ ds.filterMap Change.next).Nodup := by
    simpa only [xs,new_names,← List.map_append,nodup_names] using perm.nodup_iff
  by_cases ok : (unaffected ++ ds.filterMap Change.next).Nodup <;> simp [eq,ok]

/-- Release-before-claim also permits exchanges between a short key and an
overflow key. Only the original owner of each complete tuple matters. -/
theorem swap (fits : Key → Bool) (t : Roots) (a b : Key) (left right : String)
    (ne : a ≠ b) (first : t.get fits a = some left) (second : t.get fits b = some right) :
    check fits t [⟨left,some a,some b,false⟩,⟨right,some b,some a,false⟩] = .ok () := by
  rw [check_refines _ _ _ _ (represents_posting fits t)]
  apply UniqueIndex.swap _ (name a) (name b) left right (fun eq => ne (name_injective _ _ eq))
  · rw [represents_posting fits t a,first]; rfl
  · rw [represents_posting fits t b,second]; rfl

theorem corrupt_owner (fits : Key → Bool) (t : Roots) (d : Change) (ds : List Change)
    (key : Key) (old : d.old = some key) (wrong : t.get fits key ≠ some d.id) :
    check fits t (d :: ds) = .error .Corruption := by
  simp [check,release,old,wrong,UniqueIndex.Source.oldOwnerError]

structure Descriptor (B F V : Type) where
  collection : String
  ids : List String
  fields : List F
  compound : 1 < fields.length
  get : B → F → Option (Value V)
  normalize : F → V → String
  part : String → Width.Part
  prior : Roots

def Descriptor.fits (i : Descriptor B F V) := Width.fits i.part

/-- Compute same_fields on the original JSON operands, before normalizing
scalars. Normalization can identify different decimal spellings. -/
def change [DecidableEq V] (i : Descriptor B F V) (id : String) (old next : Option (Mutation.Document B)) : Change :=
  let key := fun (d : Mutation.Document B) => tuple i.fields (i.get d.body) i.normalize
  ⟨id,old.bind key,next.bind key,
    match old,next with
    | some a,some b => i.fields.all fun f => decide (i.get a.body f = i.get b.body f)
    | _,_ => false⟩

def changes [DecidableEq V] (i : Descriptor B F V) (old next : BatchWriteApi.Store B)
    (touched : BatchWriteApi.Target → Bool) : List Change :=
  (i.ids.filter fun id => touched (i.collection,id)).map fun id =>
    change i id (old.slot (i.collection,id)) (next.slot (i.collection,id))

theorem stable_changes [DecidableEq V] (i : Descriptor B F V) (old next : BatchWriteApi.Store B)
    (touched : BatchWriteApi.Target → Bool) :
    ∀ d ∈ changes i old next touched, d.unchanged = true → d.old = d.next := by
  intro d member h
  obtain ⟨id,_,rfl⟩ := List.mem_map.mp member
  cases a : old.slot (i.collection,id) <;> cases b : next.slot (i.collection,id) <;> simp_all [change]
  exact same_fields_key _ _ _ _ h

def withIndex [DecidableEq V] (c : StagedFinalize.Checks B) (i : Descriptor B F V) : StagedFinalize.Checks B :=
  { c with indexes := fun old next changed =>
      UniqueIndex.stageResult (check i.fits i.prior (changes i old next changed)) }

/-- For one resident compound constraint, derive the staged writer decision
from every old/new document in the journal and the unaffected keys. The two
visits return the same source records, whose scalar conversions succeeded.
The journal enumerates all affected IDs of the one changed collection. -/
theorem staged_decision [DecidableEq V] (i : Descriptor B F V) (c : StagedFinalize.Checks B)
    (s : StagedApi.Stage B) (old : BatchWriteApi.Store B) (env : BatchWriteApi.Rules B)
    (ctx : BatchWriteApi.Context) (limit : Nat) (rev : UInt64)
    (admit : StagedFinalize.Admitted s old env (withIndex c i) ctx limit rev)
    (unaffected : List Key) :
    let ops := StagedFinalize.operations s
    let candidate := ops.foldl (BatchWriteApi.applySpec env.merge rev) old
    let touched := StagedFinalize.changed ops
    let ds := changes i old candidate touched
    (∀ k, touched k = true ↔ k.1 = i.collection ∧ k.2 ∈ i.ids) →
    Owners i.fits i.prior ds →
    (unaffected ++ ds.filterMap Change.old).Nodup →
    (∀ k, k ∈ unaffected ++ ds.filterMap Change.old ↔ (i.prior.get i.fits k).isSome = true) →
    (∀ k, touched k = true ↔ k.1 = i.collection ∧ k.2 ∈ ds.map Change.id) ∧
    StagedApi.finalize s old Get.validName (BatchWriteApi.snapshot env old ctx) ctx.evaluatedAt limit
      (StagedFinalize.writer (withIndex c i) env rev) =
      if (unaffected ++ ds.filterMap Change.next).Nodup then
        .selected (StagedApi.clear s (.finished (.ok rev))) candidate (.ok rev) true
      else .selected (StagedApi.clear s (.finished (.error .conflict))) old (.error .conflict) false := by
  intro ops candidate touched ds complete owners unique faithful
  constructor
  · rintro ⟨coll,id⟩
    have ids : ds.map Change.id = i.ids.filter fun id => touched (i.collection,id) := by
      simp [ds,changes,List.map_map,change,Function.comp_def]
    rw [ids,complete,List.mem_filter]
    by_cases same : coll = i.collection <;> simp_all
  · rw [StagedFinalize.finalize_batch _ _ _ _ _ _ _ admit]
    change (match UniqueIndex.stageResult (check i.fits i.prior ds) with
      | .ok _ => _ | .error .source => _ | .error .corrupt => _ | .error _ => _) = _
    rw [final_keys i.fits i.prior ds unaffected (stable_changes i old candidate touched) owners unique faithful]
    by_cases yes : (unaffected ++ ds.filterMap Change.next).Nodup <;> simp [yes,UniqueIndex.stageResult] <;> rfl

/-- The private branch after the ordinary writer elected resident validation
and completed its document edits. The durable shortcut and publication are
separate effects. -/
def resident [DecidableEq V] (i : Descriptor B F V) (indexName : String)
    (env : BatchWriteApi.Rules B) (rev : UInt64) (old : BatchWriteApi.Store B)
    (ctx : BatchWriteApi.Context) (request : BatchWriteApi.Request B) :
    Atomic.Attempt (BatchWriteApi.Store B) BatchWriteApi.Receipt String :=
  match BatchWriteApi.ordinary env rev old ctx request with
  | .complete next receipt =>
    match check i.fits i.prior (changes i old next (StagedFinalize.changed request.ops)) with
    | .ok () => .complete next receipt
    | .error .Corruption => .corrupt next
    | .error .Conflict => .query next ("unique index " ++ indexName ++ " conflicts")
    | .error e => .query next (reprStr e)
  | .query scratch e => .query scratch e
  | .source scratch => .source scratch
  | .corrupt scratch => .corrupt scratch

theorem ordinary_decision [DecidableEq V] (i : Descriptor B F V) (indexName : String)
    (env : BatchWriteApi.Rules B) (rev : UInt64) (old : BatchWriteApi.Store B)
    (ctx : BatchWriteApi.Context) (request : BatchWriteApi.Request B)
    (a : BatchWriteApi.Admissible env rev old ctx request) (unaffected : List Key) :
    let candidate := request.ops.foldl (BatchWriteApi.applySpec env.merge rev) old
    let touched := StagedFinalize.changed request.ops
    let ds := changes i old candidate touched
    Owners i.fits i.prior ds → (unaffected ++ ds.filterMap Change.old).Nodup →
    (∀ k, k ∈ unaffected ++ ds.filterMap Change.old ↔ (i.prior.get i.fits k).isSome = true) →
    resident i indexName env rev old ctx request =
      if (unaffected ++ ds.filterMap Change.next).Nodup then
        .complete candidate ⟨rev,(request.ops.map BatchWriteApi.Op.target).reverse⟩
      else .query candidate ("unique index " ++ indexName ++ " conflicts") := by
  intro next touched ds owners unique faithful
  have gate := (Batch.ordinary_read_gate ..).mpr a.reads
  have written : BatchWriteApi.ordinary env rev old ctx request =
      .complete next ⟨rev,(request.ops.map BatchWriteApi.Op.target).reverse⟩ := by
    simpa [BatchWriteApi.ordinary,Nat.not_lt.mpr a.count,Nat.not_lt.mpr a.bytes,gate,next] using
      BatchWriteApi.legal_batch_executes env rev request.ops old a.targets a.legal a.quota
  simp only [resident,written]
  change (match check i.fits i.prior ds with
    | .ok () => _ | .error .Corruption => _ | .error .Conflict => _ | .error _ => _) = _
  rw [final_keys i.fits i.prior ds unaffected (stable_changes i old next touched) owners unique faithful]
  by_cases yes : (unaffected ++ ds.filterMap Change.next).Nodup <;> simp [yes]

end Kasumi.CompoundUnique
