import Kasumi.GetExtracted
import Std

/-! # Get across the native and MCP APIs

A selected generation belongs to the tenant/incarnation from the verified
request context. Its resident primary map and its optional pinned primary
directory are separate inputs. Archive reads, decode/ownership allocations,
authorization, quorum barriers, durable audits and response fences can fail.
The projections concern the data and error code; the transport can itself
withhold any materialized result. JSON codecs and the underlying stores are
primitive operations here.
-/

namespace Kasumi.Get

structure Collection (α : Type) where
  revision : UInt64
  strict : Bool
  records : String → Records α
  /-- Outer none is no serving directory at this generation. Some .missing
  is an authoritative key miss in that directory. Directory/read errors fail. -/
  pinned : String → Except Code (Option (Point α))

structure Engine (α : Type) where
  access : Except Code Unit
  authorizeBefore : String → Except Code Unit
  authorizeAfter : String → Except Code Unit
  admittedBarrier : Except Code Unit
  collections : String → Option (Collection α)
  strict : Bool
  readLive : Doc α → Except Code (Doc α)
  readArchive : String → String → Archive → Except Code (Doc α)
  /-- Read release performs the strict read event when selected, the policy
  recheck, cancellation, admission release and final access check. -/
  release : String → UInt64 → Bool → Except Code Unit

def selectPoint (s : Collection α) (id : String) : Except Code (Point α) :=
  match s.pinned id with
  | .error e => .error e
  | .ok (some point) => .ok point
  | .ok none => resident id s.revision (s.records id)

def fetch (e : Engine α) (collection id : String) : Point α → Except Code (Option (Doc α))
  | .missing => .ok none
  | .live d => (e.readLive d).map some
  | .archived a => (e.readArchive collection id a).map some

def read (e : Engine α) (collection id : String) : Except Code (Option (Doc α)) := do
  e.access
  e.authorizeBefore collection
  e.admittedBarrier
  e.authorizeAfter collection
  let some s := e.collections collection | throw .NotFound
  let point ← selectPoint s id
  let doc ← fetch e collection id point
  e.release collection s.revision (e.strict || s.strict)
  return doc

structure Input where
  collection : String
  id : String

def validate (q : Input) : Except Code Unit :=
  if validName q.collection && validName q.id then .ok () else .error .InvalidArgument

/-- The protobuf Document holds the UTF-8 JSON bytes of the body alone. -/
structure NativeDoc where
  id : String
  version : UInt64
  bodyJSON : ByteArray

/-- The MCP success envelope puts JSON null or the full serialized document
into structuredContent, with an empty content array. -/
inductive Structured (α : Type) where | null | document (d : Doc α)
  deriving Repr, DecidableEq

def nativePayload (encode : α → ByteArray) : Option (Doc α) → Option NativeDoc
  | none => none
  | some d => some ⟨d.id, d.version, encode d.body⟩

def mcpPayload : Option (Doc α) → Structured α
  | none => .null
  | some d => .document d

structure Adapter (α : Type) where
  /-- Verified bearer context, using the listener/authenticator gates. -/
  authenticatedTenant : Except Code String
  /-- Registry lookup and owned/admitted response fence for the verified tenant. -/
  routed : String → Except Code (Engine α)
  /-- Result/denial audit. The success-path laws below assume it succeeds. -/
  auditResult : Except Code (Option (Doc α)) → Except Code (Option (Doc α))
  /-- Output admission/serializer/final response-fence checks for this result. -/
  finalize : Option (Doc α) → Except Code Unit

def nativeGet (a : Adapter α) (enc : α → ByteArray) (q : Input) :
    Except Code (Option NativeDoc) := do
  let tenant ← a.authenticatedTenant
  validate q
  let database ← a.routed tenant
  let result ← a.auditResult (read database q.collection q.id)
  a.finalize result
  return nativePayload enc result

def mcpGet (a : Adapter α) (args : Except Code Input) : Except Code (Structured α) := do
  let tenant ← a.authenticatedTenant
  let database ← a.routed tenant
  let q ← args
  validate q
  let result ← a.auditResult (read database q.collection q.id)
  a.finalize result
  return mcpPayload result

private theorem bindOK {ε α β} (a : α) (k : α → Except ε β) :
    (Except.ok a >>= k) = k a := rfl
private theorem thenOK {ε α} (k : Except ε α) : (Except.ok () *> k) = k := rfl
private theorem mapOK {ε α β} (a : α) (k : α → β) :
    (k <$> (Except.ok a : Except ε α)) = .ok (k a) := rfl
private theorem bindError {ε α β} (err : ε) (k : α → Except ε β) :
    (Except.error err >>= k) = .error err := rfl
private theorem thenError {ε α} (err : ε) (k : Except ε α) :
    ((Except.error err : Except ε Unit) *> k) = .error err := rfl
attribute [local simp] bindOK thenOK mapOK bindError thenError

/-- Resident metadata errors prevent stale or cross-document data from reaching
either response. A hydrated live+archive pair must agree at the same version. -/
theorem bad_live_rejected (id : String) (rev : UInt64) (d : Doc α) (a : Option Archive)
    (bad : d.id ≠ id ∨ rev < d.version) :
    resident id rev ⟨some d, a⟩ = .error .Corruption := by
  rcases bad with h | h <;> simp [resident, h]

theorem inconsistent_archive_rejected (id : String) (rev : UInt64) (d : Doc α) (a : Archive)
    (bad : d.version ≠ a.version) : resident id rev ⟨some d, some a⟩ = .error .Corruption := by
  simp [resident, bad]

theorem live_selected (id : String) (rev : UInt64) (d : Doc α) (a : Option Archive)
    (same : d.id = id) (current : d.version ≤ rev)
    (consistent : ∀ x ∈ a, x.version = d.version) :
    resident id rev ⟨some d, a⟩ = .ok (.live d) := by
  cases a with
  | none => simp [resident, same, current]
  | some a =>
    have v := consistent a rfl
    simp [resident, same, v, current]

theorem archived_selected (id : String) (rev : UInt64) (a : Archive) (h : a.version ≤ rev) :
    resident (α := α) id rev ⟨none, some a⟩ = .ok (.archived a) := by
  simp [resident, h]

structure Gates (a : Adapter α) (e : Engine α) (tenant : String) (q : Input) : Prop where
  authenticated : a.authenticatedTenant = .ok tenant
  routed : a.routed tenant = .ok e
  names : validate q = .ok ()
  access : e.access = .ok ()
  before : e.authorizeBefore q.collection = .ok ()
  after : e.authorizeAfter q.collection = .ok ()
  barrier : e.admittedBarrier = .ok ()
  audited : ∀ r, a.auditResult r = r

theorem missing_collection (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (missing : e.collections q.collection = none) (enc : α → ByteArray) :
    nativeGet a enc q = .error .NotFound ∧ mcpGet a (.ok q) = .error .NotFound := by
  simp [nativeGet, mcpGet, read, h.authenticated, h.routed, h.names, h.access, h.before, h.after,
    h.barrier, h.audited, missing]
  exact ⟨rfl, rfl⟩

/-- If entry, read and output gates pass, both adapters project the same
document and version, or the same absence. The caller supplies only physical
selection/body I/O and gate results, not a whole read-command correctness hypothesis. -/
theorem api_read (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (s : Collection α) (present : e.collections q.collection = some s)
    (point : Point α) (selected : selectPoint s q.id = .ok point)
    (doc : Option (Doc α)) (loaded : fetch e q.collection q.id point = .ok doc)
    (release : e.release q.collection s.revision (e.strict || s.strict) = .ok ())
    (output : a.finalize doc = .ok ()) (enc : α → ByteArray) :
    nativeGet a enc q = .ok (nativePayload enc doc) ∧ mcpGet a (.ok q) = .ok (mcpPayload doc) := by
  simp [nativeGet, mcpGet, read, h.authenticated, h.routed, h.names, h.access, h.before, h.after,
    h.barrier, h.audited, present, selected, loaded, release, output]

/-- A directory miss at this revision takes precedence even if an old resident
copy exists. No live-body or archive read is required for this response. -/
theorem current_directory_absent (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (s : Collection α) (present : e.collections q.collection = some s)
    (miss : s.pinned q.id = .ok (some .missing))
    (release : e.release q.collection s.revision (e.strict || s.strict) = .ok ())
    (output : a.finalize none = .ok ()) (enc : α → ByteArray) :
    nativeGet a enc q = .ok none ∧ mcpGet a (.ok q) = .ok .null :=
  api_read a e tenant q h s present .missing (by simp [selectPoint, miss]) none rfl release output enc

theorem resident_absent (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (s : Collection α) (present : e.collections q.collection = some s)
    (legacy : s.pinned q.id = .ok none) (miss : s.records q.id = ⟨none,none⟩)
    (release : e.release q.collection s.revision (e.strict || s.strict) = .ok ())
    (output : a.finalize none = .ok ()) (enc : α → ByteArray) :
    nativeGet a enc q = .ok none ∧ mcpGet a (.ok q) = .ok .null :=
  api_read a e tenant q h s present .missing (by simp [selectPoint, legacy, miss, resident])
    none rfl release output enc

theorem resident_found (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (s : Collection α) (present : e.collections q.collection = some s)
    (legacy : s.pinned q.id = .ok none) (d : Doc α) (archive : Option Archive)
    (records : s.records q.id = ⟨some d,archive⟩) (id : d.id = q.id)
    (version : d.version ≤ s.revision) (consistent : ∀ x ∈ archive, x.version = d.version)
    (loaded : e.readLive d = .ok d) (release : e.release q.collection s.revision (e.strict || s.strict) = .ok ())
    (output : a.finalize (some d) = .ok ()) (enc : α → ByteArray) :
    nativeGet a enc q = .ok (some ⟨d.id,d.version,enc d.body⟩) ∧
      mcpGet a (.ok q) = .ok (.document d) :=
  api_read a e tenant q h s present (.live d)
    (by simp [selectPoint, legacy, records, live_selected q.id s.revision d archive id version consistent])
    (some d) (by simp [fetch, loaded, Except.map]) release output enc

/-- The HTTP/MCP materializer may withhold a response. If emission succeeds,
MCP uses the structured tool-error channel; gRPC uses its protocol status. -/
inductive McpResult (α : Type)
  | success (content : Structured α)
  | toolError (code : Code)
  deriving Repr, DecidableEq

def nativeResult (result : Except Code (Option NativeDoc)) : Except String (Option NativeDoc) :=
  result.mapError grpcCode

def mcpResult : Except Code (Structured α) → McpResult α
  | .ok x => .success x
  | .error e => .toolError e

theorem missing_collection_wire (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (missing : e.collections q.collection = none) (enc : α → ByteArray) :
    nativeResult (nativeGet a enc q) = .error "NotFound" ∧
    mcpResult (mcpGet a (.ok q)) = .toolError .NotFound := by
  obtain ⟨n,m⟩ := missing_collection a e tenant q h missing enc
  rw [n,m]
  exact ⟨rfl,rfl⟩

theorem invalid_names (a : Adapter α) (tenant : String) (q : Input)
    (auth : a.authenticatedTenant = .ok tenant) (e : Engine α) (route : a.routed tenant = .ok e)
    (bad : validName q.collection = false ∨ validName q.id = false) (enc : α → ByteArray) :
    nativeResult (nativeGet a enc q) = .error "InvalidArgument" ∧
    mcpResult (mcpGet a (.ok q)) = .toolError .InvalidArgument := by
  rcases bad with h | h <;> simp [nativeGet, mcpGet, auth, route, validate, h, nativeResult, mcpResult, Except.mapError, grpcCode]

theorem resident_archive_found (a : Adapter α) (e : Engine α) (tenant : String) (q : Input)
    (h : Gates a e tenant q) (s : Collection α) (present : e.collections q.collection = some s)
    (legacy : s.pinned q.id = .ok none) (archive : Archive) (d : Doc α)
    (records : s.records q.id = ⟨none,some archive⟩) (version : archive.version ≤ s.revision)
    (loaded : e.readArchive q.collection q.id archive = .ok d)
    (release : e.release q.collection s.revision (e.strict || s.strict) = .ok ())
    (output : a.finalize (some d) = .ok ()) (enc : α → ByteArray) :
    nativeGet a enc q = .ok (some ⟨d.id,d.version,enc d.body⟩) ∧
      mcpGet a (.ok q) = .ok (.document d) :=
  api_read a e tenant q h s present (.archived archive)
    (by simp [selectPoint, legacy, records, archived_selected q.id s.revision archive version])
    (some d) (by simp [fetch, loaded, Except.map]) release output enc

end Kasumi.Get
