import Kasumi.QuerySdk
import Kasumi.TextRank

/-! Fresh native row search with no explicit sort, projection, or aggregates.
The selected document bodies and optional score bit patterns are input after
text analysis, candidate selection and hydration. The public SDK receives the
ranked prefix admitted by the server row and byte bounds. -/
namespace Kasumi.QuerySdk.Rank
open RequestWire (Bytes)

abbrev Candidate (A : Type) := QueryApi.Source.Row (A × Option ResponseWire.Float32Bits)

def ranked (xs : List (Candidate A)) : List (Candidate A) :=
  OrderedQueryApi.Heap.sort (TextRank.before (·.id) (·.body.2)) xs

def returned (r : Candidate A) : Row A := ⟨r.id,r.version,r.body.1,r.body.2⟩

def page (rev : UInt64) (token : List (Candidate A) → String)
    (out rest : List (Candidate A)) : Page A :=
  ⟨rev,out.map returned,if rest.isEmpty then none else some (token rest)⟩

/-- A typed refusal on an overlarge first row is represented by none.
At a successful split the next row would exceed the remaining bytes
whenever the page still has room under its count limit. -/
theorem maximal (size : QueryApi.Source.Row A → Nat) (first : Bool) (budget bound : Nat)
    (input out rest : List (QueryApi.Source.Row A))
    (packed : QueryApi.Source.pack size first budget bound input = some (out,rest)) :
    out ++ rest = input ∧ out.length ≤ bound ∧ QueryApi.charge size first out ≤ budget ∧
    ∀ r rs, rest = r::rs → out.length < bound → budget < QueryApi.charge size first (out ++ [r]) := by
  induction bound generalizing input out rest budget first with
  | zero =>
    simp only [QueryApi.Source.pack,Option.some.injEq,Prod.mk.injEq] at packed
    obtain ⟨rfl,rfl⟩ := packed
    simp [QueryApi.charge]
  | succ n ih =>
    cases input with
    | nil =>
      simp only [QueryApi.Source.pack,Option.some.injEq,Prod.mk.injEq] at packed
      obtain ⟨rfl,rfl⟩ := packed
      simp [QueryApi.charge]
    | cons x xs =>
      by_cases over : budget < size x + (if first then 0 else 1)
      · simp only [QueryApi.Source.pack,if_pos over] at packed
        cases first with
        | true => contradiction
        | false =>
          have eq : ([],x::xs) = (out,rest) := Option.some.inj packed
          cases eq
          refine ⟨rfl,Nat.zero_le _,Nat.zero_le _,?_⟩
          intro _ _ same _
          cases same
          simpa [QueryApi.charge] using over
      · simp only [QueryApi.Source.pack,if_neg over,Option.map_eq_some_iff] at packed
        obtain ⟨⟨p,s⟩,sub,eq⟩ := packed
        cases eq
        obtain ⟨split, count, bytes, cutoff⟩ := ih _ _ _ _ _ sub
        refine ⟨by simp [split],by simp [count],?_,?_⟩
        · simp only [QueryApi.charge]; omega
        · intro r rs suffix room
          have more := cutoff r rs suffix (by simpa using room)
          simp only [List.cons_append,QueryApi.charge]
          omega

private theorem pack_tail (size : QueryApi.Source.Row A → Nat) (rows : List (QueryApi.Source.Row A))
    (budget bound : Nat) : ∃ split, QueryApi.Source.pack size false budget bound rows = some split := by
  induction bound generalizing budget rows with
  | zero => exact ⟨_,rfl⟩
  | succ n ih =>
    cases rows with
    | nil => exact ⟨_,rfl⟩
    | cons x xs =>
      by_cases over : size x + 1 > budget
      · simp [QueryApi.Source.pack,over]
      · obtain ⟨⟨out,rest⟩,h⟩ := ih xs (budget - (size x+1))
        exact ⟨(x::out,rest),by simp [QueryApi.Source.pack,over,h]⟩

/-- For a positive page limit precisely an over-budget first row prevents
packing. All subsequent count or byte stops produce a page and a suffix. -/
theorem pack_exists (size : QueryApi.Source.Row A → Nat) (rows : List (QueryApi.Source.Row A))
    (budget n : Nat) :
    (∃ split, QueryApi.Source.pack size true budget (n+1) rows = some split) ↔
      ∀ x xs, rows = x :: xs → size x ≤ budget := by
  cases rows with
  | nil => simp [QueryApi.Source.pack]
  | cons x xs =>
    by_cases fits : size x ≤ budget
    · obtain ⟨⟨out,rest⟩,h⟩ := pack_tail size xs (budget-size x) n
      simp [QueryApi.Source.pack, Nat.not_lt_of_ge fits,h,fits]
    · simp [QueryApi.Source.pack,Nat.lt_of_not_ge fits,fits]

def handler (resolve : Bytes → Option (List (Candidate A))) (measure : Candidate A → Nat)
    (budget bound : Nat) (rev : UInt64) (issue : List (Candidate A) → String) (enc : A → Bytes)
    (arg : Bytes) : Except Unit ResponseWire.QueryResponse := do
  let some candidates := resolve arg | throw ()
  let some (out,rest) := QueryApi.Source.pack measure true budget bound (ranked candidates) | throw ()
  return reply (encodePage enc (page rev issue out rest))

/-- Once ranked scores and documents have been resolved, sort, page, encode,
frame, dispatch and bounded SDK decoding preserve the first page and the exact
suffix bound to a cursor. This includes a short page stopped by bytes.
The count limit and byte charge are inclusive. -/
theorem ranked_exchange (placement : Native.Placement) (auth : ApiEntry.Auth)
    (headers : List Bytes) (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (SdkRoutes.entry .prepare_query).path) headers = .ok ())
    (headerFits : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (SdkRoutes.entry .prepare_query).path) = false)
    (resolve : Bytes → Option (List (Candidate A))) (arg : Bytes) (candidates : List (Candidate A))
    (selected : resolve arg = some candidates) (measure : Candidate A → Nat) (budget bound : Nat)
    (out rest : List (Candidate A)) (packed : QueryApi.Source.pack measure true budget bound (ranked candidates) = some (out,rest))
    (rev : UInt64) (issue : List (Candidate A) → String) (enc : A → Bytes) (read : Bytes → Option A)
    (l : Limits) (sl : Option UInt64) (tokens : TokenCost) (scan : Bytes → Bool) (i o : Nat) :
    let p := page rev issue out rest
    let coded := encodePage enc p
    (RequestWire.encode .bytes arg).length ≤ i → (RequestWire.encode .bytes arg).length < 2^32 →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length ≤ o →
    ((ResponseWire.codec .QueryResponse).enc (reply coded)).length < 2^32 →
    (∀ r ∈ coded.rows, required r l.maxString) → (∀ r ∈ p.rows, read (enc r.body) = some r.body) →
    Passes l sl none tokens scan coded →
    out = (ranked candidates).take out.length ∧ rest = (ranked candidates).drop out.length ∧
    (out ++ rest).Perm candidates ∧ (out ++ rest).Pairwise (TextRank.relation (·.id) (·.body.2)) ∧
    out.length ≤ bound ∧ QueryApi.charge measure true out ≤ budget ∧
    (∀ r rs, rest = r::rs → out.length < bound → budget < QueryApi.charge measure true (out ++ [r])) ∧
    SdkRoutes.delivered .prepare_query placement .data auth headers lengths (fun cmd =>
      if cmd = (SdkRoutes.entry .prepare_query).command then
        SdkReadExchange.literal .bytes .QueryResponse (handler resolve measure budget bound rev issue enc)
          i o arg (decode l sl none tokens scan read)
      else none) = .dispatched (some (some p)) := by
  intro p coded reqLimit reqSize respLimit respSize fields literal ok
  obtain ⟨split, count, bytes, cutoff⟩ := maximal _ _ _ _ _ _ _ packed
  obtain ⟨permutation, order⟩ := TextRank.rank_order (·.id) (·.body.2) candidates
  refine ⟨by rw [← split]; simp,by rw [← split]; simp,split ▸ permutation,split ▸ order,count,bytes,cutoff,?_⟩
  let run := handler resolve measure budget bound rev issue enc
  have sent : run arg = .ok (reply coded)  := by
    simp [run,handler,selected,packed,coded,p]
    rfl
  have native := native_page placement auth headers lengths authorized headerFits (fun _ => run)
    arg enc read p l sl none tokens scan i o sent reqLimit reqSize respLimit respSize fields literal
  rw [SdkRoutes.admitted _ _ _ _ _ _ _ rfl authorized headerFits] at native ⊢
  simpa [run,ok,coded] using native

end Kasumi.QuerySdk.Rank
