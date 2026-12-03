import Kasumi.LifecycleApiSource

namespace Kasumi.LifecycleApi

theorem native_control_identity (v p r : Bool) (tenant : String) :
    authenticated v p r tenant ↔ v ∧ p ∧ r ∧ tenant = "__kasumi_control" := by
  simp [authenticated,and_assoc]

theorem failed_intent_storage_is_not_a_status_miss (inc id : Id) (c : Control V)
    (live : id ≠ 0#128) (err : c.intents id = none) :
    lookup inc inc id (some c) = none := by simp [lookup,live,err,guard]

theorem status_first_retained_intent (inc id : Id) (c : Control V) (r : Intent V)
    (live : id ≠ 0#128) (found : c.intents id = some (some r)) :
    lookup inc inc id (some c) = some (some (.intent r)) := by simp [lookup,live,found,guard]

theorem status_second_retained_change (inc id : Id) (c : Control V) (r : Change V)
    (live : id ≠ 0#128) (empty : c.intents id = some none) (found : c.changes id = some r) :
    lookup inc inc id (some c) = some (some (.policyChange r)) := by simp [lookup,live,empty,found,guard]

theorem status_installation_or_null (inc id : Id) (c : Control V)
    (live : id ≠ 0#128) (ei : c.intents id = some none) (ec : c.changes id = none) :
    lookup inc inc id (some c) = some
      (if c.installId = id then some (.installation id c.installation c.installRevision) else none) := by
  split <;> simp_all [lookup,guard]

theorem status_sample (inc expected id : Id) (c : Control V) (e r t : UInt64)
    (entry : Option (Entry V)) (read : lookup inc expected id (some c) = some entry) :
    status inc expected id (some c) e r t = some ⟨id,expected,e,r,t,c.retired,entry⟩ := by simp [status,read]

theorem status_release_exact (digest : Option (Entry V) → String) (o i a f : Status V)
    (host : Bool) (encode : Status V → Bytes) (result : Bytes) :
    statusRpc digest o i a f host encode = some result ↔
      host ∧ result = encode o ∧
      ∀ s ∈ [i,a,f], s.term = o.term ∧ s.epoch = o.epoch ∧ s.retired = o.retired ∧
        digest s.command = digest o.command := by
  unfold statusRpc
  split <;> simp_all [statusFence,and_assoc] <;> grind

theorem initial_install_empty (v policy : V) (id : Id) (rev epoch : UInt64) :
    let c := install v id rev epoch policy
    c.installation = v ∧ c.installId = id ∧ c.installRevision = rev ∧ c.initialEpoch = epoch ∧
    c.initialPolicy = policy ∧ c.retired = false ∧ c.pending = none ∧
      ∀ k, c.intents k = some none ∧ c.changes k = none := by simp [install]

theorem intent_captures_original (req : V) (id : Id) (part : String) (epoch : UInt64)
    (digest : String) (inc : Id) (gen : UInt64) (actor : String) (expires time rev : UInt64) :
    let i := newIntent req id part epoch digest inc gen actor expires time rev
    i.request = req ∧ i.commandId = id ∧ i.partition = part ∧ i.expectedEpoch = epoch ∧
    i.digest = digest ∧ i.incarnation = inc ∧ i.generation = gen ∧ i.principal = actor ∧
    i.expiry = expires ∧ i.acceptedAt = time ∧ i.revision = rev := by simp [newIntent]

theorem begin_change_updates_only_chosen_key (c : Control V) (row : Change V) :
    let new := beginChange c row
    new.pending = some row.commandId ∧ new.changes row.commandId = some row ∧
    (∀ k, k ≠ row.commandId → new.changes k = c.changes k) ∧ new.intents = c.intents := by
  simp [beginChange] <;> grind

theorem install_replay_requires_exact_input [DecidableEq V] (c : Control V) (id inc : Id)
    (config policy : V) (rev epoch : UInt64) (nz : id ≠ 0#128) :
    prepareInstall (some c) id inc inc config policy rev epoch = .replay c.installRevision ↔
      c.installId = id ∧ c.installation = config := by
  simp [prepareInstall,nz] <;> grind

theorem permanent_intent_identity (c : Control V) (row old : Intent V) (epoch : UInt64)
    (expiry : Option UInt64) (resume config room : Bool)
    (present : c.intents row.commandId = some (some old)) :
    prepareIntent c row epoch expiry resume config room =
      (if old.digest = row.digest then .replay old.revision else .refused) := by simp [prepareIntent,present]

theorem prepare_fresh_intent (c : Control V) (row : Intent V) (epoch expires : UInt64)
    (resume config room : Bool) (absent : c.intents row.commandId = some none) :
    prepareIntent c row epoch (some expires) resume config room = .fresh {row with expiry := expires} ↔
      c.retired = false ∧ c.pending = none ∧ resume ∧ c.changes row.commandId = none ∧
      row.commandId ≠ c.installId ∧ row.expectedEpoch = epoch ∧ config ∧
      row.acceptedAt < expires ∧ room := by
  cases hp : c.pending <;> cases hc : c.changes row.commandId <;>
    simp [prepareIntent,absent,hp,hc] <;> grind

theorem immutable_change_replay (c : Control V) (row old : Change V) (epoch : UInt64)
    (config room : Bool) (found : c.changes row.commandId = some old) :
    prepareBegin c row epoch config room =
      (if old.digest = row.digest then .replay old.acceptedRevision else .refused) := by simp [prepareBegin,found]

theorem completed_replay [DecidableEq V] (s : State V) (id : Id) (row : Change V) (rev old : UInt64)
    (stops : V) (valid : State V → Bool) (ok : Bool)
    (found : s.control.changes id = some row) (done_ : row.completed = some old) :
    (row.stops = some stops → finish s id row.digest stops rev ok valid = .replay old) ∧
    (row.stops ≠ some stops → finish s id row.digest stops rev ok valid = .refused) := by
  simp [finish,found,done_]

theorem fresh_completion_publishes_candidate [DecidableEq V] (s : State V) (id : Id) (row : Change V)
    (stops : V) (rev : UInt64) (valid : State V → Bool)
    (found : s.control.changes id = some row) (fresh : row.completed = none)
    (pending : s.control.pending = some id) (epoch : s.epoch = row.expectedEpoch)
    (room : s.epoch ≠ (18446744073709551615 : UInt64)) (checked : valid (finishState s row id stops rev) = true) :
    finish s id row.digest stops rev true valid = .updated (finishState s row id stops rev) rev := by
  simp [finish,found,fresh,pending,←epoch,room,checked]

theorem completion_effect (s : State V) (id : Id) (row : Change V) (stops : V) (rev : UInt64) :
    let next := finishState s row id stops rev
    next.policy = row.candidatePolicy ∧ next.epoch = s.epoch + 1 ∧ next.control.retired = row.retire ∧
      next.control.pending = none ∧ next.control.changes id = some {row with completed := some rev, stops := some stops} ∧
      (∀ k, k ≠ id → next.control.changes k = s.control.changes k) ∧
      next.control.intents = s.control.intents := by simp [finishState] <;> grind

theorem post_acceptance_failure (row : T) (release : T → Option Bytes)
    (failed : release row = none) : executeAck (E := E) (.ok row) release = .unknown := by simp [executeAck,failed]

theorem intent_authority_exact [DecidableEq V] (c : Control V) (r : Intent V) (original : V)
    (oldT t oldE e now : UInt64) (live : Bool) :
    intentFence c r original oldT t oldE e now live ↔
      t = oldT ∧ c.retired = false ∧ c.pending = none ∧ c.installation = original ∧
      e = oldE ∧ e = r.expectedEpoch ∧ c.intents r.commandId = some (some r) ∧ now < r.expiry ∧ live := by
  simp [intentFence,and_assoc]

theorem change_authority_exact [DecidableEq V] (c : Control V) (r : Change V) (digest : Change V → Option String)
    (oldT t oldE e : UInt64) (live : Bool) :
    changeFence c r digest oldT t oldE e live ↔
      t = oldT ∧ c.retired = false ∧ c.pending = some r.commandId ∧ e = oldE ∧
      c.installation = r.installation ∧ (∃ actual, c.changes r.commandId = some actual ∧ digest actual = digest r) ∧ live := by
  cases h : c.changes r.commandId <;> simp [changeFence,h,and_assoc]

theorem signed_intent_payload [DecidableEq V] (i : Intent V) (root partition : V) (ps : String → Option V)
    (hash : String) (epoch rev term : UInt64) (found : ps i.partition = some partition) :
    intentCommitment i root root ps hash epoch rev term =
      some ⟨i,root,partition,hash,epoch,rev,term⟩ := by simp [intentCommitment,guard,found]

theorem signed_change_payload [DecidableEq V] (ch : Change V) (root part stop : V) (key : String)
    (ps : String → Option V) (derive : Change V → V → Option V) (epoch rev term : UInt64)
    (found : ps key = some part) (signedStop : derive ch part = some stop) :
    changeCommitment ch root root key ps derive epoch rev term =
      some ⟨root,stop,ch.acceptedRevision,epoch,rev,term⟩ := by simp [changeCommitment,guard,found,signedStop]

theorem observed_route [DecidableEq V] (req caller root topology : V) (inc : Id)
    (epoch term leader rev admitted lifetime expiry : UInt64) (voters : List UInt64)
    (three : voters.length = 3) (room : admitted.toNat + lifetime.toNat < 2^64) :
    observeRoute req caller root topology inc inc epoch term leader rev admitted lifetime expiry voters =
      some ⟨req,caller,root,epoch,term,leader,voters,topology,rev,min (admitted + lifetime) expiry⟩ := by
  simp [observeRoute,three,routeDeadline,room,guard]

theorem release_cannot_extend_deadline [DecidableEq V] (old cur : Routing V) (caller : V) (now : UInt64)
    (id : Id) (verified : Bool) (digest : String) (out : RoutingRelease) :
    releaseRoute old cur caller now id verified digest = some out →
      verified ∧ id ≠ 0#128 ∧ old.caller = caller ∧ now < old.deadline ∧
      cur.topology = old.topology ∧ cur.voters = old.voters ∧ old.revision ≤ cur.revision ∧
      cur.deadline = old.deadline ∧ out = ⟨id,digest,cur.revision,old.deadline⟩ := by
  unfold releaseRoute
  split <;> simp_all [routeFence,and_assoc] <;> grind

theorem writer_projection_exact [DecidableEq V] (challenge retirements fresh : V)
    (membership term rev epoch currentRev : UInt64) (registered : Bool) (out : Writer V) :
    writer challenge membership term rev epoch retirements fresh registered currentRev = some out ↔
      registered ∧ retirements = fresh ∧ rev ≤ currentRev ∧
      out = ⟨challenge,membership,term,rev,epoch,retirements⟩ := by
  unfold writer
  split <;> simp_all [and_assoc] <;> grind

end Kasumi.LifecycleApi
