import Kasumi.TextPrefix
import Kasumi.TextMatchesTerms
import Kasumi.RequestWire

/-! Feed the Kasumi byte automaton's accepted UTF-8 words into the expansion
loops over a single analyzed prefix query. The input dictionary of each
segment belongs to the selected generation. The external FST enumerator is
assumed to traverse that dictionary using the supplied automaton. -/
namespace Kasumi.PrefixDictionary
open TextExpansionSet (Entry)
open RequestWire (utf8)

abbrev Dictionary := TextMatchesTerms.Dictionary

def expand (initial : List String) (last : String) (fields : Nat) (segments : List Nat)
    (dict : Dictionary) :=
  TextMatchesTerms.search [initial ++ [last]] fields segments dict

/-- Slot f belongs to field f of the final token in the only prefix
tokenization. The earlier exact tokens allocate no expansion slots. -/
theorem slot_order (earlier fields : Nat) :
    TextExpansion.Source.slots .prefix [earlier+1] fields =
      (List.range fields).map (fun f => (0, earlier, f)) := by
  simp only [TextExpansion.Source.slots,List.zipIdx_cons,List.zipIdx_nil,List.flatMap_cons,
    List.flatMap_nil,List.append_nil,List.range_succ,List.flatMap_append]
  simp only [Bool.false_or,Bool.true_and,beq_self_eq_true,
    show (TextExpansion.Source.Mode.prefix == .fuzzy) = false from rfl,if_true]
  have empty : (List.range earlier).flatMap (fun i =>
      if i+1 == earlier+1 then (List.range fields).map (fun f => (0,i,f)) else []) = [] := by
    apply List.flatMap_eq_nil_iff.mpr
    intro i hi
    have diff : i ≠ earlier := Nat.ne_of_lt (List.mem_range.mp hi)
    simp [diff]
  simpa using congrArg (· ++ (List.range fields).map (fun f => (0,earlier,f))) empty

theorem retained (initial : List String) (last : String) (fields : Nat) (segments : List Nat)
    (dict : Dictionary) (out : List Entry) (n field : Nat) (word : String)
    (success : expand initial last fields segments dict = some (out,n)) :
    (field,word) ∈ out ↔ field < fields ∧ utf8 last <+: utf8 word ∧
      ∃ shard count segment, segments[shard]? = some count ∧ segment < count ∧
        word ∈ dict shard field segment := by
  rw [TextMatchesTerms.member_iff _ _ _ _ _ _ _ _ success]
  have plan : TextMatchesTerms.plan [initial ++ [last]] fields =
      (List.range fields).map (fun f => (0,initial.length,f)) := by
    simpa [TextMatchesTerms.plan] using slot_order initial.length fields
  constructor
  · rintro ⟨alt,term,f,tokens,needle,pos,tokenized,indexed,_len,_bounds,prefixBytes,found⟩
    have ok : field < fields := by
      obtain ⟨size,_⟩ := List.getElem?_eq_some_iff.mp pos
      simpa [plan] using size
    have expected : (TextMatchesTerms.plan [initial ++ [last]] fields)[field]? =
        some (0,initial.length,field) := by simp [plan,List.getElem?_range ok]
    rw [expected] at pos
    cases pos
    cases tokenized
    have elem : (initial ++ [last])[initial.length]? = some last := by simp
    rw [elem] at indexed
    cases indexed
    exact ⟨ok,prefixBytes,found⟩
  · rintro ⟨ok,pre,found⟩
    exact ⟨0,initial.length,field,initial ++ [last],last,by simp [plan,List.getElem?_range ok],
      rfl,by simp,by simp,ok,pre,found⟩

def occurs (segments : List Nat) (dict : Dictionary) (field : Nat) (word : String) : Prop :=
  ∃ shard count segment, segments[shard]? = some count ∧ segment < count ∧ word ∈ dict shard field segment

def hitsDocument (out : List Entry) (fields : Nat) (initial : List String)
    (posted : Nat → List String) : Bool :=
  (List.range fields).any fun f =>
    initial.all (fun t => (posted f).contains t) && (posted f).any (fun t => out.contains (f,t))

/-- The prefix disjunction searches each returned spelling on its own field.
With coherent postings, the complete expanded plan admits exactly documents
with all exact terms and the final prefix on a common surface field. -/
theorem document_matches (initial : List String) (last : String) (fields : Nat) (segments : List Nat)
    (dict : Dictionary) (out : List Entry) (n : Nat) (posted : Nat → List String)
    (valid : ∀ f, f < fields → ∀ w ∈ posted f, occurs segments dict f w)
    (success : expand initial last fields segments dict = some (out,n)) :
    hitsDocument out fields initial posted = true ↔
      ∃ f, f < fields ∧ (∀ t ∈ initial, t ∈ posted f) ∧ ∃ w ∈ posted f, utf8 last <+: utf8 w := by
  simp only [hitsDocument, List.any_eq_true, List.mem_range, Bool.and_eq_true,
    List.all_eq_true,List.contains_iff_mem]
  constructor
  · rintro ⟨f,bound,exactTerms,w,postedW,kept⟩
    exact ⟨f,bound,exactTerms,w,postedW,((retained initial last fields segments dict out n f w success).mp kept).2.1⟩
  · rintro ⟨f,bound,exactTerms,w,postedW,pre⟩
    exact ⟨f,bound,exactTerms,w,postedW,(retained initial last fields segments dict out n f w success).mpr
      ⟨bound,pre,valid f bound w postedW⟩⟩

end Kasumi.PrefixDictionary
