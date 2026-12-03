import Kasumi.PrefixExchange
import Kasumi.TextMatches

/-! Unfiltered, full-document, default-rank prefix queries over a selected
directory generation. Before physical scoring, the Rust executor requires
its global posting-work gate to pass, including repeated term occurrences
and the 8× candidate limit (see Kasumi.TextPostings). Tokenization, dictionary
traversal, storage reads, workspace and query release are external.
The externally supplied physical postings and score
bits describe this particular analyzed request. The source supplies immutable
live versions and bodies. Bodies in the logical suffix need not be hydrated
until read. Actual Rust retains the ordered IDs and scores. -/
namespace Kasumi.ScoredPrefixExchange
open QuerySdk
open QuerySdk.Rank (Candidate)
open TextMatches (Step Hit)
open TextExpansionSet (Entry)
abbrev Bits := ResponseWire.Float32Bits

structure Physical where
  row : TextMatches.Row Bits
  posted : Nat → List String

structure Generation (A : Type) where
  fields : Nat
  segments : List Nat
  dict : PrefixDictionary.Dictionary
  physical : List Physical
  archived : String → Bool
  live : String → Option (UInt64 × A)

abbrev Drive := TextMatches.Scorer Bits

def termSet (terms : List Entry) (field : Nat) (word : String) : Prop := (field,word) ∈ terms

def coherent (s : Generation A) : Prop :=
  ∀ p ∈ s.physical, ∀ f, f < s.fields → ∀ w ∈ p.posted f,
    PrefixDictionary.occurs s.segments s.dict f w

/-- The third-party scorer enumerates the physical posting matches. This
does not assume stored identity, liveness, score-map entries or page rows. -/
def covers (s : Generation A) (initial : List String) (last : String) (drive : Drive) : Prop :=
  ∀ terms count, PrefixDictionary.expand initial last s.fields s.segments s.dict = some (terms,count) →
    ∀ row, .row row ∈ drive (termSet terms) ↔ ∃ p ∈ s.physical, p.row = row ∧
    PrefixDictionary.hitsDocument terms s.fields initial p.posted = true

def current (s : Generation A) : TextMatches.Current :=
  TextMatches.directory s.archived (fun id => (s.live id).map Prod.fst)

def materialize (s : Generation A) (hit : Hit Bits) : Option (Candidate A) :=
  (s.live hit.1).map fun (v,body) => ⟨hit.1,v,body,some hit.2⟩

def candidates (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (cap : Nat) : Except TextMatches.Failure (List (Candidate A)) :=
  match PrefixDictionary.expand initial last s.fields s.segments s.dict with
  | none => .error .expansionBudget
  | some (terms,_) =>
    match TextMatches.scores cap (current s) (drive (termSet terms)) with
    | .error e => .error e
    | .ok hits => .ok (hits.filterMap (materialize s))

def pack (s : Generation A) (initial : List String) (last : String) (drive : Drive) (cap : Nat)
    (measure : Candidate A → Nat) (budget bound : Nat) : Option (List (Candidate A) × List (Candidate A)) := do
  let cs ← (candidates s initial last drive cap).toOption
  QueryApi.Source.pack measure true budget bound (Rank.ranked cs)

def matchesRow (s : Generation A) (initial : List String) (last : String) (p : Physical) : Prop :=
  ∃ f, f < s.fields ∧ (∀ exactTerm ∈ initial, exactTerm ∈ p.posted f) ∧
    ∃ w ∈ p.posted f, RequestWire.utf8 last <+: RequestWire.utf8 w

/-- Eligibility refers only to a physical row and the selected source. -/
def eligible (s : Generation A) (initial : List String) (last : String)
    (id : String) (v : UInt64) (body : A) (score : Bits) : Prop :=
  s.archived id = false ∧ s.live id = some (v,body) ∧ Get.validName id = true ∧
    ∃ p ∈ s.physical, matchesRow s initial last p ∧ p.row.cancelled = false ∧
      p.row.deleted = false ∧ p.row.score = score ∧ ∃ record, p.row.record = some record ∧
        record.ids = [some id] ∧ record.versions = [some v]

private theorem lookup_mem (hits : List (Hit Bits)) (id : String) (score : Bits)
    (unique : (hits.map Prod.fst).Nodup) :
    hits.lookup id = some score ↔ (id,score) ∈ hits := by
  induction hits with
  | nil => simp
  | cons head tail ih =>
    obtain ⟨key,val⟩ := head
    simp only [List.map_cons,List.nodup_cons] at unique
    by_cases same : id = key
    · subst key
      have absent : (id,score) ∉ tail := fun mem => unique.1 (List.mem_map.mpr ⟨(id,score),mem,rfl⟩)
      simp [absent,eq_comm]
    · have ne : (id == key) = false := beq_eq_false_iff_ne.mpr same
      simpa [List.lookup_cons,ne,same] using ih unique.2

private theorem emitted (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (coh : coherent s) (faithful : covers s initial last drive) (terms : List Entry) (n : Nat)
    (ex : PrefixDictionary.expand initial last s.fields s.segments s.dict = some (terms,n))
    (row : TextMatches.Row Bits) :
    .row row ∈ drive (termSet terms) ↔ ∃ p ∈ s.physical, p.row = row ∧ matchesRow s initial last p := by
  rw [faithful terms n ex row]
  constructor
  · rintro ⟨p,mem,eq,m⟩
    exact ⟨p,mem,eq,(PrefixDictionary.document_matches _ _ _ _ _ _ _ _ (coh p mem) ex).1 m⟩
  · rintro ⟨p,mem,eq,m⟩
    exact ⟨p,mem,eq,(PrefixDictionary.document_matches _ _ _ _ _ _ _ _ (coh p mem) ex).2 m⟩

private theorem hit_exact (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (coh : coherent s) (faithful : covers s initial last drive) (terms : List Entry) (n cap : Nat)
    (ex : PrefixDictionary.expand initial last s.fields s.segments s.dict = some (terms,n))
    (hits : List (Hit Bits)) (scored : TextMatches.scores cap (current s) (drive (termSet terms)) = .ok hits)
    (id : String) (bits : Bits) :
    (id,bits) ∈ hits ↔ ∃ v body, eligible s initial last id v body bits := by
  obtain ⟨_,_,unique,eq⟩ := (TextMatches.map_exact cap _ hits).1 scored
  rw [← lookup_mem hits id bits (eq ▸ unique),TextMatches.lookup_exact _ _ _ _ scored]
  constructor
  · rintro ⟨row,atRow,stopped,deleted,score,record,v,stored,ids,valid,versions,cur⟩
    obtain ⟨p,mem,rfl,matched⟩ := (emitted s initial last drive coh faithful _ _ ex row).1 atRow
    obtain ⟨archive,live⟩ := (TextMatches.directory_current ..).1 cur
    obtain ⟨⟨version,b⟩,present,ver⟩ := Option.map_eq_some_iff.mp live
    cases ver
    exact ⟨version,b,archive,present,valid,p,mem,matched,stopped,deleted,score.symm,record,stored,ids,versions⟩
  · rintro ⟨v,b,archive,live,valid,p,mem,matched,stopped,deleted,score,record,stored,ids,versions⟩
    refine ⟨p.row,(emitted s initial last drive coh faithful _ _ ex p.row).2 ⟨p,mem,rfl,matched⟩,
      stopped,deleted,score.symm,record,v,stored,ids,valid,versions,?_⟩
    exact (TextMatches.directory_current ..).2 ⟨archive,by simp [live]⟩

private theorem materialized_ids (s : Generation A) (hits : List (Hit Bits))
    (present : ∀ h ∈ hits, ∃ v b, s.live h.1 = some (v,b)) :
    (hits.filterMap (materialize s)).map (·.id) = hits.map Prod.fst := by
  induction hits with
  | nil => rfl
  | cons h t ih =>
    obtain ⟨v,b,hb⟩ := present h (by simp)
    have tail := ih (fun h hm => present h (by simp [hm]))
    simp only [List.filterMap_cons]
    rw [show materialize s h = some ⟨h.1,v,b,some h.2⟩ by simp [materialize,hb]]
    simp [tail]

theorem candidates_exact (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (coh : coherent s) (faithful : covers s initial last drive) (cap : Nat)
    (cs : List (Candidate A)) (ok : candidates s initial last drive cap = .ok cs) :
    (cs.map (·.id)).Nodup ∧ ∀ c, c ∈ cs ↔ ∃ bits,
      c.body.2 = some bits ∧ eligible s initial last c.id c.version c.body.1 bits := by
  cases ex : PrefixDictionary.expand initial last s.fields s.segments s.dict with
  | none => simp [candidates,ex] at ok
  | some pair =>
    rcases pair with ⟨terms,n⟩
    cases scored : TextMatches.scores cap (current s) (drive (termSet terms)) with
    | error why => simp [candidates,ex,scored] at ok
    | ok hits =>
      simp [candidates,ex,scored] at ok
      subst cs
      have included := hit_exact s initial last drive coh faithful terms n cap ex hits scored
      obtain ⟨_,_,unique,eq⟩ := (TextMatches.map_exact cap _ hits).1 scored
      have available : ∀ h ∈ hits, ∃ v b, s.live h.1 = some (v,b) := by
        rintro ⟨id,bits⟩ mem
        obtain ⟨v,b,_,live,_⟩ := (included id bits).1 mem
        exact ⟨v,b,live⟩
      refine ⟨?_,?_⟩
      · rw [materialized_ids s hits available,eq]
        exact unique
      · intro c
        rw [List.mem_filterMap]
        constructor
        · rintro ⟨⟨id,bits⟩,mem,produced⟩
          obtain ⟨v,b,elig⟩ := (included id bits).1 mem
          have live := elig.2.1
          simp [materialize,live] at produced
          subst c
          exact ⟨bits,rfl,elig⟩
        · rintro ⟨bits,score,elig⟩
          refine ⟨(c.id,bits),(included ..).2 ⟨c.version,c.body.1,elig⟩,?_⟩
          have live := elig.2.1
          obtain ⟨id,v,b,sc⟩ := c
          simp_all [materialize]

theorem page_exact (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (coh : coherent s) (faithful : covers s initial last drive) (cap : Nat)
    (measure : Candidate A → Nat) (budget limit : Nat)
    (out rest : List (Candidate A)) (done_ : pack s initial last drive cap measure budget limit = some (out,rest)) :
    ((out ++ rest).map (·.id)).Nodup ∧
    (out ++ rest).Pairwise (TextRank.relation (·.id) (·.body.2)) ∧
    (∀ c, c ∈ out ++ rest ↔ ∃ bits, c.body.2 = some bits ∧
       eligible s initial last c.id c.version c.body.1 bits) ∧
    out.length ≤ limit ∧ QueryApi.charge measure true out ≤ budget ∧
    ∀ r rs, rest = r::rs → out.length < limit → budget < QueryApi.charge measure true (out ++ [r]) := by
  cases ok : candidates s initial last drive cap with
  | error e => simp [pack,ok,Except.toOption] at done_
  | ok cs =>
    have split : QueryApi.Source.pack measure true budget limit (Rank.ranked cs) = some (out,rest) := by
      simpa [pack,ok,Except.toOption] using done_
    obtain ⟨allRows,bound,bytes,maximal⟩ := Rank.maximal _ _ _ _ _ _ _ split
    obtain ⟨perm,order⟩ := TextRank.rank_order (·.id) (·.body.2) cs
    change (Rank.ranked cs).Perm cs at perm
    change (Rank.ranked cs).Pairwise _ at order
    obtain ⟨unique,members⟩ := candidates_exact s initial last drive coh faithful cap cs ok
    rw [← allRows] at perm order
    exact ⟨(perm.map (·.id)).nodup_iff.mpr unique,order,fun c => perm.mem_iff.trans (members c),bound,bytes,maximal⟩

set_option maxHeartbeats 700000 in
/-- Produce the page and suffix from input-side bounds without providing
a match map, candidate list, packed split or page result. The last premise
is a sufficient size bound on eligible rows, including the highest-ranked.
Any physical posting/scorer failure is reflected in the ordered events. -/
theorem page_exists (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (coh : coherent s) (faithful : covers s initial last drive) (cap : Nat)
    (measure : Candidate A → Nat) (budget n : Nat)
    (fits : TextExpansion.Fits
      (TextMatchesTerms.dictionaryEntries [initial ++ [last]] s.fields s.segments s.dict))
    (admit : ∀ terms count, PrefixDictionary.expand initial last s.fields s.segments s.dict = some (terms,count) →
      let events := (drive (termSet terms)).map (TextMatches.emit (current s))
      TextMatches.readable events ∧ (TextMatches.admitted events).length ≤ cap ∧
        ((TextMatches.admitted events).map Prod.fst).Nodup)
    (rowFits : ∀ (c : Candidate A) bits, c.body.2 = some bits →
      eligible s initial last c.id c.version c.body.1 bits → measure c ≤ budget) :
    ∃ out rest, pack s initial last drive cap measure budget (n+1) = some (out,rest) := by
  let alternatives := [initial ++ [last]]
  let input := TextMatchesTerms.dictionaryEntries alternatives s.fields s.segments s.dict
  change input.eraseDups.length ≤ 256 ∧ ∀ slot,
    ((input.filter (fun e => e.1 == slot)).map Prod.snd).eraseDups.length ≤ 64 at fits
  have success := (TextMatchesTerms.success_iff alternatives s.fields s.segments s.dict).2 fits
  change (PrefixDictionary.expand initial last s.fields s.segments s.dict).isSome = true at success
  obtain ⟨pair,ex⟩ := Option.isSome_iff_exists.mp success
  obtain ⟨terms,count⟩ := pair
  let events := (drive (termSet terms)).map (TextMatches.emit (current s))
  obtain ⟨readable,bounded,unique⟩ := admit terms count ex
  let hits : List (Hit Bits) := TextMatches.admitted events
  have scored : TextMatches.scores cap (current s) (drive (termSet terms)) = .ok hits := by
    change TextMatches.collect cap [] events = .ok hits
    exact (TextMatches.map_exact cap events hits).2 ⟨readable,bounded,unique,rfl⟩
  let cs : List (Candidate A) := hits.filterMap (materialize s)
  have resolved : candidates s initial last drive cap = .ok cs := by
    simp only [candidates,ex,scored,cs]
  obtain ⟨_,members⟩ := candidates_exact s initial last drive coh faithful cap cs resolved
  have perm : (Rank.ranked cs).Perm cs :=
    (TextRank.rank_order (fun x : Candidate A => x.id) (fun x : Candidate A => x.body.2) cs).1
  have topFits : ∀ x xs, Rank.ranked cs = x :: xs → measure x ≤ budget := by
    intro x xs first
    have xmem : x ∈ Rank.ranked cs := by rw [first]; exact List.mem_cons_self
    obtain ⟨bits,score,elig⟩ := (members x).1 (perm.mem_iff.mp xmem)
    exact rowFits x bits score elig
  obtain ⟨split,packed⟩ := (Rank.pack_exists measure (Rank.ranked cs) budget n).2 topFits
  obtain ⟨out,rest⟩ := split
  refine ⟨out,rest,?_⟩
  unfold pack
  rw [resolved]
  exact packed

open RequestWire (Bytes)

/-- The analyzer and Tantivy scorer are for a single prepared request. The
query bytes are checked by the separately supplied analyzer/parser. -/
def resolver (s : Generation A) (parse : Bytes → Option (List String × String)) (drive : Drive)
    (cap : Nat) (arg : Bytes) : Option (List (Candidate A)) := do
  let (initial,last) ← parse arg
  (candidates s initial last drive cap).toOption

/-- The actual computed split also feeds the native response codec and SDK
decoder. The wire size, decoder field checks, cursor issuer, body round-trip,
transport delivery and release are the same boundaries as ranked_exchange. -/
theorem native_page (s : Generation A) (initial : List String) (last : String) (drive : Drive)
    (cap : Nat) (parse : Bytes → Option (List String × String)) (arg : Bytes)
    (parsed : parse arg = some (initial,last))
    (placement : Native.Placement) (auth : ApiEntry.Auth) (headers : List Bytes) (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (SdkRoutes.entry .prepare_query).path) headers = .ok ())
    (headersFit : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (SdkRoutes.entry .prepare_query).path) = false)
    (measure : Candidate A → Nat) (budget limit : Nat) (out rest : List (Candidate A))
    (packed : pack s initial last drive cap measure budget limit = some (out,rest))
    (rev : UInt64) (issue : List (Candidate A) → String) (enc : A → Bytes) (read : Bytes → Option A)
    (l : Limits) (sl : Option UInt64) (cost : TokenCost) (scan : Bytes → Bool) (i o : Nat) :
    let p := Rank.page rev issue out rest
    let coded := encodePage enc p
    (RequestWire.encode .bytes arg).length ≤ i → (RequestWire.encode .bytes arg).length < 2^32 →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length ≤ o →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length < 2^32 →
    (∀ r ∈ coded.rows, required r l.maxString) → (∀ r ∈ p.rows, read (enc r.body) = some r.body) →
    Passes l sl none cost scan coded →
    SdkRoutes.delivered .prepare_query placement .data auth headers lengths (fun cmd =>
      if cmd = (SdkRoutes.entry .prepare_query).command then
        SdkReadExchange.literal .bytes .QueryResponse
          (Rank.handler (resolver s parse drive cap) measure budget limit rev issue enc) i o arg (decode l sl none cost scan read)
      else none) = .dispatched (some (some p)) := by
  intro p coded inLimit inSize outLimit outSize req roundtrip passed
  cases ok : candidates s initial last drive cap with
  | error e => simp [pack,ok,Except.toOption] at packed
  | ok cs =>
    have selected : resolver s parse drive cap arg = some cs := by simp [resolver,parsed,ok,Except.toOption]
    have split : QueryApi.Source.pack measure true budget limit (Rank.ranked cs) = some (out,rest) := by
      simpa [pack,ok,Except.toOption] using packed
    obtain ⟨_,_,_,_,_,_,_,delivered⟩ :=
      Rank.ranked_exchange placement auth headers lengths authorized headersFit _ arg cs selected measure budget limit
        out rest split rev issue enc read l sl cost scan i o inLimit inSize outLimit outSize req roundtrip passed
    exact delivered

end Kasumi.ScoredPrefixExchange
