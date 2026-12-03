import Kasumi.CompoundUniqueRoots

namespace Kasumi.CompoundUnique
namespace Width

abbrev Bytes := List UInt8

/-- Scalar conversion supplies the ordered BigDecimal payload. Strings use
their UTF-8 bytes. Nulls and booleans have no payload. -/
inductive Part where
  | null | boolean (x : Bool) | number (ordered : Bytes) | text (value : String)
  deriving DecidableEq

def raw : Part → Bytes
  | .null | .boolean _ => []
  | .number bytes => bytes
  | .text s => s.toUTF8.data.toList

def escaped (bytes : Bytes) := bytes.flatMap fun b => if b = 0 then [0,255] else [b]

def encoding : Part → Bytes
  | .null => [1]
  | .boolean false => [2]
  | .boolean true => [3]
  | .number bytes => 4 :: escaped bytes ++ [0,1]
  | .text s => 5 :: escaped s.toUTF8.data.toList ++ [0,1]

private theorem escaped_length (bs : Bytes) : bs.length ≤ (escaped bs).length := by
  induction bs with
  | nil => decide
  | cons b bs ih => by_cases zero : b = 0 <;> simp_all [escaped] <;> omega

private theorem enough (v : Part) : (raw v).length ≤ (encoding v).length := by
  cases v with
  | null => decide
  | boolean b => cases b <;> decide
  | number b => have := escaped_length b; simp [raw,encoding]; omega
  | text s =>
    have := escaped_length s.toUTF8.data.toList
    simp only [raw,encoding,List.length_cons,List.length_append,List.length_nil]; omega

/-- One callback per byte pushed by part, including zero escapes. Once the
bound is exactly reached a further callback fails. Only successful prefixes
carry their new length to the next iteration. -/
def push (limit used : Nat) : Bytes → Option Nat
  | [] => some used
  | _ :: bs => if used = limit then none else push limit (used+1) bs

private theorem push_exact (bs : Bytes) (limit used : Nat) (ok : used ≤ limit) :
    push limit used bs = if used + bs.length ≤ limit then some (used + bs.length) else none := by
  induction bs generalizing used with
  | nil => simp [push,ok]
  | cons b bs ih =>
    by_cases full : used = limit
    · subst used; simp [push]
    · rw [push,if_neg full,ih _ (by omega)]
      simp only [List.length_cons]
      rw [show used + 1 + bs.length = used + (bs.length + 1) by omega]

/-- The keep_prefix=false loop checks raw payload size before trying any
pushes for a component. The raw check cannot reject a key whose escaped
components fit. -/
def run (limit used : Nat) : List Part → Option Nat
  | [] => some used
  | p :: ps =>
    if (raw p).length > limit-used then none
    else (push limit used (encoding p)).bind fun n => run limit n ps

theorem exact (parts : List Part) (limit used : Nat) (ok : used ≤ limit) :
    run limit used parts =
      if used + (parts.flatMap encoding).length ≤ limit then
        some (used + (parts.flatMap encoding).length) else none := by
  induction parts generalizing used with
  | nil => simp [run,ok]
  | cons p ps ih =>
    simp only [List.flatMap_cons,List.length_append]
    have minWidth := enough p
    by_cases rawTooLarge : (raw p).length > limit-used
    · rw [run,if_pos rawTooLarge,if_neg (by omega)]
    · rw [run,if_neg rawTooLarge,push_exact _ _ _ ok]
      by_cases line : used + (encoding p).length ≤ limit
      · rw [if_pos line,Option.bind_some,ih _ line,Nat.add_assoc]
      · rw [if_neg line,Option.bind_none,if_neg (by omega)]

def parts (toPart : String → Part) (k : Key) := k.map fun
  | .null => Part.null
  | .scalar x => toPart x

def fits (toPart : String → Part) (k : Key) : Bool :=
  (run Source.limit 0 (parts toPart k)).isSome

theorem fits_iff (toPart : String → Part) (k : Key) :
    fits toPart k = true ↔ ((parts toPart k).flatMap encoding).length ≤ 720 := by
  simp only [fits,exact _ _ _ (Nat.zero_le _),Nat.zero_add,Source.limit]
  split <;> simp_all

theorem read_slot (toPart : String → Part) (t : Roots) (k : Key) :
    t.get (fits toPart) k =
      if ((parts toPart k).flatMap encoding).length ≤ 720 then t.directory k else t.overflow k := by
  rw [tier_selection]
  simp [fits_iff]

end Width
end Kasumi.CompoundUnique
