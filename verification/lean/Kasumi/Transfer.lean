import Kasumi.TransferExtracted

namespace Kasumi.Transfer

private theorem no_value {α : Type} : (failure : Option α) = none := rfl

theorem raw_trailer_exact (n bytes seenRows seenBytes : UInt64) (hash seenHash : BitVec 256)
    (eof : Bool) :
    trailer n bytes seenRows seenBytes hash seenHash eof = true ↔
      n ≠ 0 ∧ n = seenRows ∧ bytes = seenBytes ∧ hash = seenHash ∧ eof = true := by
  simp [trailer, and_assoc]

theorem export_has_no_options (utf8 : Path → Option String) (parse : String → Option UInt64)
    (p : Path) (xs : List Path) :
    select utf8 parse "export-read-only" p xs = some (.exportRows p) ↔ xs = [] := by
  cases xs <;> simp [select]

theorem ordinary_import (utf8 : Path → Option String) (parse : String → Option UInt64)
    (p : Path) (xs : List Path) :
    (select utf8 parse "import" p xs = some (.load p none .lz4) ↔ xs = []) ∧
    (select utf8 parse "import" p xs = some (.load p none .zstd) ↔
      ∃ x, xs = [x] ∧ utf8 x = some "zstd") := by
  cases xs with
  | nil => simp [select]
  | cons x xs =>
    cases xs <;> cases h : utf8 x <;> simp [select, h] <;> split <;> simp_all

theorem filtered_count_required (utf8 : Path → Option String) (parse : String → Option UInt64)
    (p count : Path) (codec : Codec) (n : UInt64) (xs : List Path)
    (h : select utf8 parse "import-filtered" p (count :: xs) = some (.load p (some n) codec)) :
    (utf8 count).bind parse = some n ∧ n > 0 := by
  cases hc : (utf8 count).bind parse with
  | none => simp [select, hc] at h
  | some k =>
    by_cases positive : k > 0
    · simp [select, hc, positive, guard] at h
      split at h <;> cases h <;> simp [positive]
    · simp [select, hc, positive, guard, no_value] at h

theorem verify_binds_arguments (utf8 : Path → Option String) (parse : String → Option UInt64)
    (p count sum : Path) (n : UInt64) (s : String) :
    select utf8 parse "verify" p [count, sum] = some (.verify p n s) ↔
      (utf8 count).bind parse = some n ∧ utf8 sum = some s ∧ digestOK s = true := by
  cases hc : (utf8 count).bind parse <;> cases hs : utf8 sum <;> simp [select, hc, hs]
  rename_i d
  cases h : digestOK d <;> simp [guard, no_value] <;> grind

end Kasumi.Transfer
