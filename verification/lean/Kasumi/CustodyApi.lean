import Kasumi.CustodyApiSource

namespace Kasumi.CustodyApi

theorem route_only_installed_source (registry : String → String → Option T) (tenant source : String)
    (live valid : Bool) (owner : T) :
    route registry tenant source live valid = some owner ↔
      live ∧ valid ∧ tenant.startsWith "__kasumi_" = false ∧ registry tenant source = some owner := by
  unfold route
  split <;> simp_all [and_assoc] <;> grind

theorem current_custody_authorization (v : View L) (tenant actor : String) (resource names scope : Bool) :
    admin v tenant actor resource names scope ↔
      resource ∧ names ∧ scope ∧ tenant = v.tenant ∧ actor ∈ v.administrators := by
  simp [admin,and_assoc]

theorem read_custody_status (v : View L) (q : Ref) (live : Bool) :
    readCustody v q live = some (q,v.revision,v.epoch,v.administrators,v.limits) ↔ v.origin = q ∧ live := by
  unfold readCustody
  split <;> simp_all

theorem exact_receipt_observation (v : View L) (q : Req L) (r : Receipt) (live checked : Bool) :
    receiptRead v q (some r) live checked = some (some r) ↔ live ∧ q.reference = v.origin ∧ checked ∧
      r.id = q.id ∧ r.digest = q.digest ∧ r.revision ≤ v.revision ∧ r.epoch ≤ v.epoch := by
  simp [receiptRead,and_assoc]

theorem repeated_custody_uses_original_actor (v : View L) (q : Req L) (r : Receipt)
    (who reqId : String) (now rev : U) (fits : Applied L → Bool)
    (origin : q.reference = v.origin) (ordered : v.revision < rev) (same : r.digest = q.digest)
    (budget : fits ⟨{v with revision := rev},r,event q who reqId now rev v.epoch true r⟩ = true) :
    applyCustody v q (some r) who reqId now rev true fits =
      some ⟨{v with revision := rev},r,⟨who,reqId,q.id,q.digest,rev,now,v.epoch,true,r.outcome == .ok⟩⟩ := by
  simp [applyCustody,origin,ordered,same,guard,budget,event] at *

theorem new_custody_effect (v : View L) (q : Req L) (who reqId : String) (now rev : U)
    (fits : Applied L → Bool) (origin : q.reference = v.origin) (ordered : v.revision < rev)
    (onTime : now ≤ q.deadline) (matchesEpoch : q.epoch = v.epoch) (room : v.epoch ≠ umax) :
    let newView := changed {v with revision := rev} q.action
    let r := Receipt.mk q.id q.digest who rev now v.epoch newView.epoch .ok
    let output := Applied.mk newView r (event q who reqId now rev newView.epoch false r)
    applyCustody v q none who reqId now rev true fits = (if fits output then some output else none) := by
  simp [applyCustody,origin,ordered,guard,UInt64.not_lt.mpr onTime,matchesEpoch,room]

theorem custody_policy_update (v : View L) (a : List String) (l : L) :
    changed v (.replaceAdmins a) = {v with administrators := a,epoch := v.epoch+1} ∧
    changed v (.setLimits l) = {v with limits := l,epoch := v.epoch+1} := by simp [changed]

theorem custody_stale_epoch_is_permanently_recordable (v : View L) (q : Req L) (who reqId : String) (now rev : U)
    (fits : Applied L → Bool) (origin : q.reference = v.origin) (ordered : v.revision < rev)
    (onTime : now ≤ q.deadline) (stale : q.epoch ≠ v.epoch) :
    let r := Receipt.mk q.id q.digest who rev now v.epoch v.epoch .stale
    let output := Applied.mk {v with revision := rev} r (event q who reqId now rev v.epoch false r)
    applyCustody v q none who reqId now rev true fits = (if fits output then some output else none) := by
  simp [applyCustody,origin,ordered,guard,UInt64.not_lt.mpr onTime,stale]

theorem retirement_checkpoint_and_fence (s : Source C) (q : Ref) (target actor : String)
    (rev now deadline cpRev prev : U) (cp : C) (obs : Option (U × String)) (closure : String)
    (pending valid : Bool) (out : Retirement C) :
    decideRetirement s q target actor rev now deadline cpRev prev cp obs closure pending valid = some out ↔
      valid ∧ now ≤ deadline ∧ pending = false ∧ cpRev ≤ prev ∧ obs = some (prev,closure) ∧
        s.epoch ≠ umax ∧ out = ⟨s.tenant,actor,q,target,rev,s.epoch+1,now,cp,closure⟩ := by
  unfold decideRetirement
  split <;> simp_all [and_assoc] <;> grind

theorem retirement_seals_source (s : Source C) (q : Ref) (r : Retirement C) (actor : String) (rev : U) :
    let row := Stored.mk actor q.digest rev (.retired r)
    let next := publish s q row
    next.retired ∧ next.suspended ∧ next.epoch = r.epoch ∧ next.records q.source q.id = some row ∧
      (∀ src id, src ≠ q.source ∨ id ≠ q.id → next.records src id = s.records src id) := by
  simp [publish,addRecord] <;> grind

theorem abort_wins_if_first (s : Source C) (q : Ref) (actor : String) (rev : U)
    (identity : s.incarnation = q.source) (absent : s.records q.source q.id = none)
    (open_ : s.retired = false) :
    let stopped := Stored.mk actor q.digest rev (.permanentError "retirement permanently stopped")
    abort s q actor rev true true = some (addRecord s q stopped,stopped) ∧
      (addRecord s q stopped).epoch = s.epoch ∧ (addRecord s q stopped).retired = false := by
  simp [abort,resolve,lookup,identity,absent,open_,publish,addRecord]

theorem retained_retirement_wins_over_late_abort (s : Source C) (q : Ref) (old : Stored C) (actor : String)
    (rev : U) (capacity : Bool) (identity : s.incarnation = q.source) (found : s.records q.source q.id = some old)
    (same : old.digest = q.digest) : abort s q actor rev true capacity = some (s,old) := by
  simp [abort,resolve,lookup,identity,found,same]

theorem previous_abort_excludes_late_retirement (s : Source C) (q : Ref) (actor later : String) (stopRev laterRev : U)
    (r : Retirement C) (newCapacity : Bool) (identity : s.incarnation = q.source) :
    let old := Stored.mk actor q.digest stopRev (.permanentError "retirement permanently stopped")
    let stopped := addRecord s q old
    resolve stopped q later laterRev true newCapacity (.retired r) = some (stopped,old) := by
  simp [resolve,lookup,addRecord,identity]

theorem status_requires_exact_digest (s : Source C) (q : Ref) (r : Stored C)
    (identity : s.incarnation = q.source) (found : s.records q.source q.id = some r) :
    (r.digest = q.digest → servingStatus s q true =
      some (some ⟨s.tenant,r.actor,q,r.revision,r.outcome⟩)) ∧
    (r.digest ≠ q.digest → servingStatus s q true = none) := by
  simp [servingStatus,lookup,identity,found] <;> grind

theorem verify_reads_accepted_receipt (origin : Ref) (receipt : Retirement C) (released : Bool) :
    verified (retiredStatus origin receipt origin released) = some receipt ↔ released := by
  cases released <;> simp [retiredStatus,verified]

theorem rejected_retirement_cannot_verify (t a : String) (q : Ref) (rev : U) (err : String) :
    verified (C := C) (some ⟨t,a,q,rev,.permanentError err⟩) = none := rfl

theorem custody_release_requires_current_epoch (old fresh : U) (live resource admitted : Bool) :
    custodyFence old fresh live resource admitted ↔ live ∧ resource ∧ admitted ∧ old = fresh := by
  simp [custodyFence,and_assoc]

theorem postacceptance_methods (m : Method) :
    acceptedMethod m ↔ m = .ExecuteCustody ∨ m = .RetireSource ∨ m = .AbortRetirement := by
  cases m <;> decide

theorem new_custody_starts_at_own_epoch (q : Ref) (r : Retirement C) (admins : List String) (limits : L) :
    readCustody (initialView q r admins limits) q true = some (q,r.revision,1,admins,limits) := by
  simp [initialView,readCustody]

theorem replay_appends_audit_without_overwriting_receipt (n : U) (row : Applied L) (replayed : row.event.replay = true) :
    batch n (some row) = [.cursor,.head row.view,.audit (n-1) row.event] := by simp [batch,replayed]

theorem first_custody_write_publishes_head_audit_and_receipt (n : U) (row : Applied L)
    (fresh : row.event.replay = false) :
    batch n (some row) = [.cursor,.head row.view,.audit (n-1) row.event,.receipt row.receipt] ∧
      batch (L := L) n none = [.cursor] := by simp [batch,fresh]

theorem self_removal_prevents_ack (v : View L) (newAdmins : List String) (actor : String)
    (live resource names scope : Bool) (epoch : U) (audit : Bool) (removed : actor ∉ newAdmins) :
    postCommit (changed v (.replaceAdmins newAdmins)) v.tenant actor live resource names scope epoch audit = false := by
  simp [postCommit,changed,admin,removed]

theorem accepted_invocation_loses_ack_but_receipt_is_recoverable (v : View L) (q : Req L)
    (admins : List String) (actor reqId : String) (now rev : U)
    (newAdmins : q.action = .replaceAdmins admins) (removed : actor ∉ admins)
    (identity : q.reference = v.origin) (ordered : v.revision < rev) (onTime : now ≤ q.deadline)
    (current : q.epoch = v.epoch) (room : v.epoch ≠ umax) :
    let after := changed {v with revision := rev} q.action
    let r := Receipt.mk q.id q.digest actor rev now v.epoch after.epoch .ok
    let output := Applied.mk after r (event q actor reqId now rev after.epoch false r)
    applyCustody v q none actor reqId now rev true (fun _ => true) = some output ∧
      postCommit after v.tenant actor true true true true after.epoch true = false ∧
      receiptRead after q (some r) true true = some (some r) := by
  dsimp only
  rw [new_custody_effect v q actor reqId now rev _ identity ordered onTime current room]
  simp [newAdmins,changed,postCommit,admin,removed,receiptRead,identity]

end Kasumi.CustodyApi
