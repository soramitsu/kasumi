import Kasumi.AdminRead
import Kasumi.AdminReadSdkSource

/-! Typed Admin JSON after token admission. Objects are in the order of the
SDK's BTreeMap traversal. Duplicate keys remain representable to express
rejection. Serde metadata values and the definition's literal JSON subtree
are leaves. The SDK's request-specific decisions below inspect their contents. -/
namespace Kasumi.AdminReadSdk
open AdminRead

structure Policy (G : Type) where
  grants : List G
  strictReadAudit : Bool

structure Definition (M : Type) where
  name : String
  writeMode : M
  retentionClass : M
  schema : M
  indexes : M
  strictReadAudit : Bool

inductive Cell (G L M : Type) where
  | text (s : String)
  | number (n : UInt64)
  | flag (b : Bool)
  | policy (p : Policy G)
  | limits (l : L)
  | value (v : M)
  | null
  | object (fields : List (String × Cell G L M))

namespace Cell
def string? : Cell G L M → Option String | .text x => some x | _ => none
def number? : Cell G L M → Option UInt64 | .number x => some x | _ => none
def bool? : Cell G L M → Option Bool | .flag x => some x | _ => none
def policy? : Cell G L M → Option (Policy G) | .policy x => some x | _ => none
def limits? : Cell G L M → Option L | .limits x => some x | _ => none
def value? : Cell G L M → Option M | .value x => some x | _ => none

def object? : Cell G L M → Option (List (String × Cell G L M))
  | .object fs => if (fs.map Prod.fst).Nodup then some fs else none
  | _ => none

/-- After duplicate detection, consuming each required name once and checking
that no fields remain is equivalent to this field inventory. -/
def fixed (labels : List String) (v : Cell G L M) := do
  let fs ← v.object?
  guard (labels.Perm (fs.map Prod.fst))
  pure fs

def field (fs : List (String × Cell G L M)) (label : String) (read : Cell G L M → Option A) :=
  (fs.lookup label).bind read
end Cell

def policyObj (s : PolicyLimitsSnapshot (Policy G) L) : Cell G L M :=
  .object [("tenant",.text s.tenant),("incarnation",.text s.incarnation),
    ("revision",.number s.revision),("policy_epoch",.number s.policy_epoch),
    ("schema_epoch",.number s.schema_epoch),("policy",.policy s.policy),("limits",.limits s.limits)]

def policy (tenant inc : String) (maxRows : Nat) (raw : Cell G L M) :
    Option (PolicyLimitsSnapshot (Policy G) L) := do
  let fs ← raw.fixed Source.policyFields
  let t ← Cell.field fs "tenant" Cell.string?
  let u ← Cell.field fs "incarnation" Cell.string?
  let r ← Cell.field fs "revision" Cell.number?
  let p ← Cell.field fs "policy_epoch" Cell.number?
  let s ← Cell.field fs "schema_epoch" Cell.number?
  let grants ← Cell.field fs "policy" Cell.policy?
  let limits ← Cell.field fs "limits" Cell.limits?
  guard (t = tenant ∧ u = inc ∧ canonicalIncarnation u ∧ grants.grants.length ≤ maxRows)
  return ⟨t,u,r,p,s,grants,limits⟩

def definitionObj (d : Definition M) : Cell G L M :=
  .object [("name",.text d.name),("write_mode",.value d.writeMode),
    ("retention_class",.value d.retentionClass),("schema",.value d.schema),
    ("indexes",.value d.indexes),("strict_read_audit",.flag d.strictReadAudit)]

def definition (raw : Cell G L M) : Option (Definition M) := do
  let fs ← raw.fixed Source.definitionFields
  return ⟨← Cell.field fs "name" Cell.string?, ← Cell.field fs "write_mode" Cell.value?,
    ← Cell.field fs "retention_class" Cell.value?, ← Cell.field fs "schema" Cell.value?,
    ← Cell.field fs "indexes" Cell.value?, ← Cell.field fs "strict_read_audit" Cell.bool?⟩

def rowObj : Option (SchemaCollection (Definition M)) → Cell G L M
  | none => .null
  | some v => .object [("definition",definitionObj v.definition),("data_epoch",.number v.data_epoch),
      ("archived_document_count",.number v.archived_document_count)]

def schemaObj (s : SchemaSnapshot (Definition M)) : Cell G L M :=
  .object [("incarnation",.text s.incarnation),("revision",.number s.revision),
    ("policy_epoch",.number s.policy_epoch),("schema_epoch",.number s.schema_epoch),
    ("collections",.object (s.collections.map fun (k,v) => (k,rowObj v)))]

def selected : Selection → String → Bool
  | .all, _ => true
  | .named names, k => names.contains k

def permitsAbsent : Selection → Bool | .all => false | .named _ => true
def correctCount : Selection → Nat → Bool | .all, _ => true | .named names, n => n == names.length

def row (sel : Selection) (rev epoch : UInt64) (k : String) (raw : Cell G L M) :
    Option (Option (SchemaCollection (Definition M))) := do
  guard (selected sel k)
  match raw with
  | .null => guard (permitsAbsent sel); return none
  | _ =>
    let fs ← raw.fixed Source.rowFields
    let e ← Cell.field fs "data_epoch" Cell.number?
    let a ← Cell.field fs "archived_document_count" Cell.number?
    guard (epoch ≠ 0 ∧ e ≤ rev)
    let d ← Cell.field fs "definition" definition
    guard (d.name = k)
    return some ⟨d,e,a⟩

def rowList (sel : Selection) (rev epoch : UInt64) :
    List (String × Cell G L M) → Option (List (String × Option (SchemaCollection (Definition M))))
  | [] => some []
  | (k,raw)::xs => do
    let value ← row sel rev epoch k raw
    let rest ← rowList sel rev epoch xs
    return (k,value)::rest

def schema (sel : Selection) (maxRows : Nat) (raw : Cell G L M) :
    Option (SchemaSnapshot (Definition M)) := do
  let fs ← raw.fixed Source.schemaFields
  let inc ← Cell.field fs "incarnation" Cell.string?
  let rev ← Cell.field fs "revision" Cell.number?
  let p ← Cell.field fs "policy_epoch" Cell.number?
  let e ← Cell.field fs "schema_epoch" Cell.number?
  let rows ← Cell.field fs "collections" Cell.object?
  guard (canonicalIncarnation inc ∧ rows.length ≤ maxRows ∧ rows.length ≤ 128 ∧
    correctCount sel rows.length ∧ e ≤ p)
  return ⟨inc,rev,p,e,← rowList sel rev e rows⟩

end Kasumi.AdminReadSdk
