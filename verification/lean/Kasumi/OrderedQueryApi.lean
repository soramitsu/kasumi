import Kasumi.OrderedQueryApiDrain
import Kasumi.OrderedQueryApiSource
import Kasumi.QueryProjection
import Kasumi.Native
import Kasumi.Mcp

namespace Kasumi.OrderedQueryApi

inductive Scalar where
  | missing | null | boolean (b : Bool) | number (n : Rat) | string (s : String)
  deriving DecidableEq

/-- Exact numeric denotations after parsing a JSON number or declared decimal
    string. This module does not model BigDecimal input parsing or allocation. -/
local instance : Ord Rat where compare a b := compareOfLessAndEq a b
local instance : Std.TransOrd Rat :=
  Std.TransOrd.compareOfLessAndEq_of_antisymm_of_trans_of_total_of_not_le
    Rat.le_antisymm Rat.le_trans (fun _ _ => Rat.le_total) Rat.not_le
attribute [local instance] lexOrd

def code : Scalar → Nat × Bool × Rat × String
  | .missing => (Source.missingRank, false, 0, "")
  | .null => (Source.nullRank, false, 0, "")
  | .boolean b => (Source.booleanRank, b, 0, "")
  | .number n => (Source.numberRank, false, n, "")
  | .string s => (Source.stringRank, false, 0, s)

inductive Kind where | undeclared | boolean | number | decimal | string

/-- The optional pointer has already traversed the selected source document.
    A number denotes its parsed finite decimal; the supplied parser handles
    strings for declared decimal fields. Arrays and objects reject. -/
inductive Input where
  | missing | null | boolean (v : Bool) | number (v : Rat) | string (v : String) | compound

def resolveKey (parseDecimal : String → Option Rat) (kind : Kind) : Input → Option Scalar
  | .missing => some .missing
  | .null => some .null
  | .boolean b => match kind with | .undeclared | .boolean => some (.boolean b) | _ => none
  | .number n => match kind with | .undeclared | .number => some (.number n) | _ => none
  | .string s => match kind with
    | .decimal => (parseDecimal s).map Scalar.number
    | .undeclared | .string => some (.string s)
    | _ => none
  | .compound => none

theorem normalized_numeric (parseDecimal : String → Option Rat) (s : String) (n : Rat) :
    resolveKey parseDecimal .decimal (.string s) = some (.number n) ↔ parseDecimal s = some n := by
  cases h : parseDecimal s <;> simp [resolveKey, h]

theorem heterogeneous_order (a b : Scalar) (different : (code a).1 ≠ (code b).1) :
    compare (code a) (code b) = compare (code a).1 (code b).1 := by
  cases a <;> cases b <;> first | contradiction | rfl

inductive Dir where | asc | desc deriving DecidableEq
structure Clause where
  field : String
  direction : Dir
  deriving DecidableEq

/-- Sort's wire normal form. Ordinary JSON-pointer validation is a later gate. -/
def parse (s : String) : Option Clause := match s.toList with
  | '-' :: '/' :: rest => some ⟨String.ofList ('/'::rest), .desc⟩
  | '/' :: rest => some ⟨String.ofList ('/'::rest), .asc⟩
  | _ => none

def fieldCmp (k : A → String → Scalar) (c : Clause) (a b : A) :=
  let comparison := compare (code (k a c.field)) (code (k b c.field))
  if c.direction = .desc then comparison.swap else comparison

/-- The explicit sort branch compares keys in request order. Any scoring
    information is ignored for tie-breaking on this branch. -/
def cmp (id : A → String) (k : A → String → Scalar) : List Clause → A → A → Ordering
  | [], a, b => compare (id a) (id b)
  | c::cs, a, b => (fieldCmp k c a b).then (cmp id k cs a b)

private theorem field_laws (k : A → String → Scalar) (c : Clause) : Std.TransCmp (fieldCmp k c) := by
  let key := fun r => code (k r c.field)
  have normal : Std.TransCmp (compareOn key) := inferInstance
  cases h : c.direction with
  | asc =>
    have eq : fieldCmp k c = compareOn key := by
      funext a b
      simp [fieldCmp, key, h, compareOn]
    rw [eq]
    exact normal
  | desc =>
    have eq : fieldCmp k c = fun a b => compareOn key b a := by
      funext a b
      simp only [fieldCmp, h, ↓reduceIte, compareOn, key]
      exact (Std.OrientedCmp.eq_swap (cmp := compare) (a := code (k b c.field)) (b := code (k a c.field))).symm
    rw [eq]; infer_instance

theorem cmp_laws (id : A → String) (k : A → String → Scalar) (cs : List Clause) :
    Std.TransCmp (cmp id k cs) := by
  induction cs with
  | nil => exact inferInstanceAs (Std.TransCmp (compareOn id))
  | cons c cs ih =>
    letI := field_laws k c
    letI := ih
    exact inferInstanceAs (Std.TransCmp (compareLex (fieldCmp k c) (cmp id k cs)))

theorem tie_break (id : A → String) (k : A → String → Scalar) (cs : List Clause) (a b : A)
    (eq : ∀ c ∈ cs, k a c.field = k b c.field) : cmp id k cs a b = compare (id a) (id b) := by
  induction cs with
  | nil => rfl
  | cons c cs ih =>
    have first := eq c (by simp)
    have rest := ih (fun x h => eq x (by simp [h]))
    simp [cmp, fieldCmp, first, rest]

theorem first_different (id : A → String) (k : A → String → Scalar) (prior : List Clause)
    (c : Clause) (rest : List Clause) (a b : A) (eq : ∀ s ∈ prior, k a s.field = k b s.field)
    (different : fieldCmp k c a b ≠ .eq) :
    cmp id k (prior ++ c :: rest) a b = fieldCmp k c a b := by
  induction prior with
  | nil => cases cmp_ : fieldCmp k c a b <;> simp_all [cmp]
  | cons h t ih =>
    have first := eq h (by simp)
    have tail := ih (fun x hx => eq x (by simp [hx]))
    simp [cmp, fieldCmp, first, tail]


abbrev Row (Atom : Type) := QueryProjection.Row Atom

def ordered (p : QueryProjection.Row Atom → String → Scalar) (clauses : List Clause)
    (rows : List (Row Atom)) : List (Row Atom) :=
  Heap.sort (fun a b => cmp (·.id) p clauses a b == .lt) rows

/-- Fresh, explicit, unranked field ordering followed by the selected projected
    page. The sort resolves all its fields from the original row body. -/
def page (t : QueryProjection.Tree) (filterField : MergePatch.Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (getKey : Row Atom → String → Scalar) (first : Clause) (rest : List Clause)
    (rows : List (Row Atom)) (measure : QueryProjection.Measure Atom) (budget limit : Nat) :=
  let selected :=  rows.filter fun r => QueryApi.Source.scan (filterField r.body) f
  QueryProjection.page t filterField .all (ordered getKey (first::rest) selected) measure budget limit

@[local simp] private theorem all_rows (rows : List α) : rows.filter (fun _ => true) = rows :=
  List.filter_eq_self.mpr (fun _ _ => rfl)

theorem sorted_page_members (t : QueryProjection.Tree) (p : MergePatch.Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (key : Row Atom → String → Scalar) (first : Clause) (cs : List Clause)
    (rows out tailRows : List (Row Atom)) (measure : QueryProjection.Measure Atom) (budget limit : Nat)
    (result : page t p f key first cs rows measure budget limit = some (out, tailRows)) :
    ∃ original, out = original.map (QueryProjection.copy t) ∧ original.length ≤ limit ∧
      original ++ tailRows = ordered key (first :: cs) (rows.filter fun r => QueryApi.Source.scan (p r.body) f) ∧
      (original ++ tailRows).Perm (rows.filter fun r => QueryApi.Source.scan (p r.body) f) ∧
      ∀ r, r ∈ original ++ tailRows ↔ r ∈ rows ∧ QueryApi.Matches (p r.body) f := by
  obtain ⟨xs, outEq, bounded, equal_, _⟩ := QueryProjection.projected_page t p .all _ out tailRows _ _ _ result
  simp [QueryApi.Source.scan] at equal_
  have perm := Heap.permutation (fun a b => cmp (·.id) key (first::cs) a b == .lt)
    (rows.filter fun r => QueryApi.Source.scan (p r.body) f)
  refine ⟨xs, outEq, bounded, equal_, ?_, ?_⟩
  · simpa only [equal_, ordered] using perm
  · intro r
    rw [equal_, ordered, perm.mem_iff, List.mem_filter, QueryApi.scan_correct]

theorem exact_sorted_page (t : QueryProjection.Tree) (p : MergePatch.Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (key : Row Atom → String → Scalar) (first : Clause) (cs : List Clause)
    (rows : List (Row Atom)) (measure : QueryProjection.Measure Atom) (budget limit : Nat)
    (fits : QueryApi.charge (fun r => QueryProjection.ownedBytes measure (QueryProjection.copy t r)) true
      ((ordered key (first::cs) (rows.filter (fun r => QueryApi.Source.scan (p r.body) f))).take limit) ≤ budget) :
    let sorted := ordered key (first::cs) (rows.filter (fun r => QueryApi.Source.scan (p r.body) f))
    page t p f key first cs rows measure budget limit =
      some ((sorted.take limit).map (QueryProjection.copy t), sorted.drop limit) := by
  let sorted := ordered key (first::cs) (rows.filter (fun r => QueryApi.Source.scan (p r.body) f))
  have fits' : QueryApi.charge (fun r => QueryProjection.ownedBytes measure (QueryProjection.copy t r)) true
      ((sorted.filter (fun r => QueryApi.Source.scan (p r.body) .all)).take limit) ≤ budget := by
    simpa [QueryApi.Source.scan, sorted] using fits
  simpa [page, QueryApi.Source.scan, sorted] using QueryProjection.exact_projected_page t p .all sorted measure budget limit fits'

theorem general_order (getKey : Row Atom → String → Scalar) (clauses : List Clause)
    (rows : List (Row Atom)) :
    (ordered getKey clauses rows).Pairwise (fun a b => (cmp (·.id) getKey clauses a b).isLE = true) := by
  let compareRows := cmp (·.id) getKey clauses
  letI : Std.TransCmp compareRows := cmp_laws _ _ _
  apply Heap.sorted (fun a b => compareRows a b == .lt) _ rows
  · intro a b h
    have ab : compareRows a b = .lt := by simpa using h
    exact Ordering.isLE_of_eq_lt ab
  · intro a b h
    apply (Std.OrientedCmp.isGE_iff_isLE (cmp := compareRows)).mp
    cases ab : compareRows a b <;> simp_all
  · exact fun h k => Std.TransCmp.isLE_trans (cmp := compareRows) h k

/-- A scalar index partitions the selected rows into postings. The requested
direction orders distinct keys, while each posting keeps ascending IDs. -/
theorem posting_order (key : Row Atom → String → Scalar) (c : Clause)
    (rows : List (Row Atom)) (postings : List (List (Row Atom)))
    (partition : postings.flatten.Perm rows)
    (unique : ∀ a ∈ rows, ∀ b ∈ rows, a.id = b.id → a = b)
    (within : ∀ p ∈ postings, p.Pairwise fun a b =>
      key a c.field = key b c.field ∧ (compare a.id b.id).isLE = true)
    (across : postings.Pairwise fun p q => ∀ a ∈ p, ∀ b ∈ q, fieldCmp key c a b = .lt) :
    postings.flatten = ordered key [c] rows := by
  have sorted : postings.flatten.Pairwise (fun a b => (cmp (·.id) key [c] a b).isLE = true) := by
    apply List.pairwise_flatten.mpr
    constructor
    · intro p hp
      apply (within p hp).imp
      intro a b h
      rw [tie_break _ _ _ _ _ (by simpa using h.1)]
      exact h.2
    · apply across.imp
      intro p q h a ha b hb
      simp [cmp, h a ha b hb]
  have heap : (ordered key [c] rows).Perm rows := Heap.permutation _ _
  refine List.Perm.eq_of_pairwise ?_ sorted (general_order ..) (partition.trans heap.symm)
  intro a b ha hb ab ba
  apply unique a (partition.mem_iff.mp ha) b (heap.mem_iff.mp hb)
  letI := cmp_laws (·.id) key [c]
  have eq := Std.OrientedCmp.isLE_antisymm ab ba
  exact Std.compare_eq_iff_eq.mp (Ordering.then_eq_eq.mp eq).2

theorem page_is_sorted (t : QueryProjection.Tree) (p : MergePatch.Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (key : Row Atom → String → Scalar) (first : Clause) (cs : List Clause)
    (rows out tailRows : List (Row Atom)) (measure : QueryProjection.Measure Atom) (budget limit : Nat)
    (result : page t p f key first cs rows measure budget limit = some (out, tailRows)) :
    ∃ original, out = original.map (QueryProjection.copy t) ∧ original.length ≤ limit ∧
      (original ++ tailRows).Pairwise (fun a b => (cmp (·.id) key (first::cs) a b).isLE = true) ∧
      (original ++ tailRows).Perm (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)) := by
  obtain ⟨original, copy, size, eq, perm, _⟩ := sorted_page_members t p f key first cs rows out tailRows measure budget limit result
  exact ⟨original, copy, size, eq ▸ general_order _ _ _, perm⟩

inductive Endpoint where
  | native (signature : Native.Signature)
  | mcp (tool : String)

def querySignature : Native.Signature := ⟨.Data, "query", "QueryRequest", "QueryResponse"⟩

def admitsQuery : Endpoint → Bool
  | .native signature => signature == querySignature && Native.implementation.contains signature
  | .mcp name => Mcp.dispatch name == some (.QueryRequest, .query)

private theorem query_registered (entry : Endpoint)
    (intr : entry = .native querySignature ∨ entry = .mcp "kasumi_query") :
    admitsQuery entry = true := by rcases intr with rfl | rfl <;> decide

theorem ordered_dispatch (seek cursor aggregate sortEmpty scores : Bool) :
    Source.queryPath seek cursor aggregate sortEmpty scores = .ordered ↔
      seek = false ∧ cursor = false ∧ aggregate = false ∧ (sortEmpty = false ∨ scores = true) := by
  cases seek <;> cases cursor <;> cases aggregate <;> cases sortEmpty <;> cases scores <;> decide

/-- Rows as seen by the two decoded Query handlers on fresh snapshot calls
    with explicit sort. A missing value can also mean the
    request took a different executor branch. It is not an API status code.
    The response owner, epoch release and native JSON row codec are external. -/
def executeFreshSort (entry : Endpoint) (seek cursor aggregate search : Bool)
    (sort selection : List String) (p : MergePatch.Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (key : Row Atom → String → Scalar) (rows : List (Row Atom))
    (measure : QueryProjection.Measure Atom) (budget limit : Nat) := do
  guard (admitsQuery entry)
  guard (Source.queryPath seek cursor aggregate sort.isEmpty search == Source.QueryPath.ordered)
  guard (!search)
  let clauses ← sort.mapM parse
  let first :: cs := clauses | none
  if selection.isEmpty then
    let matchingRows := rows.filter (fun (r : Row Atom) => QueryApi.Source.scan (p r.body) f)
    QueryApi.Source.query p .all (ordered key (first::cs) matchingRows)
      (QueryProjection.ownedBytes measure) budget limit
  else
    let tree ← QueryProjection.compile selection
    page tree p f key first cs rows measure budget limit

/-- The same ordered projection reaches either registered adapter. For any
    number of rows the materialized prefix has the requested order, including
    ties, and the entire matching multiset is partitioned at the page bound. -/
theorem registered_sorted_projection (entry : Endpoint)
    (registered : entry = .native querySignature ∨ entry = .mcp "kasumi_query")
    (raw : String) (rawTail selection : List String) (first : Clause) (cs : List Clause)
    (parsed : (raw :: rawTail).mapM parse = some (first :: cs)) (t : QueryProjection.Tree)
    (nonempty : selection.isEmpty = false) (compiled : QueryProjection.compile selection = some t)
    (p : MergePatch.Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (key : Row Atom → String → Scalar) (rows : List (Row Atom))
    (measure : QueryProjection.Measure Atom) (budget limit : Nat)
    (fits : QueryApi.charge (fun r => QueryProjection.ownedBytes measure (QueryProjection.copy t r)) true
      ((ordered key (first::cs) (rows.filter (fun r => QueryApi.Source.scan (p r.body) f))).take limit) ≤ budget) :
    ∃ original remainder, executeFreshSort entry false false false false (raw::rawTail) selection
        p f key rows measure budget limit = some (original.map (QueryProjection.copy t), remainder) ∧
      (original ++ remainder).Pairwise (fun a b => (cmp (·.id) key (first::cs) a b).isLE = true) ∧
      (original ++ remainder).Perm (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)) ∧
      original.length = min limit (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).length := by
  have registered' := query_registered entry registered
  let matchingRows := rows.filter (fun r => QueryApi.Source.scan (p r.body) f)
  let allRows := ordered key (first::cs) matchingRows
  have perm : allRows.Perm matchingRows := Heap.permutation _ _
  refine ⟨allRows.take limit, allRows.drop limit, ?_, ?_, ?_, ?_⟩
  · simpa [executeFreshSort, registered', Source.queryPath, nonempty, parsed, compiled, allRows, matchingRows]
      using exact_sorted_page t p f key first cs rows measure budget limit fits
  · rw [List.take_append_drop]; exact general_order _ _ _
  · rw [List.take_append_drop]; exact perm
  · rw [List.length_take, perm.length_eq]

/-- Omitting select keeps each original body, ID, and version. The exact
    returned prefix and pinned suffix together are the sorted permutation. -/
theorem registered_sorted_full_rows (entry : Endpoint)
    (registered : entry = .native querySignature ∨ entry = .mcp "kasumi_query")
    (raw : String) (rawTail : List String) (first : Clause) (cs : List Clause)
    (parsed : (raw :: rawTail).mapM parse = some (first :: cs))
    (p : MergePatch.Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (key : Row Atom → String → Scalar) (rows : List (Row Atom))
    (measure : QueryProjection.Measure Atom) (budget limit : Nat)
    (fits : QueryApi.charge (QueryProjection.ownedBytes measure) true
      ((ordered key (first::cs) (rows.filter (fun r => QueryApi.Source.scan (p r.body) f))).take limit) ≤ budget) :
    ∃ sortedRows : List (Row Atom), executeFreshSort entry false false false false (raw::rawTail) [] p f key rows measure budget limit =
        some (sortedRows.take limit, sortedRows.drop limit) ∧
      sortedRows.Pairwise (fun a b => (cmp (·.id) key (first::cs) a b).isLE = true) ∧
      sortedRows.Perm (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)) := by
  let matchingRows := rows.filter (fun r => QueryApi.Source.scan (p r.body) f)
  let sortedRows := ordered key (first::cs) matchingRows
  refine ⟨sortedRows, ?_, general_order .., Heap.permutation ..⟩
  have fits' : QueryApi.charge (QueryProjection.ownedBytes measure) true
      ((sortedRows.filter (fun r => QueryApi.Source.scan (p r.body) .all)).take limit) ≤ budget := by
    simpa only [QueryApi.Source.scan, all_rows] using fits
  have packed := QueryApi.exact_page p .all sortedRows (QueryProjection.ownedBytes measure) budget limit fits'
  have registered' := query_registered entry registered
  simpa [executeFreshSort, Source.queryPath, registered', parsed, sortedRows, matchingRows, QueryApi.Source.scan]
    using packed

end Kasumi.OrderedQueryApi
