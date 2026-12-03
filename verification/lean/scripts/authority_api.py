"""Source drift and enumeration checks on the non-lease Authority RPC proofs."""
from native import position
from rust_source import Cursor, body, read, reviewed_body, write_or_check


def variant_names(items):
    cursor = Cursor(items)
    result = []
    while cursor.pos < len(cursor.items):
        result.append(cursor.word())
        if cursor.pos < len(items) and items[cursor.pos] in ('(', '{'):
            opening = items[cursor.pos]
            closing = {'(': ')', '{': '}'}[opening]
            depth = 1
            cursor.pos += 1
            while depth:
                tok = items[cursor.pos]
                depth += (tok == opening) - (tok == closing)
                cursor.pos += 1
        cursor.expect(',')
    return result


def generate():
    protocol = read('crates/kasumi-types/src/authority_protocol.rs')
    ref = body(protocol[:position(protocol, 'pub struct RecoveryTarget')], 'impl LifecycleAuthorityReference')
    reviewed_body(ref, 'fn validate(', '471823721bab3b83354b827d0e2e7c38749e593f373eee6e9126fd04d52ec264')
    reviewed_body(ref, 'fn key(', 'bdf1988508a514bb8287cd328b31d966da09a53ca3ba01860782727b16c25751')
    reviewed_body(read('crates/kasumi-authority/src/lifecycle_state.rs'), 'fn lifecycle_receipt(', '4c1458729264d7cb0b9376646b87d2aee4453b4769f335b90041217e286eb3a0')
    for path, declarations in REVIEWED.items():
        src = read(path)
        for decl, digest in declarations:
            reviewed_body(src, decl, digest)
    c = Cursor(body(read('crates/kasumi-client/proto/kasumi.proto'), 'service KasumiAuthority'))
    methods = []
    while c.take('rpc'):
        name = c.word()
        methods.append(name)
        request = 'AuthorityReceiptRequest' if name == 'Receipt' else 'AuthorityJsonRequest'
        c.expect(f'({request}) returns (AuthorityJsonResponse);')
    c.done()
    expected = 'ObserveControlSigner SigningMaintenance SignerMaintenance SignerCoverage Maintenance ExecuteLifecycle ReadLifecycleReceipt VerifyControlStop AcquireLifecycle DiscoverLease ReadIssuerStop VerifyTargetStop AcquireLease Execute Receipt'.split()
    if methods != expected:
        raise ValueError('review the changed Authority service')
    s = MODEL.replace('@METHODS@', ' | '.join(m for m in methods if m not in ('AcquireLease', 'DiscoverLease')))
    for label, path, name in (
        ('ACTIONS','crates/kasumi-types/src/authority_protocol.rs','AuthorityAction'),
        ('PHASES','crates/kasumi-types/src/lifecycle.rs','LifecyclePhase'),
        ('MAINTENANCE','crates/kasumi-serving/src/maintenance.rs','AuthorityMaintenancePhase'),
    ):
        variants = variant_names(body(read(path), 'pub enum ' + name))
        s = s.replace('@' + label + '@', ' | '.join(variants))
    return s


REVIEWED = {
    'crates/kasumi-server/src/rpc_authority.rs': [
        ('async fn release', '29155e76e4960bf9aea3f317fdf9cb8f84e4f9d99ecec2eccd02450c8f9b4266'),
        ('async fn signer_coverage', 'ce2d3fd947417dc9fa2d0d3637f75ad07444f1d8dc073e1560ccb836facc4eec'),
        ('async fn observe_control_signer', '48066c1e96f7fc0d3ecc73457bbcb633033b07baf388a9c6cefe82dcaf9e3a5a'),
        ('async fn signing_maintenance', '8bbef8fc45eac37a48fbe1147c5ce484b3dd9fa04aa25e7f01964aee79725176'),
        ('async fn signer_maintenance', '6989cd4af19618168c9fefaad1998cb0ed75ece4c9800058545c4db8c9556626'),
        ('async fn maintenance', 'ea2021685b6b4565efb63da04207a8e883348d36124954403919d5f430856879'),
        ('async fn execute_lifecycle', '66dcba9155f8c50ce729f67a0dbe74c9306bf5cab7d832eb9d2bb87bc3bb8c21'),
        ('async fn read_lifecycle_receipt', '41984c04eda331e0b7451cb70615d9640cc288be87c7a3eb96bbf06b2c48bc44'),
        ('async fn verify_control_stop', '77b4213efa9742f91cde0704b158f88583b3be0f8acab4b7c3c5e97b980cd46e'),
        ('async fn acquire_lifecycle', 'f42910f0a008996f3c534e90d2dd351758d9c93b1e59e53e671c50c54b7a4df8'),
        ('async fn read_issuer_stop', '8a322874cf04202ca8a06ecfea13bcc128bf51c66d53413732291a81f22dda8f'),
        ('async fn verify_target_stop', '7f619be6bbabffc71313f0d35476d667a73113c3684a123904f7fafd9eddd2d1'),
        ('async fn execute', '153d5b8559511addb881d212c9d81f8aec1687f98ef6aa99605c0c9435a25728'),
        ('async fn receipt', '1bbf99943234d36557de5df6b9ca56faae05a16da581e576d88995c482ad7d70'),
    ],
    'crates/kasumi-authority/src/state.rs': [
        ('fn effect', '7b7c02462a92cbe5e3a789fe02519fe535362546f71b273e89b8c12856ed63ea'),
        ('fn reduce', '42df90a58b8e1d257563a9882ddbf5e4c686175ceda770c3df64f43f40b88884'),
        ('pub fn stopped_target', '271a3420fb71c118aa375314ae0c9f4e4baf6bcb63908ae41f24fe09bb8db387'),
        ('pub fn receipt', 'ad0023371640f8f9c4d7efb601e9e80e8d58faf2294c8ba0a002df801c9296db'),
    ],
    'crates/kasumi-authority/src/service.rs': [
        ('pub async fn receipt', 'b5e4c5c6d4fc8dad0517506d5dc5296a9acf9d49f2e4a250ce74955a60031021'),
        ('pub async fn execute', 'a685d77e3a341f5bbb60205c8affa3360ccca7398da43becb6bdf0cff99af990'),
        ('async fn execute_owned', 'e422d9329472b11b2489089a5b8653e9f21bd791a32d2d0b999b61b2222bf221'),
        ('impl AuthorityResponseFence', 'cc5e42d486813c702b3383622215173d24f49d002fdf4deef9a6c222600f5b54'),
    ],
    'crates/kasumi-authority/src/lifecycle_state.rs': [
        ('pub fn lifecycle_receipt', '4c1458729264d7cb0b9376646b87d2aee4453b4769f335b90041217e286eb3a0'),
        ('fn reduce_lifecycle', 'e985c9e64f774e86f42441b8fa9c7876598d92f2cfc76901ee7c5bd3bf0fb389'),
        ('pub fn lifecycle_lease_view', '58b44cae5fe66b46265acd775abb8d2f3af45bcaf78f4de960fee6321bebfeb4'),
        ('impl ControlEpochRecord', '91264fcbe0d8d851e3d197b110c86977cb5d8d9e6bfe116a959bafdd88eab15b'),
    ],
    'crates/kasumi-authority/src/lifecycle_service.rs': [
        ('async fn execute_lifecycle', '66a1a46b64ea277edd4a33d5a3432abc0cd44e9c2cbbf2808f276f4482ca0a63'),
        ('async fn execute_lifecycle_owned', '00dba575e762270fe6af1f822580ba715872d7f3aeae385270a162967012b362'),
        ('async fn release_lifecycle', 'ddb2ab775030d2f057ce2d63b763f7cb51ae54a9bc69cb51adde74ecad659047'),
        ('async fn read_lifecycle_receipt', 'ba3def00005f63ca1ec68fa39dd5f4b0549f11493487f8e5b7ca599f8e48093a'),
        ('async fn verify_control_stop', '4a59835a52bdc10ef007d09321c47403fb2424519ddb75ef1a8bc748cc292373'),
        ('async fn acquire_lifecycle', '13453d9aca5ebce0f12b8ab9a43fb190c4ee613883cb6a0ad8e5a3ea8a192cf6'),
    ],
    'crates/kasumi-authority/src/target_stop_service.rs': [
        ('async fn issuer_stop_status', 'deb826b33e6f5dc5033706aaeffde9696457ab8cf046adf3f62c6dddf3dae768'),
        ('async fn verify_target_stop', '0e7d19782c059e2f1224760c74fb44eb821546eba839b54f011a3cd5e9f52e65'),
    ],
    'crates/kasumi-authority/src/issuer_stop_storage.rs': [
        ('fn observed_stop', '89da0c9610d53d315f82abc6ef71128e54ec9bd7cfc2e5c28c8c51a529cfa891'),
    ],
    'crates/kasumi-authority/src/control_signer_service.rs': [
        ('async fn observe_control_signer', 'ef02c912c3f61d9b349162e5cd280fda32bc0493467e2fde83ec8cae2ef2bd56'),
        ('impl ControlSignerObservationFence', '874a52a6a452247d47df6fcaea43558c0feeb9fbab16191a0f77a0cc1a50af26'),
    ],
    'crates/kasumi-authority/src/signer_coverage_service.rs': [
        ('async fn signer_coverage', 'faddf3033b907d20c792db207b9d7bc31eec10627ac0616abb3aa87de4ee38a9'),
    ],
    'crates/kasumi-authority/src/signing_state.rs': [
        ('fn apply_signing_transition', '2e37215ccc39920b68d6baac8edaef0434a101247eed57f02c9fbb7d01b896a5'),
        ('fn prepare_signing_transition', 'bf582da3a90714cd72d028acdab297d86fbb2ad4970f7c0a6a174b0210b4908a'),
    ],
    'crates/kasumi-authority/src/signing_administration.rs': [
        ('async fn signing_maintenance', '534f016d037dc7fa7217fa95925a18fcccd97bb29c083da127fa09370a7338bd'),
    ],
    'crates/kasumi-authority/src/maintenance_state.rs': [
        ('fn reduce_maintenance', '6ebbe4d574cf0f0af8c9717651256d863e1753fe666b29d8905d793452ee5afe'),
    ],
    'crates/kasumi-authority/src/maintenance_service.rs': [
        ('async fn maintenance', '7ae987d2e95b106ee5beebadb2ebb1a62026b1ef70ddfd25b47e83dd29986873'),
        ('async fn maintenance_owned', '4af845ed4dd83446a8468c17f1bbf907d7c9c7c8871a6cca415cc21bbf97319c'),
    ],
    'crates/kasumi-types/src/authority_protocol.rs': [
        ('impl AuthorityCommand', '140ee68de3d0a92fb7ccdfed8bd29ae8e9a1a3335486200886d8dcb620d528f6'),
        ('pub enum AuthorityAction', '308f55167b65c202df1e9514525b9a617d7c3426ccd940b0c1361e991990e3b0'),
    ],
    'crates/kasumi-serving/src/maintenance.rs': [
        ('pub enum AuthorityMaintenanceRequest', 'c4611c18ba72d86fa70edd4f3fcfe17296b952d3b80efbde135735727e3cbc4c'),
        ('pub enum AuthorityMaintenancePhase', '659ccdee94bd483a1bf8f33ca5d0e5d9dbd270f42ecbfb656ee998518b6c1ad9'),
        ('impl AuthorityMaintenancePhase', '5a3c0aa3608b12d8f2bb3c4531d1a0177a08d94ea49d03204150357be6309377'),
    ],
    'crates/kasumi-serving/src/authority_signing.rs': [
        ('pub enum AuthoritySigningAction', '5ec49f6ea64e1e74e613ef902e3c7fd1435bef26cb63b8ab09bc812eeba2b90e'),
    ],
    'crates/kasumi-serving/src/signer_maintenance.rs': [
        ('pub enum SignerVerifierAction', '7b453c0a0475901e14a7424d953e379e234c8782330fa6d2a8e484b9fcce8b59'),
    ],
    'crates/kasumi-serving/src/signer_coverage.rs': [
        ('pub enum SignerCoverageRequest', '2b2b8c73fa844a664e779dbbec3247cd94396d722e8f69c5f5c6a8e8083bd422'),
    ],
}

MODEL = '''-- Generated by scripts/authority_api.py.
namespace Kasumi.AuthorityApi
abbrev Id := BitVec 128
inductive Method where | @METHODS@ deriving DecidableEq, Repr
inductive Action where | @ACTIONS@ deriving DecidableEq, Repr
inductive Phase where | @PHASES@ deriving DecidableEq, Repr
inductive MaintenancePhase where | @MAINTENANCE@ deriving DecidableEq, Repr

/-- A successful status lookup distinguishes an absent key from a failed store
    read or unsuccessful signature. This applies to both kinds of receipt. -/
def signedLookup (original : Option (Option R)) (sign : R → Option S) : Option (Option S) := do
  let value ← original
  match value with
  | none => pure none
  | some r => (sign r).map some

inductive Replay (T : Type) where | prior (x : T) | conflict | fresh deriving DecidableEq
def replay (existing : Option R) (digest : R → String) (requested : String) : Replay R :=
  match existing with
  | none => .fresh
  | some r => if digest r == requested then .prior r else .conflict

structure Target (V : Type) where
  inc : Id
  nodes : V
  checkpoint : V
  deriving DecidableEq
structure Tenant (V : Type) where
  inc : Id
  epoch : UInt64
  nodes : V
  checkpoint : Option V
  fence : Option (Id × String)
  deriving DecidableEq

def max64 : UInt64 := 18446744073709551615
def enroll (existing : Option (Tenant V)) (stopped verifierOK : Bool) (inc : Id) (nodes : V) : Option (Tenant V) :=
  if verifierOK && !stopped && existing.isNone then some ⟨inc,1,nodes,none,none⟩ else none

def fence (old : Tenant V) (inc : Id) (epoch : UInt64) (receipt : Id × String) : Option (Tenant V) :=
  if old.inc == inc && old.epoch == epoch && old.fence.isNone then some {old with fence := some receipt} else none

def prepareTarget (old : Tenant V) (source : Id) (epoch : UInt64) (target : Target V)
    (verifierOK stopped prepared incarnated : Bool) : Option (Target V × UInt64) :=
  if verifierOK && old.inc == source && old.epoch == epoch && old.fence.isNone &&
      !stopped && !prepared && !incarnated then some (target,epoch + 1) else none

/-- Phase-specific control proof, manifest node validation, backup validation,
    and the comparison against any retained preparation precede this update. -/
def activate (old : Tenant V) (fenceId : Id) (digest : String) (drained : Option String)
    (target : Target V) (stopped used verifierOK controlOK targetOK prepOK : Bool) : Option (Tenant V) :=
  if old.fence == some (fenceId,digest) && drained == some digest && verifierOK && controlOK &&
      targetOK && !stopped && !used && prepOK && old.epoch != max64 then
    some ⟨target.inc,old.epoch + 1,target.nodes,some target.checkpoint,none⟩ else none

inductive StopDecision (R : Type) where | alreadyActivated (r : R) | prior (r : R) | record | conflict deriving DecidableEq
def stopTarget (activated stopped : Option (R × Bool)) (sourceOK preparationOK : Bool) : StopDecision R :=
  match activated with
  | some (r,true) => .alreadyActivated r
  | some (_,false) => .conflict
  | none => match stopped with
    | some (r,true) => .prior r
    | some (_,false) => .conflict
    | none => if sourceOK && preparationOK then .record else .conflict

/-- Same-identity activation resolution returns the original receipt. A miss
    writes a synthetic ActivationStopped receipt at the ORIGINAL activation key. -/
def stopActivation (existing : Option R) (digest : R → String) (wanted : String)
    (activationStopped : R) : Option R :=
  match replay existing digest wanted with
  | .prior r => some r | .fresh => some activationStopped | .conflict => none

def replaceAdmins (epoch : UInt64) (administrators : A) : Option (UInt64 × A) :=
  if epoch == max64 then none else some (epoch + 1, administrators)

structure AuthorityReceipt (V : Type) where
  authority : Id
  manifest : String
  partition : UInt16
  command : V
  commandHash : String
  principal : String
  term : UInt64
  revision : UInt64
  admitted : UInt64
  outcome : V
  deriving DecidableEq

/-- The permanent receipt includes an explicit Rejected outcome for a business
    rejection. Host/storage errors and rejected admission are outside this
    publication; resource charge and record bounds must accept its batch. -/
def ordered (previous : Option (AuthorityReceipt V)) (digest : String)
    (admitted deadline expectedEpoch actualEpoch : UInt64) (fresh : AuthorityReceipt V)
    (fits : Bool) : Option (AuthorityReceipt V) :=
  match replay previous (·.commandHash) digest with
  | .conflict => none | .prior old => some old
  | .fresh => if decide (admitted ≤ deadline) && expectedEpoch == actualEpoch && fits then some fresh else none

inductive EffectResult (V E : Type) where
  | physicalFailure | rejected (reason : E) | applied (outcome : V)
  deriving DecidableEq

/-- A tagged business rejection is itself represented in the permanent outcome,
    under the exact command key. An outer physical error yields no constructed
    receipt. The candidate is built from the original packet and log position. -/
def makeReceipt (authority : Id) (manifest : String) (partition : UInt16) (command : V)
    (digest principal : String) (term revision admitted : UInt64) (eff : EffectResult V E)
    (rejection : E → V) : Option (AuthorityReceipt V) :=
  let build := fun outcome => AuthorityReceipt.mk authority manifest partition command digest principal term revision admitted outcome
  match eff with
  | .physicalFailure => none | .rejected reason => some (build (rejection reason))
  | .applied outcome => some (build outcome)

def publishAt (receipts : String → Id → Option (AuthorityReceipt V)) (tenant : String)
    (id : Id) (receipt : AuthorityReceipt V) :=
  fun who key => if who == tenant && key == id then some receipt else receipts who key

/-- Signing, authorized release and JSON encoding may each fail. The following
    success model treats their composition as a partial operation on the value. -/
def readReceipt (receipts : String → Id → Option (AuthorityReceipt V)) (tenant : String)
    (id : Id) (sign : AuthorityReceipt V → Option S) (encode : Option S → Option Bytes) :=
  (signedLookup (some (receipts tenant id)) sign).bind encode

structure LifecycleReceipt (V : Type) where
  authority : Id
  manifest : String
  partition : UInt16
  reference : V
  request : V
  requestHash : String
  principal : String
  revision : UInt64
  term : UInt64
  deriving DecidableEq

inductive LAction where | acceptIntent | stopEpoch deriving DecidableEq
structure EpochView (A : Type) where
  /-- Includes installation, partition, root, first intent and subset digest. -/
  anchor : Option A
  stopped : Bool
  openEpochs : UInt64
  epochs : UInt64
  deriving DecidableEq

/-- Only the population of this epoch key and global epoch counters is modeled;
    the fresh receipt is additionally published at its exact reference key. -/
def epochUpdate (prior : EpochView A) (action : LAction) (candidate : A) (anchorOK freshVerifier : Bool)
    (admitted expiry : UInt64) : Option (EpochView A) :=
  match action with
  | .acceptIntent =>
    if !freshVerifier || admitted ≥ expiry || prior.stopped then none
    else match prior.anchor with
    | some _ => if anchorOK then some prior else none
    | none => if prior.openEpochs == max64 || prior.epochs == max64 then none else
        some {prior with anchor := some candidate, openEpochs := prior.openEpochs + 1, epochs := prior.epochs + 1}
  | .stopEpoch =>
    match prior.anchor with
    | none => some {prior with stopped := true}
    | some _ => if anchorOK && prior.openEpochs != 0 then
        some {prior with stopped := true, openEpochs := prior.openEpochs - 1} else none

/-- All reference, signature and admin admission checks have succeeded.
    The host's final size and completion-reserve checks are represented by fits. -/
def lifecycleApply (prior : EpochView A) (old : Option (LifecycleReceipt V)) (row : LifecycleReceipt V)
    (act : LAction) (candidate : A) (matchAnchor verifier : Bool)
    (now expiry : UInt64) (fits : Bool) : Option (EpochView A × LifecycleReceipt V) :=
  match replay old (·.requestHash) row.requestHash with
  | .prior receipt => some (prior,receipt)
  | .conflict => none
  | .fresh => if fits then (epochUpdate prior act candidate matchAnchor verifier now expiry).map (·,row) else none

inductive Purpose where | localStop (stopHash : String) | serving | restorePreparation deriving DecidableEq
def mayUseActivated : Phase → Bool
  | .Activate | .InspectTarget | .InspectCompletionAttempt | .InspectCompletionResolution
  | .ResolveComplete | .MaintainTarget => true
  | .Materialize | .ResumeMaterialize | .Initialize | .Complete | .InspectInitialMembership | .StopLocal => false

def lifecyclePurpose (phase : Phase) (epochStopped : Bool) (targetStop : Option String)
    (exactStop exactPreparation sourceHead activatedHead : Bool) : Option Purpose :=
  if epochStopped then none else
  if phase == .StopLocal then if exactStop then targetStop.map Purpose.localStop else none
  else if targetStop.isSome || !exactPreparation then none
  else if mayUseActivated phase && activatedHead then some .serving
  else if sourceHead && phase != .Activate then some .restorePreparation else none

/-- A grant has separate maximum lifetime and original-credential lifetime. -/
def grantLifetime (now max originalExpiry : UInt64) (nodeExpiry : Option UInt64) : Option (UInt64 × UInt64) := do
  let expires ← nodeExpiry
  let cap := min expires originalExpiry
  if now < cap then return (max,min max (cap - now)) else none

inductive Stage where | submitting | committed | draining | drained deriving DecidableEq
structure IssuerStop where
  stage : Stage
  firstHash : Option String
  deriving DecidableEq
/-- After matching slot, original command hash, target and installed member,
    distinct results represent a missing stop versus inconsistent progress. -/
def issuerStop (row : IssuerStop) (original : Option (Option String)) : Option (Option IssuerStop) :=
  match original with
  | none => if row.stage == .submitting then some (some row) else none
  | some none => some none
  | some (some first) => if row.stage == .submitting then
      some (some ⟨.committed,some first⟩)
    else if row.firstHash == some first then some (some row) else none

structure StopProof (V : Type) where
  stop : V
  acceptedRev : UInt64
  acceptedTerm : UInt64
  observedRev : UInt64
  observedTerm : UInt64
  drain : UInt64
  deriving DecidableEq

def verifyControlStop (isStopRef isStopReceipt : Bool) (witnessBefore witnessAfter : Bool)
    (stop : V) (rev term nowRev nowTerm duration : UInt64) : Option (StopProof V) :=
  if isStopRef && isStopReceipt && witnessBefore && witnessAfter then
    some ⟨stop,rev,term,nowRev,nowTerm,duration⟩ else none

def permanentTarget [DecidableEq O] (requestDigest referenceDigest : String) (requested : O)
    (record : Option (R × O)) (isStopped : Bool) : Option R :=
  if requestDigest != referenceDigest || !isStopped then none else
    match record with | some (r,o) => if o == requested then some r else none | none => none

def targetProof [DecidableEq R] (original fresh : R) (requestTerm finalTerm : UInt64)
    (interval finalInterval : Id) (firstDrain secondDrain : Bool) : Option R :=
  if original == fresh && requestTerm == finalTerm && interval == finalInterval && firstDrain && secondDrain
  then some original else none

def maintenanceStop (pendingMatches : Bool) : MaintenancePhase → Option MaintenancePhase
  | .Completed => some .Completed | .Stopped => some .Stopped | .Rejected => some .Rejected
  | .Prepared => if pendingMatches then some .Stopped else none
  | .Dispatched | .Draining => none

structure SigningHead (V : Type) where
  active : V
  staged : Option (Id × V × V)
  /-- Staging op, activation op, revision, prior cert, frozen roster. -/
  retirement : Option (Id × Id × UInt64 × V × V)
  revision : UInt64
  deriving DecidableEq

def activateSigner (head : SigningHead V) (id stageId : Id) (revision : UInt64) (freezeOK : Bool) : Option (SigningHead V) := do
  let (_,candidate,roster) ← head.staged
  guard freezeOK
  return ⟨candidate,none,some (stageId,id,revision,head.active,roster),revision⟩

inductive SignerReceipt (V : Type) where | conflict | status (r : V) | dispatch | forbidden deriving DecidableEq
def administerSigner [DecidableEq V] (command : V) (prior : Option (V × V))
    (directive : Bool) (deadline : UInt64) (expiry : Option UInt64) : SignerReceipt V :=
  match prior with
  | some (requested,r) => if requested == command then .status r else .conflict
  | none => if directive && expiry.any (fun e => decide (deadline ≤ e)) then .dispatch else .forbidden

inductive Coverage where | start | resume | status deriving DecidableEq
def contactVerifier (action : Coverage) (ackPresent : Bool) := action == .resume && !ackPresent

def controlSignerLifetime (now max : UInt64) (expiry : Option UInt64) : Option UInt64 := do
  let e ← expiry
  if now < e then some (min (e - now) max) else none

inductive LateFailure where | ordinary | grpcUnknown | kasumiUnknown deriving DecidableEq

/-- The mutation argument is chosen by the nested signing, coverage or
    maintenance request. Other methods ignore it. -/
def lateFailure (method : Method) (mutation : Bool) (encoding : Bool) : LateFailure :=
  match method with
  | .SigningMaintenance | .SignerMaintenance | .SignerCoverage =>
    if mutation then .grpcUnknown else .ordinary
  | .Maintenance => if mutation && !encoding then .kasumiUnknown else .ordinary
  | .Execute | .ExecuteLifecycle => if encoding then .grpcUnknown else .kasumiUnknown
  | .ObserveControlSigner | .ReadLifecycleReceipt | .VerifyControlStop | .AcquireLifecycle
  | .ReadIssuerStop | .VerifyTargetStop | .Receipt => .ordinary

end Kasumi.AuthorityApi
'''

if __name__ == '__main__':
    write_or_check('AuthorityApiSource', generate())
