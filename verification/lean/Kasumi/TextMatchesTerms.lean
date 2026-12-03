import Kasumi.TextExpansion
import Kasumi.TextExpansionPlan
import Kasumi.TextPrefix

/-! Prefix-clause term input after analysis, successful UTF-8 decoding and
complete enumeration of the supplied shard dictionaries. The output is the
set of terms available for the prefix disjunction in the query tree. Posting
lookups and scorer output are external to this model. -/
namespace Kasumi.TextMatchesTerms

/-- The keys present in one shard, searched field and segment. -/
abbrev Dictionary := Nat → Nat → Nat → List String

def plan (alternatives : List (List String)) (fields : Nat) :=
  TextExpansion.Source.slots .prefix (alternatives.map List.length) fields

def bytes (s : String) := s.toUTF8.data.toList

private def accepts (needle word : String) : Bool :=
  TextPrefix.Source.accept (bytes needle)
    (TextPrefix.run (bytes needle) TextPrefix.Source.start (bytes word))

private theorem accepts_eq (needle word : String) :
    accepts needle word = (bytes needle).isPrefixOf (bytes word) := by
  apply Bool.eq_iff_iff.mpr
  exact (TextPrefix.accepts_iff ..).trans List.isPrefixOf_iff_prefix.symm

private def slotInput (alternatives : List (List String)) (fields slot : Nat) : Option (Nat × String) := do
  let (alt, term, field) ← (plan alternatives fields)[slot]?
  let tokens ← alternatives[alt]?
  let needle ← tokens[term]?
  return (field, needle)

private def stream (accept : String → String → Bool) (alternatives : List (List String))
    (fields : Nat) (dictionary : Dictionary) (p : TextExpansion.Visit) : List String :=
  match slotInput alternatives fields p.2.1 with
  | none => []
  | some (field, needle) => (dictionary p.1 field p.2.2).filter (accept needle)

def search (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : Dictionary) :=
  TextExpansion.search .prefix (alternatives.map List.length) fields segments
    (stream accepts alternatives fields dictionary)

/-- Reference input for the budget check, formed by ordinary list prefix
    tests on the strings' UTF-8 bytes. It retains repeated occurrences. -/
def dictionaryEntries (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : Dictionary) :=
  TextExpansion.entries (TextExpansion.Source.visits (plan alternatives fields).length segments)
    (stream (fun needle word => (bytes needle).isPrefixOf (bytes word)) alternatives fields dictionary)

/-- The expansion phase passes exactly when all slots together contain at most
    256 distinct slot/term pairs and each slot contains at most 64 words. -/
theorem success_iff (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : Dictionary) :
    (search alternatives fields segments dictionary).isSome = true ↔
      let es := dictionaryEntries alternatives fields segments dictionary
      es.eraseDups.length ≤ 256 ∧ ∀ slot,
        ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64 := by
  unfold search
  rw [show accepts = (fun needle word => (bytes needle).isPrefixOf (bytes word)) from funext
    (fun needle => funext (accepts_eq needle))]
  exact (TextExpansion.search_exact ..).1

/-- Across arbitrary shards and segments, a successful prefix expansion offers
    exactly the dictionary words whose UTF-8 bytes start with the final
    analyzed token for this slot's alternative and searched field. -/
theorem member_iff (alternatives : List (List String)) (fields : Nat) (segments : List Nat)
    (dictionary : Dictionary) (out : List TextExpansionSet.Entry) (n slot : Nat) (word : String)
    (ok : search alternatives fields segments dictionary = some (out, n)) :
    (slot, word) ∈ out ↔ ∃ alt term field tokens needle,
      (plan alternatives fields)[slot]? = some (alt, term, field) ∧
      alternatives[alt]? = some tokens ∧ tokens[term]? = some needle ∧
      tokens.length = term + 1 ∧ field < fields ∧ bytes needle <+: bytes word ∧
      ∃ shard count segment, segments[shard]? = some count ∧ segment < count ∧
        word ∈ dictionary shard field segment := by
  rw [TextExpansion.member_iff_stream _ _ _ _ _ _ _ _ _ ok]
  constructor
  · rintro ⟨_, shard, count, segment, validShard, validSegment, hit⟩
    cases p : (plan alternatives fields)[slot]? with
    | none => simp [stream, slotInput, p] at hit
    | some v =>
      obtain ⟨alt, term, field⟩ := v
      have selected := (TextExpansionPlan.prefix_slots ..).mp (List.mem_of_getElem? p)
      cases ts : alternatives[alt]? with
      | none => simp [stream, slotInput, p, ts] at hit
      | some tokens =>
        cases nt : tokens[term]? with
        | none => simp [stream, slotInput, p, ts, nt] at hit
        | some needle =>
          simp [stream, slotInput, p, ts, nt, accepts_eq] at hit
          refine ⟨alt, term, field, tokens, needle, rfl, ts, nt, ?_, selected.2, hit.2,
            shard, count, segment, validShard, validSegment, hit.1⟩
          simpa [ts] using selected.1
  · rintro ⟨alt, term, field, tokens, needle, p, ts, nt, _, _, pre,
      shard, count, segment, validShard, validSegment, inDict⟩
    refine ⟨(List.getElem?_eq_some_iff.mp p).1, shard, count, segment, validShard, validSegment, ?_⟩
    simp [stream, slotInput, p, ts, nt, accepts_eq, inDict, pre]

end Kasumi.TextMatchesTerms
