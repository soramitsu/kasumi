import Kasumi.RequestWire

/-! Noncanonical Kasumi requests encoded as any finite stream of the declared
singular fields and unknown length-delimited fields numbered 3 through 2^29−1.
Keys, lengths and unsigned scalar values use minimal varints. The correspondence
with Prost concerns admitted, uncompressed frames, valid UTF-8 in known strings,
and in-range lengths. Fixed-width, group, overlong and malformed inputs are
outside the theorem.

The matching implementation is locked in Cargo.lock at prost and prost-derive
0.14.4. crates/kasumi-client/build.rs invokes tonic_prost_build on kasumi.proto.
prost/src/message.rs::Message::decode starts at Default and Message::merge
calls merge_field in wire order. The derive macro in prost-derive/src/lib.rs
forwards unknown tags to encoding::skip_field. Its field/scalar.rs delegates
singular values to prost/src/encoding.rs, where bool uses value != 0 and the
string and bytes mergers replace prior contents. compare_wire.py runs both
decoders on identical byte sequences for every generated request type. -/
namespace Kasumi.RequestMerge
open RequestWire (Bytes Shape Args varint readVar utf8 string)

inductive Field where
  | number (tag value : Nat)
  | sized (tag : Nat) (payload : Bytes)

def Field.encode : Field → Bytes
  | .number t n => varint (8*t) ++ varint n
  | .sized t bs => varint (8*t+2) ++ varint bs.length ++ bs

def readField (bs : Bytes) : Option (Field × Bytes) := do
  let (k,rest) ← readVar bs
  guard (8 ≤ k ∧ k < 2^32)
  let (n,tail) ← readVar rest
  match k%8 with
  | 0 => return (.number (k/8) n,tail)
  | 2 =>
    guard (n ≤ tail.length)
    return (.sized (k/8) (tail.take n),tail.drop n)
  | _ => none

private theorem read_number (t v : Nat) (tail : Bytes) (lo : 0 < t) (hi : t < 2^29) :
    readField ((Field.number t v).encode ++ tail) = some (.number t v,tail) := by
  have lower : 8 ≤ 8*t := by omega
  have upper : 8*t < 2^32 := by omega
  simp [readField,Field.encode,List.append_assoc,RequestWire.read_varint,guard,lower,upper]
private theorem read_sized (t : Nat) (bs tail : Bytes) (lo : 0 < t) (hi : t < 2^29) :
    readField ((Field.sized t bs).encode ++ tail) = some (.sized t bs,tail) := by
  have lower : 8 ≤ 8*t+2 := by omega
  have upper : 8*t+2 < 2^32 := by omega
  have quotient : (8*t+2)/8 = t := by omega
  have remainder : (8*t+2)%8 = 2 := by omega
  simp [readField,Field.encode,List.append_assoc,RequestWire.read_varint,guard,lower,upper,quotient,remainder]

abbrev UnknownTag := Fin (2^29-3)

inductive Event : Shape → Type
  | unknown {s} (offset : UnknownTag) (payload : Bytes) : Event s
  | flag (value : UInt64) : Event .flag
  | text (value : String) : Event .text
  | first (value : String) : Event .twoTexts
  | second (value : String) : Event .twoTexts
  | blob (value : Bytes) : Event .bytes

def field : {s : Shape} → Event s → Field
  | _, .unknown offset bs => .sized (offset.val+3) bs
  | _, .flag v => .number 1 v.toNat
  | _, .text v | _, .first v => .sized 1 (utf8 v)
  | _, .second v => .sized 2 (utf8 v)
  | _, .blob bs => .sized 1 bs

def step : {s : Shape} → Args s → Event s → Args s
  | _, acc, .unknown _ _ => acc
  | _, _, .flag v => v.toNat != 0
  | _, _, .text v => v
  | _, acc, .first v => (v,acc.2)
  | _, acc, .second v => (acc.1,v)
  | _, _, .blob bs => bs

def initial : (s : Shape) → Args s
  | .empty => () | .flag => false | .text => "" | .twoTexts => ("","") | .bytes => []

def merge : (s : Shape) → Args s → Field → Option (Args s)
  | .empty, a, _ => some a
  | .flag, a, .number t v => some (if t = 1 then v != 0 else a)
  | .flag, a, .sized t _ => if t = 1 then none else some a
  | .text, a, .sized t bs => if t = 1 then string bs else some a
  | .text, a, .number t _ => if t = 1 then none else some a
  | .twoTexts, a, .sized t bs =>
    if t = 1 then (string bs).map (fun v => (v,a.2))
    else if t = 2 then (string bs).map (fun v => (a.1,v))
    else some a
  | .twoTexts, a, .number t _ => if t = 1 ∨ t = 2 then none else some a
  | .bytes, a, .sized t bs => some (if t = 1 then bs else a)
  | .bytes, a, .number t _ => if t = 1 then none else some a

private theorem parse_text (s : String) : string (utf8 s) = some s := by
  cases s with | ofByteArray b h => simp [string,utf8,String.fromUTF8?,String.fromUTF8,h]

private theorem event_step {s : Shape} (e : Event s) (a : Args s) :
    merge s a (field e) = some (step a e) := by
  cases e with
  | unknown offset bs =>
    have h₁ : offset.val+3 ≠ 1 := by omega
    have h₂ : offset.val+3 ≠ 2 := by omega
    cases s <;> simp [field,merge,step,h₁,h₂]
  | _ => simp [field,merge,step,parse_text] <;> rfl

private theorem event_parse {s : Shape} (e : Event s) (tail : Bytes) :
    readField ((field e).encode ++ tail) = some (field e,tail) := by
  cases e with
  | unknown offset bs =>
    apply read_sized _ _ _ (by omega)
    have bound := offset.isLt
    omega
  | flag v => exact read_number _ _ _ (by decide) (by decide)
  | _ => exact read_sized _ _ _ (by decide) (by decide)

def wire {s : Shape} (events : List (Event s)) := events.flatMap (fun e => (field e).encode)

def loop (s : Shape) : Nat → Bytes → Args s → Option (Args s)
  | _, [], a => some a
  | 0, _::_, _ => none
  | n+1, b::rest, a => do
    let (f,suffix) ← readField (b::rest)
    let next ← merge s a f
    loop s n suffix next

def decode (s : Shape) (bs : Bytes) := loop s bs.length bs (initial s)

private theorem var_nonempty (n : Nat) : varint n ≠ [] := by
  rw [varint]
  split <;> simp

private theorem tag_nonempty (f : Field) : f.encode ≠ [] := by
  cases f <;> simp [Field.encode,var_nonempty]

private theorem fuel_bound {s : Shape} (xs : List (Event s)) : xs.length ≤ (wire xs).length := by
  induction xs with
  | nil => exact Nat.zero_le _
  | cons x xs ih =>
    have positive := List.length_pos_iff.mpr (tag_nonempty (field x))
    change xs.length+1 ≤ ((field x).encode ++ wire xs).length
    rw [List.length_append]
    omega

private theorem run {s : Shape} (xs : List (Event s)) (n : Nat) (a : Args s) (fuel : xs.length ≤ n) :
    loop s n (wire xs) a = some (xs.foldl step a) := by
  induction xs generalizing n a with
  | nil => cases n <;> rfl
  | cons x xs ih =>
    cases n with
    | zero => simp at fuel
    | succ n =>
      have parse := event_parse x (wire xs)
      change loop s (n+1) ((field x).encode ++ wire xs) a = _
      cases h : (field x).encode with
      | nil => exact False.elim (tag_nonempty _ h)
      | cons b rest =>
        rw [h] at parse
        change readField (b :: (rest ++ wire xs)) = _ at parse
        simp [loop,parse,event_step,ih n _ (by simpa using fuel)]

theorem decode_trace {s : Shape} (events : List (Event s)) :
    decode s (wire events) = some (events.foldl step (initial s)) :=
  run events _ _ (fuel_bound events)

theorem unknown_anywhere {s : Shape} (a b : List (Event s)) (tag : UnknownTag) (bs : Bytes) :
    decode s (wire (a ++ .unknown tag bs :: b)) = decode s (wire (a ++ b)) := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem boolean_last (a : List (Event .flag)) (last : UInt64) :
    decode .flag (wire (a ++ [.flag last])) = some (last.toNat != 0) := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem text_last (a : List (Event .text)) (last : String) :
    decode .text (wire (a ++ [.text last])) = some last := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem bytes_last (a : List (Event .bytes)) (last : Bytes) :
    decode .bytes (wire (a ++ [.blob last])) = some last := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem independent_fields_commute (a b : List (Event .twoTexts)) (x y : String) :
    decode .twoTexts (wire (a ++ .first x :: .second y :: b)) =
    decode .twoTexts (wire (a ++ .second y :: .first x :: b)) := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem pair_last (a : List (Event .twoTexts)) (x y : String) :
    decode .twoTexts (wire (a ++ [.second y,.first x])) = some (x,y) := by
  simp [decode_trace,List.foldl_append,step] <;> rfl

theorem framed_trace {s : Shape} (events : List (Event s)) (limit : Nat)
    (fits : (wire events).length ≤ limit) (bounded : (wire events).length < 2^32) :
    (RequestWire.unframe limit (RequestWire.frame (wire events))).bind (decode s) =
      some (events.foldl step (initial s)) := by
  rw [RequestWire.unframe_frame _ _ fits bounded,Option.bind_some,decode_trace]

theorem every_native_request (cmd : Native.Signature) (member : cmd ∈ Native.protocol) :
    ∃ shape fields, (cmd,shape,fields) ∈ RequestWire.descriptors ∧
      ∀ (events : List (Event shape)) (limit : Nat), (wire events).length ≤ limit →
        (wire events).length < 2^32 →
        (RequestWire.unframe limit (RequestWire.frame (wire events))).bind (decode shape) =
          some (events.foldl step (initial shape)) := by
  rw [← RequestWire.all_descriptors,List.mem_map] at member
  obtain ⟨⟨sig,shape,fields⟩,hit,rfl⟩ := member
  exact ⟨shape,fields,hit,framed_trace⟩

end Kasumi.RequestMerge
