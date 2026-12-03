"""Check the seven native LifecycleControl RPCs and their reviewed state projections."""
from rust_source import Cursor, body, read, reviewed_body, write_or_check


def generate():
    for path, declarations in REVIEWED.items():
        source = read(path)
        for declaration, digest in declarations:
            reviewed_body(source, declaration, digest)
    c = Cursor(body(read('crates/kasumi-client/proto/kasumi.proto'), 'service KasumiLifecycleControl'))
    methods = []
    while c.take('rpc'):
        method = c.word()
        methods.append(method)
        request = {'ObserveIntent': 'ControlIntentReference',
                   'ObserveChange': 'ControlChangeReference'}.get(method, 'ControlJsonRequest')
        c.expect(f'({request}) returns (ControlJsonResponse);')
    c.done()
    if methods != ['ObserveTargetWriter', 'Execute', 'ObserveIntent', 'ObserveChange',
                   'ReadStatus', 'ObserveTopology', 'ReleaseTopology']:
        raise ValueError('review LifecycleControl theorems for the changed RPC surface')
    c = Cursor(body(read('crates/kasumi-types/src/lifecycle.rs'), 'pub enum LifecycleControlCommand'))
    c.expect('Install { command_id: Uuid, installation: LifecycleInstallation, },')
    c.expect('CommitIntent(Box<CommitLifecycleIntent>),')
    c.expect('BeginPolicyChange(BeginControlPolicyChange),')
    c.expect('CompletePolicyChange(CompleteControlPolicyChange),')
    c.done()
    return MODEL.replace('@METHODS@', ' | '.join(methods))


REVIEWED = {
    'crates/kasumi-server/src/rpc_lifecycle.rs': [
        ('async fn context', '5458a9f5d15b447c72abb567a29de5801c85311eb5ee8a53bede6f85e953ab97'),
        ('async fn observe_target_writer', 'fba14970f311905dbf07808fc6e01d4f500a895796d913bca89044bee5a0ef13'),
        ('async fn execute', '90d50cf4675c97487035597b3a407787855da73fbb1fb1b05d2953fe8a306374'),
        ('async fn observe_intent', '521ce8d3cf4913269bfdfddddd6085781928ef5f669cc36c8c0be729663188aa'),
        ('async fn observe_change', 'b136d30a6d637fe6268dd7837f68f07539b17f442ccf54bd8fa8650b50ed0492'),
        ('async fn read_status', '51ce67c7cbca17ddcf14df3d92ff6992e358a536fa5bbece582a372c2f32fe87'),
        ('async fn observe_topology', '9aa48e975aa9ceabc67a6d583cd05367068997aa41d83ead3336b72e5ccec84a'),
        ('async fn release_topology', '3231c657bd21b1e4fdfc025c4715ba8df74f5a0c2bdf5963c7a04e677f501696'),
    ],
    'crates/kasumi-server/src/rpc_control_topology.rs': [
        ('fn topology_caller', 'eda461cad8e5732321c79b180019571e5e80277b8ccf98bd1b4da7712d39aa56'),
        ('async fn observe_topology_response', 'db3ca073f109e0e181c9c2791adac4fe5596a91a79f9fb4189c3438473fc06f9'),
        ('async fn release_topology_response', '162190746c8241544eed2cf148a391eae064a48b84cda80e03e8134ee9ac27ef'),
    ],
    'crates/kasumi-engine/src/lifecycle_state.rs': [
        ('fn exact_control', 'b6af3e3f40c846b5afb0e422a3a3e9e0e34a0d2641b38259c92f1dee3f71a9b8'),
        ('pub(crate) fn apply', '4ffb4d8bb8d42e4582a7c6be42680d52085b2fd50bf71f60542ffb2252ec8dc8'),
        ('fn apply_candidate', 'd7fe05ba1b0f8cc26843d3808d1d68fe96526d4187390ca96815bced118e46f9'),
        ('pub(crate) fn validate', 'c5cfe6a178964e9882bb93724d88f41c3ae2883931595d28159b2d99bccc5928'),
        ('fn receipt', '5de9dec4fbe6be16cadfebc778b11d8375d180fbeffed9a9fa9903c94035982b'),
    ],
    'crates/kasumi-engine/src/lifecycle_service.rs': [
        ('fn lifecycle_write_release', 'db677aae09c04662ecfc082ab52634c56548449d1f06524a994bf72ea8c1edc8'),
        ('fn lifecycle_status_command', '9c3ec81161dfbbee00c4324f1d3d7cda764842f41e5b62b3ae55e0273bbc77f2'),
        ('async fn read_lifecycle_status', '6ccc9761f4fb5f3f42a2ce12a6896ec9e7ed064b58561e4165f397767889a7a0'),
        ('async fn check_lifecycle_status_release', 'a56ddbe054b19ad7134a972922f3fb1729bdf6d19888d8776f9856b1b7100b7e'),
        ('async fn observe_intent_for', 'f4a41e7cd826ec5ba35c3d5563165d4b50c967cc72f188550a4fbada6e0566d7'),
        ('async fn check_lifecycle_intent', '7fb87e3bdf775e3297bb4f989273f8fe953f80216908417a2250889f5bb0cc5d'),
        ('async fn observe_lifecycle_change', '379abddac6d5df5243c062d32225262894ddd2f9300289628b5b6829ae27e58b'),
        ('async fn check_lifecycle_change', '948c827faac46806cea1d4e780f797c6380e60507211c4c528c987cb84ea8c4e'),
        ('async fn sign_intent', 'ff4e5e9d5a5da253daa755422a3b0fa2a3fd35660b17ebe55da98dfde5f58c5a'),
        ('async fn sign_change', '8647686fc6bd70276296193d77d1caa6f13e430071c2b31ccf61dfe7fce0a2ca'),
        ('async fn sign_topology', 'b85a29df6913ab366d69d7c60a708bcab199df7cd0c2441f86b93b845d3bfc93'),
        ('async fn sign_topology_release', 'e6b33f28093b330524076259a7f3b41351b44eda7b8cb4c516368c939ff179e0'),
        ('async fn observe_writer', 'a949a15c1536136034b253af1abde952c6b26354bbdd5ef04fbd21a101f2d93c'),
        ('async fn lifecycle_control', 'b840dc8fb876610da082bf2eb126126ebf35b670e0deeb96cc993d89a741e2b1'),
        ('async fn lifecycle_barrier', '2d8f016aeba503973ed098d48c5991054987c8bb34ee8c7cb3c36e5650d4fd0d'),
        ('async fn control_observation_barrier', '7038798917abe889915fad9d08159c180422d39122ea6a3360ddf8276efae187'),
        ('impl VerifiedLifecycleIntent', '1b97d9f96f94a99954e1cc6aaa960413416b6d507252a766d59d61a43b474049'),
        ('impl VerifiedLifecycleChange', '95705a71ae57e474b3e376623ec0e0a60e72c4567d9178b53131acad683801cb'),
    ],
    'crates/kasumi-engine/src/control_topology_service.rs': [
        ('async fn observe_control_topology', 'b709a74d4fe43be37bdca5fc8fa9d2628c3336b74ae848c045265f7ed291813d'),
        ('async fn release_control_topology', 'ce2f75ae4564796faf36f856dd06329436ffd67cd0067994b896260bd68061bf'),
        ('impl VerifiedControlTopology', '73f99b59a94a350486b74e8189a9d9f4a5f7c9ce2ff1f738b9b6f0217f3e9b0a'),
    ],
    'crates/kasumi-engine/src/state.rs': [
        ('fn next_policy_epoch', 'e8a8e4bc9a38f47e1cdd1a9d6b900e5b815f17b68a0349767be4b2514d6f19f5'),
    ],
    'crates/kasumi-engine/src/service.rs': [
        ('async fn administer_inner', 'e0ed15750da419c51f724c975640ac3debe7fcf1e8c4128f1a1f527643109dba'),
        ('pub async fn administer', '77a17b8e9a588bad4205c22868e7ab715742de637fb5dcdd7e79fc5bad5cb65d'),
    ],
}

MODEL = '''-- Generated by scripts/lifecycle_api.py.
namespace Kasumi.LifecycleApi
abbrev Id := BitVec 128
inductive Method where | @METHODS@ deriving DecidableEq, Repr
inductive Command where | install | commitIntent | beginPolicyChange | completePolicyChange deriving DecidableEq

def authenticated (verified pin resource : Bool) (tenant : String) :=
  verified && pin && resource && tenant == "__kasumi_control"

structure Intent (V : Type) where
  request : V
  commandId : Id
  partition : String
  expectedEpoch : UInt64
  digest : String
  incarnation : Id
  generation : UInt64
  principal : String
  expiry : UInt64
  acceptedAt : UInt64
  revision : UInt64
  deriving DecidableEq

structure Change (V : Type) where
  request : V
  commandId : Id
  expectedEpoch : UInt64
  digest : String
  installation : V
  incarnation : Id
  principal : String
  acceptedAt : UInt64
  acceptedRevision : UInt64
  candidatePolicy : V
  retire : Bool
  completed : Option UInt64
  stops : Option V
  deriving DecidableEq

structure Control (V : Type) where
  installation : V
  installId : Id
  installRevision : UInt64
  initialEpoch : UInt64
  initialPolicy : V
  retired : Bool
  pending : Option Id
  /-- The outer option represents a successful lookup in the protected intent source. -/
  intents : Id → Option (Option (Intent V))
  changes : Id → Option (Change V)

inductive Entry (V : Type) where
  | installation (id : Id) (config : V) (revision : UInt64)
  | intent (row : Intent V)
  | policyChange (row : Change V)
  deriving DecidableEq

/-- Outer none is a failed read. A successful miss returns an explicit null command. -/
def lookup (inc expected id : Id) (installed : Option (Control V)) : Option (Option (Entry V)) := do
  guard (id != 0 && expected == inc)
  let control ← installed
  let intent ← control.intents id
  if let some row := intent then return some (.intent row)
  if let some row := control.changes id then return some (.policyChange row)
  if control.installId = id then return some (.installation id control.installation control.installRevision)
  return none

structure Status (V : Type) where
  id : Id
  expected : Id
  epoch : UInt64
  revision : UInt64
  term : UInt64
  retired : Bool
  command : Option (Entry V)
  deriving DecidableEq

def status (inc expected id : Id) (control : Option (Control V)) (epoch rev term : UInt64) : Option (Status V) := do
  let cmd ← lookup inc expected id control
  let installed ← control
  return ⟨id, expected, epoch, rev, term, installed.retired, cmd⟩

/-- Each sample has rerun the status lookup and current Admin barrier with the
    original request. Digests here are successful staged_digest results. -/
def statusFence (digest : Option (Entry V) → String) (old fresh : Status V) :=
  fresh.term == old.term && fresh.epoch == old.epoch && fresh.retired == old.retired &&
    digest fresh.command == digest old.command

def statusRpc (digest : Option (Entry V) → String) (old : Status V)
    (inside audit finalRead : Status V) (othersOK : Bool) (encode : Status V → Bytes) :=
  if [inside,audit,finalRead].all (statusFence digest old) && othersOK then some (encode old) else none

/-- The common reducer authorizes Admin before entering the branch. All four
    fresh writes validate their candidate state before publishing it. -/
def install (v : V) (id : Id) (rev epoch : UInt64) (policy : V) : Control V :=
  ⟨v,id,rev,epoch,policy,false,none,fun _ => some none,fun _ => none⟩

def newIntent (req : V) (id : Id) (partition : String) (epoch : UInt64) (digest : String)
    (inc : Id) (gen : UInt64) (actor : String) (expiry accepted rev : UInt64) : Intent V :=
  ⟨req,id,partition,epoch,digest,inc,gen,actor,expiry,accepted,rev⟩

def beginChange (c : Control V) (row : Change V) : Control V :=
  {c with pending := some row.commandId,
          changes := fun k => if k = row.commandId then some row else c.changes k}

inductive Prepare (V : Type) where
  | refused | storageError | replay (revision : UInt64) | fresh (value : V)
  deriving DecidableEq

/-- request, deployment root and input rule validation are prior to this gate.
    Candidate validation/encoding after a fresh result may still fail. -/
def prepareInstall [DecidableEq V] (existing : Option (Control V)) (id inc installedInc : Id)
    (config policy : V) (rev epoch : UInt64) : Prepare (Control V) :=
  if id == 0 || installedInc != inc then .refused else
  match existing with
  | none => .fresh (install config id rev epoch policy)
  | some c => if c.installId == id && c.installation == config then .replay c.installRevision else .refused

/-- Production's bound intent-source branch. resumeOK covers any requested
    resumption comparison, configOK the installation digest and partition.
    room covers the fresh row's encoded-size check; validation follows. -/
def prepareIntent (c : Control V) (row : Intent V) (epoch : UInt64) (expiry : Option UInt64)
    (resumeOK configOK room : Bool) : Prepare (Intent V) :=
  match c.intents row.commandId with
  | none => .storageError
  | some (some old) => if old.digest == row.digest then .replay old.revision else .refused
  | some none =>
    if c.retired || c.pending.isSome || !resumeOK || (c.changes row.commandId).isSome ||
        row.commandId == c.installId || row.expectedEpoch != epoch || !configOK then .refused
    else match expiry with
    | none => .refused
    | some expires => if decide (row.acceptedAt < expires) && room then
                        .fresh {row with expiry := expires} else .refused

def prepareBegin (c : Control V) (proposed : Change V) (epoch : UInt64)
    (installationOK room : Bool) : Prepare (Control V) :=
  match c.changes proposed.commandId with
  | some old => if old.digest == proposed.digest then .replay old.acceptedRevision else .refused
  | none =>
    if c.retired || c.pending.isSome then .refused
    else match c.intents proposed.commandId with
    | none => .storageError
    | some (some _) => .refused
    | some none =>
      if proposed.commandId != c.installId && proposed.expectedEpoch == epoch && installationOK &&
          room && epoch != (18446744073709551615 : UInt64) then
        .fresh (beginChange c {proposed with completed := none, stops := none}) else .refused

structure State (V : Type) where
  policy : V
  epoch : UInt64
  control : Control V

inductive Finish (V : Type) where
  | refused | replay (revision : UInt64) | updated (state : State V) (revision : UInt64)

def finishState (s : State V) (ch : Change V) (id : Id) (stops : V) (rev : UInt64) : State V :=
  let completed := {ch with completed := some rev, stops := some stops}
  let control := {s.control with
    retired := ch.retire
    pending := none
    changes := fun k => if k = id then some completed else s.control.changes k}
  ⟨ch.candidatePolicy, s.epoch + 1, control⟩

def finish [DecidableEq V] (s : State V) (id : Id) (hash : String) (stops : V)
    (revision : UInt64) (signedStopsOK : Bool) (valid : State V → Bool) : Finish V :=
  match s.control.changes id with
  | none => .refused
  | some ch =>
    if ch.digest != hash then .refused
    else match ch.completed with
    | some prev => if ch.stops == some stops then .replay prev else .refused
    | none =>
      if s.control.pending != some id || s.epoch != ch.expectedEpoch ||
          !signedStopsOK || s.epoch == (18446744073709551615 : UInt64) then .refused
      else
        let next := finishState s ch id stops revision
        if valid next then .updated next revision else .refused

inductive Ack (Bytes E : Type) where | error (e : E) | unknown | reply (b : Bytes) deriving DecidableEq

/-- The input is the result already audited by the native Execute handler. -/
def executeAck (accepted : Except E Row) (release : Row → Option Bytes) : Ack Bytes E :=
  match accepted with
  | .error e => .error e
  | .ok r => match release r with | none => .unknown | some bytes => .reply bytes

def intentFence [DecidableEq V] (c : Control V) (i : Intent V) (original : V)
    (oldTerm term oldEpoch epoch now : UInt64) (liveAdmin : Bool) :=
  term == oldTerm && !c.retired && c.pending.isNone && c.installation == original &&
    epoch == oldEpoch && epoch == i.expectedEpoch && c.intents i.commandId == some (some i) &&
    decide (now < i.expiry) && liveAdmin

/-- Rust compares the Option hashes produced by staged_digest(...).ok() here. -/
def changeFence [DecidableEq V] (c : Control V) (row : Change V) (digest : Change V → Option String)
    (oldTerm term oldEpoch epoch : UInt64) (liveAdmin : Bool) :=
  term == oldTerm && !c.retired && c.pending == some row.commandId &&
    epoch == oldEpoch && c.installation == row.installation &&
    (c.changes row.commandId).any (fun actual => digest actual == digest row) && liveAdmin

structure IntentCommitment (V : Type) where
  intent : Intent V
  root : V
  partition : V
  partitionSetHash : String
  epoch : UInt64
  revision : UInt64
  term : UInt64
  deriving DecidableEq

def intentCommitment [DecidableEq V] (intent : Intent V) (configuredRoot observedRoot : V)
    (partitions : String → Option V) (setHash : String) (epoch rev term : UInt64) :
    Option (IntentCommitment V) := do
  guard (configuredRoot == observedRoot)
  let partition ← partitions intent.partition
  return ⟨intent,observedRoot,partition,setHash,epoch,rev,term⟩

structure ChangeCommitment (V : Type) where
  root : V
  stop : V
  accepted : UInt64
  epoch : UInt64
  revision : UInt64
  term : UInt64
  deriving DecidableEq

def changeCommitment [DecidableEq V] (change : Change V) (configuredRoot observedRoot : V)
    (key : String) (partitions : String → Option V) (deriveStop : Change V → V → Option V)
    (epoch rev term : UInt64) : Option (ChangeCommitment V) := do
  guard (configuredRoot == observedRoot)
  let partition ← partitions key
  let stop ← deriveStop change partition
  return ⟨observedRoot,stop,change.acceptedRevision,epoch,rev,term⟩

structure Routing (V : Type) where
  originalRequest : V
  caller : V
  root : V
  epoch : UInt64
  term : UInt64
  leader : UInt64
  voters : List UInt64
  topology : V
  revision : UInt64
  deadline : UInt64
  deriving DecidableEq

def routeDeadline (admitted lifetime expiry : UInt64) : Option UInt64 :=
  if admitted.toNat + lifetime.toNat < 2^64 then some (min (admitted + lifetime) expiry) else none

def observeRoute [DecidableEq V] (req caller root topology : V) (requested installed : Id)
    (epoch term leader rev admitted lifetime expiry : UInt64) (voters : List UInt64) :
    Option (Routing V) := do
  guard (requested == installed && voters.length == 3)
  let deadline ← routeDeadline admitted lifetime expiry
  return ⟨req,caller,root,epoch,term,leader,voters,topology,rev,deadline⟩

def routeFence [DecidableEq V] (old current : Routing V) (caller : V) (now : UInt64)
    (releaseId : Id) (signatureOK : Bool) :=
  signatureOK && releaseId != 0 && old.caller == caller && decide (now < old.deadline) &&
    current.root == old.root && current.epoch == old.epoch && current.term == old.term &&
    current.leader == old.leader && current.voters == old.voters && current.topology == old.topology &&
    decide (old.revision ≤ current.revision) && current.deadline == old.deadline &&
    current.originalRequest == old.originalRequest && current.caller == old.caller

structure RoutingRelease where
  id : Id
  originalHash : String
  revision : UInt64
  deadline : UInt64
  deriving DecidableEq

def releaseRoute [DecidableEq V] (old current : Routing V) (caller : V) (now : UInt64)
    (id : Id) (sigOK : Bool) (hash : String) : Option RoutingRelease :=
  if routeFence old current caller now id sigOK then some ⟨id,hash,current.revision,old.deadline⟩ else none

structure Writer (V : Type) where
  challenge : V
  membershipEpoch : UInt64
  term : UInt64
  revision : UInt64
  epoch : UInt64
  retirements : V
  deriving DecidableEq

/-- After the optional registration write, the protected writer must occur in
    the observed registry. The signer subsequently reloads the retirement state. -/
def writer [DecidableEq V] (challenge : V) (membership term observedRevision epoch : UInt64)
    (retirements fresh : V) (registered : Bool) (freshRevision : UInt64) : Option (Writer V) :=
  if registered && retirements == fresh && decide (observedRevision ≤ freshRevision) then
    some ⟨challenge,membership,term,observedRevision,epoch,retirements⟩ else none

end Kasumi.LifecycleApi
'''

if __name__ == '__main__':
    write_or_check('LifecycleApiSource', generate())
