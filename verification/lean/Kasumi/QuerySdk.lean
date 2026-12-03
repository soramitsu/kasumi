import Kasumi.QuerySdkAdmission
import Kasumi.SdkRoutes
import Kasumi.MirApi

/-! Model of the bounded literal SDK on canonical native row-query pages.
Failure collapses to none at this observation point. The immutable field view
can be shared across both traversals. JSON scanning and literal interpretation
are supplied, and deadline and cancellation checks must continue to succeed. -/
namespace Kasumi.QuerySdk
open RequestWire (Bytes utf8)

structure Limits where
  maxRows : Nat
  maxString : Nat
  budget : Usage

def parsed (read : Bytes → Option A) (r : Row Bytes) : Option (Row A) :=
  (read r.body).map fun v => ⟨r.id,r.version,v,r.score⟩

def construct (rev : UInt64) (read : Bytes → Option A) : List String → List (Row Bytes) → Option (List (Row A))
  | _, [] => some []
  | seen, r :: rs => do
    guard (r.version ≤ rev && !seen.contains r.id)
    let value ← parsed read r
    return value :: (← construct rev read (r.id::seen) rs)

def Identities (rev : UInt64) (seen : List String) (rs : List (Row Bytes)) : Prop :=
  (rs.map Row.id).Nodup ∧ ∀ r ∈ rs, r.version ≤ rev ∧ r.id ∉ seen
instance (rev : UInt64) (seen : List String) (rs : List (Row Bytes)) :
    Decidable (Identities rev seen rs) := inferInstanceAs (Decidable (_ ∧ ∀ _ ∈ _, _ ∧ _))

private theorem ids_cons (rev : UInt64) (seen : List String) (r : Row Bytes) (rs : List (Row Bytes)) :
    Identities rev seen (r::rs) ↔
      (r.version ≤ rev ∧ r.id ∉ seen) ∧ Identities rev (r.id::seen) rs := by
  simp only [Identities,List.map_cons,List.nodup_cons,List.forall_mem_cons]
  simp only [List.mem_cons,not_or]
  constructor
  · rintro ⟨⟨fresh, unique⟩, h, tail⟩
    refine ⟨h,unique,fun v hv => ⟨(tail v hv).1,?_,(tail v hv).2⟩⟩
    intro eq
    exact fresh (eq ▸ List.mem_map_of_mem (f := Row.id) hv)
  · rintro ⟨h,⟨unique, tail⟩⟩
    refine ⟨⟨?_,unique⟩,h,fun v hv => ⟨(tail v hv).1,(tail v hv).2.2⟩⟩
    intro existsRow
    obtain ⟨v, hv, same⟩ := List.mem_map.mp existsRow
    exact (tail v hv).2.1 same

theorem construct_exact (rev : UInt64) (read : Bytes → Option A) (seen : List String) (rs : List (Row Bytes)) :
    construct rev read seen rs =
      if Identities rev seen rs then rs.mapM (parsed read) else none := by
  induction rs generalizing seen with
  | nil => simp [Identities,construct]
  | cons r rs ih =>
    simp only [construct,ih,ids_cons]
    by_cases one : r.version ≤ rev ∧ r.id ∉ seen <;> by_cases rest : Identities rev (r.id::seen) rs <;>
      simp [one,rest,guard,List.mapM_cons] <;>
      cases parsed read r <;> simp_all [Alternative.failure]

def limit (serverLimit : Option UInt64) (l : Limits) : Nat :=
  min (serverLimit.getD 100).toNat l.maxRows

theorem compiled_row_limit (serverLimit : Option UInt64) (l : Limits) :
    ((MirApi.start MirApi.compiled ⟨0,serverLimit⟩ .resultLimit).bind
      fun | .optional v => some (min ((v.map UInt64.toNat).getD l.maxRows) l.maxRows) | _ => none) =
        some (limit serverLimit l) := by
  rw [MirApi.compiled_result_limit]; simp [MirApi.resultLimitSpec,limit]

/-- Extensionally factor the first and second passes over the same canonical
borrowed row messages. Only the second constructs decoded JSON bodies. -/
def decode (l : Limits) (serverLimit expected : Option UInt64) (tokens : TokenCost)
    (scan : Bytes → Bool) (read : Bytes → Option A) (bs : Bytes) : Option (Page A) := do
  let p ← parts bs
  let rs ← p.rows.mapM (borrowed l.maxString)
  if rs.all (fun r => scan r.body) &&
     (p.cursor.all fun c => (utf8 c).length ≤ l.maxString) &&
     preflight tokens l.budget p.cursor (limit serverLimit l) zero rs &&
     expected.all (· == p.revision) then
    (construct p.revision read [] rs).map fun xs => ⟨p.revision,xs,p.cursor⟩
  else none

def Passes (l : Limits) (serverLimit expected : Option UInt64) (tokens : TokenCost)
    (scan : Bytes → Bool) (p : Page Bytes) : Prop :=
  (p.rows.all fun r => scan r.body) ∧
  (p.cursor.all fun c => (utf8 c).length ≤ l.maxString) ∧
  (p.rows.length ≤ limit serverLimit l ∧ Fits (total tokens p.cursor p.rows) l.budget) ∧
  (expected.all (· == p.revision)) ∧ Identities p.revision [] p.rows
instance (l : Limits) (sl ex : Option UInt64) (tokens : TokenCost) (scan : Bytes → Bool) (p : Page Bytes) :
    Decidable (Passes l sl ex tokens scan p) := inferInstanceAs (Decidable (_ ∧ _ ∧ (_ ∧ _) ∧ _ ∧ _))

/-- Characterization for every canonical server row page with populated
document fields and finite scores. Returned ids, revisions, score bits, order
and cursor come from the payload. The shared budget covers the entire page. -/
theorem canonical (l : Limits) (sl ex : Option UInt64) (tokens : TokenCost)
    (scan : Bytes → Bool) (read : Bytes → Option A) (p : Page Bytes)
    (wireRows : ∀ r ∈ p.rows, required r l.maxString) :
    decode l sl ex tokens scan read ((ResponseWire.codec .QueryResponse).enc (reply p)) =
      if Passes l sl ex tokens scan p then
        (p.rows.mapM (parsed read)).map (fun rs => Page.mk p.revision rs p.cursor)
      else none := by
  unfold decode
  rw [parts_exact]
  dsimp only [Bind.bind, Option.bind]
  rw [borrowed_list _ _ wireRows]
  dsimp only [Option.bind]
  simp only [construct_exact, Bool.and_eq_true,initial_preflight, Passes]
  by_cases gates : (p.rows.all (fun r => scan r.body) = true ∧
      (p.cursor.all fun c => decide ((utf8 c).length ≤ l.maxString)) = true ∧
      (p.rows.length ≤ limit sl l ∧ Fits (total tokens p.cursor p.rows) l.budget) ∧
      ex.all (· == p.revision) = true)
  · obtain ⟨b,c,size,r⟩ := gates
    simp [b,c,size,r]
    split <;> simp_all
  · simp only [and_assoc] at gates ⊢
    by_cases ids : Identities p.revision [] p.rows <;> simp [ids]

def encodePage (encode : A → Bytes) (p : Page A) : Page Bytes :=
  ⟨p.revision,p.rows.map (Row.onBody encode),p.cursor⟩

theorem bodies (encode : A → Bytes) (read : Bytes → Option A) (rs : List (Row A))
    (literal : ∀ r ∈ rs, read (encode r.body) = some r.body) :
    (rs.map (Row.onBody encode)).mapM (parsed read) = some rs := by
  induction rs with
  | nil => rfl
  | cons r rs ih =>
    simp only [List.map_cons,List.mapM_cons,ih (fun x hx => literal x (by simp [hx]))]
    have head : parsed read (r.onBody encode) = some r := by
      simp [parsed,Row.onBody,literal r (by simp)]
    rw [head]; rfl

/-- The real registered SDK Query route, bounded canonical unary frames and
literal response reader. Assumes the engine released this page, the bodies
round-trip through the JSON literal reader, and transport delivered the frame. -/
theorem native_page (placement : Native.Placement) (auth : ApiEntry.Auth)
    (headers : List Bytes) (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (SdkRoutes.entry .prepare_query).path) headers = .ok ())
    (headerFits : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (SdkRoutes.entry .prepare_query).path) = false)
    (server : Native.Signature → Bytes → Except E ResponseWire.QueryResponse) (arg : Bytes)
    (encode : A → Bytes) (read : Bytes → Option A) (p : Page A) (l : Limits) (sl ex : Option UInt64)
    (tokens : TokenCost) (scan : Bytes → Bool) (i o : Nat)
    (sent : server (SdkRoutes.entry .prepare_query).command arg = .ok (reply (encodePage encode p)))
    (inLimit : (RequestWire.encode .bytes arg).length ≤ i) (inSize : (RequestWire.encode .bytes arg).length < 2^32)
    (outLimit : ((ResponseWire.codec .QueryResponse).enc (reply (encodePage encode p))).length ≤ o)
    (outSize : ((ResponseWire.codec .QueryResponse).enc (reply (encodePage encode p))).length < 2^32)
    (wireRows : ∀ r ∈ (encodePage encode p).rows, required r l.maxString)
    (literal : ∀ r ∈ p.rows, read (encode r.body) = some r.body) :
    SdkRoutes.delivered .prepare_query placement .data auth headers lengths (fun cmd =>
      SdkReadExchange.literal .bytes .QueryResponse (server cmd) i o arg (decode l sl ex tokens scan read)) =
      .dispatched (some (if Passes l sl ex tokens scan (encodePage encode p) then some p else none)) := by
  rw [SdkRoutes.admitted _ _ _ _ _ _ _ rfl authorized headerFits]
  have handler := ApiExchange.exchange_result .bytes .QueryResponse (server (SdkRoutes.entry .prepare_query).command) i o arg
    inSize inLimit (fun v eq => by rw [sent] at eq; cases eq; exact ⟨outLimit,outSize⟩)
  rw [sent] at handler
  rw [SdkReadExchange.literal_of_response _ _ _ _ _ _ _ _ handler,canonical _ _ _ _ _ _ _ wireRows]
  change _ = _
  rw [show (encodePage encode p).rows.mapM (parsed read) = some p.rows from bodies encode read p.rows literal]
  cases p; rfl

end Kasumi.QuerySdk
