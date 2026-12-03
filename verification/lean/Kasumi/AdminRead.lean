import Kasumi.AdminReadSource
import Kasumi.GetExtracted

/-! Administrative readback after protobuf and serde decoding. Generations are
immutable samples of the routed database. Map iteration inputs are the sorted,
unique keys of the respective Rust BTreeMap/BTreeSet. Scopes and grants project
the Admin bit. Clock, credential binding, database access, barrier, admission,
serialization and audit I/O are explicitly supplied effects. -/
namespace Kasumi.AdminRead

structure Grant where
  principal : String
  admin : Bool
  collection : Option String

structure Context where
  tenant : String
  principal : String
  admin : Bool

structure Authority where
  tenant : String
  epoch : UInt64
  grants : List Grant
  retired : Bool
  liveAndBound : Bool

def base (c : Context) (a : Authority) : Bool :=
  a.liveAndBound && c.tenant == a.tenant && c.admin

def permits (c : Context) (a : Authority) (name : Option String) : Bool :=
  base c a && a.grants.any (fun g => g.principal == c.principal && g.admin &&
    (g.collection.isNone || g.collection == name))

def discover (c : Context) (a : Authority) : Bool :=
  base c a && !a.retired && a.grants.any (fun g => g.principal == c.principal && g.admin)

theorem database_admin (c : Context) (a : Authority) : permits c a none = true ↔
    a.liveAndBound = true ∧ c.tenant = a.tenant ∧ c.admin = true ∧
    ∃ g ∈ a.grants, g.principal = c.principal ∧ g.admin = true ∧ g.collection = none := by
  simp [permits, base, and_assoc]

abbrev validName := Kasumi.Get.validName

/-- Rust's parsed non-nil UUID must equal its lowercase hyphenated display. -/
def canonicalIncarnation (s : String) : Bool :=
  let groups := s.splitOn "-"
  let digits := groups.flatMap String.toList
  groups.map String.length == [8,4,4,4,12] && digits.any (· != '0') &&
    digits.all (fun ch => ('0' ≤ ch && ch ≤ '9') || ('a' ≤ ch && ch ≤ 'f'))

structure Generation (P L D : Type) where
  tenant : String
  incarnation : String
  revision : UInt64
  policyEpoch : UInt64
  schemaEpoch : UInt64
  policy : P
  limits : L
  /-- BTreeMap iteration projected in its original order. -/
  definitions : List (String × SchemaCollection D)

def policySnapshot (g : Generation P L D) : PolicyLimitsSnapshot P L :=
  ⟨g.tenant, g.incarnation, g.revision, g.policyEpoch, g.schemaEpoch, g.policy, g.limits⟩

inductive Selection where
  | all
  /-- The decoded BTreeSet iteration, including requested names absent in the generation. -/
  | named (names : List String)

def targets (g : Generation P L D) : Selection → List String
  | .all => g.definitions.map Prod.fst
  | .named names => names

def schemaSnapshot (g : Generation P L D) (s : Selection) : SchemaSnapshot D :=
  ⟨g.incarnation, g.revision, g.policyEpoch, g.schemaEpoch,
   (targets g s).map fun n => (n, g.definitions.lookup n)⟩

theorem schema_members (g : Generation P L D) (s : Selection) (k : String) (v : Option (SchemaCollection D)) :
    (k,v) ∈ (schemaSnapshot g s).collections ↔ k ∈ targets g s ∧ v = g.definitions.lookup k := by
  simp [schemaSnapshot, eq_comm] <;> grind

structure Audit where
  action : String
  revision : UInt64
  targets : List (Option String)

def schemaReleaseNames (names : List String) : List (Option String) :=
  match names with
  | [] => [none]
  | _ :: _ => names.map some

inductive Phase where | before | afterBarrier | authorizeRelease | afterAudit

structure World (P L D : Type) where
  generation : Generation P L D
  /-- The actual state seen at each authorization check may change. -/
  auth : Phase → Option String → Authority
  entryOK : Bool -- verified context, JSON decode, route/fence capture, database access
  reserveAndBarrier : Bool -- reserve, barrier and acquire generation
  policyBytes : PolicyLimitsSnapshot P L → Nat
  schemaBytes : SchemaSnapshot D → Nat
  definitionBytes : D → Nat
  auditAndAccess : Audit → Bool -- approved audit submission and subsequent access check
  finalFence : Bool -- final audited response fence at the native adapter

def sameEpoch (g : Generation P L D) (a : Authority) : Bool := a.epoch == g.policyEpoch

def policyRead (w : World P L D) (c : Context) (tenant inc : String)
    (encode : PolicyLimitsSnapshot P L → Option (List UInt8)) : Option (List UInt8) := do
  guard (w.entryOK && validName tenant && tenant == c.tenant && canonicalIncarnation inc)
  guard (permits c (w.auth .before none) none && w.reserveAndBarrier)
  let g := w.generation
  guard (g.tenant == tenant && g.incarnation == inc)
  let atRelease := w.auth .authorizeRelease none
  guard (permits c atRelease none && sameEpoch g atRelease)
  let s := policySnapshot g
  guard (w.policyBytes s ≤ 4 * 1024 * 1024)
  guard (w.auditAndAccess ⟨"policy_limits_read", s.revision, [none]⟩)
  let last := w.auth .afterAudit none
  guard (discover c last && sameEpoch g last)
  let bytes ← encode s
  guard (bytes.length ≤ 16 * 1024 * 1024 && w.finalFence)
  pure bytes

private theorem guard_some (p : Prop) [Decidable p] (k : Unit → Option α) (a : α) :
    (guard p : Option Unit).bind k = some a ↔ p ∧ k () = some a := by
  by_cases h : p <;> simp [guard, h, failure, Alternative.failure]

theorem policy_read_exact (w : World P L D) (c : Context) (tenant inc : String)
    (encode : PolicyLimitsSnapshot P L → Option (List UInt8)) (out : List UInt8) :
    policyRead w c tenant inc encode = some out ↔
    w.entryOK ∧ validName tenant ∧ tenant = c.tenant ∧ canonicalIncarnation inc ∧
    permits c (w.auth .before none) none ∧ w.reserveAndBarrier ∧
    w.generation.tenant = tenant ∧ w.generation.incarnation = inc ∧
    permits c (w.auth .authorizeRelease none) none ∧
    (w.auth .authorizeRelease none).epoch = w.generation.policyEpoch ∧
    w.policyBytes (policySnapshot w.generation) ≤ 4 * 1024 * 1024 ∧
    w.auditAndAccess ⟨"policy_limits_read", w.generation.revision, [none]⟩ ∧
    discover c (w.auth .afterAudit none) ∧ (w.auth .afterAudit none).epoch = w.generation.policyEpoch ∧
    encode (policySnapshot w.generation) = some out ∧ out.length ≤ 16 * 1024 * 1024 ∧ w.finalFence := by
  cases h : encode (policySnapshot w.generation) with
  | none => simp [policyRead, h, and_assoc]
  | some bs =>
    simp [policyRead, guard_some, h, sameEpoch, and_assoc] <;> grind [policySnapshot]

def namedAdmission (c : Context) (w : World P L D) : Selection → Bool
  | .all => true
  | .named ns => !ns.isEmpty && ns.length ≤ 128 &&
    ns.all (fun n => validName n && permits c (w.auth .before (some n)) (some n))

def schemaRead (w : World P L D) (c : Context) (s : Selection)
    (encode : SchemaSnapshot D → Option (List UInt8)) : Option (List UInt8) := do
  guard (w.entryOK && discover c (w.auth .before none) && namedAdmission c w s && w.reserveAndBarrier)
  let g := w.generation
  let names := targets g s
  guard (names.length ≤ 128)
  guard (names.all fun n => permits c (w.auth .afterBarrier (some n)) (some n))
  guard (names.all fun n =>
    let a := w.auth .authorizeRelease (some n)
    permits c a (some n) && sameEpoch g a)
  let budget := 8 * 1024 * 1024
  let fromDefinition := fun (n : String) => ((g.definitions.lookup n).map (fun d => w.definitionBytes d.definition)).getD 0
  guard ((names.map fromDefinition).sum ≤ budget)
  let snapshot := schemaSnapshot g s
  guard (w.schemaBytes snapshot ≤ budget)
  let released := schemaReleaseNames names
  guard (w.auditAndAccess ⟨"schema_read", g.revision, released⟩)
  guard (released.all fun n =>
    let a := w.auth .afterAudit n
    sameEpoch g a && (if n.isNone then discover c a else permits c a n))
  let bytes ← encode snapshot
  guard (bytes.length ≤ 16 * 1024 * 1024 && w.finalFence)
  pure bytes

theorem schema_readback (w : World P L D) (c : Context) (s : Selection)
    (enc : SchemaSnapshot D → Option (List UInt8)) (bytes : List UInt8)
    (h : schemaRead w c s enc = some bytes) :
    enc (schemaSnapshot w.generation s) = some bytes ∧
    (∀ n ∈ targets w.generation s, permits c (w.auth .afterBarrier (some n)) (some n) = true) ∧
    w.auditAndAccess ⟨"schema_read", w.generation.revision, schemaReleaseNames (targets w.generation s)⟩ ∧
    (∀ n ∈ schemaReleaseNames (targets w.generation s),
      (w.auth .afterAudit n).epoch = w.generation.policyEpoch) ∧ w.finalFence := by
  cases e : enc (schemaSnapshot w.generation s) with
  | none => simp [schemaRead, e] at h
  | some bs =>
    simp [schemaRead, guard_some, e, sameEpoch] at h
    grind

end Kasumi.AdminRead
