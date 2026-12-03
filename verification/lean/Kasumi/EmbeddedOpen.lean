import Kasumi.EmbeddedOpenSource

/-! The two documented embedded standalone constructors given already-open paired
    catalogs and an expected UUID (the plain UUID overload). Results identify the
    bootstrap supplied to a successfully started database; later log replay may
    change its current metadata. The trace records completed deployment and
    genesis pair publications. Chunk staging or interrupted storage operations
    can have other physical effects. -/
namespace Kasumi.EmbeddedOpen
abbrev Bytes := List UInt8

structure Seed (P L : Type) where
  tenant : String
  incarnation : String
  revision : UInt64
  revisionBase : UInt64
  policy : P
  limits : L
  deriving Repr, DecidableEq

structure Image (P L : Type) where
  seed : Seed P L
  manifestDigest : String
  hashedImage : String
  /-- Validated manifest shape, scratch and exact-length ordered chunk reads. -/
  loadChecks : Except Failure Unit

structure Catalogs (P L : Type) where
  applicationMode : Option Bytes
  custodyMode : Option Bytes
  nodeIdPresent : Bool
  image : Option (Image P L)
  custodyCommitment : Option Bytes

inductive Method (P L : Type) where
  | initialize (policy : P) (limits : L)
  | existing

structure Host (P L : Type) where
  tenant : String
  expected : BitVec 128
  renderUuid : BitVec 128 → String
  /-- Stored bytes are compared to the JSON-encoded SHA-256 string. -/
  encodeDigest : String → Bytes
  servingAuthorized : Bool
  retiredSource : Bool
  standalonePurpose : Option (String × String)
  freshDigest : Seed P L → String
  /-- Validating inputs, producing the snapshot and initial Raft identity. -/
  prepareFresh : Seed P L → Except Failure Unit
  /-- The final access check follows the atomic manifest/custody commit. -/
  afterFreshCommit : Except Failure Unit
  /-- Other authenticated snapshot validation and index preparation. -/
  decodeChecks : Seed P L → Except Failure Unit
  /-- Runtime admission, dependencies, audit maintenance and local group start. -/
  startPrepared : Seed P L → Except Failure Unit

structure Observation (P L : Type) where
  installedBinding : Bool
  committedGenesis : Bool
  result : Except Failure (Seed P L)

def binding : Option Bytes → Option Bytes → Except Failure (Option Bytes)
  | none,none => .ok none
  | some a,some b => if a = b then .ok (some a) else .error Source.pairedMismatch
  | _,_ => .error Source.pairedMissing

def start (h : Host P L) (commitment : Option Bytes) (i : Image P L) : Except Failure (Seed P L) := do
  i.loadChecks
  if i.hashedImage != i.manifestDigest then throw Source.manifestDigest
  if commitment != some (h.encodeDigest i.hashedImage) then throw Source.custodyDigest
  if i.seed.tenant != h.tenant || i.seed.revision != i.seed.revisionBase then throw Source.invalidState
  h.decodeChecks i.seed
  if i.seed.incarnation != h.renderUuid h.expected then throw Source.wrongId
  if h.standalonePurpose.any (fun (t,id) => t != i.seed.tenant || id != i.seed.incarnation) then
    throw Source.wrongPurpose
  h.startPrepared i.seed
  return i.seed

def freshSeed (h : Host P L) (p : P) (l : L) : Seed P L :=
  ⟨h.tenant,h.renderUuid h.expected,0,0,p,l⟩

def fresh (h : Host P L) (p : P) (l : L) (bound nodeId : Bool) : Observation P L :=
  let s := freshSeed h p l
  match h.prepareFresh s with
  | .error e => ⟨bound,false,.error e⟩
  | .ok () =>
    if nodeId then ⟨bound,false,.error Source.occupied⟩ else
    let hash := h.freshDigest s
    ⟨bound,true,do
      h.afterFreshCommit
      start h (some (h.encodeDigest hash)) ⟨s,hash,hash,.ok ()⟩⟩

def initializeLocal (h : Host P L) (c : Catalogs P L) (p : P) (l : L)
    (observed : Option Bytes) : Observation P L :=
  if observed.any (· != Source.localMode) then ⟨false,false,.error Source.wrongBinding⟩
  else if observed.isNone && c.nodeIdPresent then ⟨false,false,.error Source.orphanBinding⟩
  else match c.image with
  | some i => ⟨observed.isNone,false,start h c.custodyCommitment i⟩
  | none => fresh h p l observed.isNone c.nodeIdPresent

def run (m : Method P L) (h : Host P L) (c : Catalogs P L) : Observation P L :=
  if h.expected = 0#128 then ⟨false,false,.error Source.nilId⟩
  else if h.servingAuthorized then ⟨false,false,.error Source.authority⟩
  else if h.retiredSource then ⟨false,false,.error Source.retired⟩
  else match binding c.applicationMode c.custodyMode with
  | .error e => ⟨false,false,.error e⟩
  | .ok obs => match m with
    | .initialize p l => initializeLocal h c p l obs
    | .existing => ⟨false,false,
        if obs != some Source.localMode then .error Source.requiredBinding
        else match c.image with
        | none => .error Source.missingManifest
        | some i => start h c.custodyCommitment i⟩

def Local (h : Host P L) := h.expected ≠ 0#128 ∧ h.servingAuthorized = false ∧ h.retiredSource = false

def Matching (h : Host P L) (c : Catalogs P L) (i : Image P L) :=
  i.loadChecks = .ok () ∧ i.hashedImage = i.manifestDigest ∧
  c.custodyCommitment = some (h.encodeDigest i.hashedImage) ∧ i.seed.tenant = h.tenant ∧
  i.seed.revision = i.seed.revisionBase ∧ h.decodeChecks i.seed = .ok () ∧
  i.seed.incarnation = h.renderUuid h.expected ∧
  h.standalonePurpose.any (fun (t,id) => t != i.seed.tenant || id != i.seed.incarnation) = false ∧
  h.startPrepared i.seed = .ok ()

private theorem existing_bound (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode) :
    run .existing h c = ⟨false,false,match c.image with
      | none => .error Source.missingManifest | some i => start h c.custodyCommitment i⟩ := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,n,s,r,a,b,binding]

/-- Reopen never publishes the projected deployment or a new genesis, including
    on every mismatch and every token returned by the runtime constructor. -/
theorem reopen_read_only (h : Host P L) (c : Catalogs P L) :
    (run .existing h c).installedBinding = false ∧ (run .existing h c).committedGenesis = false := by
  unfold run
  split <;> try exact ⟨rfl,rfl⟩
  split <;> try exact ⟨rfl,rfl⟩
  split <;> try exact ⟨rfl,rfl⟩
  split <;> exact ⟨rfl,rfl⟩

theorem reopen_unbound (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = none) (b : c.custodyMode = none) :
    run .existing h c = ⟨false,false,.error (.operation .Corruption "required deployment binding is absent or differs")⟩ := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,n,s,r,a,b,binding,Source.requiredBinding]

theorem reopen_missing_image (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (missing : c.image = none) :
    run .existing h c = ⟨false,false,.error (.source "local bootstrap is not initialized")⟩ := by
  simp [existing_bound h c ok a b,missing,Source.missingManifest]

/-- With a matching local binding and an installed image both constructors
    perform the same validation and startup; replacement defaults are ignored. -/
theorem installed_same (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (p : P) (l : L) :
    run (.initialize p l) h c = run .existing h c := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,initializeLocal,n,s,r,a,b,binding,present]

theorem matching_installed (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (valid : Matching h c i) :
    run .existing h c = ⟨false,false,.ok i.seed⟩ := by
  obtain ⟨loaded,digest,commit,tenant,rev,decode,id,purpose,started⟩ := valid
  rw [existing_bound h c ok a b,present]
  simp only [tenant,id] at purpose
  simp [start,loaded,digest,commit,tenant,rev,decode,id,purpose,started]
  rfl


def pristine : Catalogs P L := ⟨none,none,false,none,none⟩

/-- Fresh initialization commits the caller's explicit policy, limits and
    incarnation with the custody/node identity before handing the seed to
    the runtime. The reopen constructor returns Corruption on the same input. -/
theorem fresh_initialization (h : Host P L) (ok : Local h) (p : P) (l : L)
    (prepared : h.prepareFresh (freshSeed h p l) = .ok ()) (post : h.afterFreshCommit = .ok ())
    (decoded : h.decodeChecks (freshSeed h p l) = .ok ())
    (purpose : h.standalonePurpose.any (fun (t,id) => t != h.tenant || id != h.renderUuid h.expected) = false)
    (started : h.startPrepared (freshSeed h p l) = .ok ()) :
    run (.initialize p l) h pristine = ⟨true,true,.ok (freshSeed h p l)⟩ ∧
    run .existing h pristine = ⟨false,false,.error Source.requiredBinding⟩ := by
  refine ⟨?_,reopen_unbound h pristine ok rfl rfl⟩
  obtain ⟨n,s,r⟩ := ok
  simp only [freshSeed] at prepared decoded started ⊢
  simp [run,pristine,n,s,r,binding,initializeLocal,fresh,freshSeed,prepared,post,decoded,purpose,started,
    start,bind,Except.bind,pure,Except.pure]

theorem create_failed_before_genesis (h : Host P L) (ok : Local h) (p : P) (l : L)
    (failed : h.prepareFresh (freshSeed h p l) = .error e) :
    run (.initialize p l) h pristine = ⟨true,false,.error e⟩ := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,pristine,n,s,r,binding,initializeLocal,fresh,failed]

theorem create_failed_after_genesis (h : Host P L) (ok : Local h) (p : P) (l : L)
    (prepared : h.prepareFresh (freshSeed h p l) = .ok ()) (failed : h.afterFreshCommit = .error e) :
    run (.initialize p l) h pristine = ⟨true,true,.error e⟩ := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,pristine,n,s,r,binding,initializeLocal,fresh,prepared,failed,bind,Except.bind]

private theorem read_present (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) :
    (run .existing h c).result = start h c.custodyCommitment i := by rw [existing_bound h c ok a b,present]

theorem rejected_image_digest (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (readOK : i.loadChecks = .ok ()) (mismatch : i.hashedImage ≠ i.manifestDigest) :
    (run .existing h c).result = .error (.source "bootstrap digest mismatch") := by
  rw [read_present h c ok a b present]
  simp [start,readOK,mismatch,Source.manifestDigest,bind,Except.bind]

theorem rejected_custody_digest (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (readOK : i.loadChecks = .ok ()) (digest : i.hashedImage = i.manifestDigest)
    (mismatch : c.custodyCommitment ≠ some (h.encodeDigest i.hashedImage)) :
    (run .existing h c).result = .error (.source "application bootstrap/control identity differs") := by
  rw [read_present h c ok a b present]
  simp only [digest] at mismatch
  simp [start,readOK,digest,mismatch,Source.custodyDigest,bind,Except.bind,pure,Except.pure]

theorem rejected_seed_identity (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (readOK : i.loadChecks = .ok ()) (digest : i.hashedImage = i.manifestDigest)
    (matched : c.custodyCommitment = some (h.encodeDigest i.hashedImage))
    (wrong : i.seed.tenant ≠ h.tenant ∨ i.seed.revision ≠ i.seed.revisionBase) :
    (run .existing h c).result = .error (.operation .Corruption "tenant bootstrap identity or revision invalid") := by
  rw [read_present h c ok a b present]
  rcases wrong with wrong|wrong <;>
    simp [start,readOK,matched,digest,wrong,Source.invalidState,bind,Except.bind,pure,Except.pure]

theorem rejected_expected_uuid (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some Source.localMode) (b : c.custodyMode = some Source.localMode)
    (present : c.image = some i) (readOK : i.loadChecks = .ok ()) (digest : i.hashedImage = i.manifestDigest)
    (matched : c.custodyCommitment = some (h.encodeDigest i.hashedImage))
    (tenant : i.seed.tenant = h.tenant) (rev : i.seed.revision = i.seed.revisionBase)
    (dec : h.decodeChecks i.seed = .ok ()) (wrong : i.seed.incarnation ≠ h.renderUuid h.expected) :
    (run .existing h c).result = .error (.source "local incarnation differs from installed identity") := by
  rw [read_present h c ok a b present]
  simp [start,readOK,matched,digest,tenant,rev,dec,wrong,Source.wrongId,bind,Except.bind,pure,Except.pure]

theorem different_deployment (h : Host P L) (c : Catalogs P L) (ok : Local h)
    (a : c.applicationMode = some mode) (b : c.custodyMode = some mode)
    (wrong : mode ≠ Source.localMode) (p : P) (l : L) :
    (run .existing h c).result = .error Source.requiredBinding ∧
    (run (.initialize p l) h c).result = .error Source.wrongBinding := by
  obtain ⟨n,s,r⟩ := ok
  simp [run,n,s,r,binding,initializeLocal,a,b,wrong]

end Kasumi.EmbeddedOpen
