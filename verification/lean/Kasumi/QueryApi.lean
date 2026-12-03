import Kasumi.QueryApiSource
import Kasumi.Query

namespace Kasumi.QueryApi

/-- The document-side abstraction distinguishes a missing pointer, JSON null,
    uncomparable objects, and arrays. Number represents the rational value of a validated JSON number.
    QueryDecimal connects fast-path spellings to this denotation. -/
def Has (f : Field) : Prop := match f with | .missing => False | _ => True

def Contains (f : Field) (v : Scalar) : Prop :=
  match f with | .array xs => some v ∈ xs | _ => False

/-- Direction of comparison of two validated, same-type scalar values. -/
def MeetsBound (lower : Bool) (actual : Scalar) : Bound → Prop
  | .open => True
  | .inclusive bound => Source.compatible actual bound ∧
      (if lower then Source.cmp actual bound ≠ .lt else Source.cmp actual bound ≠ .gt)
  | .exclusive bound => Source.compatible actual bound ∧
      (if lower then Source.cmp actual bound = .gt else Source.cmp actual bound = .lt)

def Satisfies (f : Field) : Test → Prop
  | .equal v => ∃ x, f = .scalar x ∧ x = v
  | .among vs => ∃ x, f = .scalar x ∧ x ∈ vs
  | .exists_ b => (Has f ↔ b = true)
  | .contains v => Contains f v
  | .range lo hi => ∃ x, f = .scalar x ∧ x ≠ .null ∧ MeetsBound true x lo ∧ MeetsBound false x hi

def Matches (field : String → Field) : Filter → Prop
  | .all => True
  | .leaf path test => Satisfies (field path) test
  | .neg f => ¬ Matches field f
  | .both l r => Matches field l ∧ Matches field r
  | .either l r => Matches field l ∨ Matches field r

private theorem bound_correct (isLower : Bool) (a : Scalar) (bound : Bound) :
    Source.inside isLower a bound = true ↔ MeetsBound isLower a bound := by
  cases bound <;> cases isLower <;> simp [Source.inside, MeetsBound]

private theorem leaf_correct (f : Field) (test : Test) : Source.leaf f test = true ↔ Satisfies f test := by
  cases test with
  | range lo hi =>
    cases f with
    | scalar x => cases x <;> simp [Source.leaf, Satisfies, bound_correct]
    | missing | object | array => simp [Source.leaf, Satisfies]
  | exists_ b => cases b <;> cases f <;> simp [Source.leaf, Satisfies, Has]
  | equal v => cases f <;> simp [Source.leaf, Satisfies]
  | among vs => cases f <;> simp [Source.leaf, Satisfies]
  | contains v => cases f <;> simp [Source.leaf, Satisfies, Contains]

theorem scan_correct (p : String → Field) (f : Filter) : Source.scan p f = true ↔ Matches p f := by
  induction f with
  | all => simp [Source.scan, Matches]
  | leaf path test => exact leaf_correct _ _
  | neg _ ih => simp [Source.scan, Matches, Bool.eq_false_iff, ih]
  | both _ _ lhs rhs | either _ _ lhs rhs => simp [Source.scan, Matches, lhs, rhs]

/-- Each admitted page is a prefix and the pinned remainder is exactly the
    uncopied suffix in result order, including when a byte bound stops copying. -/
private theorem pack_split (bytes : Source.Row Body → Nat) (first : Bool) (budget limit : Nat)
    (input page rest : List (Source.Row Body))
    (h : Source.pack bytes first budget limit input = some (page, rest)) :
    page ++ rest = input ∧ page.length ≤ limit := by
  induction limit generalizing first budget input page rest with
  | zero =>
    simp [Source.pack] at h; obtain ⟨rfl, rfl⟩ := h; simp
  | succ n ih =>
    cases input with
    | nil => simp [Source.pack] at h; obtain ⟨rfl, rfl⟩ := h; simp
    | cons x xs =>
      by_cases over : bytes x + (if first then 0 else 1) > budget
      · cases first <;> simp_all [Source.pack] <;> omega
      · simp only [Source.pack, if_neg over, Option.map_eq_some_iff] at h
        obtain ⟨⟨ys, zs⟩, packed, eq⟩ := h
        cases eq
        obtain ⟨same, bounded⟩ := ih false _ _ _ _ packed
        simp [same, bounded]

/-- Encoded rows consume their length plus a separator after the first. -/
def charge (bytes : Source.Row Body → Nat) (first : Bool) : List (Source.Row Body) → Nat
  | [] => 0
  | r :: rs => bytes r + (if first then 0 else 1) + charge bytes false rs

private theorem pack_exact (bytes : Source.Row Body → Nat) (first : Bool) (budget limit : Nat)
    (rows : List (Source.Row Body)) (fits : charge bytes first (rows.take limit) ≤ budget) :
    Source.pack bytes first budget limit rows = some (rows.take limit, rows.drop limit) := by
  induction limit generalizing rows first budget with
  | zero => rfl
  | succ n ih =>
    cases rows with
    | nil => rfl
    | cons r rs =>
      simp only [List.take_succ_cons, charge] at fits
      have small : ¬ bytes r + (if first then 0 else 1) > budget := by omega
      have rest : charge bytes false (rs.take n) ≤ budget - (bytes r + (if first then 0 else 1)) := by omega
      simp only [Source.pack, if_neg small, ih false _ rs rest, Option.map_some,
                 List.take_succ_cons, List.drop_succ_cons]

/-- Exact first page when all bytes of the requested prefix fit, including the
    per-row separator. The survivors of the filter retain their input ID order. -/
theorem exact_page (p : Body → String → Field) (f : Filter) (rows : List (Source.Row Body))
    (bytes : Source.Row Body → Nat) (budget limit : Nat)
    (fits : charge bytes true ((rows.filter (fun r => Source.scan (p r.body) f)).take limit) ≤ budget) :
    Source.query p f rows bytes budget limit =
      some ((rows.filter (fun r => Source.scan (p r.body) f)).take limit,
            (rows.filter (fun r => Source.scan (p r.body) f)).drop limit) :=
  pack_exact _ _ _ _ _ fits

theorem oversized_first (p : Body → String → Field) (f : Filter) (rows : List (Source.Row Body))
    (bytes : Source.Row Body → Nat) (budget n : Nat) (x : Source.Row Body) (xs : List (Source.Row Body))
    (candidates : rows.filter (fun r => Source.scan (p r.body) f) = x :: xs)
    (over : bytes x > budget) : Source.query p f rows bytes budget (n+1) = none := by
  simp [Source.query, candidates, Source.pack, over]

/-- A fresh native or MCP snapshot scan, with default ID ordering and full
    bodies, returns only matching rows and defers exactly its other matches.
    The input rows must resolve against the selected collection in ID order.
    This characterizes the complete result even for pages stopped by bytes. -/
theorem query_result (pointer : Body → String → Field) (f : Filter) (rows : List (Source.Row Body))
    (bytes : Source.Row Body → Nat) (budget limit : Nat) (page rest : List (Source.Row Body))
    (ok : Source.query pointer f rows bytes budget limit = some (page, rest)) :
    page ++ rest = rows.filter (fun r => Source.scan (pointer r.body) f) ∧ page.length ≤ limit ∧
      ∀ r, r ∈ page ++ rest ↔ r ∈ rows ∧ Matches (pointer r.body) f := by
  have ⟨same, bound⟩ := pack_split _ _ _ _ _ _ _ ok
  exact ⟨same, bound, fun r => by rw [same, List.mem_filter, scan_correct]⟩

/-- No matches gives an empty response and no continuation rows. -/
theorem no_match (pointer : Body → String → Field) (f : Filter) (rows : List (Source.Row Body))
    (bytes : Source.Row Body → Nat) (budget limit : Nat)
    (none : ∀ r ∈ rows, ¬ Matches (pointer r.body) f) :
    Source.query pointer f rows bytes budget limit = some ([], []) := by
  have empty : rows.filter (fun r => Source.scan (pointer r.body) f) = [] := by
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro r
    simp only [List.mem_filter, scan_correct]
    exact fun ⟨mem, hit⟩ => none r mem hit
  cases limit <;> simp [Source.query, empty, Source.pack]

/-- Connect the existing Rows-backed ID-page theorem to scan evaluation on
    each actual fallback window. Merging live and archived IDs is duplicate-free,
    strictly ordered and excludes IDs at or before its exclusive cursor. -/
theorem window_matches (after : Option String) (live archived : List String)
    (sl : live.Pairwise (· < ·)) (sa : archived.Pairwise (· < ·))
    (field : String → String → Field) (f : Filter) :
    ∃ allIds : List String, allIds.Nodup ∧ allIds.Pairwise (· < ·) ∧
    (∀ id, id ∈ allIds ↔ (id ∈ live ∨ id ∈ archived) ∧ (∀ k, after = some k → k < id)) ∧
    ∀ id, id ∈ (Query.page compare after 32 live archived).filter (fun i => Source.scan (field i) f) ↔
      id ∈ allIds.take 32 ∧ Matches (field id) f := by
  obtain ⟨ids, strict, unique, members, window⟩ := Query.rows_page_correct Query.string_keys after 32 live archived sl sa
  exact ⟨ids, unique, strict, members, fun id => by rw [window, List.mem_filter, scan_correct]⟩

end Kasumi.QueryApi
