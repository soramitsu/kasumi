import Kasumi.ResponseWire
import Kasumi.QuerySdkSource

/-! Successful row-query traversal of Prost's canonical response fields. The
borrowed bytes and score bits are preserved until the SDK constructs each DTO.
Fields in a different order are outside this canonical projection. -/
namespace Kasumi.QuerySdk
open RequestWire (Bytes utf8 string)
open ResponseWire

structure Row (A : Type) where
  id : String
  version : UInt64
  body : A
  score : Option Float32Bits
  deriving DecidableEq

structure Page (A : Type) where
  revision : UInt64
  rows : List (Row A)
  cursor : Option String
  deriving DecidableEq

def Row.onBody (f : A → B) (r : Row A) : Row B := ⟨r.id,r.version,f r.body,r.score⟩

def wireRow (r : Row Bytes) : QueryRow :=
  ⟨some ⟨r.id,r.version,r.body⟩,r.score⟩

def reply (p : Page Bytes) : QueryResponse :=
  ⟨p.revision,p.rows.map wireRow,[],p.cursor⟩

def finite (b : Float32Bits) : Bool :=
  !(b.b3.toNat % 128 = 127 && b.b2.toNat ≥ 128)

def required (r : Row Bytes) (limit : Nat) : Prop :=
  r.id ≠ "" ∧ (utf8 r.id).length ≤ limit ∧ r.version ≠ 0 ∧ r.body ≠ [] ∧ r.score.all finite
instance (r : Row Bytes) (n : Nat) : Decidable (required r n) := inferInstanceAs (Decidable (_ ∧ _ ∧ _ ∧ _ ∧ _))

def document (score : Option Float32Bits) (limit : Nat) (bs : Bytes) : Option (Row Bytes) := do
  let [(.one,.blob name),(.two,.scalar rev),(.three,.blob data)] ← unpack bs | none
  guard (name.length ≤ limit)
  let id ← string name
  guard (!id.isEmpty && rev != 0 && rev < 2^64)
  return ⟨id,UInt64.ofNat rev,data,score⟩

def borrowed (limit : Nat) (bs : Bytes) : Option (Row Bytes) := do
  match ← unpack bs with
  | [(.one,.blob doc)] => document none limit doc
  | [(.one,.blob doc),(.two,.fixed score)] =>
    if finite score then document (some score) limit doc else none
  | _ => none

private theorem utf8_valid (s : String) : string (utf8 s) = some s := by
  cases s with | ofByteArray bs valid => simp [utf8,string,String.fromUTF8?,String.fromUTF8,valid]

def rowBytes (r : Row Bytes) : Bytes := (message codecQueryRow).enc (wireRow r)

private theorem doc_view (r : Row Bytes) (limit : Nat) (h : required r limit) :
    document r.score limit ((message codecDocument).enc ⟨r.id,r.version,r.body⟩) = some r := by
  obtain ⟨name,len,rev,body,_⟩ := h
  have nonzero : r.version.toNat ≠ 0 := fun eq => rev (UInt64.toNat_inj.mp (by simpa using eq))
  simp [document, message,codecDocument,group,implicitDefault,ResponseWire.text,unsigned,bytes,
        name,len,rev,body,nonzero,r.version.toNat_lt,utf8_valid,guard]

theorem borrow_exact (r : Row Bytes) (limit : Nat) (h : required r limit) :
    borrowed limit (rowBytes r) = some r := by
  have doc := doc_view r limit h
  cases choice : r.score with
  | none =>
    simpa [rowBytes,wireRow,borrowed,codecQueryRow,message,present,submessage,group,choice] using
      (show document none limit ((message codecDocument).enc ⟨r.id,r.version,r.body⟩) = some r by simpa [choice] using doc)
  | some s =>
    have fin : finite s = true := by simpa [choice] using h.2.2.2.2
    simpa [rowBytes,wireRow,borrowed,codecQueryRow,message,present,submessage,group,floatBits,choice,fin] using
      (show document (some s) limit ((message codecDocument).enc ⟨r.id,r.version,r.body⟩) = some r by simpa [choice] using doc)

/-- The SDK rejects every NaN and both infinities before constructing a
document. The independent protobuf codec preserves their bit patterns. -/
theorem rejects_nonfinite (r : Row Bytes) (limit : Nat) (s : Float32Bits)
    (score : r.score = some s) (invalid : finite s = false) :
    borrowed limit (rowBytes r) = none := by
  simp [rowBytes,wireRow,borrowed,codecQueryRow,message,present,submessage,group,floatBits,score,invalid]

theorem finite_examples :
    finite ⟨0,0,0,128⟩ = true ∧ finite ⟨1,0,0,0⟩ = true ∧
    finite ⟨0,0,128,127⟩ = false ∧ finite ⟨0,0,128,255⟩ = false ∧
    finite ⟨69,35,193,127⟩ = false := by decide

structure Parts where
  revision : UInt64
  rows : List Bytes
  cursor : Option String

/-- Partition the canonical envelope into its borrowed row messages. An aggregate
in an ordinary query is rejected. Revision defaults to zero on omission. -/
def parts (bs : Bytes) : Option Parts := do
  let fields ← unpack bs
  guard ((pick .three fields).isEmpty)
  let rev ← (implicitDefault 0 unsigned).dec (pick .one fields)
  let rows ← (pick .two fields).mapM bytes.dec
  let cursor ← (present ResponseWire.text).dec (pick .four fields)
  return ⟨rev,rows,cursor⟩

private theorem blobs (xs : List Bytes) : (xs.map Value.blob).mapM bytes.dec = some xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.map_cons, List.mapM_cons, ih]
    rfl

theorem parts_exact (p : Page Bytes) :
    parts ((codec .QueryResponse).enc (reply p)) = some ⟨p.revision,p.rows.map rowBytes,p.cursor⟩ := by
  have rows : ((p.rows.map wireRow).map (submessage codecQueryRow).enc).mapM bytes.dec =
        some (p.rows.map rowBytes) := by
    simpa [List.map_map,Function.comp_def,rowBytes,submessage] using blobs (p.rows.map rowBytes)
  simp [List.mapM_map, Function.comp_def] at rows
  simp [parts,codec,message,reply,codecQueryResponse,repeated]
  simpa [Function.comp_def] using congrArg
    (fun v => v.bind fun xs => some (Parts.mk p.revision xs p.cursor)) rows

theorem borrowed_list (xs : List (Row Bytes)) (limit : Nat) (valid : ∀ r ∈ xs, required r limit) :
    (xs.map rowBytes).mapM (borrowed limit) = some xs := by
  induction xs with
  | nil => rfl
  | cons r xs ih =>
    simp [List.mapM_cons,borrow_exact r limit (valid _ (by simp)),ih (fun y hy => valid y (by simp [hy]))]

end Kasumi.QuerySdk
