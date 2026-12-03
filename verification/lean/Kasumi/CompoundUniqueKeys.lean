import Kasumi.UniqueIndex

/-! The resident compound index uses a vector of normalized scalars as its map
key. A component is explicit null or the equality class of a present scalar.
Field lookup and the scalar library supply the raw value and its class. -/
namespace Kasumi.CompoundUnique

inductive Value (V : Type) where
  | null
  | scalar (value : V)
  deriving DecidableEq, Repr

abbrev Key := List (Value String)

/-- Rust collects every fallible conversion before checking whether the tuple
has a missing component. In particular a missing first field does not hide a
later conversion failure. -/
def convert (parse : F → R → Except E String) (field : F) :
    Option (Value R) → Except E (Option (Value String))
  | none => .ok none
  | some .null => .ok (some .null)
  | some (.scalar x) => (parse field x).map (fun s => some (.scalar s))

def pack (values : List (Option (Value String))) : Option Key :=
  if none ∈ values then none else some (values.filterMap id)

def readKey (fields : List F) (get : F → Option (Value R)) (parse : F → R → Except E String) :
    Except E (Option Key) := do
  let values ← fields.mapM fun f => convert parse f (get f)
  return pack values

theorem sparse (values : List (Option (Value String))) : pack values = none ↔ none ∈ values := by
  by_cases h : none ∈ values <;> simp [pack,h]

theorem dense (values : Key) : pack (values.map some) = some values := by
  simp [pack,List.filterMap_map,Function.comp_def]

theorem ordered_components (values : List (Option (Value String))) (key : Key) :
    pack values = some key ↔ values = key.map some := by
  constructor
  · induction values generalizing key with
    | nil => intro h; have k : [] = key := Option.some.inj h; subst key; rfl
    | cons v vs ih =>
      cases v with
      | none => simp [pack]
      | some x =>
        by_cases missing : none ∈ vs
        · simp [pack,missing]
        · intro h
          have result : x :: vs.filterMap id = key := by simpa [pack,missing] using h
          subst key
          exact congrArg (List.cons (some x)) (ih (key := vs.filterMap id) (by simp [pack,missing]))
  · rintro rfl
    exact dense _

theorem missing_before_error (bad : E) :
    readKey [false,true] (fun f => if f then some (.scalar ()) else none)
      (fun _ _ => .error bad) = .error bad := rfl

theorem null_is_a_key (n : Nat) :
    pack (List.replicate n (some .null)) = some (List.replicate n .null) := by
  simpa using dense (List.replicate n .null)

/-- Total projection after the command's scalar conversions succeeded. -/
def normalized (f : F) (normalize : F → R → String) : Option (Value R) → Option (Value String)
  | none => none
  | some .null => some .null
  | some (.scalar x) => some (.scalar (normalize f x))

def tuple (fields : List F) (get : F → Option (Value R)) (normalize : F → R → String) : Option Key :=
  pack (fields.map fun f => normalized f normalize (get f))

private theorem collect_ok (fields : List F) (get : F → Option (Value R)) (parse : F → R → Except E String)
    (normalize : F → R → String)
    (valid : ∀ f ∈ fields, ∀ x, get f = some (.scalar x) → parse f x = .ok (normalize f x)) :
    fields.mapM (m := Except E) (fun f => convert parse f (get f)) =
      .ok (fields.map fun f => normalized f normalize (get f)) := by
  induction fields with
  | nil => rfl
  | cons f fs ih =>
    have tail := ih (fun g mem => valid g (by simp [mem]))
    have step : convert parse f (get f) = .ok (normalized f normalize (get f)) := by
      cases h : get f with
      | none => rfl
      | some v => cases v with
        | null => rfl
        | scalar x => simp [convert,normalized,valid f (by simp) x h,Except.map]
    rw [List.mapM_cons,step,tail]; rfl

theorem read_key_exact (fields : List F) (get : F → Option (Value R)) (parse : F → R → Except E String)
    (normalize : F → R → String)
    (valid : ∀ f ∈ fields, ∀ x, get f = some (.scalar x) → parse f x = .ok (normalize f x)) :
    readKey fields get parse = .ok (tuple fields get normalize) := by
  unfold readKey; rw [collect_ok fields get parse normalize valid]; rfl

theorem same_fields_key (fields : List F) (a b : F → Option (Value R)) (normalize : F → R → String)
    (same : ∀ f ∈ fields, a f = b f) : tuple fields a normalize = tuple fields b normalize :=
  congrArg pack (List.map_congr_left fun f mem => congrArg _ (same f mem))

/-- A lossless logical name lets the generic release/claim theorems for string
keys apply to tuples. This name has no role in physical storage or tier choice. -/
private def componentChars : List Char → List Char → List Char
  | [], tail => 'e' :: tail
  | c :: cs, tail => 's' :: c :: componentChars cs tail

private theorem split_chars (a b l r : List Char) (eq : componentChars a l = componentChars b r) :
    a = b ∧ l = r := by
  induction a generalizing b with
  | nil => cases b <;> simp_all [componentChars]
  | cons c cs ih =>
    cases b with
    | nil => simp [componentChars] at eq
    | cons d ds =>
      obtain ⟨rfl,rest⟩ := (by simpa [componentChars] using eq : c = d ∧ componentChars cs l = componentChars ds r)
      obtain ⟨rfl,rfl⟩ := ih ds rest
      exact ⟨rfl,rfl⟩

private def names : Key → List Char
  | [] => []
  | .null :: rest => 'n' :: names rest
  | .scalar x :: rest => 'v' :: componentChars x.toList (names rest)

def name (k : Key) : String := String.ofList (names k)

theorem name_injective (a b : Key) (h : name a = name b) : a = b := by
  have eq : names a = names b := by simpa [name] using congrArg String.toList h
  clear h
  induction a generalizing b with
  | nil => cases b with
    | nil => rfl
    | cons v vs => cases v <;> simp [names] at eq
  | cons v vs ih =>
    cases b with
    | nil => cases v <;> simp [names] at eq
    | cons w ws =>
      cases v <;> cases w <;> simp [names] at eq
      · rw [ih _ eq]
      · obtain ⟨chars,tail⟩ := split_chars _ _ _ _ eq
        obtain rfl := ih _ tail
        simpa using congrArg String.ofList chars

end Kasumi.CompoundUnique
