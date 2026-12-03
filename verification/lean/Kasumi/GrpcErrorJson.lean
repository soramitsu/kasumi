import Kasumi.SdkReplyExtracted
import Kasumi.ResponseWireCodec
import Kasumi.ReceiptApiSource

/-! Canonical UTF-8 JSON string fragments used by serde_json. The decoder below
covers the canonical object emitted by the server; other legal JSON spellings
can also be accepted by serde's general deserializer. -/
namespace Kasumi.GrpcError
open Kasumi.RequestWire (Bytes utf8 string)
abbrev Code := Kasumi.Get.Code

def hex (n : Nat) : UInt8 := UInt8.ofNat (if n < 10 then 48+n else 87+n)
def digit (b : UInt8) : Option Nat :=
  if b ≥ 48 && b ≤ 57 then some (b.toNat - 48)
  else if b ≥ 97 && b ≤ 102 then some (b.toNat - 87) else none

def fragment (b : UInt8) : Bytes :=
  if b = 34 then [92,34] else if b = 92 then [92,92] else
  if b < 32 then
    match b with
    | 8 => [92,98] | 9 => [92,116] | 10 => [92,110] | 12 => [92,102] | 13 => [92,114]
    | v => [92,117,48,48,hex (v.toNat/16),hex (v.toNat%16)]
  else [b]

def afterSlash : Bytes → Option (UInt8 × Bytes)
  | 34::rest => some (34,rest)
  | 92::rest => some (92,rest)
  | 98::rest => some (8,rest)
  | 116::rest => some (9,rest)
  | 110::rest => some (10,rest)
  | 102::rest => some (12,rest)
  | 114::rest => some (13,rest)
  | 117::48::48::hi::lo::rest => do
    let h ← digit hi
    let l ← digit lo
    pure (UInt8.ofNat (16*h+l),rest)
  | _ => none

def readFragment : Bytes → Option (UInt8 × Bytes)
  | [] => none
  | b :: bs => if b = 92 then afterSlash bs
    else if b = 34 ∨ b < 32 then none else some (b,bs)

private theorem fragment_facts (b : UInt8) (suffix : Bytes) :
    readFragment (fragment b ++ suffix) = some (b,suffix) ∧
    ∃ head tail, fragment b = head :: tail ∧ head ≠ 34 := by
  by_cases quote : b = 34
  · subst b; exact ⟨rfl,92,[34],rfl,by decide⟩
  by_cases slash : b = 92
  · subst b; exact ⟨rfl,92,[92],rfl,by decide⟩
  by_cases small : b < 32
  · have cases32 : ∀ (n : Fin 32),
        UInt8.ofNat n.val = 0 ∨ UInt8.ofNat n.val = 1 ∨ UInt8.ofNat n.val = 2 ∨ UInt8.ofNat n.val = 3 ∨
        UInt8.ofNat n.val = 4 ∨ UInt8.ofNat n.val = 5 ∨ UInt8.ofNat n.val = 6 ∨ UInt8.ofNat n.val = 7 ∨
        UInt8.ofNat n.val = 8 ∨ UInt8.ofNat n.val = 9 ∨ UInt8.ofNat n.val = 10 ∨ UInt8.ofNat n.val = 11 ∨
        UInt8.ofNat n.val = 12 ∨ UInt8.ofNat n.val = 13 ∨ UInt8.ofNat n.val = 14 ∨ UInt8.ofNat n.val = 15 ∨
        UInt8.ofNat n.val = 16 ∨ UInt8.ofNat n.val = 17 ∨ UInt8.ofNat n.val = 18 ∨ UInt8.ofNat n.val = 19 ∨
        UInt8.ofNat n.val = 20 ∨ UInt8.ofNat n.val = 21 ∨ UInt8.ofNat n.val = 22 ∨ UInt8.ofNat n.val = 23 ∨
        UInt8.ofNat n.val = 24 ∨ UInt8.ofNat n.val = 25 ∨ UInt8.ofNat n.val = 26 ∨ UInt8.ofNat n.val = 27 ∨
        UInt8.ofNat n.val = 28 ∨ UInt8.ofNat n.val = 29 ∨ UInt8.ofNat n.val = 30 ∨ UInt8.ofNat n.val = 31 := by decide
    have choice := cases32 ⟨b.toNat,small⟩
    simp only [UInt8.ofNat_toNat] at choice
    rcases choice with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
      exact ⟨rfl,92,_,rfl,by decide⟩
  · simp [fragment,readFragment,quote,slash,small]

def pieces (xs : Bytes) := xs.flatMap fragment
def quoted (s : String) : Bytes := 34 :: (pieces (utf8 s) ++ [34])

def readBody : Nat → Bytes → Option (Bytes × Bytes)
  | 0, _ | _, [] => none
  | fuel+1, b::rest =>
    if b = 34 then some ([],rest) else do
      let (ch,tail) ← readFragment (b::rest)
      let (xs,suffix) ← readBody fuel tail
      pure (ch::xs,suffix)

private theorem enough (xs : Bytes) : xs.length ≤ (pieces xs).length := by
  induction xs with
  | nil => decide
  | cons b xs ih =>
    obtain ⟨head,tail,h,_⟩ := (fragment_facts b []).2
    simp [pieces,List.flatMap_cons,h] at *; omega

private theorem read_encoded (xs tail : Bytes) (n : Nat) (size : xs.length < n) :
    readBody n (pieces xs ++ 34 :: tail) = some (xs,tail) := by
  induction xs generalizing n with
  | nil => cases n <;> simp_all [pieces,readBody]
  | cons b xs ih =>
    cases n with
    | zero => simp at size
    | succ n =>
      have ⟨decode,head,bs,eq,neq⟩ := fragment_facts b (pieces xs ++ 34::tail)
      change readBody (n+1) ((fragment b ++ pieces xs) ++ 34 :: tail) = _
      rw [eq] at decode
      simp only [List.cons_append] at decode
      rw [List.append_assoc,eq]
      simp [readBody,neq,decode,ih n (by simpa using size)]

def readString : Bytes → Option (String × Bytes)
  | 34::bs => do
    let (s,rest) ← readBody bs.length bs
    return (← string s,rest)
  | _ => none

theorem quoted_exact (s : String) (tail : Bytes) : readString (quoted s ++ tail) = some (s,tail) := by
  have bound : (utf8 s).length < (pieces (utf8 s) ++ 34::tail).length := by
    have h := enough (utf8 s)
    simp; omega
  have valid : string (utf8 s) = some s := by
    cases s with | ofByteArray bs h => simp [utf8,string,String.fromUTF8?,String.fromUTF8,h]
  simp only [quoted,List.cons_append,List.append_assoc,List.nil_append,readString]
  rw [read_encoded _ _ _ bound]
  simp [valid]

def start := utf8 "{\"code\":"
def middle := utf8 ",\"message\":"
def encodeDetails (c : Code) (msg : String) := start ++
  (quoted (Kasumi.ReceiptApi.errorSpelling c) ++ (middle ++ (quoted msg ++ [125])))

def consume : Bytes → Bytes → Option Bytes
  | [], input => some input
  | a :: tail, b :: rest => if a == b then consume tail rest else none
  | _ :: _, [] => none

@[simp] theorem consume_prefix (p rest : Bytes) : consume p (p ++ rest) = some rest := by
  induction p <;> simp_all [consume]

def readDetails (input : Bytes) : Option (Code × String) := do
  let first ← consume start input
  let (name,more) ← readString first
  let second ← consume middle more
  let (msg,last) ← readString second
  guard (last == [125])
  return (← Kasumi.SdkReply.parseDatabaseError name,msg)

theorem code_exact (code : Code) :
    Kasumi.SdkReply.parseDatabaseError (Kasumi.ReceiptApi.errorSpelling code) = some code := by
  cases code <;> rfl

theorem details_exact (c : Code) (msg : String) : readDetails (encodeDetails c msg) = some (c,msg) := by
  simp [readDetails,encodeDetails,quoted_exact,code_exact,guard]

end Kasumi.GrpcError
