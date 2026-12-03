import Kasumi.CredentialsApiSource
import Kasumi.GetExtracted
import Kasumi.ReceiptApi
import Std

/-! One local credential family under the ledger writer lock. An issuance
contains the original signing-key generation. The ledger has atomic WriteBatch
semantics and the selected row decoder, signing and encoding can fail. Proofs
about a successful write assume the batch succeeded. The final response guard
runs after the batch, so a withheld token does not undo its issuance. -/
namespace Kasumi.CredentialsApi

abbrev Id := BitVec 128
inductive Resource where
  | database (id : Id) | control (id : Id) | custody (id : Id) | authority (id : Id) (partition : UInt16)
  deriving Repr, DecidableEq

def validResource : Resource → Bool
  | .database id | .control id | .custody id => id != 0
  | .authority id p => id != 0 && p < 1024

structure Spec where
  family : Id
  principal : String
  tenant : String
  resource : Resource
  scopes : List String -- iteration of the typed, distinct scope set
  lifetimeSeconds : UInt64
  mcp : Bool
  certificate : Option String
  deriving Repr, DecidableEq

def validSpec (s : Spec) : Bool :=
  Kasumi.Get.validName s.principal && Kasumi.Get.validName s.tenant && validResource s.resource &&
  s.family != 0 && !s.scopes.isEmpty && 1 ≤ s.lifetimeSeconds && s.lifetimeSeconds ≤ 3600 &&
  s.certificate.all (fun b => !s.mcp && Kasumi.ReceiptApi.isDigest b)

structure Family where
  spec : Spec
  created : UInt64
  revoked : Option UInt64
  deriving Repr, DecidableEq

structure Issuance where
  id : Id
  issued : UInt64 -- epoch seconds
  expires : UInt64
  signer : UInt64
  deriving Repr, DecidableEq

structure Ledger where
  family : Option Family
  issued : Id → Option Issuance
  latest : Option (Id × UInt64)
  events : List Method -- chronological operations in this family's audit
  renewalCharges : Nat

inductive Reply where | token (spec : Spec) (issuance : Issuance) | status (f : Family)
  deriving Repr, DecidableEq

structure Proof where
  family : Id
  issuance : Id
  expiresMs : UInt64

inductive Command where
  | create (s : Spec)
  | renew (family newId : Id)
  | recover (family newId : Id) (proof : Proof)
  | revoke (family : Id)
  | status (family : Id)

def Command.kind : Command → Method
  | .create _ => .create | .renew .. => .renew | .recover .. => .recover
  | .revoke _ => .revoke | .status _ => .status

structure Caller where
  control : Bool
  controlAdmin : Bool
  own : Option Id
  requireBinding : Bool
  recoveryVerified : Bool
  grants : List String
  /-- Each name in grants denotes a current grant to the verified principal. -/
  databaseTargetServing : Spec → Bool
  routed : Bool

def canCall (c : Caller) (s : Ledger) (cmd : Command) : Bool :=
  c.routed && (!c.control || c.controlAdmin) &&
  match cmd with
  | .create spec => c.control && (spec.mcp || spec.certificate.isSome || !c.requireBinding) &&
      (match spec.resource with | .database _ => c.databaseTargetServing spec | _ => true)
  | .renew id _ => c.own == some id || (c.control && s.family.any (fun f => f.spec.family == id && f.spec.mcp))
  | .revoke _ => c.control
  | .status id => c.control || c.own == some id
  | .recover id _ p => c.recoveryVerified && p.family == id &&
      s.family.any (fun f => f.spec.scopes.all (fun a => c.grants.contains a))

def openWindow (exp now : UInt64) : Bool :=
  exp.toNat ≤ now.toNat && now.toNat < min (2^64 - 1) (exp.toNat + 24 * 3600 * 1000)

theorem recovery_window_exact (exp now : UInt64) :
    openWindow exp now ↔ exp.toNat ≤ now.toNat ∧ now.toNat < 2^64 - 1 ∧
      now.toNat < exp.toNat + 86400000 := by simp [openWindow, Nat.lt_min]

structure Effects where
  now : UInt64
  signer : UInt64
  budgetAvailable : Nat
  /-- Successful canonical storage, signing and necessary worker completion on this branch. -/
  workerOK : Bool
  finalOK : Bool -- encoded response fence and (for recovery) success audit

def writeIssue (l : Ledger) (op : Method) (f : Family) (id : Id) (e : Effects) : Option (Ledger × Reply) := do
  let issued := e.now / 1000
  let expiry := issued.toNat + f.spec.lifetimeSeconds.toNat
  guard (expiry * 1000 < 2^64)
  let row : Issuance := ⟨id, issued, UInt64.ofNat expiry, e.signer⟩
  let next := { l with family := some f, issued := fun k => if k = id then some row else l.issued k,
                       latest := some (id, row.expires), events := l.events ++ [op],
                       renewalCharges := l.renewalCharges + (if op = .renew then 1 else 0) }
  pure (next, .token f.spec row)

def issue (l : Ledger) (f : Family) (id : Id) (p : Option Proof) (e : Effects) : Option (Ledger × Reply) := do
  guard (id != 0 && id != f.spec.family && f.revoked.isNone)
  guard (p.all fun recovered => openWindow recovered.expiresMs e.now)
  if let some row := l.issued id then return (l, .token f.spec row)
  if let some proof := p then
    guard (l.latest.any fun (latestId, exp) => latestId == proof.issuance && exp.toNat * 1000 == proof.expiresMs.toNat)
    writeIssue l .recover f id e
  else
    guard (e.budgetAvailable > 0)
    writeIssue l .renew f id e

def lookup (l : Ledger) (id : Id) : Option Family :=
  l.family.filter fun f => f.spec.family == id

def execute (l : Ledger) (c : Caller) (cmd : Command) (e : Effects) : Option (Ledger × Reply) := do
  guard (canCall c l cmd && e.workerOK)
  match cmd with
  | .create s =>
    guard (validSpec s)
    -- l denotes precisely s.family's namespace, also for the empty case.
    if let some f := l.family then
      guard (f.spec == s && f.revoked.isNone)
      let row ← l.issued s.family
      pure (l, .token s row)
    else writeIssue l .create ⟨s, e.now, none⟩ s.family e
  | .renew id n => do let f ← lookup l id; issue l f n none e
  | .recover id n p => do let f ← lookup l id; issue l f n (some p) e
  | .status id => do let f ← lookup l id; pure (l, .status f)
  | .revoke id => do
    let f ← lookup l id
    if f.revoked.isSome then return (l, .status f)
    let closed := { f with revoked := some e.now }
    pure ({ l with family := some closed, events := l.events ++ [.revoke] }, .status closed)

def deliver (l : Ledger) (c : Caller) (cmd : Command) (e : Effects) : Option (Ledger × Option Reply) := do
  let (next, reply) ← execute l c cmd e
  pure (next, if e.finalOK then some reply else none)

theorem post_write_effect (l s : Ledger) (c : Caller) (cmd : Command) (e : Effects) (v : Reply)
    (h : execute l c cmd e = some (s,v)) :
    deliver l c cmd e = some (s, if e.finalOK then some v else none) := by simp [deliver, h]

theorem blocked_after_revoke (l : Ledger) (f : Family) (n : Id) (p : Option Proof)
    (e : Effects) (t : UInt64) (closed : f.revoked = some t) :
    issue l f n p e = none := by simp [issue, closed, guard, failure, Alternative.failure]

theorem exact_replay (l : Ledger) (f : Family) (n : Id) (p : Option Proof) (e : Effects)
    (live : f.revoked = none) (nz : n ≠ 0) (freshId : n ≠ f.spec.family)
    (window : p.all (fun v => openWindow v.expiresMs e.now) = true)
    (row : Issuance) (found : l.issued n = some row) :
    issue l f n p e = some (l, .token f.spec row) := by
  have positive : n ≠ 0#128 := nz
  simp [issue, positive, freshId, live, window, found, guard]

theorem recover_requires_latest (l : Ledger) (f : Family) (n : Id) (p : Proof) (e : Effects)
    (miss : l.issued n = none) (s : Ledger) (r : Reply) (ok : issue l f n (some p) e = some (s,r)) :
    openWindow p.expiresMs e.now ∧ ∃ exp, l.latest = some (p.issuance, exp) ∧ exp.toNat * 1000 = p.expiresMs.toNat := by
  cases w : openWindow p.expiresMs e.now <;> cases old : l.latest with
  | none => simp [issue, miss, w, old, guard, failure, Alternative.failure] at ok
  | some pair =>
    obtain ⟨id, exp⟩ := pair
    by_cases h : id = p.issuance <;> by_cases hr : exp.toNat * 1000 = p.expiresMs.toNat <;>
      simp_all [issue, guard, failure, Alternative.failure]

theorem status_observes (l : Ledger) (c : Caller) (id : Id) (e : Effects) (f : Family)
    (admit : canCall c l (.status id)) (worker : e.workerOK) (selected : lookup l id = some f) :
    execute l c (.status id) e = some (l, .status f) := by simp [execute, admit, worker, selected, guard]

theorem revoke_idempotent (l : Ledger) (c : Caller) (id : Id) (e : Effects) (f : Family) (t : UInt64)
    (admit : canCall c l (.revoke id)) (worker : e.workerOK) (selected : lookup l id = some f)
    (revoked : f.revoked = some t) :
    execute l c (.revoke id) e = some (l, .status f) := by simp [execute, admit, worker, selected, revoked, guard]

theorem fresh_issuance (l : Ledger) (op : Method) (f : Family) (id : Id) (e : Effects)
    (next : Ledger) (r : Reply) (h : writeIssue l op f id e = some (next, r)) :
    ∃ row, r = .token f.spec row ∧ next.family = some f ∧ next.issued id = some row ∧
      next.latest = some (id, row.expires) ∧ row.issued = e.now / 1000 ∧ row.signer = e.signer ∧
      next.events = l.events ++ [op] ∧ (∀ k, k ≠ id → next.issued k = l.issued k) := by
  by_cases cap : (e.now.toNat / 1000 + f.spec.lifetimeSeconds.toNat) * 1000 < 2^64
  · simp [writeIssue, UInt64.toNat_div, cap, guard] at h
    obtain ⟨rfl,rfl⟩ := h
    exact ⟨_, rfl, rfl, by simp, rfl, rfl, rfl, rfl, by intro k hk; simp [hk]⟩
  · simp [writeIssue, UInt64.toNat_div, cap, guard, failure, Alternative.failure] at h

end Kasumi.CredentialsApi
