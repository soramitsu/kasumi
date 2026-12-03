import Kasumi.ObservationExtracted
import Std

/-! # Protected HTTP observation commands

The client and the server are composed at the HTTP method/path and response
byte stream. The filesystem loaders return validated inputs or an error. Lower
level fallible effects are explicit: a mutual TLS peer, bearer/control
authorization, acquiring a sample, producing encoded text, the final release
fence, and the physical compaction/audit outcomes. The normal-delivery theorem
assumes only the chunks and Content-Length actually delivered for that reply,
and successful command startup, memory allocation, network and stdout I/O.
-/
namespace Kasumi.Observation

open Kasumi.Client.Rust (DatabaseCode)

def spelling : Command → String
  | .health => "health" | .ready => "ready" | .metrics => "metrics" | .compact => "compact"

def flag : Source → String
  | .config => "--config" | .profile => "--profile"

def parse : List String → Option (Source × String × Command)
  | [f, path, v] => do
    let source ← if f == "--config" then some .config else if f == "--profile" then some .profile else none
    let command ← match v with
      | "health" => some .health | "ready" => some .ready
      | "metrics" => some .metrics | "compact" => some .compact | _ => none
    pure (source, path, command)
  | _ => none

theorem entry (s : Source) (c : Command) (path : String) :
    Kasumi.Client.entersData [some (flag s), some path, some (spelling c)] = false ∧
    parse [flag s, path, spelling c] = some (s, path, c) := by
  cases s <;> cases c <;> exact ⟨rfl, rfl⟩

/-- Successful member validation checks, structured file reads, TLS setup and
bearer file read. File loading or independent validation failure is modeled by none. -/
structure Files where
  config : String → Option Config
  profile : String → Option Profile
  validatedToken : Config → Option String

def fromProfile (p : Profile) : Option Config :=
  match p.members with
  | [(origin, pins)] => some ⟨origin, p.identity, p.ca, pins, p.tokenFile⟩
  | _ => none

theorem unique_profile_member (p : Profile) (c : Config) :
    fromProfile p = some c ↔
    p.members = [(c.endpoint, c.pins)] ∧
      c.identity = p.identity ∧ c.ca = p.ca ∧ c.tokenFile = p.tokenFile := by
  cases p with | mk members i ca token =>
    cases c with | mk e ci cc pins ct =>
      cases members with
      | nil => simp [fromProfile]
      | cons x xs =>
        obtain ⟨u, ps⟩ := x
        cases xs <;> simp [fromProfile, and_assoc, and_left_comm, and_comm, eq_comm]

def selectConfig (files : Files) (source : Source) (path : String) : Option Config :=
  match source with
  | .config => files.config path
  | .profile => (files.profile path).bind fromProfile

def request (cfg : Config) (token : String) (c : Command) : Request :=
  let (m,p) := clientRoute c
  ⟨m, p, (cfg.endpoint.dropEndWhile '/').toString ++ p, cfg.identity, cfg.ca, cfg.pins,
    "Bearer " ++ token⟩

theorem routes_agree (cfg : Config) (token : String) (c : Command) :
    handler (request cfg token c).method (request cfg token c).path = some c := by
  cases c <;> rfl

def coverage (s : Snapshot) : Bool :=
  s.complete && s.coveredEpoch == some s.epoch && s.fresh &&
    s.expected.any (fun n => n > 0 && s.examined == n)

def diskReady (s : Snapshot) : Bool :=
  s.diskOpen && s.filesystemAdmitted && s.minFree + s.pending < 2^64 &&
    s.available.any (fun n => s.minFree + s.pending ≤ n)

def ready (s : Snapshot) : Bool :=
  s.lifecycle == .serving && coverage s && s.hasToken && diskReady s && s.usable &&
    !s.pressured && !s.auditFailed && (!s.standalone || s.recoveryPending == some false)

inductive Failure where
  | generic (code : DatabaseCode)
  | expired
  /-- The server's enumeration supplies the reason label. -/
  | classified (code : DatabaseCode) (reason : String)

def failureReply (f : Failure) : Reply :=
  let code : DatabaseCode := match f with
    | .expired => .Unauthorized
    | .generic code | .classified code _ => code
  let status := match code with
    | .Unauthorized => 401 | .Forbidden => 403 | _ => 503
  let body := match f with
    | .generic _ => "protected node observation unavailable\n"
    | .expired => "{\"error\":\"credential_expired\",\"detail\":\"the access token expired\"}\n"
    | .classified _ r => "{\"error\":\"protected node observation unavailable\",\"reason\":\"" ++ r ++ "\"}\n"
  ⟨status, body⟩

theorem withheld_is_failure (f : Failure) : (failureReply f).status ≠ 200 := by
  cases f with
  | generic c | classified c _ => cases c <;> simp [failureReply]
  | expired => decide

structure Target where
  database : String
  identity : Nat
  deriving Repr, DecidableEq

/-- The shared node is first. A duplicate store retains the first owner name.
A poisoned generations lock supplies an empty generation list. -/
def collectOwned (owned : List Target) : List Target → List Target
  | [] => owned
  | x :: xs => collectOwned
      (if owned.any (fun t => t.identity == x.identity) then owned else owned ++ [x]) xs

def compactReport (quoteJSON : String → String) (outcomes : List (String × Bool)) : String :=
  let count := outcomes.countP Prod.snd
  let rows := outcomes.map fun (name, ok) =>
    "{\"database\":" ++ quoteJSON name ++ ",\"accepted\":" ++ toString ok ++ "}"
  "{\"accepted\":" ++ toString count ++ ",\"refused\":" ++ toString (outcomes.length-count) ++
    ",\"databases\":[" ++ String.intercalate "," rows ++ "]}"

/-- Primitives called inside a routed handler. Snapshot encoders stand for
serde_json and the Prometheus renderer. Compaction outcomes and audit writes
are per-operation effects, so a completed response can contain refusals. -/
structure Effects where
  hasPeer : Bool
  authorization : Request → Except Failure Unit
  snapshot : Except Failure Snapshot
  json : Snapshot → Option String
  prometheus : Snapshot → String
  release : Command → Snapshot → Except Failure Unit
  lifecycle : Lifecycle
  recheckAdmin : Except Failure Unit
  auditStarted : Except Failure Unit
  sharedNode : Nat
  generations : List Target
  requestStore : Nat → Bool
  auditCompleted : Bool → Except Failure Unit
  quoteJSON : String → String

def compactRows (w : Effects) : List (String × Bool) :=
  (collectOwned [⟨"node", w.sharedNode⟩] w.generations).map
    fun t => (t.database, w.requestStore t.identity)

def observe (w : Effects) (r : Request) (c : Command) : Except Failure Reply := do
  if !w.hasPeer then throw (.generic .Unauthorized)
  w.authorization r
  if c == .compact then
    if w.lifecycle != .serving then throw (.classified .Unavailable "lifecycle")
    w.recheckAdmin
    w.auditStarted
    let rows := compactRows w
    w.auditCompleted (rows.all Prod.snd)
    return ⟨200, compactReport w.quoteJSON rows⟩
  let s ← w.snapshot
  let text ← if c == .metrics then pure (w.prometheus s)
             else match w.json s with
                  | some text => pure text
                  | none => throw (.classified .Unavailable "unclassified")
  if text.toUTF8.size > serverLimit then throw (.classified .ResourceExhausted "response_limit")
  let status := if (c == .ready && !ready s) || (c == .health && s.lifecycle != .serving) then 503 else 200
  w.release c s
  return ⟨status, text⟩

def http (w : Effects) (r : Request) : Option Reply := do
  let c ← handler r.method r.path
  return match observe w r c with | .ok reply => reply | .error err => failureReply err

/-- Fallible transport reads and allocations are represented by an outer error.
Here each chunk has arrived; the remaining-capacity guard still runs each time. -/
def collect (acc : List UInt8) : List (List UInt8) → Option (List UInt8)
  | [] => some acc
  | chunk :: chunks =>
    if chunk.length ≤ limit - acc.length then collect (acc ++ chunk) chunks else none

theorem collect_exact (acc : List UInt8) (chunks : List (List UInt8)) (h : acc.length ≤ limit) :
    collect acc chunks =
      if acc.length + chunks.flatten.length ≤ limit then some (acc ++ chunks.flatten) else none := by
  induction chunks generalizing acc with
  | nil => simp [collect, h]
  | cons chunk chunks ih =>
    simp only [collect, List.flatten_cons, List.length_append]
    split <;> rename_i test
    · rw [ih _ (by simp; omega)]
      simp [List.append_assoc, Nat.add_assoc]
    · have large : ¬acc.length + (chunk.length + chunks.flatten.length) ≤ limit := by omega
      rw [if_neg large]

def decode (declared : Option Nat) (chunks : List (List UInt8)) : Option String := do
  if declared.any (· > limit) then none else
    let bytes ← collect [] chunks
    String.fromUTF8? ⟨bytes.toArray⟩

def display (c : Command) (status : Nat) (body : Option String) : Output :=
  match body with
  | none => ⟨1, ""⟩
  | some text => ⟨if status == successStatus then 0 else 1,
      if c == .compact then text ++ "\n" else text⟩

structure Wire where
  declared : Option Nat
  chunks : List (List UInt8)

def invoke (files : Files) (w : Effects) (deliver : Request → Reply → Option Wire)
    (argv : List String) : Output := Id.run do
  let some (src, path, c) := parse argv | return ⟨1, ""⟩
  let some cfg := selectConfig files src path | return ⟨1, ""⟩
  let some token := files.validatedToken cfg | return ⟨1, ""⟩
  let req := request cfg token c
  let some reply := http w req | return ⟨1, ""⟩
  let some wire := deliver req reply | return ⟨1, ""⟩
  return display c reply.status (decode wire.declared wire.chunks)

def complete (wire : Wire) (reply : Reply) : Prop :=
  wire.chunks.flatten = reply.body.toUTF8.data.toList ∧
    wire.declared.any (· > limit) = false ∧ reply.body.toUTF8.size ≤ limit

theorem decode_complete (wire : Wire) (reply : Reply) (h : complete wire reply) :
    decode wire.declared wire.chunks = some reply.body := by
  rcases h with ⟨chunks, header, size⟩
  simp [decode, header, collect_exact [] _ (by decide), chunks]
  cases reply with
  | mk status s =>
    cases s with
    | ofByteArray arr valid =>
      change arr.size ≤ limit at size
      simp [size, String.fromUTF8?, String.fromUTF8, valid]

/-- Compose argv selection, config/member choice, HTTP routing, server execution,
bounded UTF-8 decoding, stdout, and the command's process exit. The premise
about observation is a lower-level computation whose cases are proved below. -/
theorem invoke_delivered (s : Source) (c : Command) (path : String) (files : Files)
    (w : Effects) (deliver : Request → Reply → Option Wire) (cfg : Config) (token : String)
    (selected : selectConfig files s path = some cfg) (loaded : files.validatedToken cfg = some token)
    (reply : Reply) (wire : Wire)
    (server : (match observe w (request cfg token c) c with
      | .ok r => r | .error e => failureReply e) = reply)
    (sent : deliver (request cfg token c) reply = some wire) (ok : complete wire reply) :
    invoke files w deliver [flag s, path, spelling c] =
      ⟨if reply.status == 200 then 0 else 1, if c == .compact then reply.body ++ "\n" else reply.body⟩ := by
  have hr : http w (request cfg token c) = some reply := by
    unfold http
    rw [routes_agree]
    change some _ = some reply
    exact congrArg some server
  simp [invoke, (entry s c path).2, selected, loaded, hr, sent, decode_complete wire reply ok, display, successStatus]

private theorem bindOK {ε α β} (a : α) (k : α → Except ε β) :
    (Except.ok a >>= k) = k a := rfl
private theorem thenOK {ε α} (k : Except ε α) : (Except.ok () *> k) = k := rfl
private theorem mapOK {ε α β} (a : α) (k : α → β) :
    (k <$> (Except.ok a : Except ε α)) = .ok (k a) := rfl
private theorem throwBind {ε α β} (e : ε) (k : α → Except ε β) :
    (throw e >>= k) = .error e := rfl
private theorem throwThen {ε α} (e : ε) (k : Except ε α) :
    ((throw e : Except ε Unit) *> k) = .error e := rfl

attribute [local simp] bindOK thenOK mapOK throwBind throwThen

/-- An ordinary observation after all lower-level gates pass. The sampled
state, rendered body and release result suffice to determine the wire status. -/
def sampledStatus (c : Command) (s : Snapshot) : Nat := match c with
  | .health => if s.lifecycle = .serving then 200 else 503
  | .ready => if ready s then 200 else 503
  | _ => 200

theorem sampled (w : Effects) (r : Request) (c : Command) (s : Snapshot) (text : String)
    (kind : c ≠ .compact) (peer : w.hasPeer = true) (auth : w.authorization r = .ok ())
    (sample : w.snapshot = .ok s)
    (encoded : (if c == .metrics then some (w.prometheus s) else w.json s) = some text)
    (fits : text.toUTF8.size ≤ serverLimit) (fence : w.release c s = .ok ()) :
    observe w r c = .ok ⟨sampledStatus c s, text⟩ := by
  cases c <;> simp_all [observe, sampledStatus]
  all_goals try (split <;> simp_all)
  · omega
  · cases ready s <;> rfl

theorem without_peer (w : Effects) (r : Request) (c : Command) (h : w.hasPeer = false) :
    observe w r c = .error (.generic .Unauthorized) := by simp [observe, h]

/-- A successfully audited compaction returns the complete report even when
some stores refuse the request. No assumption about all stores accepting is needed. -/
theorem compact_response (w : Effects) (r : Request) (peer : w.hasPeer = true)
    (auth : w.authorization r = .ok ()) (serving : w.lifecycle = .serving)
    (admin : w.recheckAdmin = .ok ()) (started : w.auditStarted = .ok ())
    (completed : w.auditCompleted ((compactRows w).all Prod.snd) = .ok ()) :
    observe w r .compact = .ok ⟨200, compactReport w.quoteJSON (compactRows w)⟩ := by
  simp [observe, peer, auth, serving, admin, started, completed]

/-- End-to-end result for every physical observation that reaches the released
sample. The physical premises are independent file, I/O, sample and fence facts. -/
theorem observed_stdout (src : Source) (c : Command) (path : String) (files : Files)
    (w : Effects) (deliver : Request → Reply → Option Wire) (cfg : Config) (token : String)
    (selected : selectConfig files src path = some cfg) (loaded : files.validatedToken cfg = some token)
    (s : Snapshot) (text : String) (kind : c ≠ .compact) (peer : w.hasPeer = true)
    (auth : w.authorization (request cfg token c) = .ok ()) (sample : w.snapshot = .ok s)
    (encoded : (if c == .metrics then some (w.prometheus s) else w.json s) = some text)
    (fits : text.toUTF8.size ≤ serverLimit) (fence : w.release c s = .ok ())
    (wire : Wire)
    (sent : deliver (request cfg token c) ⟨sampledStatus c s,text⟩ = some wire)
    (ok : complete wire ⟨sampledStatus c s,text⟩) :
    invoke files w deliver [flag src, path, spelling c] =
      ⟨if sampledStatus c s == 200 then 0 else 1, text⟩ := by
  have server := sampled w (request cfg token c) c s text kind peer auth sample encoded fits fence
  have result := invoke_delivered src c path files w deliver cfg token selected loaded
    ⟨sampledStatus c s,text⟩ wire (by rw [server]) sent ok
  simpa [kind] using result

end Kasumi.Observation
