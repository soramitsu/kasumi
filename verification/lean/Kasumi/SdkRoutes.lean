import Kasumi.SdkRoutesSource
import Kasumi.TonicDispatch
import Kasumi.SdkReadExchange

/-! Bounded SDK reads send their own paths to Tonic. Several serialize a
ReadSnapshotRequest for a service whose declared request has a different Rust
type. Its length-delimited field has the same tag and shape. -/
namespace Kasumi.SdkRoutes

def shape : Site → RequestWire.Shape
  | .get => .twoTexts
  | .collections => .empty
  | _ => .bytes

private theorem route_row (s : Site) :
    ApiEntry.paths[(entry s).index]? = some ((entry s).command,(entry s).path) := by
  cases s <;> rfl

private theorem declared (s : Site) :
    (RequestWire.descriptors[(entry s).index]?).map (fun r => (r.1,r.2.1)) =
      some ((entry s).command,shape s) := by cases s <;> rfl

private theorem emitted (s : Site) :
    (RequestWire.descriptors[(entry s).outgoingIndex]?).map (fun r => (r.1.request,r.2.1)) =
      some ((entry s).outgoing,shape s) := by cases s <;> rfl

theorem compatible (s : Site) :
    (∃ fields, ((entry s).command,shape s,fields) ∈ RequestWire.descriptors) ∧
    (∃ surrogate fields, (surrogate,shape s,fields) ∈ RequestWire.descriptors ∧
       surrogate.request = (entry s).outgoing) := by
  have ⟨⟨sig,k,fields⟩,atRow,eq⟩ := Option.map_eq_some_iff.mp (declared s)
  have ⟨sigEq,shapeEq⟩ := Prod.mk.inj eq
  have ⟨⟨sent,sentK,sentFields⟩,atSent,eqSent⟩ := Option.map_eq_some_iff.mp (emitted s)
  have ⟨reqEq,kEq⟩ := Prod.mk.inj eqSent
  dsimp only at sigEq shapeEq reqEq kEq
  subst sig k sentK
  exact ⟨⟨fields,List.mem_of_getElem? atRow⟩,⟨sent,sentFields,List.mem_of_getElem? atSent,reqEq⟩⟩

/-- This uses the stored path in the SDK transport and the independent Tonic
server table. The handler result can depend on both the method and the decoded
argument. Admitted canonical messages preserve arbitrary byte payloads. -/
theorem dispatch (s : Site) (p : Native.Placement) (endp : Native.Endpoint)
    (mounted : Native.registered p (entry s).command.service = some endp)
    (arg : RequestWire.Args (shape s)) (limit : Nat)
    (fits : (RequestWire.encode (shape s) arg).length ≤ limit)
    (size : (RequestWire.encode (shape s) arg).length < 2^32)
    (run : Native.Signature → RequestWire.Args (shape s) → V) :
    TonicDispatch.invoke p endp (entry s).path (fun actual =>
      ((RequestWire.unframe limit (RequestWire.frame (RequestWire.encode (shape s) arg))).bind
         (RequestWire.decode (shape s))).map (run actual)) =
      some (some (run (entry s).command arg)) := by
  have route := TonicDispatch.registered_method _ _ _ _ (List.mem_of_getElem? (route_row s)) mounted
  simp [TonicDispatch.invoke,route,RequestWire.unary_roundtrip _ _ _ fits size]

/-- The SDK supplies the concrete path to the ingress and generated router.
The receiver for an unselected method may return a different observation. -/
def delivered (s : Site) (p : Native.Placement) (ep : Native.Endpoint)
    (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes) (lengths : List (Option UInt64))
    (run : Native.Signature → V) :=
  ApiEntry.native auth (entry s).path hs lengths
    (fun _ => TonicDispatch.invoke p ep (entry s).path run)

theorem admitted (s : Site) (p : Native.Placement) (ep : Native.Endpoint)
    (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes) (lengths : List (Option UInt64))
    (run : Native.Signature → V) (mounted : Native.registered p (entry s).command.service = some ep)
    (allowed : ApiEntry.authenticate auth (ApiEntry.mode (entry s).path) hs = .ok ())
    (fits : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (entry s).path) = false) :
    delivered s p ep auth hs lengths run = .dispatched (some (run (entry s).command)) := by
  have route := TonicDispatch.registered_method _ _ _ _ (List.mem_of_getElem? (route_row s)) mounted
  simp [delivered,ApiEntry.native,allowed,fits,TonicDispatch.invoke,route]

/-- A successful call of public Get on an authoritative miss. This connects
the SDK's direct path, authentication, server method, generation, literal
response reader and MCP's null result. No document body is consumed. -/
theorem get_miss (p : Native.Placement) (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes)
    (lengths : List (Option UInt64))
    (authorized : ApiEntry.authenticate auth (ApiEntry.mode (entry .get).path) hs = .ok ())
    (header : (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit (entry .get).path) = false)
    (server : Native.Signature → Get.Adapter D) (g : Get.Engine D) (tenant : String) (q : Get.Input)
    (gate : Get.Gates (server (entry .get).command) g tenant q)
    (c : Get.Collection D) (selected : g.collections q.collection = some c)
    (missing : c.pinned q.id = .ok (some .missing))
    (release : g.release q.collection c.revision (g.strict || c.strict) = .ok ())
    (output : (server (entry .get).command).finalize none = .ok ())
    (enc : D → ByteArray) (i o : Nat)
    (fits : (RequestWire.encode .twoTexts (q.collection,q.id)).length ≤ i)
    (size : (RequestWire.encode .twoTexts (q.collection,q.id)).length < 2^32)
    (limit : Nat) (parse : String → RequestWire.Bytes → Option V) :
    delivered .get p .data auth hs lengths (fun cmd =>
      SdkReadExchange.literal .twoTexts .GetResponse (ApiExchange.get (server cmd) enc) i o (q.collection,q.id)
        (SdkReply.Reads.getCanonical q.id limit parse)) = .dispatched (some (some none)) ∧
      Get.mcpGet (server (entry .get).command) (.ok q) = .ok .null := by
  obtain ⟨sdk,mcp⟩ := SdkReadExchange.get_miss _ g tenant q gate c selected missing release output enc i o fits size limit parse
  rw [admitted _ _ _ _ _ _ _ rfl authorized header,sdk]
  exact ⟨rfl,mcp⟩

end Kasumi.SdkRoutes
