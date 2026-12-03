import Kasumi.RequestWireSource
import Kasumi.Native

/-! Canonical, uncompressed unary requests. This parser is intentionally scoped
to the bytes the SDK encodes. Protobuf also permits unknown fields, reordering
and alternate encodings. Success here is independent of the payload's JSON
meaning, the credential or the handler. -/
namespace Kasumi.RequestWire
abbrev Bytes := List UInt8

def varint (n : Nat) : Bytes :=
  if h : n < 128 then [UInt8.ofNat n]
  else UInt8.ofNat (128 + n % 128) :: varint (n / 128)
termination_by n
decreasing_by exact Nat.div_lt_self (by omega) (by decide)

def readVar : Bytes → Option (Nat × Bytes)
  | [] => none
  | b :: rest =>
    if b.toNat < 128 then some (b.toNat, rest)
    else (readVar rest).map (fun (n, tail) => (b.toNat - 128 + 128*n, tail))

theorem read_varint (n : Nat) (suffix : Bytes) :
    readVar (varint n ++ suffix) = some (n, suffix) := by
  induction n using Nat.strongRecOn with
  | ind n ih =>
    rw [varint]
    split
    · rename_i small
      simp [readVar, UInt8.toNat_ofNat_of_lt' (by omega : n < 256), small]
    · rename_i large
      have fits : 128 + n % 128 < 256 := by omega
      have high : ¬ 128 + n % 128 < 128 := by omega
      have recur := ih (n / 128) (Nat.div_lt_self (by omega) (by decide))
      simp [readVar, Nat.mod_eq_of_lt fits, high, recur, Nat.mod_add_div]

def field (tag : UInt8) (payload : Bytes) : Bytes :=
  if payload.isEmpty then [] else tag :: (varint payload.length ++ payload)

def readField (tag : UInt8) : Bytes → Option (Bytes × Bytes)
  | [] => some ([], [])
  | b :: tail =>
    if b != tag then some ([], b :: tail) else do
      let (n, rest) ← readVar tail
      guard (n ≤ rest.length)
      pure (rest.take n, rest.drop n)

private theorem field_present (tag : UInt8) (x : UInt8) (xs suffix : Bytes) :
    readField tag (field tag (x :: xs) ++ suffix) = some (x :: xs, suffix) := by
  simp [field, readField, List.append_assoc, read_varint, guard]

private theorem field_whole (tag : UInt8) (xs : Bytes) :
    readField tag (field tag xs) = some (xs, []) := by
  cases xs with
  | nil => rfl
  | cons x xs => simpa using field_present tag x xs []

private theorem two_fields (a b : UInt8) (x y : Bytes) (different : b ≠ a) :
    readField a (field a x ++ field b y) = some (x, field b y) := by
  cases x with
  | cons head tail => exact field_present _ _ _ _
  | nil => cases y <;> simp [field, readField, different]

def utf8 (s : String) : Bytes := s.toUTF8.data.toList
def string (bytes : Bytes) := String.fromUTF8? ⟨bytes.toArray⟩

private theorem utf8_exact (s : String) : string (utf8 s) = some s := by
  cases s with | ofByteArray bytes valid => simp [utf8, string, String.fromUTF8?, String.fromUTF8, valid]

def Args : Shape → Type
  | .empty => Unit | .flag => Bool | .text => String | .twoTexts => String × String | .bytes => Bytes

def encode : (s : Shape) → Args s → Bytes
  | .empty, _ => []
  | .flag, true => [8,1]
  | .flag, false => []
  | .text, s => field 10 (utf8 s)
  | .twoTexts, (a,b) => field 10 (utf8 a) ++ field 18 (utf8 b)
  | .bytes, bs => field 10 bs

def one (tag : UInt8) (bs : Bytes) : Option Bytes := do
  let (v, rest) ← readField tag bs
  guard rest.isEmpty
  pure v

def decode : (s : Shape) → Bytes → Option (Args s)
  | .empty, bs => if bs.isEmpty then some () else none
  | .flag, [] => some false
  | .flag, [8, 1] => some true
  | .flag, _ => none
  | .text, bs => (one 10 bs).bind string
  | .twoTexts, bs => do
    let (first,rest) ← readField 10 bs
    let second ← one 18 rest
    pure (← string first, ← string second)
  | .bytes, bs => one 10 bs

theorem protobuf_roundtrip (s : Shape) (v : Args s) : decode s (encode s v) = some v := by
  cases s with
  | empty => cases v; rfl
  | flag => cases v <;> rfl
  | text => simp [decode, encode, one, field_whole, guard, utf8_exact] <;> rfl
  | bytes => simp [decode, encode, one, field_whole, guard] <;> rfl
  | twoTexts =>
    rcases v with ⟨a,b⟩
    simp [decode, encode, two_fields 10 18 _ _ (by decide), one, field_whole, guard, utf8_exact]

def bigEndian : Nat → Nat → Bytes
  | 0, _ => []
  | k+1, n => bigEndian k (n/256) ++ [UInt8.ofNat n]

def fromBigEndian (bytes : Bytes) : Nat := bytes.foldl (fun n b => 256*n + b.toNat) 0

private theorem bytes_length (k n : Nat) : (bigEndian k n).length = k := by
  induction k generalizing n <;> simp_all [bigEndian]

private theorem header_value (k n : Nat) (fits : n < 256^k) : fromBigEndian (bigEndian k n) = n := by
  induction k generalizing n with
  | zero =>
    have : n = 0 := by simpa using fits
    subst n
    rfl
  | succ k ih =>
    have small : n / 256 < 256^k := (Nat.div_lt_iff_lt_mul (by decide)).mpr (by simpa [Nat.pow_succ] using fits)
    change fromBigEndian (bigEndian k (n/256) ++ [UInt8.ofNat n]) = n
    rw [fromBigEndian, List.foldl_append]
    change 256 * fromBigEndian (bigEndian k (n/256)) + (UInt8.ofNat n).toNat = n
    rw [ih _ small, UInt8.toNat_ofNat']
    exact Nat.div_add_mod _ _

def frame (payload : Bytes) : Bytes := 0 :: (bigEndian 4 payload.length ++ payload)

def unframe (limit : Nat) : Bytes → Option Bytes
  | [] => none
  | flag :: rest =>
    let payload := rest.drop 4
    let n := fromBigEndian (rest.take 4)
    if flag == 0 && rest.length ≥ 4 && n == payload.length && n ≤ limit then some payload else none

theorem unframe_frame (payload : Bytes) (limit : Nat)
    (admitted : payload.length ≤ limit) (bounded : payload.length < 2^32) :
    unframe limit (frame payload) = some payload := by
  have k := bytes_length 4 payload.length
  have be := header_value 4 payload.length (by exact bounded)
  have t : (bigEndian 4 payload.length ++ payload).take 4 = bigEndian 4 payload.length := by
    rw [← k]; exact List.take_left
  have d : (bigEndian 4 payload.length ++ payload).drop 4 = payload := by
    rw [← k]; exact List.drop_left
  simp only [frame, unframe, t, d, be, List.length_append, k]
  simp [admitted]

theorem unframe_payload (payload returned : Bytes) (limit : Nat)
    (admitted : unframe limit (frame payload) = some returned) : returned = payload := by
  have drop : (bigEndian 4 payload.length ++ payload).drop 4 = payload := by
    rw [← bytes_length 4 payload.length]; exact List.drop_left
  unfold frame unframe at admitted
  split at admitted <;> simp_all

theorem unary_roundtrip (s : Shape) (v : Args s) (limit : Nat)
    (admitted : (encode s v).length ≤ limit) (bounded : (encode s v).length < 2^32) :
    (unframe limit (frame (encode s v))).bind (decode s) = some v := by
  rw [unframe_frame _ _ admitted bounded, Option.bind_some]
  exact protobuf_roundtrip _ _

theorem all_descriptors : descriptors.map Prod.fst = Kasumi.Native.protocol := by rfl

theorem every_request_roundtrips (cmd : Kasumi.Native.Signature) (member : cmd ∈ Kasumi.Native.protocol) :
    ∃ shape fields, (cmd,shape,fields) ∈ descriptors ∧ ∀ (args : Args shape) (limit : Nat),
      (encode shape args).length ≤ limit → (encode shape args).length < 2^32 →
      (unframe limit (frame (encode shape args))).bind (decode shape) = some args := by
  rw [← all_descriptors, List.mem_map] at member
  obtain ⟨⟨sig, shape, fields⟩, hit, rfl⟩ := member
  exact ⟨shape, fields, hit, unary_roundtrip shape⟩

end Kasumi.RequestWire
