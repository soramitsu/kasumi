import Kasumi.SdkReplyReceipt
import Kasumi.SdkReplyReads

namespace Kasumi.SdkReply
open Kasumi.ResponseWire (WriteReceipt VersionEntry ReceiptResponse MutationReceiptScope Response)
open Kasumi.RequestWire (Bytes frame unframe)

structure Original where
  key : String
  targets : List Target
  /-- Canonical hash of the complete original batch; failure to encode is observable. -/
  digest : Option String

inductive Outcome where
  | committed (write : Write)
  | rejected (code : Code) (message : String)
  deriving DecidableEq

structure Receipt where
  scope : MutationReceiptScope
  digest : String
  outcome : Outcome
  deriving DecidableEq

def retained (scope : MutationReceiptScope) (original : Original) (p : ReceiptResponse) :
    Except Error (Option Receipt) :=
  match p.outcome with
  | none => if p.request_digest.isEmpty && p.scope.isNone then .ok none else .error (.invalid orphanIdentity)
  | some outcome => match p.scope with
    | none => .error (.invalid missingScope)
    | some supplied =>
      if supplied != scope then .error (.invalid otherScope) else
      match original.digest with
      | none => .error (.invalid badOriginal)
      | some digest =>
        if p.request_digest != digest then .error (.invalid otherInput) else
        let record := fun out => some (Receipt.mk supplied digest out)
        match outcome with
        | .committed wr => (verifyCommitted original.targets wr).map (fun w => record (.committed w))
        | .rejected err => match parseDatabaseError err.code with
          | none => .error (.json err.code)
          | some code => .ok (record (.rejected code err.message))

theorem absent_iff (s : MutationReceiptScope) (o : Original) (p : ReceiptResponse) :
    retained s o p = .ok none ↔ p.outcome = none ∧ p.request_digest = "" ∧ p.scope = none := by
  cases p with | mk outcome digest scope =>
    cases outcome with
    | none => cases scope <;> simp [retained,String.isEmpty_iff]
    | some out =>
      cases scope <;> simp [retained]
      split <;> simp_all
      cases o.digest <;> simp_all
      split <;> try simp_all
      cases out with
      | rejected err => cases h : parseDatabaseError err.code <;> simp [h]
      | committed wr => cases h : verifyCommitted o.targets wr <;> simp [Except.map,h]

theorem committed_iff (s : MutationReceiptScope) (o : Original) (p : ReceiptResponse)
    (wr : WriteReceipt) (tag : p.outcome = some (.committed wr)) (w : Write) (d : String) :
    retained s o p = .ok (some ⟨s,d,.committed w⟩) ↔
    p.scope = some s ∧ o.digest = some d ∧ p.request_digest = d ∧ verifyCommitted o.targets wr = .ok w := by
  cases ps : p.scope <;> simp [retained,tag,ps]
  split <;> simp_all
  cases hd : o.digest with
  | none => simp
  | some digest =>
    simp
    split <;> simp_all <;> try grind
    cases hv : verifyCommitted o.targets wr <;> simp_all [Except.map] <;> grind

theorem rejected_iff (s : MutationReceiptScope) (o : Original) (p : ReceiptResponse)
    (err : Kasumi.ResponseWire.DatabaseError) (tag : p.outcome = some (.rejected err)) (d : String) (code : Code) :
    retained s o p = .ok (some ⟨s,d,.rejected code err.message⟩) ↔
      p.scope = some s ∧ o.digest = some d ∧ p.request_digest = d ∧ parseDatabaseError err.code = some code := by
  cases ps : p.scope <;> simp [retained,tag,ps]
  split <;> simp_all
  cases hd : o.digest with
  | none => simp
  | some digest =>
    simp
    split <;> simp_all <;> try grind

/-- `KasumiClient::resolve_mutation` selects the original key and bounds both
the RPC and verification with the effective deadline. Within that interval
only the typed response validator determines whether a logical receipt exists. -/
def lookup (query : String → Except ε ReceiptResponse) (scope : MutationReceiptScope)
    (o : Original) (beforeDeadline : Bool) (deadline : ε) (wrap : Error → ε) :
    Except ε (Option Receipt) :=
  if !beforeDeadline then .error deadline else
    match query o.key with | .error e => .error e | .ok p => (retained scope o p).mapError wrap

theorem lookup_original_key (query : String → Except ε ReceiptResponse) (s : MutationReceiptScope)
    (o : Original) (p : ReceiptResponse) (timed : ε) (wrap : Error → ε) (got : query o.key = .ok p) :
    lookup query s o true timed wrap = (retained s o p).mapError wrap := by simp [lookup,got]

def sdkFrame (r : Response) (maxBytes : Nat) (wire : Bytes)
    (parse : Kasumi.ResponseWire.Args r → Except Error α) : Except Error α :=
  match (unframe maxBytes wire).bind (Kasumi.ResponseWire.codec r).dec with
  | some p => parse p | none => .error .wire

theorem canonical_sdk_frame (r : Response) (p : Kasumi.ResponseWire.Args r) (limit : Nat)
    (parse : Kasumi.ResponseWire.Args r → Except Error α) (fits : ((Kasumi.ResponseWire.codec r).enc p).length ≤ limit)
    (bounded : ((Kasumi.ResponseWire.codec r).enc p).length < 2^32) :
    sdkFrame r limit (frame ((Kasumi.ResponseWire.codec r).enc p)) parse = parse p := by
  simp [sdkFrame,Kasumi.RequestWire.unframe_frame _ _ fits bounded]

theorem committed_frame_exact_targets (o : Original) (p : WriteReceipt) (limit : Nat) (w : Write)
    (fits : ((Kasumi.ResponseWire.codec .WriteReceipt).enc p).length ≤ limit)
    (bounded : ((Kasumi.ResponseWire.codec .WriteReceipt).enc p).length < 2^32)
    (sdk : sdkFrame .WriteReceipt limit (frame ((Kasumi.ResponseWire.codec .WriteReceipt).enc p))
      (verifyCommitted o.targets) = .ok w) :
    decodeWrite p = .ok w ∧ (w.versions.map Prod.fst).Perm (o.targets.map targetPath) := by
  rw [canonical_sdk_frame _ _ _ _ fits bounded] at sdk
  exact original_targets_exact _ _ _ sdk

theorem duplicate_targets_rejected_over_wire (p : WriteReceipt)
    (dup : ¬ (p.versions.map VersionEntry.target_path).Nodup)
    (limit : Nat) (fits : ((Kasumi.ResponseWire.codec .WriteReceipt).enc p).length ≤ limit)
    (bounded : ((Kasumi.ResponseWire.codec .WriteReceipt).enc p).length < 2^32) :
    ∀ w, sdkFrame .WriteReceipt limit (frame ((Kasumi.ResponseWire.codec .WriteReceipt).enc p)) decodeWrite ≠ .ok w := by
  intro w h
  rw [canonical_sdk_frame _ _ _ _ fits bounded] at h
  exact dup (valid_rows _ _ h).1

theorem wrong_namespace_rejected_over_wire (s wrong : MutationReceiptScope) (o : Original)
    (p : ReceiptResponse) (out : Kasumi.ResponseWire.Outcome) (present : p.outcome = some out)
    (presentScope : p.scope = some wrong) (different : wrong ≠ s) (limit : Nat)
    (fits : ((Kasumi.ResponseWire.codec .ReceiptResponse).enc p).length ≤ limit)
    (bounded : ((Kasumi.ResponseWire.codec .ReceiptResponse).enc p).length < 2^32) :
    sdkFrame .ReceiptResponse limit (frame ((Kasumi.ResponseWire.codec .ReceiptResponse).enc p)) (retained s o) =
      .error (.invalid otherScope) := by
  rw [canonical_sdk_frame _ _ _ _ fits bounded]
  simp [retained,present,presentScope,different]

end Kasumi.SdkReply
