import Kasumi.QueryProjectionSource
import Kasumi.QueryApi
import Kasumi.MergePatch

namespace Kasumi.QueryProjection
open MergePatch (Value Fields)

abbrev Path := List String

inductive Tree where
  | empty
  | leaf (key : String) (rest : Tree)
  | branch (key : String) (children rest : Tree)
  deriving DecidableEq

def escapes : List Char → Bool
  | '~' :: '0' :: xs | '~' :: '1' :: xs => escapes xs
  | '~' :: _ => false
  | _ :: xs => escapes xs | [] => true

def parse (p : String) : Option Path :=
  if p.utf8ByteSize > Source.pointerByteLimit || !escapes p.toList then none
  else match p.toList with
  | '/' :: rest => some ((rest.splitOn '/').map fun t => Source.decodeToken (String.ofList t))
  | _ => none

def entry (k : String) : Option Tree → Tree → Tree
  | none => .leaf k
  | some t => .branch k t

def find (k : String) : Tree → Option (Option Tree)
  | .empty => none
  | .leaf x rest => if k = x then some none else find k rest
  | .branch x c rest => if k = x then some (some c) else find k rest

/-- BTreeMap order on decoded keys used during projection and serialization. -/
def put (key : String) (child : Option Tree) : Tree → Tree
  | .empty => entry key child .empty
  | node@(.leaf x rest) =>
    if key = x then entry key child rest else
    if key < x then entry key child node else .leaf x (put key child rest)
  | node@(.branch x c rest) =>
    if key = x then entry key child rest else
    if key < x then entry key child node else .branch x c (put key child rest)

def insert (tree : Tree) : Path → Option Tree
  | [] => none
  | [k] => if (find k tree).isSome then none else some (put k none tree)
  | k :: x :: xs =>
    match find k tree with
    | some none => none
    | some (some child) => (insert child (x :: xs)).map (fun t => put k (some t) tree)
    | none => (insert .empty (x :: xs)).map (fun t => put k (some t) tree)

def compile (ps : List String) : Option Tree :=
  ps.foldlM (fun t p => (parse p).bind (insert t)) .empty

/-- The decoded selection's terminal paths. -/
def paths : Tree → List Path
  | .empty => []
  | .leaf k r => [k] :: paths r
  | .branch k c r => ((paths c).map (k :: ·)) ++ paths r

/-- Field selection descends only into objects. Whole arrays and arbitrary
    scalar representations are included in Atom and copied at selection leaves. -/
def read (value : Value Atom) : Path → Option (Value Atom)
  | [] => some value
  | k :: path => (value.fields.get k).bind fun v => read v path

def present (value : Value Atom) : Tree → Bool
  | .empty => false
  | .leaf k rest => (value.fields.get k).isSome || present value rest
  | .branch k child rest => (value.fields.get k).any (fun v => present v child) || present value rest

def projectFields (value : Value Atom) : Tree → Fields Atom
  | .empty => .nil
  | .leaf k rest =>
    let tail := projectFields value rest
    match value.fields.get k with | some v => .entry k v tail | none => tail
  | .branch k child rest =>
    let tail := projectFields value rest
    match value.fields.get k with
    | some v => if present v child then .entry k (.object (projectFields v child)) tail else tail
    | none => tail

def project (tree : Tree) (value : Value Atom) := Value.object (projectFields value tree)

/-- An independent construction builds child objects first and omits the
    corresponding key exactly when the resulting child object is empty. -/
def collect (value : Value Atom) : Tree → Fields Atom
  | .empty => .nil
  | .leaf k rest =>
    match value.fields.get k with
    | none => collect value rest
    | some v => .entry k v (collect value rest)
  | .branch k child rest =>
    match value.fields.get k with
    | none => collect value rest
    | some v =>
      match collect v child with
      | .nil => collect value rest
      | children@(.entry ..) => .entry k (.object children) (collect value rest)

theorem present_iff (value : Value Atom) (t : Tree) :
    present value t = true ↔ ∃ p ∈ paths t, ∃ v, read value p = some v := by
  induction t generalizing value with
  | empty => simp [present, paths]
  | leaf k rest ih =>
    cases h : value.fields.get k <;> simp [present, paths, read, h, ih]
  | branch k child rest ih ir =>
    cases h : value.fields.get k <;> simp [present, paths, h, ih, ir]
    all_goals grind [read]

private theorem nonempty_collect (v : Value Atom) (t : Tree) :
    (collect v t).keys.isEmpty = !(present v t) := by
  induction t generalizing v with
  | empty => rfl
  | leaf k r ih => cases h : v.fields.get k <;> simp [collect, present, h, MergePatch.Fields.keys, ih]
  | branch k c r ic ir =>
    cases h : v.fields.get k with
    | none => simp [collect, present, h, ir]
    | some v' =>
      have child := ic v'
      cases h' : collect v' c <;> simp_all [collect, present, MergePatch.Fields.keys]

theorem project_correct (v : Value Atom) (t : Tree) :
    project t v = .object (collect v t) := by
  unfold project
  congr 1
  induction t generalizing v with
  | empty => rfl
  | leaf k r ih => cases h : v.fields.get k <;> simp [projectFields, collect, h, ih]
  | branch k c r ic ir =>
    cases h : v.fields.get k with
    | none => simp [projectFields, collect, h, ir]
    | some w =>
      have hx := nonempty_collect w c
      cases hc : collect w c <;> simp_all [projectFields, collect, MergePatch.Fields.keys]

/-- Events emitted by the borrowed JSON serializer. Each whole leaf value is
    serialized by serde_json. Only the selected object-member stream is built here. -/
inductive Event (Atom : Type) where
  | startObject | endObject | key (s : String) | whole (v : Value Atom)

def view (v : Value Atom) : Tree → List (Event Atom)
  | .empty => []
  | .leaf k rest => match v.fields.get k with
    | none => view v rest | some w => .key k :: .whole w :: view v rest
  | .branch k child rest => match v.fields.get k with
    | some w => if present w child then
        [.key k, .startObject] ++ view w child ++ [.endObject] ++ view v rest
        else view v rest
    | none => view v rest

/- Rendering whole values recursively is left to serde_json. The same encoder
    must render an owned object and a stream of borrowed object members. -/
mutual
def wireValue (v : Value Atom) : List (Event Atom) :=
  match v with
  | .object f => .startObject :: wireFields f ++ [.endObject]
  | .null => [.whole .null]
  | .atom a => [.whole (.atom a)]
def wireFields : Fields Atom → List (Event Atom)
  | .nil => [] | .entry k v rest => .key k :: wireValue v ++ wireFields rest
end

def expand : Event Atom → List (Event Atom)
  | .whole v => wireValue v | .key k => [.key k] | .startObject => [.startObject] | .endObject => [.endObject]

theorem view_correct (v : Value Atom) (t : Tree) :
    (view v t).flatMap expand = wireFields (projectFields v t) := by
  induction t generalizing v with
  | empty => rfl
  | leaf k r ih => cases h : v.fields.get k <;> simp [view, projectFields, h, wireFields, expand, ih]
  | branch k c r ic ir =>
    cases h : v.fields.get k with
    | none => simp [view, projectFields, h, ir]
    | some w => cases hp : present w c <;>
      simp [view, projectFields, h, hp, expand, ic, ir, wireFields, wireValue, List.append_assoc]

def onePath : Path → Tree
  | [] => .empty
  | [key] => .leaf key .empty
  | key :: k :: ks => .branch key (onePath (k :: ks)) .empty

theorem build_one (k : String) (ks : Path) : insert .empty (k :: ks) = some (onePath (k :: ks)) := by
  induction ks generalizing k with
  | nil => rfl
  | cons x xs ih => simp [insert, find, ih x, onePath, put, entry]

theorem compile_one (encoded : String) (k : String) (ks : Path) (h : parse encoded = some (k :: ks)) :
    compile [encoded] = some (onePath (k :: ks)) := by
  simp [compile, List.foldlM, h, build_one, bind, Option.bind, pure]

/-- Distinguish a vacant address from a terminal leaf and from an internal
    prefix that already owns a descendant. -/
def atPath (t : Tree) : Path → Option (Option Tree)
  | [] => some (some t)
  | [k] => find k t
  | k :: x :: xs => ((find k t).join).bind (fun child => atPath child (x :: xs))

def ancestorLeaf (t : Tree) : Path → Bool
  | [] | [_] => false
  | k :: x :: xs =>
    match find k t with
    | some none => true
    | some (some c) => ancestorLeaf c (x :: xs)
    | none => false

theorem insert_admission (t : Tree) (k : String) (ks : Path) :
    (insert t (k :: ks)).isSome = true ↔ atPath t (k :: ks) = none ∧
      ancestorLeaf t (k :: ks) = false := by
  induction ks generalizing t k with
  | nil => cases h : find k t <;> simp [insert, atPath, ancestorLeaf, h]
  | cons x xs ih =>
    cases h : find k t with
    | none => simp [insert, atPath, ancestorLeaf, h, build_one]
    | some value =>
      cases value with
      | none => simp [insert, atPath, ancestorLeaf, h]
      | some child => simp [insert, atPath, ancestorLeaf, h, ih]

theorem find_set (t : Tree) (k key : String) (value : Option Tree) :
    find k (put key value t) = if k = key then some value else find k t := by
  have node (j x : String) (v : Option Tree) (r : Tree) :
      find j (entry x v r) = if j = x then some v else find j r := by cases v <;> rfl
  induction t with
  | empty => simp [put, node]
  | leaf x r ih | branch x children r _ ih =>
    by_cases eq : key = x
    · subst x; by_cases same : k = key <;> simp [put, node, find, same]
    · by_cases prior : key < x
      · simp [put, eq, prior, node]
      · by_cases compare_ : k = key
        · subst k; simp [put, eq, prior, find, ih]
        · simp [put, eq, prior, find, ih, compare_]

theorem inserted_is_leaf (t newTree : Tree) (k : String) (ks : Path)
    (added : insert t (k :: ks) = some newTree) :
    atPath newTree (k :: ks) = some none := by
  induction ks generalizing t newTree k with
  | nil =>
    simp only [insert] at added
    split at added <;> cases added
    simp [atPath, find_set]
  | cons x xs ih =>
    cases h : find k t with
    | none =>
      obtain ⟨child, hc, eq⟩ := Option.map_eq_some_iff.mp (by simpa [insert, h] using added)
      subst newTree
      simp [atPath, find_set, ih _ _ _ hc]
    | some child =>
      cases child with
      | none => simp [insert, h] at added
      | some previous =>
        obtain ⟨child, hc, eq⟩ := Option.map_eq_some_iff.mp (by simpa [insert, h] using added)
        subst newTree
        simp [atPath, find_set, ih _ _ _ hc]

theorem paths_one (k : String) (ks : Path) : paths (onePath (k :: ks)) = [k :: ks] := by
  induction ks generalizing k with
  | nil => rfl
  | cons x xs ih => simp [onePath, paths, ih x]

def nest (value : Value Atom) : Path → Value Atom
  | [] => value
  | k :: xs => .object (.entry k (nest value xs) .nil)

theorem single_value (k : String) (ks : Path) (v : Value Atom) :
    project (onePath (k :: ks)) v =
      ((read v (k :: ks)).map (fun found => nest found (k :: ks))).getD (.object .nil) := by
  induction ks generalizing k v with
  | nil => cases h : v.fields.get k <;> simp [onePath, project, projectFields, read, h, nest]
  | cons x xs ih =>
    cases hk : v.fields.get k with
    | none => simp [onePath, project, projectFields, read, hk]
    | some child =>
      have seen := present_iff child (onePath (x :: xs))
      rw [paths_one] at seen
      have exactValue := ih x child
      have step : read v (k :: x :: xs) = read child (x :: xs) := by rw [read, hk]; rfl
      rw [step]
      cases hr : read child (x :: xs) with
      | none =>
        have absent : present child (onePath (x :: xs)) = false := by simpa [hr] using seen
        simp [onePath, project, projectFields, hk, absent]
      | some found =>
        have present_ : present child (onePath (x :: xs)) = true := by simpa [hr] using seen
        have childValue : Value.object (projectFields child (onePath (x :: xs))) = nest found (x :: xs) := by
          simpa [project, hr] using exactValue
        simp [onePath, project, projectFields, hk, present_, nest, childValue]

abbrev Row (Atom : Type) := QueryApi.Source.Row (Value Atom)

def copy (tree : Tree) (row : Row Atom) : Row Atom :=
  ⟨row.id, row.version, project tree row.body⟩

/-- Score is None on the default-order path. The measure includes the row
    envelope and payload. JSON escaping, UTF-8, leaf encoding and the envelope
    are parameters shared by the borrowed and owned encoders. -/
abbrev Measure (Atom : Type) := String → UInt64 → List (Event Atom) → Nat

def borrowedBytes (measure : Measure Atom) (t : Tree) (row : Row Atom) :=
  measure row.id row.version (.startObject :: (view row.body t).flatMap expand ++ [.endObject])

def ownedBytes (measure : Measure Atom) (row : Row Atom) :=
  measure row.id row.version (wireValue row.body)

theorem measured_body (measure : Measure Atom) (t : Tree) (r : Row Atom) :
    borrowedBytes measure t r = ownedBytes measure (copy t r) := by
  simp [borrowedBytes, ownedBytes, copy, project, wireValue, view_correct]

/-- The pinned suffix denotes the original matching rows. The production
    iterator retains their IDs; their bodies are looked up when requested. -/
def page (t : Tree) (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat) :=
  (QueryApi.Source.query p f rows (borrowedBytes measure t) budget limit).map
    fun (emitted, rest) => (emitted.map (copy t), rest)

theorem projected_page (t : Tree) (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows out rest : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat)
    (h : page t p f rows measure budget limit = some (out, rest)) :
    ∃ prefixRows, out = prefixRows.map (copy t) ∧ prefixRows.length ≤ limit ∧
      prefixRows ++ rest = rows.filter (fun r => QueryApi.Source.scan (p r.body) f) ∧
      ∀ r, r ∈ prefixRows ++ rest ↔ r ∈ rows ∧ QueryApi.Matches (p r.body) f := by
  obtain ⟨⟨xs, zs⟩, base, eq⟩ := Option.map_eq_some_iff.mp h
  cases eq
  obtain ⟨same, bound, all⟩ := QueryApi.query_result _ _ _ _ _ _ _ _ base
  exact ⟨xs, rfl, bound, same, all⟩

theorem exact_projected_page (t : Tree) (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat)
    (fits : QueryApi.charge (fun r => ownedBytes measure (copy t r)) true
      ((rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).take limit) ≤ budget) :
    page t p f rows measure budget limit =
      some (((rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).take limit).map (copy t),
        (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).drop limit) := by
  have costs : borrowedBytes measure t = fun r => ownedBytes measure (copy t r) := funext (measured_body measure t)
  have ok := QueryApi.exact_page p f rows _ budget limit fits
  simp [page, costs, ok]

def run (selection : List String) (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat) :=
  if selection.isEmpty then QueryApi.Source.query p f rows (ownedBytes measure) budget limit
  else (compile selection).bind (fun t => page t p f rows measure budget limit)

theorem select_omitted (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat) :
    run [] p f rows measure budget limit = QueryApi.Source.query p f rows (ownedBytes measure) budget limit := rfl

theorem select_invalid (selection : List String) (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter)
    (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat)
    (sent : selection ≠ []) (bad : compile selection = none) :
    run selection p f rows measure budget limit = none := by simp [run, sent, bad]

theorem selected_page (selection : List String) (t : Tree)
    (p : Value Atom → String → QueryApi.Field) (f : QueryApi.Filter) (rows out rest : List (Row Atom))
    (measure : Measure Atom) (budget limit : Nat) (nonempty : selection ≠ [])
    (compiled : compile selection = some t) (ok : run selection p f rows measure budget limit = some (out, rest)) :
    ∃ original, out = original.map (fun r => ⟨r.id, r.version, .object (collect r.body t)⟩) ∧
      original.length ≤ limit ∧ original ++ rest = rows.filter (fun r => QueryApi.Source.scan (p r.body) f) ∧
      ∀ r, r ∈ original ++ rest ↔ r ∈ rows ∧ QueryApi.Matches (p r.body) f := by
  have projected : page t p f rows measure budget limit = some (out, rest) := by
    simpa [run, nonempty, compiled] using ok
  have emit : (copy t : Row Atom → Row Atom) = fun r => ⟨r.id, r.version, .object (collect r.body t)⟩ := by
    funext r
    simp [copy, project_correct]
  simpa only [emit] using projected_page t p f rows out rest measure budget limit projected

/-- The full singleton path passes through parse, trie construction, filter
    evaluation on the stored body, borrowed accounting, and owned row emission. -/
theorem singleton_page (encoded k : String) (ks : Path) (p : Value Atom → String → QueryApi.Field)
    (f : QueryApi.Filter) (rows : List (Row Atom)) (measure : Measure Atom) (budget limit : Nat)
    (decoded : parse encoded = some (k :: ks))
    (fits : QueryApi.charge (fun r => ownedBytes measure (copy (onePath (k :: ks)) r)) true
      ((rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).take limit) ≤ budget) :
    run [encoded] p f rows measure budget limit = some
      (((rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).take limit).map (fun r =>
        ⟨r.id, r.version, ((read r.body (k :: ks)).map (fun v => nest v (k :: ks))).getD (.object .nil)⟩),
       (rows.filter (fun r => QueryApi.Source.scan (p r.body) f)).drop limit) := by
  rw [run]
  simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte, compile_one _ _ _ decoded, Option.bind]
  rw [exact_projected_page _ _ _ _ _ _ _ fits]
  have emit : (copy (onePath (k :: ks)) : Row Atom → Row Atom) = fun r =>
      ⟨r.id, r.version, ((read r.body (k :: ks)).map (fun v => nest v (k :: ks))).getD (.object .nil)⟩ := by
    funext r
    simp [copy, single_value]
  rw [emit]

/-- This concrete escape/order case distinguishes "~01" from "/" and
    preserves an empty key. The sibling checks cover both insertion orders. -/
theorem parser_examples :
    parse "/a~1b/~01/" = some ["a/b","~1",""] ∧
    parse "/a~2" = none ∧ parse "" = none ∧
    compile ["/x", "/x/a"] = none ∧ compile ["/x/a","/x"] = none ∧ compile ["/x","/x"] = none := by
  decide

end Kasumi.QueryProjection
