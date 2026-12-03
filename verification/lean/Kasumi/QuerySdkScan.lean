import Kasumi.QuerySdk
import Kasumi.QueryApi

/-! Fresh, full-document, default-id scan on a pinned collection with no text,
aggregate or explicit sorting. At this boundary the query was authorized,
the source rows are in id order and the server can release the selected page.
The cursor issuer supplies an admitted token when a suffix remains. -/
namespace Kasumi.QuerySdk
open RequestWire (Bytes)

def scanRow (r : QueryApi.Source.Row A) : Row A := ⟨r.id,r.version,r.body,none⟩

def scanPage (rev : UInt64) (page suffix : List (QueryApi.Source.Row A))
    (issue : List (QueryApi.Source.Row A) → String) : Page A :=
  ⟨rev,page.map scanRow,if suffix.isEmpty then none else some (issue suffix)⟩

/-- The admitted scan's response converter runs on the actual engine result.
The parser is supplied only for the request JSON. -/
def handler (request : Bytes → Option QueryApi.Filter) (pointer : A → String → QueryApi.Field)
    (rows : List (QueryApi.Source.Row A)) (bytes : QueryApi.Source.Row A → Nat) (budget bound : Nat)
    (rev : UInt64) (issue : List (QueryApi.Source.Row A) → String) (encode : A → Bytes)
    (arg : Bytes) : Except Unit ResponseWire.QueryResponse := do
  let some filter := request arg | throw ()
  let some (page, suffix) := QueryApi.Source.query pointer filter rows bytes budget bound | throw ()
  return reply (encodePage encode (scanPage rev page suffix issue))

/-- The public query reply is the exact permitted prefix of the matching
source rows, with their original ids, revisions and literal bodies. The cursor
comes from precisely the remaining suffix; an empty suffix omits the cursor.
An eligible prefix must fit the server row-byte allowance. -/
theorem scan_exchange (placement : Native.Placement) (auth : ApiEntry.Auth)
    (headers : List Bytes) (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (SdkRoutes.entry .prepare_query).path) headers = .ok ())
    (headerFits : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (SdkRoutes.entry .prepare_query).path) = false)
    (request : Bytes → Option QueryApi.Filter) (arg : Bytes) (filter : QueryApi.Filter)
    (decoded : request arg = some filter) (pointer : A → String → QueryApi.Field)
    (rows : List (QueryApi.Source.Row A)) (bytes : QueryApi.Source.Row A → Nat)
    (budget bound : Nat) (rev : UInt64) (issue : List (QueryApi.Source.Row A) → String)
    (encode : A → Bytes) (read : Bytes → Option A) (l : Limits) (sl : Option UInt64)
    (tokens : TokenCost) (scan : Bytes → Bool) (i o : Nat) :
    let selectedRows := rows.filter (fun r => QueryApi.Source.scan (pointer r.body) filter)
    let p := scanPage rev (selectedRows.take bound) (selectedRows.drop bound) issue
    let encoded := encodePage encode p
    QueryApi.charge bytes true (selectedRows.take bound) ≤ budget →
    (RequestWire.encode .bytes arg).length ≤ i → (RequestWire.encode .bytes arg).length < 2^32 →
    ((ResponseWire.codec .QueryResponse).enc (reply encoded)).length ≤ o →
    ((ResponseWire.codec .QueryResponse).enc (reply encoded)).length < 2^32 →
    (∀ r ∈ encoded.rows, required r l.maxString) →
    (∀ r ∈ p.rows, read (encode r.body) = some r.body) →
    Passes l sl none tokens scan encoded →
    SdkRoutes.delivered .prepare_query placement .data auth headers lengths (fun cmd =>
      if cmd = (SdkRoutes.entry .prepare_query).command then
        SdkReadExchange.literal .bytes .QueryResponse
          (handler request pointer rows bytes budget bound rev issue encode) i o arg
          (decode l sl none tokens scan read)
      else none) = .dispatched (some (some p)) := by
  intro selectedRows p encoded room reqLimit reqSize replyLimit replySize fields literal ok
  let run := handler request pointer rows bytes budget bound rev issue encode
  have returns : run arg = .ok (reply encoded) := by
    simp [run,handler,decoded,QueryApi.exact_page pointer filter rows bytes budget bound room,
      p,encoded,selectedRows]
    rfl
  have native := native_page placement auth headers lengths authorized headerFits (fun _ => run)
    arg encode read p l sl none tokens scan i o returns reqLimit reqSize replyLimit replySize fields literal
  rw [SdkRoutes.admitted _ _ _ _ _ _ _ rfl authorized headerFits] at native ⊢
  simpa [run,ok,encoded] using native

end Kasumi.QuerySdk
