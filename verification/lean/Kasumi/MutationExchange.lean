import Kasumi.ApiExchange
import Kasumi.BatchWriteApi
import Kasumi.SdkReply

namespace Kasumi.MutationExchange
open Kasumi.BatchWriteApi
open Kasumi.SdkReply (targetPath)
open Kasumi.ResponseWire (WriteReceipt VersionEntry)

/-- An ordered map is observed through its iteration API. These are the two
standard-library facts used for keys that the writer inserted exactly once.
The engine and SDK source checks compare their target-escaping functions. -/
structure MapOrder where
  enumerate : List String → List String
  members : ∀ xs, (enumerate xs).Perm xs
  ordered : ∀ xs, xs.Nodup → (enumerate xs).Pairwise SdkReply.before

def wireReceipt (maps : MapOrder) (r : BatchWriteApi.Receipt) : WriteReceipt :=
  ⟨r.revision,SdkReply.contract,(maps.enumerate (r.keys.map targetPath)).map fun k => ⟨k,r.revision⟩⟩

private theorem unique_paths (keys : List Target) (h : keys.Nodup) : (keys.map targetPath).Nodup := by
  induction keys with
  | nil => simp
  | cons a xs ih =>
    obtain ⟨absent,unique⟩ := List.nodup_cons.mp h
    refine List.nodup_cons.mpr ⟨?_,ih unique⟩
    rintro mem
    obtain ⟨b,member,equal⟩ := List.mem_map.mp mem
    exact absent (SdkReply.targetPath_injective equal ▸ member)

theorem verify_writer_receipt (maps : MapOrder) (r : BatchWriteApi.Receipt) (targets : List Target)
    (keys : r.keys.Perm targets) (unique : targets.Nodup) (nonempty : targets ≠ [])
    (names : ∀ t ∈ targets, Get.validName t.1 ∧ Get.validName t.2) (revision : r.revision ≠ 0) :
    SdkReply.verifyCommitted targets (wireReceipt maps r) = .ok (SdkReply.result (wireReceipt maps r)) := by
  have uniquePaths := unique_paths targets unique
  have members := (maps.members (r.keys.map targetPath)).trans (keys.map targetPath)
  have sorted := maps.ordered (r.keys.map targetPath) ((keys.map targetPath).symm.nodup uniquePaths)
  apply SdkReply.verified_from_fields targets _ nonempty names rfl revision _ uniquePaths
  · simpa [wireReceipt,List.map_map,Function.comp_def] using sorted
  · simpa [wireReceipt,List.map_map,Function.comp_def] using members
  · intro entry he
    obtain ⟨p,inMap,rfl⟩ := List.mem_map.mp he
    obtain ⟨t,inTargets,rfl⟩ := List.mem_map.mp (members.mem_iff.mp inMap)
    exact ⟨SdkReply.valid_target_is_canonical _ _ (names t inTargets).1 (names t inTargets).2,rfl⟩

inductive Error where | json | rejected | unknown | unconfirmed

def server (maps : MapOrder) (parse : RequestWire.Bytes → Option (Request B))
    (env : Rules B) (e : MutateApi.Entry) (ctx : Context) (c : MutateApi.Command (Store B) Receipt)
    (h : MutateApi.Handoff) (bytes : RequestWire.Bytes) : Except Error WriteReceipt := do
  let some req := parse bytes | throw .json
  let result := MutateApi.invoke .native e .active {c with work := ordinary env c.revision c.previous ctx req} h
  match result.reply with
  | .receipt receipt => return wireReceipt maps receipt
  | .unknown => throw .unknown
  | .rejection => throw .rejected
  | .unconfirmed => throw .unconfirmed

/-- Through request framing, a full batch write, publication, reply framing and
the public SDK's exact original-target check. The JSON parser, the BTreeMap
iteration contract, successful resource and publication effects, and an
uninterrupted acknowledgement are explicit boundaries. -/
theorem committed (maps : MapOrder) (parse : RequestWire.Bytes → Option (Request B))
    (env : Rules B) (e : MutateApi.Entry) (ctx : Context) (req : Request B)
    (c : MutateApi.Command (Store B) Receipt) (h : MutateApi.Handoff)
    (bytes : RequestWire.Bytes) (parsed : parse bytes = some req) (i o : Nat)
    (admitted : (RequestWire.encode .bytes bytes).length ≤ i) (limit : (RequestWire.encode .bytes bytes).length < 2^32)
    (entered : MutateApi.Source.entersDatabase .native e = true) (admit : e.servicePreflight = true)
    (authorized : c.denial = none) (absent : c.lookup = none)
    (valid : Admissible env c.revision c.previous ctx req) (budgets : MutateApi.AdmittedFresh c.budgets)
    (ready : h.ready) (confirmed : h.confirmed) (post : Publication.Requirements h.post (MutateApi.candidateRoute h))
    (delivered : h.observed && h.effectRelease && h.adapterRelease)
    (nonempty : req.ops ≠ []) (revision : c.revision ≠ 0)
    (collections : ∀ op ∈ req.ops, Get.validName op.target.1) :
    let targets := req.ops.map Op.target
    let result := wireReceipt maps ⟨c.revision,targets.reverse⟩
    ((ResponseWire.codec .WriteReceipt).enc result).length ≤ o →
    ((ResponseWire.codec .WriteReceipt).enc result).length < 2^32 →
    (MutateApi.invoke .native e .active {c with work := ordinary env c.revision c.previous ctx req} h).visible =
        req.ops.foldl (applySpec env.merge c.revision) c.previous ∧
    (ApiExchange.exchange .bytes .WriteReceipt (server maps parse env e ctx c h) i o bytes).toOption.bind
        (fun p => (SdkReply.verifyCommitted targets p).toOption) = some (SdkReply.result result) := by
  dsimp only
  intro fits bounded
  have published := published_batch .native e env ctx req c h entered admit authorized absent valid budgets ready confirmed post
  simp only [delivered,if_true] at published
  refine ⟨congrArg MutateApi.Result.visible published,?_⟩
  have names : ∀ k ∈ req.ops.map Op.target, Get.validName k.1 ∧ Get.validName k.2 := by
    intro k mem
    obtain ⟨op,member,rfl⟩ := List.mem_map.mp mem
    exact ⟨collections op member,(valid.legal op member).1⟩
  have sdk := verify_writer_receipt maps ⟨c.revision,(req.ops.map Op.target).reverse⟩ _ (List.reverse_perm _)
    valid.targets (by simpa using nonempty) names revision
  have answer : server maps parse env e ctx c h bytes =
      .ok (wireReceipt maps ⟨c.revision,(req.ops.map Op.target).reverse⟩) := by
    simp [server,parsed,published]
    rfl
  rw [ApiExchange.exchange_result _ _ _ _ _ _ limit admitted ?_,answer]
  · exact congrArg (fun x => Except.toOption x) sdk
  · intro v hv; rw [answer] at hv; cases hv; exact ⟨fits,bounded⟩

end Kasumi.MutationExchange
