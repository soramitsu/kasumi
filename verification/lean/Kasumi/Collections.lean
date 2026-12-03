import Kasumi.CollectionsSource

namespace Kasumi.Collections

def Readable (c : Context) (gs : List Grant) (name : String) : Prop :=
  c.read = true ∧ ∃ g ∈ gs, g.principal = c.principal ∧ g.read = true ∧
    (g.collection = none ∨ g.collection = some name)

private theorem allows_exact (c : Context) (gs : List Grant) (name : String) :
    allows c gs name = true ↔ Readable c gs name := by
  simp [allows, Readable, and_assoc, Option.isNone_iff_eq_none]

theorem catalog_membership (c : Context) (s : PolicyState) (defs : List (Definition P))
    (d : Definition P) :
    d ∈ selected c s defs ↔ d ∈ defs ∧ Readable c s.grants d.name := by
  simp [selected, allows_exact]

theorem stable_order (c : Context) (s : PolicyState) (defs : List (Definition P)) :
    (selected c s defs).Sublist defs := List.filter_sublist

theorem discovery_exact (c : Context) (s : PolicyState) :
    discovery c s = true ↔ c.tenant = s.tenant ∧ c.read = true ∧
      (∃ g ∈ s.grants, g.principal = c.principal ∧ g.read = true) ∧
      s.suspended = false ∧ s.retired = false := by
  simp [discovery, and_assoc]

def Gates (c : Context) (r : Reads P) : Prop :=
  discovery c r.before = true ∧ c.tenant = r.atBarrier.tenant ∧
  r.jsonLength (selected c r.atBarrier r.defs) ≤ r.resultLimit ∧
  mayRelease c r (selected c r.atBarrier r.defs) = true

theorem engine_result (c : Context) (r : Reads P) (defs : List (Definition P)) :
    engine c r = some defs ↔ Gates c r ∧ defs = selected c r.atBarrier r.defs := by
  unfold engine Gates
  by_cases a : discovery c r.before = true <;> by_cases b : c.tenant = r.atBarrier.tenant <;>
    by_cases n : r.jsonLength (selected c r.atBarrier r.defs) ≤ r.resultLimit <;>
    by_cases s : mayRelease c r (selected c r.atBarrier r.defs) = true <;>
    simp [a, b, n, s, guard, failure, Alternative.failure] <;> grind

/-- On an empty catalog the release check is tenant-wide. A nonempty catalog
    rechecks *each* definition against the epoch observed after the barrier,
    allowing the policy observed for one release check to differ from the next. -/
theorem release_nonempty (c : Context) (r : Reads P) (d : Definition P) (ds : List (Definition P)) :
    mayRelease c r (d :: ds) = true ↔
      ∀ row ∈ (d :: ds).zipIdx, (r.epochRelease row.2).epoch = r.atBarrier.epoch ∧
        c.tenant = (r.epochRelease row.2).tenant ∧
        Readable c (r.epochRelease row.2).grants row.1.name ∧
        (r.epochRelease row.2).retired = false ∧ (r.epochRelease row.2).suspended = false := by
  simp [mayRelease, releaseOK, allows_exact, and_assoc]

theorem empty_release (c : Context) (r : Reads P) :
    mayRelease c r [] = true ↔ discovery c (r.epochRelease 0) = true ∧
      (r.epochRelease 0).epoch = r.atBarrier.epoch := by simp [mayRelease]

private theorem native_ok (c : Context) (r : Reads P) (codec : Codec P J) (externalOK : Bool)
    (reply : Reply J) :
    call .native c r codec externalOK = some reply ↔ externalOK = true ∧
      c.tenant.startsWith "__kasumi_" = false ∧ Gates c r ∧
      reply = .native ((selected c r.atBarrier r.defs).map (fun d => codec.bytes (codec.value d))) := by
  cases externalOK <;> cases reserved : c.tenant.startsWith "__kasumi_" <;>
    simp [call, guard, reserved, failure, Alternative.failure] <;>
    cases result : engine c r with
    | none =>
      have h : ¬ Gates c r := by
        intro h
        have := (engine_result c r _).mpr ⟨h, rfl⟩
        simp [result] at this
      simp [h]
    | some ds =>
      obtain ⟨h,rfl⟩ := (engine_result c r ds).mp result
      simp [h,eq_comm]

private theorem mcp_ok (c : Context) (r : Reads P) (codec : Codec P J) (externalOK : Bool)
    (keys : List String) (reply : Reply J) :
    call (.mcp keys) c r codec externalOK = some reply ↔ externalOK = true ∧
      c.tenant.startsWith "__kasumi_" = false ∧ keys = [] ∧ Gates c r ∧
      reply = .mcp (codec.array ((selected c r.atBarrier r.defs).map codec.value)) := by
  cases externalOK <;> cases reserved : c.tenant.startsWith "__kasumi_" <;>
    cases keys <;> simp [call, guard, reserved, failure, Alternative.failure] <;>
    cases result : engine c r with
    | none =>
      have h : ¬ Gates c r := by
        intro h
        have := (engine_result c r _).mpr ⟨h, rfl⟩
        simp [result] at this
      simp [h]
    | some ds =>
      obtain ⟨h,rfl⟩ := (engine_result c r ds).mp result
      simp [h,eq_comm]

/-- Both transports deliver their documented wire representations of the
    *same* complete, ordered list of permitted definitions. Every payload is
    preserved. The codec parameters denote serde's JSON serialization laws. -/
theorem response_exact (c : Context) (r : Reads P) (codec : Codec P J) (externalOK : Bool)
    (t : Transport) (reply : Reply J) :
    call t c r codec externalOK = some reply ↔
      externalOK = true ∧ c.tenant.startsWith "__kasumi_" = false ∧ Gates c r ∧
      (match t with
       | .native => reply = .native ((selected c r.atBarrier r.defs).map fun d => codec.bytes (codec.value d))
       | .mcp keys => keys = [] ∧ reply = .mcp (codec.array ((selected c r.atBarrier r.defs).map codec.value))) := by
  cases t with
  | native => exact native_ok ..
  | mcp keys => rw [mcp_ok]; grind

/-- A successful response selects the registry entry of the verified tenant.
    The request has no alternate tenant selector. -/
theorem registry_routing (registry : String → Option (Reads P)) (c : Context)
    (t : Transport) (codec : Codec P J) (ok : Bool) (reply : Reply J) :
    serve registry t c codec ok = some reply ↔
    c.tenant.startsWith "__kasumi_" = false ∧ ∃ r, registry c.tenant = some r ∧
      call t c r codec ok = some reply := by
  cases reserved : c.tenant.startsWith "__kasumi_" <;>
    cases lookup : registry c.tenant <;> simp [serve, reserved, lookup, guard, failure, Alternative.failure]

/-- Under the standard codec round trips, decoding either successful
    reply recovers the complete list of authorized definitions. -/
theorem decoded_responses (codec : Codec P J)
    (fromBytes : ByteArray → Option (Definition P))
    (fromArray : J → Option (List (Definition P)))
    (bytesLaw : ∀ d, fromBytes (codec.bytes (codec.value d)) = some d)
    (arrayLaw : ∀ ds, fromArray (codec.array (ds.map codec.value)) = some ds)
    (c : Context) (r : Reads P) (ok : Bool) (t : Transport) (reply : Reply J)
    (success : call t c r codec ok = some reply) :
    (match reply with
     | .native xs => xs.mapM fromBytes
     | .mcp x => fromArray x) = some (selected c r.atBarrier r.defs) := by
  obtain ⟨_, _, _, form⟩ := (response_exact ..).1 success
  cases t with
  | mcp keys => obtain ⟨_, rfl⟩ := form; exact arrayLaw _
  | native =>
    subst reply
    change ((selected c r.atBarrier r.defs).map fun d => codec.bytes (codec.value d)).mapM fromBytes = _
    clear success
    generalize selected c r.atBarrier r.defs = ds
    induction ds with
    | nil => rfl
    | cons a as ih => simp_all [List.mapM_cons]

end Kasumi.Collections
