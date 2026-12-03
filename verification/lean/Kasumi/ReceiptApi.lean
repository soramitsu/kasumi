import Kasumi.ReceiptApiSource
import Kasumi.GetExtracted
import Std

/-! Retained receipt point reads. The outer Option is successful completion of
all fallible work. The inner Option is the logical absence or presence observed
by the caller. Physical reads, hashes, serialization, validation of the original
applied position, current credential state and durable audit writes are inputs. -/
namespace Kasumi.ReceiptApi
open Kasumi.Client.Rust (DatabaseCode)

structure Scope where
  tenant : String
  incarnation : String
  principal : String
  deriving Repr, DecidableEq

inductive Outcome where
  | committed (revision : UInt64) (versions : List (String × UInt64))
  | rejected (code : DatabaseCode) (message : String)
  deriving Repr, DecidableEq

structure Receipt where
  scope : Scope
  requestDigest : String
  outcome : Outcome
  deriving Repr, DecidableEq

structure Row where
  key : String
  idempotencyKey : String
  ordinal : Nat
  appliedRevision : UInt64
  previousHash : String
  canonicalBytes : Bool
  appliedAndReceiptValid : Bool -- original position, canonical collections/versions, frame size
  collections : List String
  receipt : Receipt

structure Head where
  count : Nat
  lastApplied : UInt64
  root : String
  origin : String

structure View where
  head : Head
  /-- Successful read and decode (inner none = missing physical row). -/
  fetch : String → Option (Option Row)
  /-- Decoded canonical ordinal index with validated digests or an error. -/
  index : Nat → Option (String × String)
  hashRow : Row → String
  genesisHash : String → String → String

def isDigest (s : String) : Bool :=
  s.utf8ByteSize == 64 && s.toList.all fun c => ('0' ≤ c && c ≤ '9') || ('a' ≤ c && c ≤ 'f')

def committedTo (v : View) (key : String) (row : Row) : Bool :=
  row.canonicalBytes && row.key == key && row.ordinal > 0 &&
  (row.ordinal != v.head.count || row.appliedRevision == v.head.lastApplied) &&
  v.index row.ordinal == some (key, v.hashRow row) &&
  (if row.ordinal == 1 then row.previousHash == v.genesisHash row.receipt.scope.tenant v.head.origin
   else (v.index (row.ordinal - 1)).any fun p => p.2 == row.previousHash) &&
  (v.index v.head.count).any (fun p => p.2 == v.head.root)

def point (v : View) (key : String) : Option (Option Row) := do
  guard (isDigest key)
  let physical ← v.fetch ("id/" ++ key)
  let some r := physical | return none
  if r.ordinal > v.head.count then return none
  guard (committedTo v key r)
  pure (some r)

theorem beyond_selected_head (v : View) (key : String) (r : Row) (hk : isDigest key)
    (f : v.fetch ("id/" ++ key) = some (some r)) (ahead : v.head.count < r.ordinal) :
    point v key = some none := by simp [point, hk, f, ahead, guard]

theorem exact_selected_row (v : View) (key : String) (r : Row) :
    point v key = some (some r) ↔ isDigest key ∧ v.fetch ("id/" ++ key) = some (some r) ∧
      r.ordinal ≤ v.head.count ∧ committedTo v key r := by
  cases h : isDigest key <;> simp [point, h, guard, failure, Alternative.failure]
  cases f : v.fetch ("id/" ++ key) with
  | none => simp
  | some physical =>
    cases physical with
    | none => simp
    | some row =>
      by_cases n : v.head.count < row.ordinal <;> cases d : committedTo v key row <;>
        simp [n, d] <;> grind

structure Request where
  tenant : String
  principal : String
  key : String

structure Runtime where
  view : View
  hashPair : String → String → String
  tenant : String
  entryOK : Bool -- verified/routed, Write discovery, barrier, admitted read and captured fence
  strictAll : Bool
  strictCollection : String → Bool
  /-- Same order as retained collections, independent of audit batch boundaries. -/
  audit : List (Option String) → Bool
  writeRelease : Option String → Bool -- includes credential, tenant, policy and snapshot epoch
  finalOK : Bool -- access and clock/deadline checks, encoding and response fence

def selected (rt : Runtime) (req : Request) : Option (Option Receipt) := do
  guard (rt.entryOK && Kasumi.Get.validName req.key && Kasumi.Get.validName req.principal &&
    req.tenant == rt.tenant)
  let key := rt.hashPair req.principal req.key
  let found ← point rt.view key
  match found with
  | none =>
    guard (rt.audit (if rt.strictAll then [none] else []) && rt.writeRelease none && rt.finalOK)
    pure none
  | some r =>
    guard (r.appliedAndReceiptValid && r.receipt.scope.tenant == rt.tenant &&
      rt.hashPair r.receipt.scope.principal r.idempotencyKey == key)
    let strict := r.collections.filter fun n => rt.strictAll || rt.strictCollection n
    guard (rt.audit (strict.map some) && r.collections.all (fun n => rt.writeRelease (some n)) && rt.finalOK)
    pure (some r.receipt)

inductive NativeOutcome where
  | committed (contract : String) (revision : UInt64) (versions : List (String × UInt64))
  | rejected (code message : String)
  deriving Repr, DecidableEq

structure NativeReply where
  scope : Option Scope
  requestDigest : String
  outcome : Option NativeOutcome
  deriving Repr, DecidableEq

def native : Option Receipt → NativeReply
  | none => ⟨none, "", none⟩
  | some r => ⟨some r.scope, r.requestDigest, some (match r.outcome with
      | .committed rev vs => .committed contract rev vs
      | .rejected code msg => .rejected (errorSpelling code) msg)⟩

/-- MCP success contains one structured value, null or the complete logical
serde receipt object. A recorded mutation rejection is data in the response. -/
inductive Structured where | null | receipt (r : Receipt) deriving Repr, DecidableEq

def responses (rt : Runtime) (req : Request) : Option (NativeReply × Structured) :=
  (selected rt req).map fun data => (native data, data.elim .null .receipt)

private theorem guard_ok (p : Prop) [Decidable p] (k : Unit → Option α) (a : α) :
    (guard p : Option Unit).bind k = some a ↔ p ∧ k () = some a := by
  by_cases h : p <;> simp [guard, h, failure, Alternative.failure]

theorem retained_iff (rt : Runtime) (q : Request) (r : Receipt) :
    selected rt q = some (some r) ↔
    rt.entryOK ∧ Kasumi.Get.validName q.key ∧ Kasumi.Get.validName q.principal ∧ q.tenant = rt.tenant ∧
    ∃ row, point rt.view (rt.hashPair q.principal q.key) = some (some row) ∧
      row.appliedAndReceiptValid ∧ row.receipt.scope.tenant = rt.tenant ∧
      rt.hashPair row.receipt.scope.principal row.idempotencyKey = rt.hashPair q.principal q.key ∧
      rt.audit ((row.collections.filter fun n => rt.strictAll || rt.strictCollection n).map some) ∧
      (∀ n ∈ row.collections, rt.writeRelease (some n) = true) ∧ rt.finalOK ∧ row.receipt = r := by
  cases p : point rt.view (rt.hashPair q.principal q.key) with
  | none => simp [selected, p]
  | some found => cases found <;> simp [selected, p, guard_ok, and_assoc]

/-- No global injectivity of SHA-256 is assumed. Owner equality needs only
absence of a collision for this particular live request and stored identity. -/
theorem retained_owner (rt : Runtime) (q : Request) (r : Receipt)
    (h : selected rt q = some (some r))
    (safe : ∀ p k, rt.hashPair p k = rt.hashPair q.principal q.key → p = q.principal ∧ k = q.key) :
    r.scope.tenant = q.tenant ∧ r.scope.principal = q.principal := by
  obtain ⟨_,_,_,ht,row,_,_,htr,hash,_,_,_,rfl⟩ := (retained_iff rt q r).mp h
  exact ⟨htr.trans ht.symm, (safe _ _ hash).1⟩

theorem missing_result (rt : Runtime) (q : Request) :
    responses rt q = some (⟨none, "", none⟩, .null) ↔
    rt.entryOK ∧ Kasumi.Get.validName q.key ∧ Kasumi.Get.validName q.principal ∧ q.tenant = rt.tenant ∧
    point rt.view (rt.hashPair q.principal q.key) = some none ∧
    rt.audit (if rt.strictAll then [none] else []) ∧ rt.writeRelease none ∧ rt.finalOK := by
  unfold responses
  rw [Option.map_eq_some_iff]
  simp only [Option.elim] -- eliminate the success representation below
  constructor
  · rintro ⟨o, h, eq⟩
    cases o with
    | some row => cases eq
    | none =>
      cases p : point rt.view (rt.hashPair q.principal q.key) with
      | none => simp [selected, p] at h
      | some found =>
        cases found <;> simp_all [selected, guard_ok, and_assoc]
  · rintro ⟨entry,key,principal,tenant,miss,audit,releaseOK,finalOK⟩
    exact ⟨none, by simp [selected, entry, key, principal, tenant, miss, audit, releaseOK, finalOK, guard], rfl⟩

theorem retained_result (rt : Runtime) (q : Request) (r : Receipt)
    (h : selected rt q = some (some r)) :
    responses rt q = some (native (some r), .receipt r) := by simp [responses, h]

end Kasumi.ReceiptApi
