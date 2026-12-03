import Kasumi.TonicDispatchSource
import Kasumi.ApiEntry
import Kasumi.ApiExchange
import Lean

/-! Client paths and server unary calls are extracted independently from the
Tonic output of the actual client crate build. An unknown path at the selected
generated service falls through to Unimplemented. Tonic readiness, HTTP/2
delivery, compression and its implementation of unary remain trusted. -/
namespace Kasumi.TonicDispatch

def pathFor (cmd : Native.Signature) : Option String :=
  (clients.find? fun e => e.1 == cmd).map Prod.snd

def methodAt (p : Native.Placement) (endpoint : Native.Endpoint) (path : String) : Option Native.Signature :=
  (servers.find? fun e => e.2 == path && Native.registered p e.1.service == some endpoint).map Prod.fst

theorem generated_agree : clients = ApiEntry.paths ∧ servers = ApiEntry.paths := ⟨rfl,rfl⟩

private theorem lookup_unique (entries : List (K × V)) [BEq K] [LawfulBEq K] (k : K) (v : V)
    (unique : (entries.map Prod.fst).Nodup) (atKey : (k,v) ∈ entries) :
    (entries.find? fun x => x.1 == k) = some (k,v) := by
  induction entries with
  | nil => contradiction
  | cons hd rest ih =>
    obtain ⟨excluded,nodup⟩ := List.nodup_cons.mp unique
    rcases List.mem_cons.mp atKey with eq | mem
    · subst hd; simp
    · have diff : hd.1 ≠ k := fun eq => excluded (eq ▸ List.mem_map_of_mem (f := Prod.fst) mem)
      simp [diff,ih nodup mem]

private theorem path_find (entries : List (Native.Signature × String)) (p : Native.Placement) (endp : Native.Endpoint)
    (cmd : Native.Signature) (path : String) (unique : (entries.map Prod.snd).Nodup)
    (registered : (cmd,path) ∈ entries) (mounted : Native.registered p cmd.service = some endp) :
    (entries.find? fun e => e.2 == path && Native.registered p e.1.service == some endp) = some (cmd,path) := by
  induction entries with
  | nil => contradiction
  | cons hd rest ih =>
    obtain ⟨excluded,nodup⟩ := List.nodup_cons.mp unique
    rcases List.mem_cons.mp registered with eq | mem
    · subst hd; simp [mounted]
    · have diff : hd.2 ≠ path := fun eq => excluded (eq ▸ List.mem_map_of_mem (f := Prod.snd) mem)
      simp [diff,ih nodup mem]

private theorem unique_commands : (clients.map Prod.fst).Nodup := by
  rw [generated_agree.1, ApiEntry.all_routes_have_paths]
  exact List.Pairwise.of_map (fun s : Native.Signature => (s.service, s.method))
    (fun _ _ different equal => different (by cases equal; rfl)) Native.unique_signatures

-- Reflect the literal paths into character lists so that kernel reduction only
-- compares adjacent words. The equality below checks the entire certificate.
private def words : List (List Char) := by_elab
  return Lean.toExpr (servers.map fun row => row.2.toList)

set_option maxRecDepth 16384 in
private theorem path_spellings : servers.map Prod.snd = words.map String.ofList := by rfl

private def ascending : List (List Char) → Bool
  | a :: b :: rest => decide (a < b) && ascending (b :: rest)
  | _ => true

private theorem strictly_ordered (xs : List (List Char)) (sorted : ascending xs = true) :
    xs.Pairwise (· < ·) := by
  induction xs with
  | nil => exact .nil
  | cons a rest ih =>
    cases rest with
    | nil => simp
    | cons b tail =>
      obtain ⟨ab, remainder⟩ := Bool.and_eq_true_iff.mp sorted
      have ab' : a < b := of_decide_eq_true ab
      have ordered := ih remainder
      apply List.Pairwise.cons _ ordered
      intro c member
      rcases List.mem_cons.mp member with rfl | after
      · exact ab'
      · exact Std.lt_trans ab' ((List.pairwise_cons.mp ordered).1 c after)

private theorem unique_paths : (servers.map Prod.snd).Nodup := by
  rw [path_spellings]
  apply List.Pairwise.map String.ofList (fun _ _ lt eq => Std.ne_of_lt lt (String.ofList_injective eq))
  apply strictly_ordered
  set_option maxRecDepth 16384 in decide

theorem registered_method (cmd : Native.Signature) (path : String) (p : Native.Placement)
    (endp : Native.Endpoint) (row : (cmd,path) ∈ ApiEntry.paths)
    (mounted : Native.registered p cmd.service = some endp) :
    methodAt p endp path = some cmd := by
  have server : (cmd,path) ∈ servers := generated_agree.2 ▸ row
  simp [methodAt,path_find _ _ _ _ _ unique_paths server mounted]

theorem routes_to_implementation (cmd : Native.Signature) (existsCmd : cmd ∈ Native.protocol)
    (p : Native.Placement) (endp : Native.Endpoint) (mounted : Native.registered p cmd.service = some endp) :
    ∃ path, pathFor cmd = some path ∧ methodAt p endp path = some cmd ∧
      (cmd,path) ∈ ApiEntry.paths ∧ cmd ∈ Native.implementation := by
  have implementation := (Native.every_rpc_implemented cmd).1 existsCmd
  rw [← ApiEntry.all_routes_have_paths,List.mem_map] at existsCmd
  obtain ⟨⟨sig,path⟩,member,rfl⟩ := existsCmd
  have c : (sig,path) ∈ clients := generated_agree.1 ▸ member
  exact ⟨path,by simp [pathFor,lookup_unique _ _ _ unique_commands c],
    registered_method _ _ _ _ member mounted, member,implementation⟩

/-- MethodAt supplies the handler to run. Thus a path targeting a different
registered trait method would change the observation for a distinguishing
handler. A missing or unmounted path does not invoke any method. -/
def invoke (p : Native.Placement) (endp : Native.Endpoint) (path : String)
    (run : Native.Signature → V) := (methodAt p endp path).map run

/-- A generated service falls through to Unimplemented on an unmatched path.
The outer listener's response to an unmounted service belongs to Tonic. -/
theorem missing_method (p : Native.Placement) (endp : Native.Endpoint) (path : String) :
    methodAt p endp path = none ↔
    ∀ row ∈ servers, row.2 = path → Native.registered p row.1.service ≠ some endp := by
  simp [methodAt, List.find?_eq_none]

theorem authorized_call (cmd : Native.Signature) (known : cmd ∈ Native.protocol) (p : Native.Placement)
    (endp : Native.Endpoint) (mounted : Native.registered p cmd.service = some endp)
    (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes) (lengths : List (Option UInt64)) (run : Native.Signature → V) :
    ∃ path, pathFor cmd = some path ∧
      (ApiEntry.authenticate auth (ApiEntry.mode path) hs = .ok () →
       (ApiEntry.declared lengths).any (fun n => n > ApiEntry.wireLimit path) = false →
       ApiEntry.native auth path hs lengths (fun _ => invoke p endp path run) = .dispatched (some (run cmd))) ∧
      (ApiEntry.token hs = none →
       ApiEntry.native auth path hs lengths (fun _ => invoke p endp path run) = .grpc .Unauthenticated) := by
  obtain ⟨path,client,server,_⟩ := routes_to_implementation cmd known p endp mounted
  exact ⟨path,client,fun authorized fits => by simp [ApiEntry.native,authorized,fits,invoke,server],
    ApiEntry.native_invalid auth path hs lengths _⟩


/-- Under admission and message-size bounds, the Rust client's path selects
the Rust server's method. The canonical request preserves the argument and the
decoded response preserves that method's result, including its typed failure.
Other handlers may have completely different results. -/
theorem routed_exchange (cmd : Native.Signature) (member : cmd ∈ Native.protocol)
    (p : Native.Placement) (endp : Native.Endpoint) (mounted : Native.registered p cmd.service = some endp)
    (auth : ApiEntry.Auth) (hs : List ApiEntry.Bytes) (len : List (Option UInt64)) :
    ∃ path q r qs rs, pathFor cmd = some path ∧ (cmd,q,qs) ∈ RequestWire.descriptors ∧
      (cmd,r,rs) ∈ ResponseWire.descriptors ∧
      ∀ (handlers : Native.Signature → RequestWire.Args q → Except E (ResponseWire.Args r))
        (i o : Nat) (input : RequestWire.Args q),
        ApiEntry.authenticate auth (ApiEntry.mode path) hs = .ok () →
        (ApiEntry.declared len).any (fun n => n > ApiEntry.wireLimit path) = false →
        (RequestWire.encode q input).length < 2^32 → (RequestWire.encode q input).length ≤ i →
        (∀ v, handlers cmd input = .ok v → ((ResponseWire.codec r).enc v).length ≤ o ∧
          ((ResponseWire.codec r).enc v).length < 2^32) →
        ApiEntry.native auth path hs len (fun _ => invoke p endp path
          (fun selected => ApiExchange.exchange q r (handlers selected) i o input)) =
          .dispatched (some ((handlers cmd input).mapError ApiExchange.Failure.handler)) := by
  obtain ⟨path,client,route,_⟩ := routes_to_implementation cmd member p endp mounted
  obtain ⟨q,r,qs,rs,request,response,exchange⟩ := ApiExchange.every_rpc_exchange (E := E) cmd member
  refine ⟨path,q,r,qs,rs,client,request,response,?_⟩
  intro handlers i o input authenticated header size admitted bounded
  simp [ApiEntry.native,authenticated,header,invoke,route,exchange (handlers cmd) i o input size admitted bounded]

end Kasumi.TonicDispatch
