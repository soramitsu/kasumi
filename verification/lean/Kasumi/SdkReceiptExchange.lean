import Kasumi.ApiExchange
import Kasumi.SdkReply

/-! Native Receipt from the admitted point lookup to the public SDK result.
Physical storage/authorization are supplied to ReceiptApi; wire lengths apply
to canonical, uncompressed unary frames. The supplied original digest is the
digest of the caller's complete original batch. -/
namespace Kasumi.SdkReceiptExchange
open Kasumi

def scope (s : ReceiptApi.Scope) : ResponseWire.MutationReceiptScope :=
  ⟨s.tenant,s.incarnation,s.principal⟩

def write (revision : UInt64) (vs : List (String × UInt64)) : ResponseWire.WriteReceipt :=
  ⟨revision,ReceiptApi.contract,vs.map fun (k,v) => ⟨k,v⟩⟩

def packet (r : ReceiptApi.Receipt) := ApiExchange.receiptOutput (ReceiptApi.native (some r))

def sdk (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (s : ResponseWire.MutationReceiptScope)
    (o : SdkReply.Original) (i limit : Nat) : Except SdkReply.Error (Option SdkReply.Receipt) :=
  match ApiExchange.exchange .text .ReceiptResponse (ApiExchange.receipt rt q.tenant q.principal)
    i limit o.key with
  | .error _ => .error .wire
  | .ok p => SdkReply.retained s o p

theorem resolution_missing (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (i limit : Nat)
    (entry : rt.entryOK) (validKey : Get.validName q.key) (validActor : Get.validName q.principal)
    (tenant : q.tenant = rt.tenant) (missing : ReceiptApi.point rt.view (rt.hashPair q.principal q.key) = some none)
    (audited : rt.audit (if rt.strictAll then [none] else [])) (permission : rt.writeRelease none)
    (finalOK : rt.finalOK) (admitted : (RequestWire.encode .text q.key).length ≤ i)
    (bounded : (RequestWire.encode .text q.key).length < 2^32) (s : ResponseWire.MutationReceiptScope)
    (o : SdkReply.Original) (key : o.key = q.key) : sdk rt q s o i limit = .ok none := by
  simp only [sdk,key,ApiExchange.missing_receipt rt q i limit entry validKey validActor tenant missing
    audited permission finalOK admitted bounded]
  rfl

theorem resolution_recorded (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (r : ReceiptApi.Receipt)
    (kept : ReceiptApi.selected rt q = some (some r)) (i limit : Nat)
    (admitted : (RequestWire.encode .text q.key).length ≤ i)
    (bounded : (RequestWire.encode .text q.key).length < 2^32)
    (fits : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length ≤ limit)
    (size : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length < 2^32)
    (s : ResponseWire.MutationReceiptScope) (o : SdkReply.Original) (key : o.key = q.key) :
    sdk rt q s o i limit = SdkReply.retained s o (packet r) := by
  obtain ⟨wire,_⟩ := ApiExchange.recorded_receipt rt q r kept i limit admitted bounded fits size
  simp [sdk,key,wire,packet]

private theorem codes_match (c : Get.Code) : SdkReply.parseDatabaseError (ReceiptApi.errorSpelling c) = some c := by
  cases c <;> rfl

/-- An actual retained rejection is nested inside a successful SDK response.
Its original code and message survive the storage-to-SDK exchange. -/
theorem resolution_rejected (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (r : ReceiptApi.Receipt)
    (kept : ReceiptApi.selected rt q = some (some r)) (i limit : Nat)
    (admitted : (RequestWire.encode .text q.key).length ≤ i)
    (bounded : (RequestWire.encode .text q.key).length < 2^32)
    (fits : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length ≤ limit)
    (size : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length < 2^32)
    (o : SdkReply.Original) (key : o.key = q.key) (digest : o.digest = some r.requestDigest)
    (code : Get.Code) (msg : String) (rejected : r.outcome = .rejected code msg) :
    sdk rt q (scope r.scope) o i limit = .ok (some ⟨scope r.scope,r.requestDigest,.rejected code msg⟩) := by
  rw [resolution_recorded rt q r kept i limit admitted bounded fits size _ o key]
  simp [packet,ApiExchange.receiptOutput,ReceiptApi.native,rejected,SdkReply.retained,scope,digest,codes_match]

theorem resolution_committed (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (r : ReceiptApi.Receipt)
    (kept : ReceiptApi.selected rt q = some (some r)) (i limit : Nat)
    (admitted : (RequestWire.encode .text q.key).length ≤ i)
    (bounded : (RequestWire.encode .text q.key).length < 2^32)
    (fits : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length ≤ limit)
    (size : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length < 2^32)
    (o : SdkReply.Original) (key : o.key = q.key) (digest : o.digest = some r.requestDigest)
    (rev : UInt64) (vs : List (String × UInt64)) (committed : r.outcome = .committed rev vs)
    (nonzero : rev ≠ 0) (nonempty : o.targets ≠ [])
    (names : ∀ t ∈ o.targets, Get.validName t.1 ∧ Get.validName t.2)
    (rows : ∀ e ∈ vs, SdkReply.canonical e.1 ∧ e.2 = rev)
    (unique : (o.targets.map SdkReply.targetPath).Nodup)
    (sorted : (vs.map Prod.fst).Pairwise SdkReply.before)
    (same : (vs.map Prod.fst).Perm (o.targets.map SdkReply.targetPath)) :
    sdk rt q (scope r.scope) o i limit = .ok (some ⟨scope r.scope,r.requestDigest,.committed ⟨rev,vs⟩⟩) := by
  rw [resolution_recorded rt q r kept i limit admitted bounded fits size _ o key]
  have rowOk : ∀ e ∈ (write rev vs).versions, SdkReply.canonical e.target_path ∧ e.revision = rev := by
    intro e mem
    obtain ⟨⟨path,v⟩,h,rfl⟩ := List.mem_map.mp mem
    exact rows (path,v) h
  have paths : ((write rev vs).versions.map ResponseWire.VersionEntry.target_path) = vs.map Prod.fst := by
    simp [write,List.map_map,Function.comp_def]
  have accepted := SdkReply.verified_from_fields o.targets (write rev vs) nonempty names rfl nonzero rowOk
    unique (paths ▸ sorted) (paths ▸ same)
  have result : SdkReply.result (write rev vs) = ⟨rev,vs⟩ := by
    simp [SdkReply.result,write,List.map_map,Function.comp_def]
  have out := (SdkReply.committed_iff (scope r.scope) o (packet r) (write rev vs)
    (by simp [packet,ApiExchange.receiptOutput,ReceiptApi.native,committed,write]) ⟨rev,vs⟩ r.requestDigest).2
  apply out
  exact ⟨rfl,digest,rfl,result ▸ accepted⟩

theorem resolution_mismatch (rt : ReceiptApi.Runtime) (q : ReceiptApi.Request) (r : ReceiptApi.Receipt)
    (kept : ReceiptApi.selected rt q = some (some r)) (i limit : Nat)
    (admitted : (RequestWire.encode .text q.key).length ≤ i)
    (bounded : (RequestWire.encode .text q.key).length < 2^32)
    (fits : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length ≤ limit)
    (size : ((ResponseWire.codec .ReceiptResponse).enc (packet r)).length < 2^32)
    (o : SdkReply.Original) (key : o.key = q.key) :
    (∀ s, s ≠ scope r.scope → sdk rt q s o i limit = .error (.invalid SdkReply.otherScope)) ∧
    (∀ d, o.digest = some d → r.requestDigest ≠ d →
      sdk rt q (scope r.scope) o i limit = .error (.invalid SdkReply.otherInput)) := by
  constructor
  · intro s neq
    rw [resolution_recorded rt q r kept i limit admitted bounded fits size _ o key]
    cases h : r.outcome <;> simp [packet,ApiExchange.receiptOutput,ReceiptApi.native,h,SdkReply.retained,scope] at neq ⊢ <;> grind
  · intro d digest neq
    rw [resolution_recorded rt q r kept i limit admitted bounded fits size _ o key]
    cases h : r.outcome <;> simp [packet,ApiExchange.receiptOutput,ReceiptApi.native,h,SdkReply.retained,scope,digest,neq]

end Kasumi.SdkReceiptExchange
