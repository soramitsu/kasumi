import Kasumi.ControlSignerApiSource
import Kasumi.AuthorityApi

namespace Kasumi.ControlSignerApi

theorem only_stage_and_activate (a : Action V) (g : Id) (ga : Option Id) :
    directive a g ga ↔ g ≠ 0#128 ∧
      ((∃ c, a = .stage c ∧ ga = none) ∨
       (∃ local_ hash global_, a = .activate local_ hash ∧ local_ ≠ 0#128 ∧ ga = some global_ ∧ global_ ≠ 0#128)) := by
  cases a <;> cases ga <;> simp [directive,and_assoc]

theorem global_stage_can_follow_activated_winner [DecidableEq V] (active cert : Cert V) (stage : Id) (ga : Option Id)
    (pending : Option (Id × Cert V)) (retiring : Option (Id × Id)) :
    globalBinding (.stage cert) stage ga active pending retiring ↔
      pending = some (stage,cert) ∨ ((∃ activation, retiring = some (stage,activation)) ∧ active = cert) := by
  cases retiring with
  | none => simp [globalBinding]
  | some pair => rcases pair with ⟨s,a⟩; simp [globalBinding]

theorem exact_global_activation [DecidableEq V] (active : Cert V) (local_ stage : Id) (hash : String)
    (ga : Option Id) (pending : Option (Id × Cert V)) (retiring : Option (Id × Id)) :
    globalBinding (.activate local_ hash) stage ga active pending retiring ↔
      (∃ activation, retiring = some (stage,activation) ∧ ga = some activation) ∧ active.hash = hash := by
  cases retiring with
  | none => simp [globalBinding]
  | some pair => rcases pair with ⟨s,a⟩; simp [globalBinding]; grind

theorem current_permission_for_fresh_effect [DecidableEq V] (cmd : Command V) (permit : Bool) (expires : U) :
    receiverAdmission cmd none permit (some expires) = .dispatch ↔ permit ∧ cmd.deadline ≤ expires := by
  exact AuthorityApi.administer_signer_deadline (.inl cmd : Sum (Command V) (Receipt V)) cmd.deadline expires permit

theorem installed_route_exact [DecidableEq V] (all : List (Installed V)) (digest : String) (node : V) (r : Installed V) :
    route all digest node = some r ↔
      all.filter (fun e => e.domainDigest == digest) = [r] ∧ r.physicalReceiver = node := by
  cases h : all.filter (fun e => e.domainDigest == digest) with
  | nil => simp [route,h]
  | cons a xs => cases xs <;> simp [route,h] <;> grind

theorem original_issuer_admin_and_epoch [DecidableEq V] (cmd : Command V) (original : String) (admins : List String)
    (expected current expires : U) :
    receiverAdmission cmd none (mayApply expected current original admins) (some expires) = .dispatch ↔
      expected = current ∧ original ∈ admins ∧ cmd.deadline ≤ expires := by
  rw [current_permission_for_fresh_effect]
  simp [mayApply,and_assoc]

theorem historical_receipt_replayed [DecidableEq V] (r : Receipt V) (permit : Bool) (expires : Option U) :
    receiverAdmission r.command (some r) permit expires = .status (.inr r) := by
  simp [receiverAdmission,AuthorityApi.administerSigner]

theorem conflicting_operations_refused [DecidableEq V] (cmd : Command V) (r : Receipt V)
    (permit : Bool) (expires : Option U) (neq : r.command ≠ cmd) :
    receiverAdmission cmd (some r) permit expires = .conflict := by simp [receiverAdmission,AuthorityApi.administerSigner,neq]

theorem stage_exact (s : Local V) (id : Id) (rev deadline : U) (c : Cert V) (cert keyUse : Bool) :
    localTransition s ⟨id,rev,deadline,.stage c⟩ cert keyUse =
      some {s with staged := some (id,c),revision := s.revision+1} ↔
      rev = s.revision ∧ s.revision ≠ umax ∧ s.staged = none ∧ s.retiring = none ∧
      cert ∧ keyUse ∧ s.active.generation ≠ umax ∧ s.active.generation+1 = c.generation := by
  simp [localTransition,and_assoc]

theorem activation_consumes_original_stage (s : Local V) (id staged : Id) (old : Cert V) (rev deadline : U)
    (pending : s.staged = some (staged,old)) (room : s.revision ≠ umax)
    (cert key : Bool) (expected : rev = s.revision) :
    localTransition s ⟨id,rev,deadline,.activate staged old.hash⟩ cert key =
      some {s with revision := s.revision+1, active := old, staged := none,
                   retiring := some (id,s.active.generation,s.active.hash)} := by
  simp [localTransition,pending,room,expected]

theorem unsupported_remote_actions (s : Local V) (id target : Id) (rev deadline : U) (cert key : Bool) :
    localTransition s ⟨id,rev,deadline,.stopStage target⟩ cert key = none ∧
    localTransition s ⟨id,rev,deadline,.completeRetirement target⟩ cert key = none := by
  simp [localTransition]

theorem changed_owner_blocks_persist [DecidableEq V] (old current next : Local V)
    (closed committed : Bool) (cmd : Command V) (hash actor : String) (changed : current ≠ old) :
    persist old current next closed committed cmd hash actor = .compareFailed := by simp [persist,changed]

theorem uncertain_publication_closes_owner [DecidableEq V] (old next : Local V) (cmd : Command V) (hash actor : String) :
    persist old old next false false cmd hash actor = .closedUncertain ∧
    persist old old next false true cmd hash actor = .committed next
      ⟨cmd,hash,actor,next.revision,next.active.generation,next.active.hash,next.retiring.isSome⟩ := by
  simp [persist,makeReceipt]

theorem release_requires_all_observations (dispatched : Bool) (row : R) (encode : R → Option Bytes)
    (a b : Check) (audit quorum : Bool) (out : Bytes) :
    finish dispatched (some row) encode a audit quorum b = .output out ↔
      encode row = some out ∧ a.control ∧ a.scope ∧ a.physical ∧ audit ∧ quorum ∧ b.control ∧ b.scope ∧ b.physical := by
  cases h : encode row <;> simp [finish,h,released,and_assoc] <;> grind

theorem errors_after_dispatch (encode : R → Option Bytes) (a b : Check) (audit quorum : Bool) :
    finish true none encode a audit quorum b = .unknownOutcome ∧
      finish false none encode a audit quorum b = .conflict := by simp [finish]

theorem physical_observation_cannot_cross_revision (ok closed : Bool) (current observed : U) :
    physicalCheck ok closed observed current ↔ ok ∧ closed = false ∧ current = observed := by
  simp [physicalCheck,and_assoc]

theorem release_of_original_data (id : Id) (hash : String) (local_ : Local V) (r : Receipt V) (issuer : Obs)
    (encode : Reply V Obs → Option Bytes) (bytes : Bytes)
    (good : encode ⟨id,hash,local_,r,issuer⟩ = some bytes) (already : Bool) :
    let check := Check.mk true true true
    finish already (some (response id hash local_ r issuer)) encode check true true check = .output bytes := by
  simp [response,finish,released,good]

end Kasumi.ControlSignerApi
