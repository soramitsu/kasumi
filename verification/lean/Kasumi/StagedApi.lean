import Kasumi.StagedApiSource
import Kasumi.Batch
import Kasumi.Mutation

namespace Kasumi.StagedApi

structure Scope where
  tenant : String
  incarnation : String
  principal : String
  deriving DecidableEq

structure Ref where
  scope : Scope
  id : String
  digest : String
  deriving DecidableEq

structure Limits where
  operations : Nat
  assertions : Nat
  bytes : Nat
  collections : Nat
  chunkOperations : Nat
  chunkBytes : Nat
  documentBytes : Nat

structure Manifest where
  digests : List String
  bytes : Nat
  operations : Nat
  assertions : Nat
  reads : List String
  writes : List String

structure Operation (Body : Type) where
  collection : String
  id : String
  value : Mutation.Write Body
  expected : Mutation.Expected
  /-- Encoded Put or Patch value, zero for Delete. -/
  valueBytes : Nat

structure Chunk (Body : Type) where
  /-- SHA-256 of the canonical chunk and its encoded byte length. -/
  digest : String
  bytes : Nat
  operations : List (Operation Body)
  reads : List Batch.Assertion

inductive Error where
  | conflict | invalid | exhausted | quota | notFound | corrupt | source | denied | rejected (detail : String)
  deriving DecidableEq
abbrev Reply := Except Error UInt64

inductive Phase where
  | uploading | finished (outcome : Reply) | aborted (atRev : UInt64) | expired (atRev : UInt64)

structure Stage (Body : Type) where
  ref : Ref
  manifest : Manifest
  ttl : Nat
  expiry : Option Nat
  phase : Phase
  slot : Nat → Option (Chunk Body)

structure Status where
  ref : Ref
  manifest : Manifest
  received : List Nat
  expiry : Option Nat
  phase : Phase

def active : Phase → Bool | .uploading => true | _ => false

def resolved : Phase → Option Reply
  | .uploading => none
  | .finished r => some r
  | .aborted _ | .expired _ => some (.error .conflict)

/-- Reachable stages have no slot outside their manifest. Enumerating that domain
    in ascending order implements the selected BTreeMap's key/value order. -/
def received (s : Stage B) :=
  (List.range s.manifest.digests.length).filter fun i => (s.slot i).isSome

def chunks (s : Stage B) :=
  (List.range s.manifest.digests.length).filterMap s.slot

def status (s : Stage B) : Status := ⟨s.ref, s.manifest, received s, s.expiry, s.phase⟩

def clear (s : Stage B) (p : Phase) : Stage B := {s with slot := fun _ => none, phase := p}

def sweep (s : Stage B) (now : Nat) (revision : UInt64) : Stage B :=
  if active s.phase && s.expiry.any (· ≤ now) then clear s (.expired revision) else s

def validTtl (ttl : Nat) := decide (0 < ttl ∧ ttl ≤ Source.maxTtl)

def manifestBounds (digest : String → Bool) (l : Limits) (m : Manifest) : Bool :=
  !m.digests.isEmpty && m.digests.length ≤ Source.maxChunks && m.digests.all digest &&
  0 < m.operations && m.operations ≤ l.operations && m.assertions ≤ l.assertions &&
  0 < m.bytes && m.bytes ≤ l.bytes && !m.writes.isEmpty &&
  m.writes.length ≤ Source.maxCollections && m.reads.length ≤ Source.maxCollections &&
  m.writes.length ≤ l.collections && m.reads.length ≤ l.collections

def manifestDenial (name digest : String → Bool) (l : Limits) (m : Manifest) : Option Error :=
  if !manifestBounds digest l m then some .exhausted
  else if (m.reads ++ m.writes).all name then none else some .invalid

def manifestFits (name digest : String → Bool) (l : Limits) (m : Manifest) : Bool :=
  (manifestDenial name digest l m).isNone

/-- Scope/lineage is evaluated against verified credentials; authenticated storage
    selects the tenant and the permanent key hashes the verified principal and ID. -/
def scopeAllowed (tenant principal current : String) (lineage : List String) (scope : Scope) : Bool :=
  scope.tenant == tenant && scope.principal == principal &&
    (scope.incarnation == current || lineage.contains scope.incarnation)

def uploadAllowed (current : String) (s : Stage B) :=
  !(active s.phase) || s.ref.scope.incarnation == current

def matchesRef (r : Ref) (s : Stage B) : Bool := s.ref == r

def initial (r : Ref) (m : Manifest) (ttl : Nat) (expiry : Option Nat) (p : Phase) : Stage B :=
  ⟨r, m, ttl, expiry, p, fun _ => none⟩

/-- Suboperations run after authorization and the stamped expiry sweep. Temporary
    candidates below project successful record-accounting calls; outer quota,
    source or arithmetic failures may still prevent their publication. -/
def beginStage (r : Ref) (m : Manifest) (ttl now : Nat) (rev : UInt64) (current : String)
    (name digest : String → Bool) (l : Limits) (old : Option (Stage B)) :
    Except Error (Stage B × Reply) :=
  if !validTtl ttl then .error .invalid else
  match old with
  | some s =>
    if !matchesRef r s || s.ttl != ttl || !uploadAllowed current s then .error .conflict
    else .ok (s, (resolved s.phase).getD (.ok rev))
  | none =>
    if r.scope.incarnation != current then .error .conflict
    else if let some err := manifestDenial name digest l m then .error err
    else if now + ttl > UInt64.size - 1 then .error .invalid
    else .ok (initial r m ttl (some (now + ttl)) .uploading, .ok rev)

def readCollection : Batch.Assertion → Option String
  | .collection c _ | .document c _ _ => some c
  | _ => none

def chunkBounds (l : Limits) (c : Chunk B) : Bool :=
  c.operations.length ≤ l.chunkOperations && c.reads.length ≤ Source.maxChunkAssertions &&
  !(c.operations.isEmpty && c.reads.isEmpty) && c.bytes ≤ l.chunkBytes

def operationDenial (name : String → Bool) (l : Limits) (o : Operation B) : Option Error :=
  if !name o.collection || !name o.id then some .invalid
  else match o.value with
    | .delete => none
    | .put _ | .patch _ => if o.valueBytes ≤ l.documentBytes then none else some .exhausted

def chunkDenial (name : String → Bool) (l : Limits) (c : Chunk B) : Option Error :=
  if chunkBounds l c then c.operations.findSome? (operationDenial name l) else some .exhausted

def chunkFits (name : String → Bool) (l : Limits) (c : Chunk B) : Bool :=
  (chunkDenial name l c).isNone

def appendGate (name : String → Bool) (l : Limits) (s : Stage B) (i : Nat) (c : Chunk B) :
    Source.AppendGuard → Option Error
  | .index => if i < s.manifest.digests.length then none else some .invalid
  | .shape => chunkDenial name l c
  | .digest => if s.manifest.digests[i]? == some c.digest then none else some .conflict
  | .writes => if c.operations.all (fun o => s.manifest.writes.contains o.collection) then none else some .conflict
  | .reads => if (c.reads.filterMap readCollection).all s.manifest.reads.contains then none else some .conflict

def appendDenial (name : String → Bool) (l : Limits) (s : Stage B) (i : Nat) (c : Chunk B) :=
  Source.appendGuards.findSome? (appendGate name l s i c)

def ops (cs : List (Chunk B)) := cs.flatMap Chunk.operations
def assertions (cs : List (Chunk B)) := cs.flatMap Chunk.reads
def byteCount (cs : List (Chunk B)) := (cs.map Chunk.bytes).sum

def within (m : Manifest) (cs : List (Chunk B)) : Bool :=
  byteCount cs ≤ m.bytes && (ops cs).length ≤ m.operations && (assertions cs).length ≤ m.assertions

def insert (s : Stage B) (i : Nat) (c : Chunk B) : Stage B :=
  {s with slot := fun j => if i = j then some c else s.slot j}

/-- Cumulative uploaded counters equal the sums of retained chunks on reachable
    states; this projection uses those sums and assumes checked byte arithmetic fits. -/
def append (name : String → Bool) (l : Limits) (s : Stage B) (i : Nat) (c : Chunk B)
    (rev : UInt64) : Except Error (Stage B × Reply) :=
  match appendDenial name l s i c with
  | some e => .error e
  | none =>
    match resolved s.phase with
    | some r => .ok (s, r)
    | none =>
      if (s.slot i).isSome then .ok (s, .ok rev)
      else if within s.manifest (c :: chunks s) then .ok (insert s i c, .ok rev)
      else .error .conflict

def sameSet (xs ys : List String) :=
  xs.all ys.contains && ys.all xs.contains

def totalsMatch (s : Stage B) :=
  let cs := chunks s
  byteCount cs == s.manifest.bytes && (ops cs).length == s.manifest.operations &&
    (assertions cs).length == s.manifest.assertions &&
    sameSet ((assertions cs).filterMap readCollection) s.manifest.reads &&
    sameSet ((ops cs).map Operation.collection) s.manifest.writes

def hashesMatch (s : Stage B) :=
  (received s).all fun i => (s.slot i).map Chunk.digest == s.manifest.digests[i]?

inductive Attempt (Docs : Type) where
  | accepted (documents : Docs) (revision : UInt64)
  | deterministic (error : Error)
  | sourceFault | corrupt

inductive Final (B Docs : Type) where
  | outer (error : Error)
  | selected (s : Stage B) (documents : Docs) (result : Reply) (reindex : Bool)

/-- The supplied writer and uniqueness check operates on a scratch generation.
    The snapshot and original documents must refer to the same generation. -/
def finalize (s : Stage B) (old : Docs) (name : String → Bool) (snap : Batch.Snapshot)
    (now : UInt64) (limit : Nat) (write : List (Operation B) → Docs → Attempt Docs) : Final B Docs :=
  match resolved s.phase with
  | some r => .selected s old r false
  | none =>
    if (received s).length != s.manifest.digests.length then .outer .conflict
    else
      let fail := fun e => Final.selected (clear s (.finished (.error e))) old (.error e) false
      if !hashesMatch s then .outer .corrupt
      else if !totalsMatch s then fail .conflict
      else if !Batch.Source.validate name snap now (assertions (chunks s)) limit then
        fail (.rejected "read assertion")
      else match write (ops (chunks s)) old with
      | .sourceFault => .outer .source
      | .corrupt => .outer .corrupt
      | .deterministic e => fail e
      | .accepted updated r => .selected (clear s (.finished (.ok r))) updated (.ok r) true

def stopAdmission (name : String → Bool) (snap : Batch.Snapshot) (now : UInt64)
    (rs : List Batch.Assertion) (limit : Nat) :=
  rs.any (fun | .snapshot .. => true | _ => false) &&
  rs.any (fun | .before _ => true | _ => false) && Batch.Source.validate name snap now rs limit

/-- Stop-specific authority, validation under historical limits, and the
    admission assertions precede this point decision. -/
def stop (r : Ref) (m : Manifest) (ttl : Nat) (rev : UInt64) (current : String)
    (old : Option (Stage B)) : Except Error (Stage B) :=
  match old with
  | none => if r.scope.incarnation != current then .error .conflict
            else .ok (initial r m ttl none (.aborted rev))
  | some s =>
    if !matchesRef r s || s.ttl != ttl then .error .conflict
    else if active s.phase then .ok (clear s (.aborted rev)) else .ok s

def readStatus (r : Ref) (selected : Option (Stage B)) : Except Error Status :=
  match selected with
  | none => .error .notFound
  | some s => if matchesRef r s then .ok (status s) else .error .conflict


theorem scope_correct (tenant principal current : String) (lineage : List String) (scope : Scope) :
    scopeAllowed tenant principal current lineage scope = true ↔
      scope.tenant = tenant ∧ scope.principal = principal ∧
      (scope.incarnation = current ∨ scope.incarnation ∈ lineage) := by
  simp [scopeAllowed, and_assoc]

theorem begin_new (r : Ref) (m : Manifest) (ttl now : Nat) (rev : UInt64) (l : Limits)
    (name digest : String → Bool) (bounded : 0 < ttl ∧ ttl ≤ 86400000)
    (fits : manifestFits name digest l m = true) (noOverflow : now + ttl < UInt64.size) :
    beginStage (B := B) r m ttl now rev r.scope.incarnation name digest l none =
      .ok (initial r m ttl (some (now + ttl)) .uploading, .ok rev) := by
  change now + ttl < 18446744073709551616 at noOverflow
  have cap : now + ttl ≤ 18446744073709551615 := by omega
  have allowed : manifestDenial name digest l m = none := by simpa [manifestFits] using fits
  simp [beginStage, validTtl, Source.maxTtl, bounded.1, bounded.2, allowed, cap]

theorem begin_bad_name (r : Ref) (m : Manifest) (ttl now : Nat) (rev : UInt64) (l : Limits)
    (name digest : String → Bool) (valid : validTtl ttl = true) (bounds : manifestBounds digest l m = true)
    (invalidName : (m.reads ++ m.writes).all name = false) :
    beginStage (B := B) r m ttl now rev r.scope.incarnation name digest l none = .error .invalid := by
  simp [beginStage,valid,manifestDenial,bounds,invalidName]

theorem begin_changed_input (r : Ref) (m : Manifest) (ttl now : Nat) (rev : UInt64) (l : Limits)
    (name digest : String → Bool) (s : Stage B) (current : String)
    (t : validTtl ttl = true) (changed : s.ref ≠ r ∨ s.ttl ≠ ttl) :
    beginStage r m ttl now rev current name digest l (some s) = .error .conflict := by
  rcases changed with h | h <;> simp [beginStage, t, matchesRef, h]

theorem begin_replay (s : Stage B) (now : Nat) (rev : UInt64) (l : Limits)
    (name digest : String → Bool) (current : String)
    (t : validTtl s.ttl = true) (allowed : uploadAllowed current s = true) :
    beginStage s.ref s.manifest s.ttl now rev current name digest l (some s) =
      .ok (s, (resolved s.phase).getD (.ok rev)) := by
  simp [beginStage, t, matchesRef, allowed]

theorem sweep_at_deadline (s : Stage B) (t now : Nat) (revision : UInt64)
    (up : s.phase = .uploading) (expiry : s.expiry = some t) (due : t ≤ now) :
    sweep s now revision = clear s (.expired revision) := by
  simp [sweep, active, up, expiry, due]

theorem status_slot (s : Stage B) (i : Nat) :
    i ∈ (status s).received ↔ i < s.manifest.digests.length ∧ ∃ c, s.slot i = some c := by
  simp [status, received, Option.isSome_iff_exists]

theorem status_sorted (s : Stage B) : (status s).received.Pairwise (· < ·) := by
  exact List.pairwise_lt_range.sublist (List.filter_sublist ..)

theorem cleared_status (s : Stage B) (p : Phase) :
    status (clear s p) = ⟨s.ref, s.manifest, [], s.expiry, p⟩ := by
  simp [status, clear, received]

theorem status_of_selected (s : Stage B) :
    readStatus s.ref (some s) = .ok (status s) := by simp [readStatus, matchesRef]

theorem status_ref_mismatch (s : Stage B) (ref : Ref) (different : s.ref ≠ ref) :
    readStatus ref (some s) = .error .conflict := by simp [readStatus, matchesRef, different]

theorem append_checks (s : Stage B) (name : String → Bool) (l : Limits) (i : Nat) (c : Chunk B) :
    appendDenial name l s i c = none ↔
      i < s.manifest.digests.length ∧ chunkFits name l c = true ∧
      s.manifest.digests[i]? = some c.digest ∧
      (∀ o ∈ c.operations, o.collection ∈ s.manifest.writes) ∧
      (∀ r ∈ c.reads.filterMap readCollection, r ∈ s.manifest.reads) := by
  rw [appendDenial, List.findSome?_eq_none_iff]
  simp [Source.appendGuards, appendGate, chunkFits]
  intro _ _ _ _
  constructor
  · intro all r x mem h
    simpa [h] using all x mem
  · intro all x mem
    cases h : readCollection x with
    | none => rfl
    | some r => simp [all r x mem h]

theorem append_first_bad_target (s : Stage B) (name : String → Bool) (l : Limits) (i : Nat)
    (c : Chunk B) (op : Operation B) (rest : List (Operation B)) (rev : UInt64)
    (inside : i < s.manifest.digests.length) (bounds : chunkBounds l c = true)
    (head : c.operations = op :: rest) (bad : name op.collection = false ∨ name op.id = false) :
    append name l s i c rev = .error .invalid := by
  rcases bad with bad | bad <;>
    simp [append, appendDenial, Source.appendGuards, appendGate, inside, chunkDenial, bounds, head,
      operationDenial,bad]

theorem chunk_outer_bound_first (name : String → Bool) (l : Limits) (c : Chunk B)
    (over : chunkBounds l c = false) : chunkDenial name l c = some .exhausted := by
  simp [chunkDenial,over]

theorem append_duplicate (s : Stage B) (name : String → Bool) (l : Limits) (i : Nat) (c old : Chunk B)
    (rev : UInt64) (checks : appendDenial name l s i c = none) (up : s.phase = .uploading)
    (stored : s.slot i = some old) :
    append name l s i c rev = .ok (s, .ok rev) := by simp [append, checks, up, resolved, stored]

theorem append_slot (s : Stage B) (name : String → Bool) (l : Limits) (i : Nat) (c : Chunk B)
    (rev : UInt64) (checks : appendDenial name l s i c = none) (up : s.phase = .uploading)
    (missing : s.slot i = none) (cap : within s.manifest (c :: chunks s) = true) :
    append name l s i c rev = .ok (insert s i c, .ok rev) ∧
    (insert s i c).slot i = some c ∧ (∀ j, j ≠ i → (insert s i c).slot j = s.slot j) ∧
    (insert s i c).phase = .uploading := by
  simp [append, checks, up, resolved, missing, cap, insert]
  exact fun j h => by simp [Ne.symm h]

theorem append_replays_after_validation (s : Stage B) (name : String → Bool) (l : Limits)
    (i : Nat) (c : Chunk B) (rev : UInt64) (saved : Reply) (terminal : resolved s.phase = some saved) :
    append name l s i c rev = match appendDenial name l s i c with
      | some e => .error e | none => .ok (s, saved) := by
  cases h : appendDenial name l s i c <;> simp [append, h, terminal]

theorem incomplete_stays_open (s : Stage B) (old : Docs) (name : String → Bool) (snap : Batch.Snapshot)
    (now : UInt64) (limit : Nat) (write : List (Operation B) → Docs → Attempt Docs)
    (active_ : s.phase = .uploading) (missing : (received s).length ≠ s.manifest.digests.length) :
    finalize s old name snap now limit write = .outer .conflict := by simp [finalize, active_, resolved, missing]

theorem bad_totals_permanent (s : Stage B) (old : Docs) (name : String → Bool) (snap : Batch.Snapshot)
    (now : UInt64) (limit : Nat) (write : List (Operation B) → Docs → Attempt Docs)
    (up : s.phase = .uploading) (full : (received s).length = s.manifest.digests.length)
    (hashes : hashesMatch s = true) (bad : totalsMatch s = false) :
    finalize s old name snap now limit write =
      .selected (clear s (.finished (.error .conflict))) old (.error .conflict) false := by
  simp [finalize, up, resolved, full, hashes, bad]

theorem permanent_replay (s : Stage B) (old : Docs) (name : String → Bool) (snap : Batch.Snapshot)
    (now : UInt64) (limit : Nat) (write : List (Operation B) → Docs → Attempt Docs)
    (saved : Reply) (terminal : resolved s.phase = some saved) :
    finalize s old name snap now limit write = .selected s old saved false := by
  simp [finalize, terminal]

/-- After intrinsic checks, every source/uniqueness/writer result selects its
    own branch. An ordinary failure persists an error while discarding all
    scratch documents; source/corruption faults never synthesize a completion. -/
theorem final_selection (s : Stage B) (old : Docs) (name : String → Bool) (snap : Batch.Snapshot)
    (now : UInt64) (limit : Nat) (write : List (Operation B) → Docs → Attempt Docs)
    (up : s.phase = .uploading) (full : (received s).length = s.manifest.digests.length)
    (hashes : hashesMatch s = true) (totals : totalsMatch s = true)
    (reads : (assertions (chunks s)).length ≤ limit ∧ ((assertions (chunks s)).map Batch.address).Nodup ∧
      ∀ r ∈ assertions (chunks s), Batch.Holds name snap now r) :
    finalize s old name snap now limit write = match write (ops (chunks s)) old with
      | .sourceFault => .outer .source | .corrupt => .outer .corrupt
      | .deterministic e => .selected (clear s (.finished (.error e))) old (.error e) false
      | .accepted next r => .selected (clear s (.finished (.ok r))) next (.ok r) true := by
  have valid := (Batch.validate_correct ..).mpr reads
  simp [finalize, up, resolved, full, hashes, totals, valid]

theorem stop_guard (name : String → Bool) (snap : Batch.Snapshot) (now : UInt64)
    (rs : List Batch.Assertion) (limit : Nat) :
    stopAdmission name snap now rs limit = true ↔
      (∃ incarnation policy schema, .snapshot incarnation policy schema ∈ rs) ∧
      (∃ deadline, .before deadline ∈ rs) ∧ rs.length ≤ limit ∧
      (rs.map Batch.address).Nodup ∧ ∀ a ∈ rs, Batch.Holds name snap now a := by
  rw [stopAdmission, Bool.and_eq_true, Bool.and_eq_true, Batch.validate_correct]
  have hs : rs.any (fun | .snapshot .. => true | _ => false) = true ↔
      ∃ incarnation policy schema, .snapshot incarnation policy schema ∈ rs := by
    rw [List.any_eq_true]
    constructor
    · rintro ⟨a, h, m⟩
      cases a <;> simp_all
      exact ⟨_, _, _, h⟩
    · rintro ⟨i, p, sc, h⟩; exact ⟨.snapshot i p sc, h, rfl⟩
  have hb : rs.any (fun | .before _ => true | _ => false) = true ↔ ∃ t, .before t ∈ rs := by
    rw [List.any_eq_true]
    constructor
    · rintro ⟨a, h, m⟩
      cases a <;> simp_all
      exact ⟨_, h⟩
    · rintro ⟨t, h⟩; exact ⟨.before t, h, rfl⟩
  rw [hs, hb, and_assoc]

theorem stop_active (s : Stage B) (r : UInt64) (current : String) (up : s.phase = .uploading) :
    stop s.ref s.manifest s.ttl r current (some s) = .ok (clear s (.aborted r)) := by
  simp [stop, matchesRef, active, up]

theorem stop_terminal (s : Stage B) (rev : UInt64) (current : String) (done_ : active s.phase = false) :
    stop s.ref s.manifest s.ttl rev current (some s) = .ok s := by simp [stop, matchesRef, done_]

theorem stop_before_begin (r : Ref) (m : Manifest) (ttl now : Nat) (rev later : UInt64)
    (l : Limits) (name digest : String → Bool) (valid : validTtl ttl = true) :
    let stopped := initial (B := B) r m ttl none (.aborted rev)
    stop (B := B) r m ttl rev r.scope.incarnation none = .ok stopped ∧
    beginStage r m ttl now later r.scope.incarnation name digest l (some stopped) =
      .ok (stopped, .error .conflict) ∧
    (status stopped).expiry = none ∧ (status stopped).received = [] := by
  simp [stop, beginStage, matchesRef, valid, active, uploadAllowed, initial, resolved, status, received]


/-- Singleton branch of staged apply_mutations with version entries disabled.
    It projects admitted, non-archived mutable targets in collections for which
    schema, quota, index uniqueness, and the resolver permit this write. -/
def oneWriter (merge : B → B → B) (epoch rev : UInt64)
    (multi : List (Operation B) → Option (Mutation.Document B) → Attempt (Option (Mutation.Document B)))
    (os : List (Operation B)) (old : Option (Mutation.Document B)) :=
  match os with
  | [o] =>
    match Mutation.Source.execute merge false .mutable o.value o.expected old epoch rev false with
    | .ok effect => Attempt.accepted effect.slot rev
    | .error e => .deterministic (match e with
      | .conflict => .conflict | .forbidden => .denied | .notFound => .notFound)
  | _ => multi os old

/-- The final visible document and permanent receipt for a complete staged
    unconditional Put are calculated from its input. This instantiation never
    assumes that its writer returned a successful result. -/
theorem finalize_single_put (s : Stage B) (old : Option (Mutation.Document B))
    (name : String → Bool) (snap : Batch.Snapshot) (now epoch rev : UInt64) (limit : Nat)
    (merge : B → B → B)
    (multi : List (Operation B) → Option (Mutation.Document B) → Attempt (Option (Mutation.Document B)))
    (doc : B) (collection id : String) (valueBytes : Nat)
    (up : s.phase = .uploading) (full : (received s).length = s.manifest.digests.length)
    (hashes : hashesMatch s = true) (totals : totalsMatch s = true)
    (reads : (assertions (chunks s)).length ≤ limit ∧ ((assertions (chunks s)).map Batch.address).Nodup ∧
      ∀ a ∈ assertions (chunks s), Batch.Holds name snap now a)
    (one : ops (chunks s) = [⟨collection, id, .put doc, .any, valueBytes⟩]) :
    finalize s old name snap now limit (oneWriter merge epoch rev multi) =
      .selected (clear s (.finished (.ok rev))) (some ⟨rev, doc⟩) (.ok rev) true := by
  rw [final_selection s old name snap now limit _ up full hashes totals reads, one]
  rfl

/-- Status is read from the selected point record. A guarded Stop may already
    have taken effect when its subsequent read, encoding or response fence fails. -/
inductive StopReply where | status (s : Status) | unknown

def stopReply (selected : Option Status) (encoded fence : Bool) :=
  match selected with
  | some s => if encoded && fence then StopReply.status s else .unknown
  | none => .unknown

theorem stop_lost_ack (s : Stage B) (rev : UInt64) (current : String) (up : s.phase = .uploading)
    (encoded fence : Bool) (lost : encoded = false ∨ fence = false) :
    stop s.ref s.manifest s.ttl rev current (some s) = .ok (clear s (.aborted rev)) ∧
    stopReply (some (status (clear s (.aborted rev)))) encoded fence = .unknown ∧
    readStatus s.ref (some (clear s (.aborted rev))) = .ok ⟨s.ref, s.manifest, [], s.expiry, .aborted rev⟩ := by
  refine ⟨stop_active s rev current up, ?_, ?_⟩
  · rcases lost with h | h <;> simp [stopReply, h]
  · rw [show s.ref = (clear s (.aborted rev)).ref from rfl, status_of_selected, cleared_status]
    rfl

structure Capacity where
  auditBytes : Nat
  auditLimit : Nat
  snapshotFits : Bool
  completionFits : Bool

def canRetain (capacity : Capacity) :=
  capacity.auditBytes ≤ capacity.auditLimit && capacity.snapshotFits && capacity.completionFits

/-- Higher-level resource rejection starts from the original generation. A
    Finalize that took an active identity to a pending terminal can permanently
    record its resource error if the rejection candidate itself fits. -/
def resourceRejected (isFinalize : Bool) (old : Option (Stage B)) (oldDocs : Docs)
    (pending : Option (Stage B)) (resourceError : Error) (capacity : Capacity) :
    Option (Stage B) × Docs :=
  let candidate := match old, pending with
    | some previous, some completed =>
      if isFinalize && active previous.phase && !active completed.phase
      then some {completed with phase := .finished (.error resourceError)} else old
    | _, _ => old
  (if canRetain capacity then candidate else old, oldDocs)

theorem capacity_rollback (isFinalize : Bool) (old : Option (Stage B)) (oldDocs : Docs)
    (pending : Option (Stage B)) (e : Error) (capacity : Capacity) :
    (resourceRejected isFinalize old oldDocs pending e capacity).2 = oldDocs ∧
    ((capacity.auditBytes > capacity.auditLimit ∨ capacity.snapshotFits = false ∨ capacity.completionFits = false) →
      (resourceRejected isFinalize old oldDocs pending e capacity).1 = old) := by
  refine ⟨rfl, ?_⟩
  rintro (lim | hs | hc)
  · simp [resourceRejected, canRetain, Nat.not_le_of_gt lim]
  · simp [resourceRejected, canRetain, hs]
  · simp [resourceRejected, canRetain, hc]

theorem quota_finalization (old next : Stage B) (docs : Docs) (e : Error) (capacity : Capacity)
    (before : old.phase = .uploading) (done_ : active next.phase = false)
    (cap : capacity.auditBytes ≤ capacity.auditLimit ∧ capacity.snapshotFits = true ∧
      capacity.completionFits = true) :
    resourceRejected true (some old) docs (some next) e capacity =
      (some {next with phase := .finished (.error e)}, docs) := by
  have up : active old.phase = true := by simp [before, active]
  simp [resourceRejected, canRetain, up, done_, cap.1, cap.2.1, cap.2.2]

theorem manifest_count_bounds (name digest : String → Bool) (l : Limits) (m : Manifest)
    (admit : manifestFits name digest l m = true) :
    m.digests.length ≤ 512 ∧ 0 < m.operations ∧ m.operations ≤ l.operations ∧
    m.assertions ≤ l.assertions ∧ 0 < m.bytes ∧ m.bytes ≤ l.bytes ∧
    m.writes.length ≤ 1024 ∧ m.reads.length ≤ 1024 := by
  have bounds : manifestBounds digest l m = true := by
    cases h : manifestBounds digest l m <;> simp_all [manifestFits,manifestDenial]
  simp [manifestBounds, Source.maxChunks, Source.maxCollections, and_assoc] at bounds
  grind

theorem chunk_count_bounds (name : String → Bool) (l : Limits) (c : Chunk B)
    (valid : chunkFits name l c = true) :
    c.reads.length ≤ 512 ∧ c.operations.length ≤ l.chunkOperations ∧
    c.bytes ≤ l.chunkBytes ∧ (c.operations ≠ [] ∨ c.reads ≠ []) := by
  have bounds : chunkBounds l c = true := by
    cases h : chunkBounds l c <;> simp_all [chunkFits,chunkDenial]
  simp [chunkBounds, Source.maxChunkAssertions, and_assoc] at bounds
  grind

end Kasumi.StagedApi
