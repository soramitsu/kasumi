import Kasumi.RequestWire

namespace Kasumi.ResponseWire
open Kasumi.RequestWire (Bytes varint readVar utf8 string)

inductive Tag where | one | two | three | four
  deriving DecidableEq, Repr

/-- Four little-endian IEEE-754 bytes, including signed zero and NaN payloads.
Rust prost writes the raw f32 bits in this order. -/
structure Float32Bits where
  b0 : UInt8
  b1 : UInt8
  b2 : UInt8
  b3 : UInt8
  deriving DecidableEq, Repr

inductive Value where
  | scalar (n : Nat) | blob (bytes : Bytes) | fixed (bits : Float32Bits)
  deriving DecidableEq, Repr

abbrev Atom := Tag × Value
inductive Kind where | scalar | blob | fixed
  deriving DecidableEq

def key (t : Tag) (k : Kind) : UInt8 := UInt8.ofNat
  ((match t with | .one => 8 | .two => 16 | .three => 24 | .four => 32) +
   (match k with | .scalar => 0 | .blob => 2 | .fixed => 5))

def parseKey : UInt8 → Option (Tag × Kind)
  | 8 => some (.one,.scalar) | 10 => some (.one,.blob) | 13 => some (.one,.fixed)
  | 16 => some (.two,.scalar) | 18 => some (.two,.blob) | 21 => some (.two,.fixed)
  | 24 => some (.three,.scalar) | 26 => some (.three,.blob) | 29 => some (.three,.fixed)
  | 32 => some (.four,.scalar) | 34 => some (.four,.blob) | 37 => some (.four,.fixed)
  | _ => none

@[simp] theorem key_exact (t : Tag) (k : Kind) : parseKey (key t k) = some (t,k) := by
  cases t <;> cases k <;> decide

def encodeAtom : Atom → Bytes
  | (t,.scalar n) => key t .scalar :: varint n
  | (t,.blob bs) => key t .blob :: (varint bs.length ++ bs)
  | (t,.fixed x) => [key t .fixed,x.b0,x.b1,x.b2,x.b3]

def payload (k : Kind) (bs : Bytes) : Option (Value × Bytes) :=
  match k with
  | .scalar => (readVar bs).map fun (n,tail) => (.scalar n,tail)
  | .blob => do
    let (n,rest) ← readVar bs
    guard (n ≤ rest.length)
    pure (.blob (rest.take n), rest.drop n)
  | .fixed => match bs with
    | a :: b :: c :: d :: tail => some (.fixed ⟨a,b,c,d⟩,tail)
    | _ => none

def parseOne : Bytes → Option (Atom × Bytes)
  | [] => none
  | k :: tail => do
    let (t,kind) ← parseKey k
    let (v,rest) ← payload kind tail
    pure ((t,v),rest)

theorem parse_atom (a : Atom) (suffix : Bytes) :
    parseOne (encodeAtom a ++ suffix) = some (a,suffix) := by
  rcases a with ⟨t,n | bs | ⟨x,y,z,w⟩⟩ <;>
    simp [parseOne, encodeAtom, payload, List.append_assoc, Kasumi.RequestWire.read_varint, guard]

def pack (atoms : List Atom) : Bytes := atoms.flatMap encodeAtom

def parse : Nat → Bytes → Option (List Atom)
  | _, [] => some []
  | 0, _ :: _ => none
  | fuel+1, x :: xs => do
    let (a,tail) ← parseOne (x :: xs)
    return a :: (← parse fuel tail)

private theorem parse_step (fuel : Nat) (a : Atom) (suffix : Bytes) :
    parse (fuel+1) (encodeAtom a ++ suffix) =
      (parse fuel suffix).map (a :: ·) := by
  have nonempty : encodeAtom a ++ suffix ≠ [] := by
    rcases a with ⟨t,n | bs | x⟩ <;> simp [encodeAtom]
  generalize he : encodeAtom a ++ suffix = bytes at *
  cases bytes with
  | nil => contradiction
  | cons x xs =>
    have h := parse_atom a suffix
    rw [he] at h
    simp [parse,h]
    cases parse fuel suffix <;> rfl

theorem parse_pack (atoms : List Atom) (fuel : Nat) (h : atoms.length ≤ fuel) :
    parse fuel (pack atoms) = some atoms := by
  induction atoms generalizing fuel with
  | nil => cases fuel <;> rfl
  | cons a atoms ih =>
    cases fuel with
    | zero => simp at h
    | succ fuel =>
      change parse (fuel+1) (encodeAtom a ++ pack atoms) = _
      rw [parse_step,ih fuel (by simpa using h)]
      rfl

private theorem count_bounded (atoms : List Atom) : atoms.length ≤ (pack atoms).length := by
  induction atoms with
  | nil => decide
  | cons a l ih =>
    have positive : 0 < (encodeAtom a).length := by rcases a with ⟨t,n | bs | x⟩ <;> simp [encodeAtom]
    change l.length + 1 ≤ (encodeAtom a ++ pack l).length
    rw [List.length_append]
    omega

def unpack (bytes : Bytes) := parse bytes.length bytes
@[simp] theorem unpack_pack (atoms : List Atom) : unpack (pack atoms) = some atoms :=
  parse_pack _ _ (count_bounded atoms)

def group (t : Tag) (vals : List Value) : List Atom := vals.map fun v => (t,v)
def pick (t : Tag) (atoms : List Atom) : List Value :=
  atoms.filterMap fun (u,v) => if t == u then some v else none

@[simp] theorem pick_append (t : Tag) (a b : List Atom) :
    pick t (a ++ b) = pick t a ++ pick t b := by simp [pick]
@[simp] theorem pick_group (t u : Tag) (v : List Value) :
    pick t (group u v) = if t = u then v else [] := by
  induction v with
  | nil => simp [pick,group]
  | cons a v ih => by_cases h : t = u <;> simp_all [pick,group]

/-- An encoder and partial decoder with a kernel-checked left inverse. -/
structure Codec (α : Type) (β : Type) where
  enc : α → β
  dec : β → Option α
  law : ∀ x, dec (enc x) = some x
attribute [simp] Codec.law

def message (c : Codec α (List Atom)) : Codec α Bytes where
  enc x := pack (c.enc x)
  dec bs := (unpack bs).bind c.dec
  law x := by simp

def bytes : Codec Bytes Value where
  enc := Value.blob
  dec | .blob b => some b | _ => none
  law _ := rfl

def unsigned : Codec UInt64 Value where
  enc x := .scalar x.toNat
  dec | .scalar n => if n < 2^64 then some (UInt64.ofNat n) else none | _ => none
  law x := by
    have h : x.toNat < 2^64 := x.toNat_lt
    simp [h]

def floatBits : Codec Float32Bits Value where
  enc := .fixed
  dec | .fixed b => some b | _ => none
  law _ := rfl

def text : Codec String Value where
  enc s := .blob (utf8 s)
  dec | .blob b => string b | _ => none
  law s := by
    cases s with | ofByteArray bs valid => simp [string,utf8,String.fromUTF8?,String.fromUTF8,valid]

def submessage (c : Codec α (List Atom)) : Codec α Value where
  enc x := .blob ((message c).enc x)
  dec | .blob b => (message c).dec b | _ => none
  law x := (message c).law x

def repeated (c : Codec α Value) : Codec (List α) (List Value) where
  enc xs := xs.map c.enc
  dec vs := vs.mapM c.dec
  law xs := by induction xs with | nil => rfl | cons x xs ih => simp [List.mapM_cons,ih]

def present (c : Codec α Value) : Codec (Option α) (List Value) where
  enc | none => [] | some x => [c.enc x]
  dec | [] => some none | [v] => (c.dec v).map some | _ => none
  law x := by cases x <;> simp

def implicitDefault [DecidableEq α] (d : α) (c : Codec α Value) : Codec α (List Value) where
  enc x := if x = d then [] else [c.enc x]
  dec | [] => some d | [v] => c.dec v | _ => none
  law x := by
    by_cases h : x = d <;> simp [h]

end Kasumi.ResponseWire
