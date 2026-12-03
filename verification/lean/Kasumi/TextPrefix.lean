import Kasumi.TextPrefixSource

/-! Membership in a Kasumi prefix-mode text query after analysis. The transition
consumes UTF-8 bytes. The dictionary and document postings are supplied by the
selected Tantivy generation. Scoring, analyzer behavior and posting I/O are
separate from the membership result. -/
namespace Kasumi.TextPrefix
open Source (Bytes Clause)

def run (needle : Bytes) (state : Nat) (input : Bytes) : Nat :=
  input.foldl (Source.step needle) state

private theorem at_end (needle input : Bytes) :
    run needle needle.length input = needle.length := by
  induction input with
  | nil => rfl
  | cons a rest ih => simpa [run,List.foldl_cons,Source.step] using ih

private theorem at_sink (needle input : Bytes) :
    run needle (needle.length+1) input = needle.length+1 := by
  induction input with
  | nil => rfl
  | cons a rest ih =>
    simpa [run,List.foldl_cons,Source.step,List.getElem?_eq_none (by omega : needle.length ≤ needle.length+1)] using ih

private theorem next_byte (seen rest : Bytes) (a b : UInt8) :
    Source.step (seen ++ a :: rest) seen.length b =
      if a = b then seen.length+1 else (seen ++ a :: rest).length+1 := by
  simp [Source.step]

private theorem at_offset (rest seen word : Bytes) :
    run (seen ++ rest) seen.length word = (seen ++ rest).length ↔ rest <+: word := by
  induction rest generalizing seen word with
  | nil => simp [at_end]
  | cons a rest ih =>
    cases word with
    | nil => simp [run]
    | cons b bs =>
      change run _ (Source.step _ _ b) bs = _ ↔ _
      rw [next_byte,List.cons_prefix_cons]
      by_cases eq : a = b
      · subst b
        simpa [List.append_assoc] using ih (seen ++ [a]) bs
      · rw [if_neg eq, at_sink]
        simp [eq]

/-- The implementation's byte automaton accepts exactly the strings with
this prefix, including equality and the empty prefix. -/
theorem accepts_iff (needle input : Bytes) :
    Source.accept needle (run needle Source.start input) = true ↔ needle <+: input := by
  simpa [Source.accept, Source.start] using at_offset needle [] input

/-- Rust's increment and mismatch sentinel fit usize for every reachable
state on an addressable slice. This includes walking further past a mismatch. -/
theorem machine_bound (needle input : Bytes) (state : Nat) (ok : state ≤ needle.length+1) :
    run needle state input ≤ needle.length+1 := by
  induction input generalizing state with
  | nil => exact ok
  | cons b bs ih =>
    apply ih
    unfold Source.step
    split
    · exact ok
    split <;> rename_i selected
    · obtain ⟨bound,_⟩ := List.getElem?_eq_some_iff.mp selected
      omega
    · exact Nat.le_refl _

/-- A dictionary walker may prune a state precisely when there is no possible
suffix that could match. This applies at internal nodes before seeing any
of their descendant terms. -/
theorem can_complete (needle : Bytes) (state : Nat) :
    Source.live needle state = true ↔ ∃ suffix, Source.accept needle (run needle state suffix) = true := by
  simp only [Source.live,Source.accept,decide_eq_true_eq]
  constructor
  · intro ok
    refine ⟨needle.drop state, ?_⟩
    have matchRest := (at_offset (needle.drop state) (needle.take state) (needle.drop state)).2 (List.prefix_refl _)
    simpa [List.length_take,Nat.min_eq_left ok] using matchRest
  · rintro ⟨suffix,good⟩
    apply Classical.byContradiction
    intro above
    have past : needle.length < state := by omega
    cases suffix with
    | nil => simp [run] at good; omega
    | cons b bs =>
      change run needle (Source.step needle state b) bs = needle.length at good
      simp [Source.step,Nat.ne_of_gt past,List.getElem?_eq_none (Nat.le_of_lt past),at_sink] at good

private theorem wrapped_run (needle : Bytes) (state : Option Nat) (samples : List (Bool × UInt8)) :
    samples.foldl (Source.wrappedStep needle) state =
      if samples.any Prod.fst then none else state.map (fun s => run needle s (samples.map Prod.snd)) := by
  induction samples generalizing state with
  | nil => simp [run]
  | cons head tail ih =>
    rcases head with ⟨cancelled,b⟩
    cases cancelled <;> cases state <;> cases isCancelled : tail.any Prod.fst <;>
      simp [ih,Source.wrappedStep,isCancelled,run]

theorem cancellation_exact (needle : Bytes) (samples : List (Bool × UInt8)) (finalCheck : Bool) :
    Source.wrappedAccept needle finalCheck (samples.foldl (Source.wrappedStep needle) (some Source.start)) = true ↔
      finalCheck = false ∧ samples.any Prod.fst = false ∧ needle <+: samples.map Prod.snd := by
  rw [wrapped_run]
  cases finalCheck <;> cases samples.any Prod.fst <;> simp [Source.wrappedAccept, accepts_iff]

def expanded (needle : Bytes) (dictionary : List Bytes) : List Bytes :=
  dictionary.filter (fun term => Source.accept needle (run needle Source.start term))

theorem expanded_iff (needle term : Bytes) (dictionary : List Bytes) :
    term ∈ expanded needle dictionary ↔ term ∈ dictionary ∧ needle <+: term := by
  simp [expanded, accepts_iff]

private theorem plan_split (i : Nat) (initial : List Bytes) (last : Bytes) :
    Source.planFrom (i + initial.length + 1) i (initial ++ [last]) =
      initial.map Clause.term ++ [.expansion last] := by
  induction initial generalizing i with
  | nil => simp [Source.planFrom]
  | cons a rest ih =>
    have different : i+1 ≠ i+(rest.length+1)+1 := by omega
    simp only [List.length_cons, List.cons_append,Source.planFrom,if_neg different,List.map_cons,List.cons.injEq,true_and]
    simpa [Nat.add_assoc, Nat.add_comm, Nat.add_left_comm] using ih (i+1)

def hits (dictionary posted : List Bytes) : Clause → Prop
  | .term word => word ∈ posted
  | .expansion needle => ∃ word ∈ expanded needle dictionary, word ∈ posted

/-- An alternative per surface field, with a required clause per query token.
The dictionary expansion appears in the last clause only. -/
def search (fields : List F) (dictionary posted : F → List Bytes) (tokens : List Bytes) : Prop :=
  ∃ f ∈ fields, ∀ c ∈ Source.planFrom tokens.length 0 tokens, hits (dictionary f) (posted f) c

/-- A document matches if a single field contains all earlier analyzed terms
and contains a term with the last analyzed prefix. All dictionary entries
may be shared by many documents. Only terms posted for this document count. -/
theorem document_matches (fields : List F) (dictionary posted : F → List Bytes)
    (consistent : ∀ f ∈ fields, ∀ word ∈ posted f, word ∈ dictionary f)
    (initial : List Bytes) (last : Bytes) :
    search fields dictionary posted (initial ++ [last]) ↔
      ∃ f ∈ fields, (∀ t ∈ initial, t ∈ posted f) ∧ ∃ word ∈ posted f, last <+: word := by
  unfold search
  have plan := plan_split 0 initial last
  simp only [Nat.zero_add] at plan
  rw [List.length_append]
  change (∃ f ∈ fields, ∀ c ∈ Source.planFrom (initial.length+1) 0 (initial ++ [last]), _) ↔ _
  rw [plan]
  constructor
  · rintro ⟨f,mem,all⟩
    refine ⟨f,mem,fun t ht => all (.term t) (List.mem_append_left _ (List.mem_map.mpr ⟨_,ht,rfl⟩)),?_⟩
    obtain ⟨w,hit,inDoc⟩ := all (.expansion last) (List.mem_append_right _ (by simp))
    exact ⟨w,inDoc,(expanded_iff ..).mp hit |>.2⟩
  · rintro ⟨f,mem,exactTerms,w,inDoc,pre⟩
    refine ⟨f,mem,?_⟩
    intro c hc
    rcases List.mem_append.mp hc with term | tail
    · obtain ⟨t,ht,rfl⟩ := List.mem_map.mp term
      exact exactTerms t ht
    · have eq := List.mem_singleton.mp tail
      subst c
      exact ⟨w,(expanded_iff ..).mpr ⟨consistent f mem w inDoc,pre⟩,inDoc⟩

end Kasumi.TextPrefix
