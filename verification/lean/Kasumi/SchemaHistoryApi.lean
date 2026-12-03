import Kasumi.SchemaHistoryApiArchive
import Kasumi.AdminWrite
import Kasumi.Batch

namespace Kasumi.SchemaHistoryApi

abbrev Code := Kasumi.AdminWrite.Code
abbrev State := Kasumi.AdminWrite.State
abbrev Definition := Kasumi.AdminWrite.Definition
abbrev Collection := Kasumi.AdminWrite.Collection

inductive Failure where | query (error : Code) | source
abbrev Work := Except Failure

structure Change where
  definition : Definition
  /-- None is Create. Some epoch is Replace. -/
  replaceEpoch : Option UInt64

structure Request where
  /-- The permanent tenant-local key hashes the principal and activation ID;
      the digest separately hashes the complete, typed original request. -/
  key : String
  digest : String
  sourceIncarnation : String
  sourceSchema : UInt64
  changes : List Change
  reads : List Batch.Assertion
  encodedBytes : Nat

structure Record where
  digest : String
  outcome : Except Code UInt64

structure Env where
  incarnation : String
  snapshot : Batch.Snapshot
  now : UInt64
  revision : UInt64
  validate : Collection → Work Unit
  metadata : State → Work Unit
  readError : Code
  /-- Number of bytes needed for the canonical record, key and separator. -/
  entryBytes : Record → Nat
  headroom : Nat

def liftResult : Except Code A → Work A
  | .ok a => .ok a | .error e => .error (.query e)

def changeOne (env : Env) (s : State) (c : Change) : Work State :=
  let old := s.collections c.definition.name
  if c.replaceEpoch.any (fun expected => old.any (fun k => k.dataEpoch != expected)) then
    .error (.query .Conflict)
  else match AdminWrite.prepare c.definition old c.replaceEpoch.isNone with
  | .error err => .error (.query err)
  | .ok prepared => match env.validate prepared with
    | .error err => .error err
    | .ok () => .ok {s with collections := AdminWrite.replaceAt s prepared}

def changes (env : Env) (s : State) : List Change → Work State
  | [] => .ok s
  | c :: cs => match changeOne env s c with
    | .error e => .error e
    | .ok next => changes env next cs

def finishStep (env : Env) (s : State) : Source.Finish → Work State
  | .metadata => do env.metadata s; return s
  | .schema => do let epoch ← liftResult (AdminWrite.next s.schemaEpoch); return {s with schemaEpoch := epoch}
  | .policy => do let epoch ← liftResult (AdminWrite.next s.policyEpoch); return {s with policyEpoch := epoch}

def activate (e : Env) (s : State) (q : Request) : Work State :=
  if !Batch.Source.validate Kasumi.Get.validName e.snapshot e.now q.reads Source.maxReads then
    .error (.query e.readError)
  else if e.incarnation != q.sourceIncarnation || s.schemaEpoch != q.sourceSchema then .error (.query .Conflict)
  else match changes e s q.changes with
    | .ok changed => Source.finishing.foldlM (finishStep e) changed
    | .error err => .error err

structure Selected where
  state : State
  record : Option Record
  result : Except Code UInt64
  changed : Bool

inductive Prepare where | outer (error : Failure) | selected (next : Selected)

/-- After ACL, name, digest and encoded-size checks, prepare a fresh record or
    replay the selected permanent row. A source error or corruption cannot
    publish a deterministic outcome. -/
def retain (e : Env) (s : State) (q : Request) (next : State) (outcome : Except Code UInt64)
    (changed : Bool) : Prepare :=
  let record := Record.mk q.digest outcome
  if e.entryBytes record + e.headroom + s.usage.schemaActivations > s.limits.schemaActivations then
    .outer (.query .QuotaExceeded)
  else match outcome with
    | .error .Corruption => .outer (.query .Corruption)
    | _ => .selected ⟨next, some record, outcome, changed⟩

def selectResult (e : Env) (s : State) (q : Request) : Work State → Prepare
  | .error .source => .outer .source
  | .error (.query err) => retain e s q s (.error err) false
  | .ok n => retain e s q n (.ok e.revision) true

def prepare (e : Env) (s : State) (q : Request) (row : Option Record) : Prepare :=
  match row with
  | some r => if r.digest == q.digest then .selected ⟨s, some r, r.outcome, false⟩ else .outer (.query .Conflict)
  | none =>
    if q.changes.isEmpty || q.changes.length > Source.maxChanges || q.encodedBytes > Source.maxBytes
    then .outer (.query .ResourceExhausted)
    else if !(q.changes.map (fun c => c.definition.name)).Nodup then .outer (.query .InvalidArgument)
    else selectResult e s q (activate e s q)

def status (digest : String) : Option Record → Except Code Record
  | none => .error .NotFound
  | some r => if r.digest == digest then .ok r else .error .Conflict

def readAdmission (e : Env) (rs : List Batch.Assertion) :=
  Batch.Source.validate Kasumi.Get.validName e.snapshot e.now rs Source.maxReads

def readStatus (e : Env) (rs : List Batch.Assertion) (digest : String) (row : Option Record)
    (release : Bool) : Option (Except Code Record) :=
  if readAdmission e rs then
    match status digest row with
    | .error err => some (.error err)
    | .ok r => if release then some (.ok r) else none
  else some (.error e.readError)

theorem status_with_current_reads (e : Env) (rs : List Batch.Assertion) (r : Record) (released : Bool)
    (checks : rs.length ≤ 512 ∧ (rs.map Batch.address).Nodup ∧
      ∀ a ∈ rs, Batch.Holds Kasumi.Get.validName e.snapshot e.now a) :
    readStatus e rs r.digest (some r) released = if released then some (.ok r) else none := by
  have gate := (Batch.validate_correct Kasumi.Get.validName e.snapshot e.now rs 512).mpr checks
  simp [readStatus, readAdmission, Source.maxReads, gate, status]

theorem replay_without_reapplication (e : Env) (s : State) (q : Request) (r : Record) :
    prepare e s q (some r) =
      if r.digest = q.digest then .selected ⟨s, some r, r.outcome, false⟩ else .outer (.query .Conflict) := by
  simp [prepare]

theorem stale_schema (e : Env) (s : State) (q : Request)
    (reads : readAdmission e q.reads = true)
    (stale : e.incarnation ≠ q.sourceIncarnation ∨ s.schemaEpoch ≠ q.sourceSchema) :
    activate e s q = .error (.query .Conflict) := by
  unfold readAdmission at reads
  rcases stale with h | h <;> simp [activate, reads, h]

def docs (s : State) (name : String) :=
  (s.collections name).elim [] AdminWrite.Collection.documents
def dataEpoch (s : State) (name : String) :=
  (s.collections name).elim 0 AdminWrite.Collection.dataEpoch

private theorem change_frame (e : Env) (s n : State) (c : Change)
    (ok : changeOne e s c = .ok n) :
    (∀ k, docs n k = docs s k ∧ dataEpoch n k = dataEpoch s k) ∧
    n.schemaEpoch = s.schemaEpoch ∧ n.policyEpoch = s.policyEpoch := by
  unfold changeOne at ok
  dsimp only at ok
  split at ok
  · contradiction
  · cases hp : AdminWrite.prepare c.definition (s.collections c.definition.name) c.replaceEpoch.isNone with
    | error err => simp [hp] at ok
    | ok prepared =>
      cases hv : e.validate prepared with
      | error err => simp [hp, hv] at ok
      | ok u =>
        cases u
        simp [hp, hv] at ok
        subst n
        obtain ⟨defn, ep, d, _, _⟩ := AdminWrite.prepared_preserves_documents _ _ _ _ hp
        refine ⟨?_, rfl, rfl⟩
        intro k
        by_cases eq : k = c.definition.name
        · subst k; simp [docs, dataEpoch, AdminWrite.replaceAt, defn, ep, d]
        · simp [docs, dataEpoch, AdminWrite.replaceAt, defn, eq]

theorem changes_preserve_data (e : Env) (s n : State) (cs : List Change) (ok : changes e s cs = .ok n) :
    (∀ k, docs n k = docs s k ∧ dataEpoch n k = dataEpoch s k) ∧
    n.schemaEpoch = s.schemaEpoch ∧ n.policyEpoch = s.policyEpoch := by
  induction cs generalizing s with
  | nil => cases ok; simp
  | cons c cs ih =>
    cases step : changeOne e s c with
    | error err => simp [changes, step] at ok
    | ok next =>
      have frame := change_frame e s next c step
      have rest := ih next (by simpa [changes, step] using ok)
      exact ⟨fun k => ⟨(rest.1 k).1.trans (frame.1 k).1, (rest.1 k).2.trans (frame.1 k).2⟩,
             rest.2.1.trans frame.2.1, rest.2.2.trans frame.2.2⟩

theorem stale_is_retained (e : Env) (s : State) (q : Request)
    (read : readAdmission e q.reads = true)
    (stale : e.incarnation ≠ q.sourceIncarnation ∨ s.schemaEpoch ≠ q.sourceSchema)
    (nonempty : q.changes ≠ []) (bound : q.changes.length ≤ 128 ∧ q.encodedBytes ≤ 8388608)
    (unique : (q.changes.map (fun c => c.definition.name)).Nodup)
    (reserve : e.entryBytes ⟨q.digest, .error .Conflict⟩ + e.headroom + s.usage.schemaActivations ≤
      s.limits.schemaActivations) :
    prepare e s q none = .selected ⟨s, some ⟨q.digest, .error .Conflict⟩, .error .Conflict, false⟩ := by
  simp [prepare, nonempty, Nat.not_lt.mpr bound.1, Nat.not_lt.mpr bound.2, Source.maxChanges, Source.maxBytes, unique,
        stale_schema e s q read stale, selectResult, retain, Nat.not_lt.mpr reserve]

theorem deterministic_rollback (e : Env) (s : State) (q : Request) (err : Code)
    (ordinary : err ≠ .Corruption) :
    selectResult e s q (.error (.query err)) =
      if e.entryBytes ⟨q.digest, .error err⟩ + e.headroom + s.usage.schemaActivations ≤ s.limits.schemaActivations
      then .selected ⟨s, some ⟨q.digest, .error err⟩, .error err, false⟩
      else .outer (.query .QuotaExceeded) := by
  by_cases cap : e.entryBytes ⟨q.digest, .error err⟩ + e.headroom + s.usage.schemaActivations ≤ s.limits.schemaActivations
  <;> cases err <;> simp_all [selectResult, retain]

theorem source_failure_has_no_candidate (e : Env) (s : State) (q : Request) :
    selectResult e s q (.error .source) = .outer .source ∧
    (∃ err, selectResult e s q (.error (.query .Corruption)) = .outer (.query err)) := by
  refine ⟨rfl, ?_⟩
  simp only [selectResult, retain]
  split <;> exact ⟨_, rfl⟩

def newlyCreated (s : State) (d : Definition) : State :=
  {s with collections := AdminWrite.replaceAt s ⟨d, 0, [], [], 0⟩}

theorem singleton_create (e : Env) (s : State) (q : Request) (d : Definition)
    (request : q.changes = [⟨d, none⟩]) (source_ : e.incarnation = q.sourceIncarnation ∧
      s.schemaEpoch = q.sourceSchema)
    (read : readAdmission e q.reads = true) (name : Kasumi.Get.validName d.name = true)
    (eligible : (!d.archivable || d.appendOnly) = true) (absent : s.collections d.name = none)
    (valid : e.validate ⟨d, 0, [], [], 0⟩ = .ok ()) (budgetOK : e.metadata (newlyCreated s d) = .ok ())
    (schema : s.schemaEpoch ≠ 18446744073709551615) (policy : s.policyEpoch ≠ 18446744073709551615) :
    activate e s q = .ok {(newlyCreated s d) with schemaEpoch := s.schemaEpoch + 1, policyEpoch := s.policyEpoch + 1} := by
  have checked : AdminWrite.prepare d none true = .ok ⟨d,0,[],[],0⟩ := by
    simp [AdminWrite.prepare, AdminWrite.need, name, eligible, bind, Except.bind, pure, Except.pure]
  have change : changes e s q.changes = .ok (newlyCreated s d) := by
    simp [changes, changeOne, request, absent, checked, valid, newlyCreated]
  unfold readAdmission at read
  have aligned : (e.incarnation != q.sourceIncarnation || s.schemaEpoch != q.sourceSchema) = false := by
    simp [source_.1, source_.2]
  simp only [activate, read, Bool.not_true, aligned, Bool.false_eq_true, ↓reduceIte, change]
  simp [Source.finishing, List.foldlM, finishStep, budgetOK, liftResult, AdminWrite.next, bind, Except.bind, pure, Except.pure]
  simp [newlyCreated, schema, policy]

/-- A quota rollback can substitute the resource error only in a newly-created
    activation record. The Rust caller begins with the original definitions. -/
def rejectBudget (old candidate : Option Record) (code : Code) : Option Record :=
  match old, candidate with
  | none, some c => some {c with outcome := .error code}
  | _, _ => old

theorem quota_preserves_previous (row : Record) (candidate : Option Record) (code : Code) :
    rejectBudget (some row) candidate code = some row := rfl

theorem quota_replaces_fresh (row : Record) (code : Code) :
    rejectBudget none (some row) code = some ⟨row.digest, .error code⟩ := rfl

/-- Service-level acknowledgement maps a post-success Conflict/Unauthorized
    to UnknownOutcome. The adapter maps any later failed committed fence. -/
def afterSuccess (revision : UInt64) (serviceFailure : Option Code) (adapter : Bool) :
    Except Code UInt64 :=
  match serviceFailure with
  | some .Conflict | some .Unauthorized => .error .UnknownOutcome
  | some other => .error other
  | none => if adapter then .ok revision else .error .UnknownOutcome

theorem response_loss (e : Env) (s : State) (q : Request) (record : Record) (adapter : Bool)
    (effect : record.outcome = .ok e.revision) (binding : record.digest = q.digest) :
    (afterSuccess e.revision (some .Conflict) adapter = .error .UnknownOutcome ∧
     afterSuccess e.revision none false = .error .UnknownOutcome) ∧
    prepare e s q (some record) = .selected ⟨s, some record, .ok e.revision, false⟩ := by
  simp [afterSuccess, prepare, binding, effect]

end Kasumi.SchemaHistoryApi
