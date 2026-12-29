import Kasumi.AdminReadSdkChecks
import Kasumi.SdkJsonEnvelope

/-! ReadPolicyLimits and ReadSchema from the selected generation to the
bounded Admin client, for canonical uncompressed unary frames. The caller
supplies parsed request JSON, syntax-level response serialization and parsing,
token admission, and the external engine checks in AdminRead.World. -/
namespace Kasumi.AdminReadSdk
open AdminRead
open RequestWire (Bytes)

structure Transport where
  placement : Native.Placement
  auth : ApiEntry.Auth
  headers : List Bytes
  lengths : List (Option UInt64)
  input : Nat
  output : Nat
  jsonLimit : Nat

def ingress (c : SdkJsonEnvelope.Call) (t : Transport) : Prop :=
  let path := (SdkRoutes.entry (SdkJsonEnvelope.site c)).path
  ApiEntry.authenticate t.auth (ApiEntry.mode path) t.headers = .ok () ∧
  (ApiEntry.declared t.lengths).any (fun n => n > ApiEntry.wireLimit path) = false

def frameFits (c : SdkJsonEnvelope.Call) (t : Transport) (arg body : Bytes) : Prop :=
  let payload := (ResponseWire.codec (SdkJsonEnvelope.response c)).enc (SdkJsonEnvelope.wrap c body)
  (RequestWire.encode .bytes arg).length ≤ t.input ∧ (RequestWire.encode .bytes arg).length < 2^32 ∧
  payload.length ≤ t.output ∧ payload.length < 2^32 ∧ body.length < 2^32

def session (c : SdkJsonEnvelope.Call) (t : Transport) (arg : Bytes) (server : Bytes → Option Bytes)
    (sdk : Bytes → Option V) :=
  let site := SdkJsonEnvelope.site c
  let run := fun input => (server input).elim (Except.error ()) (Except.ok ∘ SdkJsonEnvelope.wrap c)
  SdkRoutes.delivered site t.placement .admin t.auth t.headers t.lengths (fun method =>
    if method = (SdkRoutes.entry site).command then
      SdkReadExchange.literal .bytes (SdkJsonEnvelope.response c) run t.input t.output arg
        (fun payload => (SdkJsonEnvelope.read t.jsonLimit payload).toOption.bind sdk)
    else none)

private theorem received (c : SdkJsonEnvelope.Call) (t : Transport) (arg body : Bytes)
    (mounted : Native.registered t.placement (SdkRoutes.entry (SdkJsonEnvelope.site c)).command.service = some .admin)
    (server : Bytes → Option Bytes) (sdk : Bytes → Option V) (sent : server arg = some body)
    (entry : ingress c t) (frames : frameFits c t arg body) (nonempty : body ≠ []) (small : body.length ≤ t.jsonLimit) :
    session c t arg server sdk = .dispatched (some (sdk body)) := by
  let run : Bytes → Except Unit (ResponseWire.Args (SdkJsonEnvelope.response c)) :=
    fun input => (server input).elim (Except.error ()) (Except.ok ∘ SdkJsonEnvelope.wrap c)
  have ok : run arg = .ok (SdkJsonEnvelope.wrap c body) := by simp [run,sent]
  obtain ⟨inf,ins,outf,outs,raws⟩ := frames
  have h := ApiExchange.exchange_result .bytes (SdkJsonEnvelope.response c) run t.input t.output arg ins inf
    (fun v hv => by rw [ok] at hv; cases hv; exact ⟨outf,outs⟩)
  rw [ok] at h
  unfold session
  rw [SdkRoutes.admitted _ _ _ _ _ _ _ mounted entry.1 entry.2]
  simp only [↓reduceIte]
  have delivered := SdkReadExchange.literal_of_response .bytes (SdkJsonEnvelope.response c) run t.input t.output arg
    (SdkJsonEnvelope.wrap c body) (fun payload => (SdkJsonEnvelope.read t.jsonLimit payload).toOption.bind sdk) h
  dsimp only [run] at delivered
  rw [delivered,SdkJsonEnvelope.sdk_response c body t.jsonLimit raws,if_neg nonempty,if_pos small]
  rfl

structure Json (G L M : Type) where
  encode : Cell G L M → Bytes
  parse : Bytes → Option (Cell G L M)
  admitted : Bytes → Bool

def policyClient (j : Json G L M) (tenant inc : String) (limit : Nat) (body : Bytes) := do
  guard (body.length ≤ 4*1024*1024 ∧ j.admitted body)
  policy tenant inc limit (← j.parse body)

def schemaClient (j : Json G L M) (sel : Selection) (limit : Nat) (body : Bytes) := do
  guard (j.admitted body)
  schema sel limit (← j.parse body)

def policyServer (w : World (Policy G) L D) (c : Context) (j : Json G L M)
    (decode : Bytes → Option (String × String)) (arg : Bytes) := do
  let (tenant,inc) ← decode arg
  policyRead w c tenant inc (fun p => some (j.encode (policyObj p)))

def schemaServer (w : World P L (Definition M)) (c : Context) (j : Json G L M)
    (decode : Bytes → Option Selection) (arg : Bytes) := do
  let selection ← decode arg
  schemaRead w c selection (fun s => some (j.encode (schemaObj s)))

structure PolicyGates (w : World (Policy G) L D) (c : Context) (tenant inc : String) : Prop where
  entry : w.entryOK ∧ validName tenant ∧ tenant = c.tenant ∧ canonicalIncarnation inc
  before : permits c (w.auth .before none) none ∧ w.reserveAndBarrier
  identity : w.generation.tenant = tenant ∧ w.generation.incarnation = inc
  release : permits c (w.auth .authorizeRelease none) none ∧ (w.auth .authorizeRelease none).epoch = w.generation.policyEpoch
  size : w.policyBytes (policySnapshot w.generation) ≤ 4*1024*1024
  audit : w.auditAndAccess ⟨"policy_limits_read",w.generation.revision,[none]⟩
  last : discover c (w.auth .afterAudit none) ∧ (w.auth .afterAudit none).epoch = w.generation.policyEpoch ∧ w.finalFence

/-- Both identity checks use the originating SDK arguments. The successful
result contains all seven generation fields and the original policy grant list. -/
theorem policy_exchange (w : World (Policy G) L D) (c : Context) (j : Json G L M) (t : Transport)
    (decode : Bytes → Option (String × String)) (arg : Bytes) (tenant inc : String) (limit : Nat)
    (request : decode arg = some (tenant,inc)) (gates : PolicyGates w c tenant inc) (entry : ingress .policy t) :
    let s := policySnapshot w.generation
    let obj := policyObj (M := M) s
    let body := j.encode obj
    frameFits .policy t arg body → body ≠ [] → body.length ≤ t.jsonLimit →
    body.length ≤ 4*1024*1024 → j.admitted body → j.parse body = some obj → s.policy.grants.length ≤ limit →
    session .policy t arg (policyServer w c j decode) (policyClient j tenant inc limit) = .dispatched (some (some s)) := by
  intro s obj body fits nonempty budget small admit parsed grants
  have sent : policyServer w c j decode arg = some body := by
    simp only [policyServer,request,Option.bind_eq_bind,Option.bind_some]
    apply (policy_read_exact w c tenant inc (fun p => some (j.encode (policyObj p))) body).mpr
    exact ⟨gates.entry.1,gates.entry.2.1,gates.entry.2.2.1,gates.entry.2.2.2,gates.before.1,gates.before.2,
      gates.identity.1,gates.identity.2,gates.release.1,gates.release.2,gates.size,gates.audit,gates.last.1,
      gates.last.2.1,rfl,by omega,gates.last.2.2⟩
  rw [received .policy t arg body rfl _ _ sent entry fits nonempty budget]
  have good : policyValid tenant inc limit s :=
    ⟨gates.identity.1,gates.identity.2,by simpa only [s,policySnapshot,gates.identity.2] using gates.entry.2.2.2,grants⟩
  simp [policyClient,guard,small,admit,parsed,obj,(policy_exact (M := M) tenant inc limit s).mpr good]

def requestValid (sel : Selection) (maxRows : Nat) : Bool :=
  match sel with
  | .all => true
  | .named ns => !ns.isEmpty && ns.length ≤ maxRows && ns.length ≤ 128

/-- Outer none is the refusal during SDK preparation, before Tonic receives
a request. Admission of the read options and request JSON encoding precede it. -/
def schemaCall (sel : Selection) (limit : Nat) (t : Transport) (arg : Bytes)
    (server : Bytes → Option Bytes) (reader : Bytes → Option V) :=
  if requestValid sel limit then some (session .schema t arg server reader) else none

theorem named_preflight (names : List String) (limit : Nat) :
    requestValid (.named names) limit = true ↔ names ≠ [] ∧ names.length ≤ limit ∧ names.length ≤ 128 := by
  simp [requestValid,and_assoc]

structure SchemaGates (w : World P L (Definition M)) (c : Context) (sel : Selection) : Prop where
  start : w.entryOK && discover c (w.auth .before none) && namedAdmission c w sel && w.reserveAndBarrier
  count : (targets w.generation sel).length ≤ 128
  after : (targets w.generation sel).all fun n => permits c (w.auth .afterBarrier (some n)) (some n)
  auth : (targets w.generation sel).all fun n =>
    let a := w.auth .authorizeRelease (some n)
    permits c a (some n) && sameEpoch w.generation a
  definitions : ((targets w.generation sel).map (fun n =>
    ((w.generation.definitions.lookup n).map (fun d => w.definitionBytes d.definition)).getD 0)).sum ≤ 8*1024*1024
  bytes : w.schemaBytes (schemaSnapshot w.generation sel) ≤ 8*1024*1024
  audit : w.auditAndAccess ⟨"schema_read",w.generation.revision,schemaReleaseNames (targets w.generation sel)⟩
  last : (schemaReleaseNames (targets w.generation sel)).all fun n =>
    let a := w.auth .afterAudit n
    sameEpoch w.generation a && (if n.isNone then discover c a else permits c a n)
  release : w.finalFence

/-- These are independent properties of the selected generation. Named reads
may request absent keys. A complete enumeration contains only installed keys. -/
structure SchemaState (g : Generation P L (Definition M)) (sel : Selection) (limit : Nat) : Prop where
  uniqueKeys : (targets g sel).Nodup
  incarnation : canonicalIncarnation g.incarnation
  count : (targets g sel).length ≤ limit
  epochs : g.schemaEpoch ≤ g.policyEpoch
  installed : ∀ n v, g.definitions.lookup n = some v →
    g.schemaEpoch ≠ 0 ∧ v.data_epoch ≤ g.revision ∧ v.definition.name = n

theorem schema_state_valid (g : Generation P L (Definition M)) (sel : Selection) (limit : Nat)
    (state : SchemaState g sel limit) (count : (targets g sel).length ≤ 128) :
    schemaValid sel limit (schemaSnapshot g sel) := by
  simp only [schemaValid,schemaSnapshot,List.map_map,List.length_map]
  have countOK : correctCount sel (targets g sel).length := by cases sel <;> simp [correctCount,targets]
  refine ⟨?_,state.incarnation,state.count,count,countOK,state.epochs,?_⟩
  · simpa [Function.comp_def] using state.uniqueKeys
  · intro kv mem
    obtain ⟨n, hn, rfl⟩ := List.mem_map.mp mem
    have chosen : selected sel n := by
      cases sel with
      | all => rfl
      | named names => simpa [selected,targets] using hn
    refine ⟨chosen,?_⟩
    cases h : g.definitions.lookup n with
    | some v => exact state.installed n v h
    | none =>
      cases sel with
      | named names => rfl
      | all =>
        obtain ⟨v,member,rfl⟩ := List.mem_map.mp hn
        have absurd := List.lookup_eq_none_iff.mp h v member
        simp at absurd

theorem schema_exchange (w : World P L (Definition M)) (c : Context) (j : Json G L M) (t : Transport)
    (decode : Bytes → Option Selection) (arg : Bytes) (sel : Selection) (limit : Nat)
    (req : decode arg = some sel) (gates : SchemaGates w c sel) (state : SchemaState w.generation sel limit)
    (prepared : requestValid sel limit = true) (entry : ingress .schema t) :
    let s := schemaSnapshot w.generation sel
    let obj := schemaObj (G := G) (L := L) s
    let body := j.encode obj
    frameFits .schema t arg body → body ≠ [] → body.length ≤ t.jsonLimit →
    body.length ≤ 16*1024*1024 → j.admitted body → j.parse body = some obj →
    schemaCall sel limit t arg (schemaServer w c j decode) (schemaClient j sel limit) =
      some (.dispatched (some (some s))) := by
  intro s obj body fits nonempty budget size admit parsed
  have sent : schemaServer w c j decode arg = some body := by
    simp only [schemaServer,req,Option.bind_eq_bind,Option.bind_some,schemaRead, gates.start,gates.count,gates.after,
      gates.auth,gates.definitions,gates.bytes,gates.audit,gates.last,gates.release]
    change (do guard (body.length ≤ 16*1024*1024 && true); pure body) = some body
    simp [guard,size]
  have valid := schema_state_valid w.generation sel limit state gates.count
  rw [schemaCall,if_pos prepared,received .schema t arg body rfl _ _ sent entry fits nonempty budget]
  simp [schemaClient,guard,admit,parsed,obj,(schema_exact (G := G) (L := L) sel limit s).mpr valid]

end Kasumi.AdminReadSdk
