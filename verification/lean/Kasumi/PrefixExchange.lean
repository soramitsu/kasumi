import Kasumi.PrefixDictionary
import Kasumi.QuerySdkRank

/-! Native prefix search over a selected text generation, followed by ranked
page construction, framing and bounded SDK decode. The document source
supplies live hydrated documents, surface postings and the scorer's bits.
This fresh full-document row query has default sorting and no structured filter.
The proof assumes complete live inputs, successful posting-work and candidate
checks, tokenization, and the database's release gates. -/
namespace Kasumi.PrefixExchange
open QuerySdk
open QuerySdk.Rank (Candidate)
open RequestWire (Bytes utf8)

structure Index (A : Type) where
  fields : Nat
  segments : List Nat
  dictionary : PrefixDictionary.Dictionary
  rows : List (Candidate A)
  posted : Candidate A → Nat → List String

def coherent (s : Index A) : Prop :=
  ∀ r ∈ s.rows, ∀ f, f < s.fields → ∀ w ∈ s.posted r f, PrefixDictionary.occurs s.segments s.dictionary f w

/-- Document-side specification, independent of term expansion and its slots. -/
def satisfies (s : Index A) (initial : List String) (last : String) (r : Candidate A) : Bool :=
  (List.range s.fields).any fun f => initial.all (fun t => (s.posted r f).contains t) &&
    (s.posted r f).any (fun word => (utf8 last).isPrefixOf (utf8 word))

def resolve (s : Index A) (parse : Bytes → Option (List String × String)) (arg : Bytes) := do
  let (initial,last) ← parse arg
  let (terms,_) ← PrefixDictionary.expand initial last s.fields s.segments s.dictionary
  return s.rows.filter (fun r => PrefixDictionary.hitsDocument terms s.fields initial (s.posted r))

open Classical in
theorem exact_selection (s : Index A) (valid : coherent s) (parse : Bytes → Option (List String × String))
    (arg : Bytes) (initial : List String) (last : String) (decoded : parse arg = some (initial,last)) :
    let es := TextMatchesTerms.dictionaryEntries [initial ++ [last]] s.fields s.segments s.dictionary
    resolve s parse arg =
      if es.eraseDups.length ≤ 256 ∧ ∀ slot,
          ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64 then
        some (s.rows.filter (satisfies s initial last))
      else none := by
  intro es
  have fits := TextMatchesTerms.success_iff [initial ++ [last]] s.fields s.segments s.dictionary
  dsimp only at fits
  change (PrefixDictionary.expand initial last s.fields s.segments s.dictionary).isSome = true ↔
    es.eraseDups.length ≤ 256 ∧ ∀ slot, _ at fits
  split <;> rename_i h
  · obtain ⟨⟨terms,count⟩,computed⟩ := Option.isSome_iff_exists.mp (fits.mpr h)
    simp [resolve,decoded,computed]
    apply List.filter_congr
    intro r row
    apply Bool.eq_iff_iff.mpr
    rw [PrefixDictionary.document_matches _ _ _ _ _ _ _ _ (valid r row) computed]
    simp only [satisfies,List.any_eq_true,List.mem_range,Bool.and_eq_true,List.all_eq_true,
      List.contains_iff_mem,List.isPrefixOf_iff_prefix]
  · have failed : PrefixDictionary.expand initial last s.fields s.segments s.dictionary = none := by
      apply Option.not_isSome_iff_eq_none.mp
      intro success
      exact h (fits.mp success)
    simp [resolve,decoded,failed]

open Classical in
/-- For any positive page count the expansion and page-packing stages succeed
exactly when the term expansion fits and the highest-ranked match fits.
An empty result satisfies the row-size condition for every byte budget. -/
theorem has_page_iff (s : Index A) (valid : coherent s) (parse : Bytes → Option (List String × String))
    (arg : Bytes) (initial : List String) (last : String) (parsed : parse arg = some (initial,last))
    (measure : Candidate A → Nat) (budget n : Nat) (rev : UInt64)
    (issue : List (Candidate A) → String) (enc : A → Bytes) :
    let es := TextMatchesTerms.dictionaryEntries [initial ++ [last]] s.fields s.segments s.dictionary
    let rows := Rank.ranked (s.rows.filter (satisfies s initial last))
    (∃ p, Rank.handler (resolve s parse) measure budget (n+1) rev issue enc arg = .ok p) ↔
      (es.eraseDups.length ≤ 256 ∧ ∀ slot,
        ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64) ∧
      ∀ x xs, rows = x :: xs → measure x ≤ budget := by
  intro es rows
  let fits := es.eraseDups.length ≤ 256 ∧ ∀ slot,
    ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64
  have selected := exact_selection s valid parse arg initial last parsed
  change resolve s parse arg = (if fits then _ else none) at selected
  by_cases within : fits
  · rw [if_pos within] at selected
    constructor
    · rintro ⟨p,produced⟩
      refine ⟨within,(Rank.pack_exists measure rows budget n).mp ?_⟩
      cases packed : QueryApi.Source.pack measure true budget (n+1) rows with
      | some pair => exact ⟨pair,rfl⟩
      | none =>
        change QueryApi.Source.pack measure true budget (n+1) (Rank.ranked _) = none at packed
        simp [Rank.handler,selected,packed] at produced
    · rintro ⟨_,first⟩
      obtain ⟨⟨out,rest⟩,packed⟩ := (Rank.pack_exists measure rows budget n).mpr first
      change QueryApi.Source.pack measure true budget (n+1) (Rank.ranked _) = some (out,rest) at packed
      exact ⟨_,by simp [Rank.handler,selected,packed]; rfl⟩
  · rw [if_neg within] at selected
    constructor
    · rintro ⟨p,produced⟩
      simp [Rank.handler,selected] at produced
    · exact fun h => (within h.1).elim

/-- For an analyzed request within both expansion budgets, compute selection
from the segment dictionaries and the current postings. Rank the selected
documents, emit the byte-bounded page, and observe its actual native SDK
decode. Candidate scores, the cursor issuer, and the JSON read/scan remain
inputs. The returned suffix is exactly the uncopied part of this ranking. -/
theorem native_prefix (s : Index A) (valid : coherent s)
    (parse : Bytes → Option (List String × String)) (arg : Bytes) (initial : List String) (last : String)
    (parsed : parse arg = some (initial,last))
    (placement : Native.Placement) (auth : ApiEntry.Auth) (hs : List Bytes) (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (SdkRoutes.entry .prepare_query).path) hs = .ok ())
    (headersFit : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (SdkRoutes.entry .prepare_query).path) = false)
    (measure : Candidate A → Nat) (budget bound : Nat) (out rest : List (Candidate A))
    (rev : UInt64) (issue : List (Candidate A) → String) (enc : A → Bytes) (read : Bytes → Option A)
    (l : Limits) (sl : Option UInt64) (cost : TokenCost) (scan : Bytes → Bool) (i o : Nat) :
    let es := TextMatchesTerms.dictionaryEntries [initial ++ [last]] s.fields s.segments s.dictionary
    let candidates := s.rows.filter (satisfies s initial last)
    let p := Rank.page rev issue out rest
    let coded := encodePage enc p
    es.eraseDups.length ≤ 256 →
    (∀ slot, ((es.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64) →
    QueryApi.Source.pack measure true budget bound (Rank.ranked candidates) = some (out,rest) →
    (RequestWire.encode .bytes arg).length ≤ i → (RequestWire.encode .bytes arg).length < 2^32 →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length ≤ o →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length < 2^32 →
    (∀ r ∈ coded.rows, required r l.maxString) → (∀ r ∈ p.rows, read (enc r.body) = some r.body) →
    Passes l sl none cost scan coded →
    (out ++ rest).Perm candidates ∧ (out ++ rest).Pairwise (TextRank.relation (·.id) (·.body.2)) ∧
    (∀ r rs, rest = r::rs → out.length < bound → budget < QueryApi.charge measure true (out ++ [r])) ∧
    SdkRoutes.delivered .prepare_query placement .data auth hs lengths (fun cmd =>
      if cmd = (SdkRoutes.entry .prepare_query).command then
        SdkReadExchange.literal .bytes .QueryResponse
          (Rank.handler (resolve s parse) measure budget bound rev issue enc) i o arg (decode l sl none cost scan read)
      else none) = .dispatched (some (some p)) := by
  intro es candidates p coded total slots packed inputLimit inputSize outputLimit outputSize requiredRows literal passes
  have selected : resolve s parse arg = some candidates := by
    rw [exact_selection s valid parse arg initial last parsed, if_pos ⟨total,slots⟩]
  obtain ⟨_,_,perm,ordered,_,_,maximal,observed⟩ :=
    Rank.ranked_exchange placement auth hs lengths authorized headersFit _ arg candidates selected measure budget bound
      out rest packed rev issue enc read l sl cost scan i o inputLimit inputSize outputLimit outputSize requiredRows literal passes
  exact ⟨perm,ordered,maximal,observed⟩

end Kasumi.PrefixExchange
