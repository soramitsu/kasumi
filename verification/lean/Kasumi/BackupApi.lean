import Kasumi.BackupApiSource

/-! Backup checkpoints and sessions. Inputs named physical, bound or graph stand
for authenticated reads from the configured destination and Control. The model
starts after verifying those reads. Epoch authorization, audit, cancellation,
signature/hash computations and the final response fence are external effects. -/
namespace Kasumi.BackupApi

inductive Outcome where
  | complete (intentCipher : String) (proof : Checkpoint)
  | aborted (intentCipher : String) (id : Id) (principal reason : String)
  deriving DecidableEq, Repr

structure Status where
  intent : Intent
  outcome : Option Outcome
  sourcePurpose : String
  deriving DecidableEq, Repr

structure Physical where
  status : Status
  intentCipher : String
  outcomeCipher : Option String
  sameResource : Bool

structure Claim where
  intent : Intent
  sourcePurpose : String
  intentCipher : String
  terminal : Option (Outcome × String)

def allowed (current : String) (lineage : List Checkpoint) (p : Physical) : Bool :=
  if p.status.intent.source_incarnation == current then p.sameResource
  else match p.status.outcome with
    | some (.complete _ checkpoint) => lineage.contains checkpoint
    | _ => false

theorem historical_session (current : String) (lineage : List Checkpoint) (p : Physical)
    (old : p.status.intent.source_incarnation ≠ current) :
    allowed current lineage p = true ↔ ∃ h c, p.status.outcome = some (.complete h c) ∧ c ∈ lineage := by
  cases found : p.status.outcome with
  | none => simp [allowed, old, found]
  | some o => cases o <;> simp [allowed, old, found] <;> grind

def matchesClaim (p : Physical) (b : Claim) : Bool :=
  p.status.sourcePurpose == b.sourcePurpose && p.intentCipher == b.intentCipher &&
    p.status.intent.source_incarnation == b.intent.source_incarnation &&
    p.status.intent.revision == b.intent.revision

def coherent (terminal : Option (Outcome × String)) : Option Physical → Bool
  | none => terminal.isNone
  | some p =>
    match terminal, p.status.outcome with
    | none, none | some _, none => true
    | some (o,digest), some read => o == read && p.outcomeCipher == some digest
    | none, some _ => false

/-- Read-only status never repairs the destination. The no-orphan and unchanged
claim checks reflect a physical read followed by a second Control read. -/
def status (current : String) (lineage : List Checkpoint) (physical : Option Physical)
    (claim : Option Claim) (noOrphan stable releaseOK : Bool) : Option Status :=
  if releaseOK && physical.all (allowed current lineage) then
    match claim with
    | none => physical.map Physical.status
    | some b =>
      if (physical.isSome || noOrphan) && stable && physical.all (fun p => matchesClaim p b) &&
          coherent b.terminal physical
      then some ⟨b.intent, b.terminal.map Prod.fst, b.sourcePurpose⟩ else none
  else none

theorem status_from_control (current : String) (lineage : List Checkpoint) (p : Option Physical)
    (b : Claim) (noOrphan stable releaseOK : Bool) (s : Status)
    (h : status current lineage p (some b) noOrphan stable releaseOK = some s) :
    s.intent = b.intent ∧ s.outcome = b.terminal.map Prod.fst ∧ s.sourcePurpose = b.sourcePurpose ∧
    coherent b.terminal p ∧ stable ∧ releaseOK := by
  simp only [status] at h
  split at h <;> try contradiction
  rename_i first
  split at h <;> try contradiction
  rename_i second
  cases h
  simp_all

def binds (i : Intent) (c : Checkpoint) : Bool :=
  c.tenant == i.tenant && c.source_incarnation == i.source_incarnation &&
    c.revision == i.revision && c.backup_id == i.session_id

/-- The graph checker supplies the checkpoint reconstructed from the encrypted graph.
A caller may verify a pending session only when it holds the same authenticated intent. -/
def verifyGraph (pending : Bool) (s : Status) (graph : Checkpoint) : Bool :=
  binds s.intent graph && match s.outcome with
    | some (.complete _ stored) => stored == graph
    | some (.aborted ..) => false
    | none => pending

def verify (session : Option Status) (requested : Id) (tenant : String)
    (graph : Checkpoint) (fences : Bool) : Option Checkpoint := do
  let s ← session
  if s.intent.session_id == requested && graph.tenant == tenant && verifyGraph false s graph && fences
  then some graph else none

theorem verified_checkpoint (session : Option Status) (id : Id) (tenant : String) (graph answer : Checkpoint)
    (fences : Bool) (h : verify session id tenant graph fences = some answer) :
    answer = graph ∧ answer.tenant = tenant ∧ answer.backup_id = id ∧
    ∃ s hash, session = some s ∧ s.outcome = some (.complete hash answer) ∧ binds s.intent answer := by
  cases hs : session with
  | none => simp [verify,hs] at h
  | some s =>
    cases ho : s.outcome with
    | none => simp [verify, verifyGraph,hs,ho] at h
    | some outcome =>
      cases outcome with
      | aborted => simp [verify, verifyGraph,hs,ho] at h
      | complete hash c =>
        simp [verify,verifyGraph,hs,ho] at h
        obtain ⟨⟨⟨⟨sid,ten⟩,cg,cEq⟩,_⟩,ha⟩ := h
        subst answer; subst c
        have ident : graph.backup_id = s.intent.session_id := by
          have fields := cg; simp [binds] at fields; exact fields.2
        exact ⟨rfl,ten,ident.trans sid,s,hash,rfl,ho,cg⟩

inductive CreateInput where
  | retained (s : Status)
  | published (s : Status) (expected : Checkpoint)

/-- Finish succeeds only after the permanent record is reread as the submitted
completion. This parameter carries that readback, including its intent digest. -/
def create (input : CreateInput) (requested : Id) (reread : Status) (graph : Checkpoint)
    (originalCipher rereadCipher : String) (resolved : Option Outcome) (released : Bool) : Option Checkpoint :=
  let finish (initial : Status) :=
    initial.intent == reread.intent && originalCipher == rereadCipher && verifyGraph true reread graph &&
      resolved == some (.complete originalCipher graph)
  let ok := match input with
    | .retained initial =>
      match initial.outcome with
      | some (.complete ..) => verifyGraph false reread graph
      | some (.aborted ..) => false
      | none => finish initial
    | .published initial expected => matchesPublication expected graph && finish initial
  if requested != 0 && reread.intent.session_id == requested && ok && released then some graph else none

theorem fresh_checkpoint (s reread : Status) (requested : Id) (root graph result : Checkpoint)
    (originalCipher rereadCipher : String) (resolved : Option Outcome) (released : Bool)
    (h : create (.published s root) requested reread graph originalCipher rereadCipher resolved released = some result) :
    result = graph ∧ root.tenant = result.tenant ∧ root.source_incarnation = result.source_incarnation ∧
    root.revision = result.revision ∧ root.resident_sha256 = result.resident_sha256 ∧
    root.backup_id = result.backup_id ∧ root.manifest_ciphertext_sha256 = result.manifest_ciphertext_sha256 ∧
    resolved = some (.complete originalCipher result) ∧ s.intent = reread.intent ∧ originalCipher = rereadCipher ∧
    requested ≠ 0 ∧ reread.intent.session_id = requested := by
  simp [create, matchesPublication] at h
  obtain ⟨⟨⟨⟨nz,sid⟩,roots,finished⟩,_⟩,rfl⟩ := h
  obtain ⟨⟨⟨sameIntent,sameCipher⟩,_⟩,done_⟩ := finished
  exact ⟨rfl,roots.1.1.1.1.1,roots.1.1.1.1.2,roots.1.1.1.2,
    roots.1.1.2,roots.1.2,roots.2,done_,sameIntent,sameCipher,nz,sid⟩

/-- The existing authenticated outcome wins before submitting a new terminal.
A published root sends the request through graph verification and completion. -/
inductive AbortStep where
  | refused | reuse (o : Outcome) | verifyRoot | submit (o : Outcome)
  deriving DecidableEq, Repr

def abortStep (s : Status) (cipher principal reason : String) (canWrite hasRoot : Bool) : AbortStep :=
  if reason.isEmpty || reason.utf8ByteSize > 1024 then .refused
  else match s.outcome with
    | some o => .reuse o
    | none => if !canWrite then .refused else if hasRoot then .verifyRoot
      else .submit (.aborted cipher s.intent.session_id principal reason)

theorem abort_submits_only_for_unpublished (s : Status) (cipher principal reason : String) (canWrite root : Bool)
    (o : Outcome) (h : abortStep s cipher principal reason canWrite root = .submit o) :
    s.outcome = none ∧ root = false ∧ canWrite ∧ reason.utf8ByteSize ≤ 1024 ∧
    o = .aborted cipher s.intent.session_id principal reason := by
  cases ho : s.outcome <;> cases canWrite <;> cases root <;> simp [abortStep, ho] at h ⊢ <;> grind

structure CleanupPage where
  objects : List Id
  more : Bool

def cleanup (s : Status) (id : Id) (limit : Nat) (page : CleanupPage)
    (owns guardedDelete releaseOK : Bool) : Option CleanupResult :=
  match s.outcome with
  | some (.aborted _ sid ..) =>
    if sid == id && 0 < limit && limit ≤ maxCleanup && owns && guardedDelete && releaseOK
    then some ⟨id,UInt64.ofNat page.objects.length,page.more⟩ else none
  | _ => none

theorem cleanup_receipt (s : Status) (id : Id) (limit : Nat) (p : CleanupPage) (own del rel : Bool)
    (r : CleanupResult) (pageBound : p.objects.length ≤ limit)
    (h : cleanup s id limit p own del rel = some r) :
    r.session_id = id ∧ r.deleted_objects.toNat = p.objects.length ∧ r.more_objects_observed = p.more ∧
    r.deleted_objects.toNat ≤ 256 ∧ ∃ hash principal reason, s.outcome = some (.aborted hash id principal reason) := by
  cases ho : s.outcome with
  | none => simp [cleanup,ho] at h
  | some o =>
    cases o with
    | complete => simp [cleanup,ho] at h
    | aborted hash sid principal reason =>
      simp [cleanup,ho, maxCleanup] at h
      obtain ⟨g,rfl⟩ := h
      have lim := g.1.1.1.2
      have sidEq := g.1.1.1.1.1
      have b : p.objects.length ≤ 256 := by omega
      have exactCount : (UInt64.ofNat p.objects.length).toNat = p.objects.length :=
        UInt64.toNat_ofNat_of_lt' (by change p.objects.length < 18446744073709551616; omega)
      exact ⟨rfl, exactCount,rfl,by simpa [exactCount] using b, hash,principal,reason,by simp_all⟩

end Kasumi.BackupApi
