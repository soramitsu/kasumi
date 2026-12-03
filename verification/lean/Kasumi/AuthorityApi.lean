import Kasumi.AuthorityApiSource

namespace Kasumi.AuthorityApi

theorem receipt_lookup (sign : R → Option S) (r : R) :
    signedLookup none sign = none ∧ signedLookup (some none) sign = some none ∧
    signedLookup (some (some r)) sign = (sign r).map some := by simp [signedLookup]

theorem receipt_replay_first (old fresh : AuthorityReceipt V) (admitted deadline expected epoch : UInt64) (fits : Bool) :
    ordered (some old) old.commandHash admitted deadline expected epoch fresh fits = some old := by simp [ordered,replay]

theorem ordered_fresh_bound (row : AuthorityReceipt V) (digest : String)
    (admitted deadline expected epoch : UInt64) (fits : Bool) :
    ordered none digest admitted deadline expected epoch row fits = some row ↔
      admitted ≤ deadline ∧ expected = epoch ∧ fits := by simp [ordered,replay,and_assoc]

theorem enrollment_eligibility (old : Option (Tenant V)) (stopped allowed : Bool) (id : Id) (nodes : V) (t : Tenant V) :
    enroll old stopped allowed id nodes = some t ↔
      old = none ∧ stopped = false ∧ allowed ∧ t = ⟨id,1,nodes,none,none⟩ := by
  cases old <;> cases stopped <;> cases allowed <;> simp [enroll] <;> grind

theorem fence_exact (old : Tenant V) (id : Id) (epoch : UInt64) (receipt : Id × String) (t : Tenant V) :
    fence old id epoch receipt = some t ↔
      old.inc = id ∧ old.epoch = epoch ∧ old.fence = none ∧ t = {old with fence := some receipt} := by
  unfold fence
  split <;> simp_all [and_assoc] <;> grind

theorem prepared_target_exact (s : Tenant V) (src : Id) (e : UInt64) (t : Target V)
    (ok stopped prepared used : Bool) :
    prepareTarget s src e t ok stopped prepared used = some (t,e+1) ↔
      ok ∧ s.inc = src ∧ s.epoch = e ∧ s.fence = none ∧ stopped = false ∧ prepared = false ∧ used = false := by
  simp [prepareTarget,and_assoc]

/-- Applies to both Activate and ActivateCommitted after their specific control
    and verifier checks. An accepted target becomes active at the next epoch. -/
theorem activate_exact (s : Tenant V) (f : Id) (hash : String) (drain : Option String) (t : Target V)
    (stopped used verifier control validTarget validPrep : Bool) (next : Tenant V) :
    activate s f hash drain t stopped used verifier control validTarget validPrep = some next ↔
      s.fence = some (f,hash) ∧ drain = some hash ∧ verifier ∧ control ∧ validTarget ∧
      stopped = false ∧ used = false ∧ validPrep ∧ s.epoch ≠ max64 ∧
      next = ⟨t.inc,s.epoch+1,t.nodes,some t.checkpoint,none⟩ := by
  unfold activate
  split <;> simp_all [and_assoc] <;> grind

theorem stop_cannot_replace_winning_activation (old : R) (prior : Option (R × Bool)) (s p : Bool) :
    stopTarget (some (old,true)) prior s p = .alreadyActivated old ∧
    stopTarget (some (old,false)) prior s p = .conflict := by simp [stopTarget]

theorem stop_keeps_first_tombstone (old : R) (s p : Bool) :
    stopTarget none (some (old,true)) s p = .prior old ∧
    stopTarget (R := R) none none s p = .record ↔ s ∧ p := by simp [stopTarget]

theorem activation_resolution_preserves_permanent_receipt (old replacement : R) (hash : R → String) :
    stopActivation (some old) hash (hash old) replacement = some old ∧
    stopActivation none hash (hash old) replacement = some replacement := by simp [stopActivation,replay]

theorem replace_admins_checked (epoch : UInt64) (admins : A) :
    replaceAdmins epoch admins = some (epoch+1,admins) ↔ epoch ≠ max64 := by simp [replaceAdmins]

theorem retained_lifecycle_replay (v : EpochView A) (retained candidate : LifecycleReceipt V)
    (a : LAction) (anchor : A) (m ok fits : Bool) (now expiry : UInt64)
    (same : retained.requestHash = candidate.requestHash) :
    lifecycleApply v (some retained) candidate a anchor m ok now expiry fits = some (v,retained) := by
  simp [lifecycleApply,replay,same]

theorem register_first_intent (v : EpochView A) (candidate : A) (now expires : UInt64)
    (absent : v.anchor = none) (active : v.stopped = false) (valid : now < expires)
    (r1 : v.openEpochs ≠ max64) (r2 : v.epochs ≠ max64) (m : Bool) :
    epochUpdate v .acceptIntent candidate m true now expires =
      some {v with anchor := some candidate, openEpochs := v.openEpochs+1, epochs := v.epochs+1} := by
  simp [epochUpdate,absent,active,UInt64.not_le.mpr valid,r1,r2]

theorem stopped_epoch_refuses_fresh_intent (v : EpochView A) (candidate : A) (now expires : UInt64)
    (closed : v.stopped = true) (m ok : Bool) :
    epochUpdate v .acceptIntent candidate m ok now expires = none := by simp [epochUpdate,closed]

theorem stop_consumes_open_epoch_reservation (v : EpochView A) (anchor candidate : A) (now expires : UInt64)
    (open_ : v.anchor = some anchor) (positive : v.openEpochs ≠ 0) (ok : Bool) :
    epochUpdate v .stopEpoch candidate true ok now expires = some {v with stopped := true,openEpochs := v.openEpochs-1} := by
  simp [epochUpdate,open_,positive]

theorem stopped_lifecycle_prevents_grant (p : Phase) (hash : Option String) (a b c d : Bool) :
    lifecyclePurpose p true hash a b c d = none := by simp [lifecyclePurpose]

theorem stop_local_requires_tombstone (hash : Option String) (same prepared src active : Bool) (h : String) :
    lifecyclePurpose .StopLocal false hash same prepared src active = some (.localStop h) ↔ same ∧ hash = some h := by
  cases same <;> cases hash <;> simp [lifecyclePurpose]

theorem activate_requires_independent_winner (hash : Option String) (a prep source active : Bool) :
    lifecyclePurpose .Activate false hash a prep source active = some .serving ↔
      hash = none ∧ prep ∧ active := by
  cases hash <;> cases prep <;> cases active <;> simp [lifecyclePurpose,mayUseActivated]

theorem grant_limits_both_credentials (now maximum controlExpiry nodeExpiry : UInt64)
    (expiry : now < min nodeExpiry controlExpiry) :
    grantLifetime now maximum controlExpiry (some nodeExpiry) =
      some (maximum,min maximum (min nodeExpiry controlExpiry - now)) := by simp [grantLifetime,expiry]

theorem no_lifecycle_grant_without_node_expiry (t m c : UInt64) : grantLifetime t m c none = none := rfl

theorem submitter_observation_advances_only_on_original_stop (h : Option String) (first : String) :
    issuerStop ⟨.submitting,h⟩ (some (some first)) = some (some ⟨.committed,some first⟩) ∧
    issuerStop ⟨.submitting,h⟩ none = some (some ⟨.submitting,h⟩) ∧
    issuerStop ⟨.submitting,h⟩ (some none) = some none := by simp [issuerStop]

theorem verify_control_stop_exact (s : V) (rev term nowRev nowTerm drain : UInt64)
    (ref receipt a b : Bool) :
    verifyControlStop ref receipt a b s rev term nowRev nowTerm drain =
      some ⟨s,rev,term,nowRev,nowTerm,drain⟩ ↔ ref ∧ receipt ∧ a ∧ b := by
  simp [verifyControlStop,and_assoc]

theorem target_tombstone_refers_to_original [DecidableEq O] (hash : String) (outcome : O) (original : R) :
    permanentTarget hash hash outcome (some (original,outcome)) true = some original := by simp [permanentTarget]

theorem target_stop_drain_fence [DecidableEq R] (old fresh : R) (term finalTerm : UInt64) (i j : Id) (a b : Bool) :
    targetProof old fresh term finalTerm i j a b = some old ↔
    old = fresh ∧ term = finalTerm ∧ i = j ∧ a ∧ b := by simp [targetProof,and_assoc]

theorem maintenance_can_cancel_prepared_only (m : MaintenancePhase) :
    maintenanceStop true m = some .Stopped ↔ m = .Prepared ∨ m = .Stopped := by cases m <;> decide

theorem signing_retirement_keeps_prior_key (head : SigningHead V) (id stageId : Id) (rev : UInt64)
    (cert roster : V) (staged : head.staged = some (stageId,cert,roster)) :
    activateSigner head id stageId rev true =
      some ⟨cert,none,some (stageId,id,rev,head.active,roster),rev⟩ := by simp [activateSigner,guard,staged]

theorem administer_signer_deadline [DecidableEq V] (cmd : V) (deadline expires : UInt64) (directive : Bool) :
    administerSigner cmd none directive deadline (some expires) = .dispatch ↔ directive ∧ deadline ≤ expires := by
  simp [administerSigner]

theorem previously_administered_signer_is_replayed [DecidableEq V] (cmd old : V)
    (deadline : UInt64) (expiry : Option UInt64) (directive : Bool) :
    administerSigner cmd (some (cmd,old)) directive deadline expiry = .status old := by simp [administerSigner]

theorem coverage_contacts_only_unacknowledged_resume (a : Coverage) (present : Bool) :
    contactVerifier a present ↔ a = .resume ∧ present = false := by simp [contactVerifier]

theorem signer_credential_lifetime (now maximum expires : UInt64) (live : now < expires) :
    controlSignerLifetime now maximum (some expires) = some (min (expires-now) maximum) := by
  simp [controlSignerLifetime,live]

theorem command_failure_is_recordable (authority : Id) (manifest : String) (partition : UInt16)
    (cmd : V) (digest principal : String) (term rev time : UInt64) (reason : E) (reject : E → V) :
    makeReceipt authority manifest partition cmd digest principal term rev time (.rejected reason) reject =
      some ⟨authority,manifest,partition,cmd,digest,principal,term,rev,time,reject reason⟩ ∧
    makeReceipt authority manifest partition cmd digest principal term rev time .physicalFailure reject = none := by
  simp [makeReceipt]

theorem ordered_receipt_can_be_read_after_lost_ack (receipts : String → Id → Option (AuthorityReceipt V))
    (tenant : String) (id : Id) (fresh row : AuthorityReceipt V) (time expiry expected epoch : UInt64)
    (fits : Bool) (sign : AuthorityReceipt V → Option Signed) (encode : Option Signed → Option Bytes)
    (signed : Signed) (bytes : Bytes)
    (commit : ordered (receipts tenant id) fresh.commandHash time expiry expected epoch fresh fits = some row)
    (signedOK : sign row = some signed) (encoded : encode (some signed) = some bytes) :
    (ordered (receipts tenant id) fresh.commandHash time expiry expected epoch fresh fits).any
      (fun r => r.commandHash == fresh.commandHash) ∧
    readReceipt (publishAt receipts tenant id row) tenant id sign encode = some bytes ∧
    (∀ who key, who ≠ tenant ∨ key ≠ id →
      publishAt receipts tenant id row who key = receipts who key) := by
  have same : row.commandHash = fresh.commandHash := by
    cases h : receipts tenant id with
    | none =>
      simp [ordered,replay,h] at commit
      grind
    | some old =>
      simp [ordered,replay,h] at commit
      grind
  simp [commit,same,readReceipt,publishAt,signedLookup,signedOK,encoded] <;> grind

theorem accepted_execution_status (mutation : Bool) :
    lateFailure .Execute mutation true = .grpcUnknown ∧ lateFailure .Execute mutation false = .kasumiUnknown ∧
    lateFailure .ExecuteLifecycle mutation true = .grpcUnknown ∧ lateFailure .ExecuteLifecycle mutation false = .kasumiUnknown ∧
    lateFailure .Maintenance true true = .ordinary ∧ lateFailure .Maintenance true false = .kasumiUnknown := by
  simp [lateFailure]

theorem read_failures_keep_source_code (m : Method) (mutation encoding : Bool)
    (readOnly : m ∈ [.ObserveControlSigner,.ReadLifecycleReceipt,.VerifyControlStop,.AcquireLifecycle,
                     .ReadIssuerStop,.VerifyTargetStop,.Receipt]) : lateFailure m mutation encoding = .ordinary := by
  cases m <;> simp_all [lateFailure]

/-- A missing intent ID selects the epoch-stop key. The formatter supplies
the Rust canonical hyphenated UUID representation. -/
def lifecycleKey (uuid : Id → String) (control : Id) (epoch : UInt64) (intent : Option Id) : Option String :=
  if control = 0 then none else match intent with
  | none => some ("lc/e/" ++ uuid control ++ "/" ++ toString epoch)
  | some i => if i = 0 then none else some ("lc/i/" ++ uuid control ++ "/" ++ toString epoch ++ "/" ++ uuid i)

inductive LifecycleRow (R : Type) where | lifecycle (v : R) | other

/-- The callback reads the exact key. An outer none indicates a storage error,
and some none indicates a successful lookup that found no record. -/
def lifecycleRead (uuid : Id → String) (control : Id) (epoch : UInt64) (intent : Option Id)
    (read : String → Option (Option (LifecycleRow R))) (sign : R → Option S)
    (allowed released : Bool) : Option (Option S) := do
  guard allowed
  let k ← lifecycleKey uuid control epoch intent
  let found ← read k
  let value ← match found with
    | some (.lifecycle v) => (sign v).map some
    | some .other => none
    | none => some none
  if released then some value else none

theorem lifecycle_receipt_for_key (uuid : Id → String) (control : Id) (epoch : UInt64) (intent : Option Id)
    (read : String → Option (Option (LifecycleRow R))) (sign : R → Option S) (key : String) (stored : R) (value : S)
    (valid : lifecycleKey uuid control epoch intent = some key) (found : read key = some (some (.lifecycle stored)))
    (signature : sign stored = some value) (allowed released : Bool) :
    lifecycleRead uuid control epoch intent read sign allowed released = some (some value) ↔ allowed ∧ released := by
  cases allowed <;> cases released <;> simp [lifecycleRead,valid,found,signature,guard,failure,Alternative.failure]

theorem lifecycle_missing_vs_wrong_type (uuid : Id → String) (control : Id) (epoch : UInt64) (intent : Option Id)
    (sign : R → Option S) (key : String) (valid : lifecycleKey uuid control epoch intent = some key) :
    lifecycleRead uuid control epoch intent (fun _ => some none) sign true true = some none ∧
    lifecycleRead uuid control epoch intent (fun _ => some (some .other)) sign true true = none := by
  simp [lifecycleRead, valid, guard]

end Kasumi.AuthorityApi
