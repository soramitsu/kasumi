"""Check native TargetRecovery admission, journal projection and response semantics."""
from rust_source import Cursor, body, read, reviewed_body, write_or_check


def generate():
    proto = read('crates/kasumi-client/proto/kasumi.proto')
    types = read('crates/kasumi-types/src/target_runtime_protocol.rs')
    journal = read('crates/kasumi-engine/src/target_journal.rs')
    c=Cursor(body(proto, 'service KasumiTargetRecovery'))
    names=[]
    while c.take('rpc'):
        names.append(c.word())
        c.expect('(')
        c.word()
        c.expect(') returns (')
        c.word()
        c.expect(');')
    c.done()
    if names != ['RefreshTargetWriter', 'Execute', 'ReadInitialMembershipHistory',
                 'ReadInitialStart', 'ReadDeletionStatus']:
        raise ValueError('review TargetRecovery theorems for the changed RPC surface')
    c=Cursor(body(types, 'pub enum TargetDeletionProgress'))
    progress=[]
    while c.pos < len(c.items):
        progress.append(c.word())
        c.expect(',')
    c=Cursor(body(journal,'fn from(value: TargetOwnerDrain)'))
    c.expect('match value {')
    drains=[]
    while c.take('TargetOwnerDrain::'):
        src=c.word()
        c.expect('=> Self::')
        dest=c.word()
        c.expect(',')
        drains.append((src,dest))
    c.expect('}')
    c.done()
    files={}
    for path,decl,digest in REVIEWED:
        if path not in files:
            files[path]=read(path)
        reviewed_body(files[path],decl,digest)
    for subj, label in [('TargetInitialStartStatus','kasumi.initial-start-status.v1'),
                        ('TargetInitialMembershipHistoryStatus','kasumi.initial-membership-history.v1')]:
        c=Cursor(body(types, 'impl ' + subj))
        c.expect(f'pub const CONTRACT: &\'static str = "{label}";')
    return (MODEL.replace('@METHODS@',' | '.join(names)).replace('@PROGRESS@',' | '.join(progress))
            .replace('@DRAINS@',' | '.join(a for a,_ in drains))
            .replace('@DRAINMATCH@','\n'.join(f'  | .{a} => .{b}' for a,b in drains)))


REVIEWED = [
    # Request limits count exactly the bytes serde_json::to_vec writes via to_writer.
    ('crates/kasumi-types/src/canonical_json.rs', 'fn encoded_len', '917a0e1c574f9ada291a1a927e1e795186ef20bdd8e9d649606365e9dff65135'),
    ('crates/kasumi-types/src/canonical_json.rs', 'fn measure', '6965de4716c2723e51cc9a54270770c4a4329cebc1ae835986cbe864a6c3ab23'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetDeletionQuery', '9b65e8733499fb66b185d1f82696ebccb4aa3eb9dc39b104a6bcb251e59c226a'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetInitialDispatchIdentity', 'be8f1cb3c67975083a696197dbc90bc004dd78c00178fd69508cfbb585572d28'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetInitialStartRequest', 'a2a65e8956df38d4f6736e52ecd03c76104eff16006847d7f95a24dd6915ce23'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetInitialMembershipHistoryRequest', 'b2a65a0a53ed03830b2328c62423fac48a1a67dedcbb9abae3285e48b2c3f0cc'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'pub enum TargetRuntimeStep', '84e8fd7a37c5e3b6102cf8de8652e73cebcd308bb753cbb1ccc9b84b18623d8f'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetRuntimeRequest', '0da58fc29a8712d359b20080fb04d092b7c6debb8ddb9d4da1ae7ad70ba93cb2'),
    ('crates/kasumi-server/src/rpc_target.rs', 'async fn refresh_target_writer', '3188b69f7ab34f8ec1d71144b78e3ecb138c7fe6294ccf785a6916131414b0e7'),
    ('crates/kasumi-server/src/rpc_target.rs', 'async fn execute', 'ae635a5766d13c35efc3a43f927b1eb18e4cef30dbd6ae1d3ad1fa06797af479'),
    ('crates/kasumi-server/src/rpc_target.rs', 'async fn read_initial_start', '511ab292c0e4aa3df41a3eb047ee3f260ff349f32dd3a7611a18ac8cc6aaea5a'),
    ('crates/kasumi-server/src/rpc_target.rs', 'async fn read_deletion_status', '5003f2c71232e8041247191238a8e007f6d6d4be40d17f765fdfd0059af9a742'),
    ('crates/kasumi-server/src/rpc_target.rs', 'async fn read_initial_membership_history', '1cfa5607b45a0fcce4d7f058533f888135a8850a530aca453daef28ce752cd99'),
    ('crates/kasumi-server/src/rpc_target.rs', 'fn executed_release', '276c84af6805ebb27166c0746763ac7456f9e4096c392feb9c0753dbff0854f5'),
    ('crates/kasumi-server/src/rpc_target.rs', 'fn unresolved', '1991b609185d45f3e02ce5954c3852cd59e1124e3473cef44c9e4f52e1f744e4'),
    ('crates/kasumi-server/src/rpc_target.rs', 'fn retained_error', 'cdac07353ed80f11a06f8148e61b59ca905adc8cc6915ce1a38b2da51726f52d'),
    ('crates/kasumi-server/src/target_runtime.rs', 'fn refresh_writer', '424424da9e081b5258d625147edbd4a037422e02c85a32acd736128c4b9d508f'),
    ('crates/kasumi-server/src/target_runtime.rs', 'pub(crate) async fn execute', 'c2b17157898c714b0f9a9edb52456e84f0b0087020b9ab82788ebb397904b4c0'),
    ('crates/kasumi-server/src/target_membership_status.rs', 'fn release_inner', 'f1798ccddf23306ce134b286960c97e138b91c6a4953369b7911a22f1d0620be'),
    ('crates/kasumi-server/src/target_membership_status.rs', 'async fn check_initial_membership_status', '2c926515b49d95762e63e25be6298a722a9d3d41780e63e0bba2cfc9f78db837'),
    ('crates/kasumi-server/src/target_membership_status.rs', 'fn read_initial_membership_history_inner', '76acf45d19a3519fb35f95cb04507933afe30046aa04be09d4dda9da5676369a'),
    ('crates/kasumi-server/src/target_start_status.rs', 'async fn release', '815f94dcf198c2d338d710990ee3d75e1c933ee31c66a526e16d37100f4547d8'),
    ('crates/kasumi-server/src/target_start_status.rs', 'async fn check_initial_start_status', '7937ad55a8a08f06519dd983213fb94fa7939bdfe3331c92cb4aeff5c9cdfcab'),
    ('crates/kasumi-server/src/target_start_status.rs', 'async fn read_initial_start', '87801dfb76522b3c31288257dd5695ca13f5c350facd685973c60dc5dea2a0dc'),
    ('crates/kasumi-server/src/target_deletion_status.rs', 'async fn release', 'ea958c39063dce0dfb18a7679a154a37f95b66b0a4f6858db48afbf27fd6309d'),
    ('crates/kasumi-server/src/target_deletion_status.rs', 'async fn observe_deletion', 'ea1ed144958d83199ed6c834d20f6fa3fe389f9dc6e9e6f3fbcf73d6fe4cd2e7'),
    ('crates/kasumi-server/src/target_deletion_status.rs', 'async fn read_deletion_status', 'cc32075013d9a01cb248a036a2a1b085e56dc722102f87934257681845f21174'),
    ('crates/kasumi-engine/src/target_journal.rs', 'pub fn deletion_status', '53a64a67a56a1e1394678a2aab123ef49002fc2bf20e66b1790175008f4c703f'),
    ('crates/kasumi-engine/src/target_journal_start.rs', 'fn resolve_initial_start_locked', 'e5c4e2931a6d29e98d8072b7c22f451cec2f488a243ab646abb4c848939b152a'),
    ('crates/kasumi-engine/src/target_journal_start.rs', 'pub fn resolve_initial_start', '311b53e2b967dd5ef2339bad602078e1565f9c0f06f57392acd7c6e9cb5e11fd'),
    ('crates/kasumi-engine/src/target_journal_dispatch.rs', 'fn resolve_initial_membership_history_locked', '3fce3bc2980d71d85872485fb342f8f972bed187a47c5ec9ffb6c34688f2b5bb'),
    ('crates/kasumi-engine/src/target_journal_dispatch.rs', 'pub fn resolve_initial_membership_history', '04ef93e4264297d3c9d8d1e76b52580b214cf1a94ebe539b5a016838c112bf60'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetDeletionStatus', '14069e78c71cb982c5feb45612bb458f990fc50a6d66dc898de7b009b69c3574'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetInitialStartStatus', 'c75717bbe2b8427dc3710d9e386399bbb4e784d669cf2553fe51101993af7404'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetInitialMembershipHistoryStatus', '87db136c5a2998e944db42e6a8be9392bbed75167fd51eafada97e3227dd3b28'),
    ('crates/kasumi-types/src/target_runtime_protocol.rs', 'impl TargetExecuteRequest', 'b6759cfedb2dafb84e118c926aab17f36f33962f9c949563ffbda0b35acafb4f'),
]

MODEL = '''-- Generated by scripts/target_api.py.
namespace Kasumi.TargetApi
abbrev Id := BitVec 128
inductive Method where | @METHODS@ deriving DecidableEq, Repr
inductive Progress where | @PROGRESS@ deriving DecidableEq, Repr
inductive Drain where | @DRAINS@ deriving DecidableEq, Repr
inductive Cleanup where | deleting | unlinked | parentSynced | deleted deriving DecidableEq, Repr

def drainProgress : Drain → Progress
@DRAINMATCH@

def progress (owner : Option Drain) : Option Cleanup → Progress
  | none => (owner.map drainProgress).getD .StopRecorded
  | some .deleting => .Deleting
  | some .unlinked => .Unlinked
  | some .parentSynced => .ParentSynced
  | some .deleted => .Deleted

structure Query where
  op : Id
  phase : Id
  target : Id
  node : UInt64
  deriving DecidableEq

structure Deletion where
  query : Query
  intent : Id
  attempt : Id
  receipt : String
  binding : Option String
  progress : Progress
  deriving DecidableEq

def validQuery (q : Query) :=
  q.node != 0 && q.op != 0 && q.phase != 0 && q.target != 0

inductive Marked where | pending | stopped | other deriving DecidableEq, Repr

/-- Pending requires the exact live intent, resolved requires a matching signed
    historical acknowledgement and absence of a live intent. -/
def evidence : Marked → Option Bool → Bool → Bool
  | .pending, some sameIntent, _ => sameIntent
  | .stopped, none, validSignedHistory => validSignedHistory
  | _, _, _ => false

def bindingRequired : Progress → Bool
  | .Deleting | .Unlinked | .ParentSynced => true
  | _ => false

/-- The journal has already checked the operation/phase/node against a
    Control StopLocal effect and the signed local stop. The supplied hashes
    are computed from that stop and its original physical binding. -/
def deletion (query : Query) (intent attempt : Id) (receipt : String)
    (binding : Option String) (physical : Option Cleanup) (owner : Option Drain)
    (marked : Marked) (liveIntent : Option Bool) (signedOK : Bool) (validHash : String → Bool) : Option Deletion :=
  let p := progress owner physical
  let bound : Bool := binding.elim (!bindingRequired p) validHash
  if validQuery query && evidence marked liveIntent signedOK &&
      (marked == .pending || p == .Deleted) &&
      intent != 0 && attempt != 0 && validHash receipt && bound
  then some ⟨query,intent,attempt,receipt,binding,p⟩ else none

structure Identity where
  op : Id
  phase : Id
  attempt : Id
  digest : String
  deriving DecidableEq
inductive StepClass where | quorumStart | initialize | other deriving DecidableEq
def firstMembership (step : StepClass) := step != .other

def validIdentity (node : UInt64) (i : Identity) (frozen : String) (validHash : String → Bool) :=
  node != 0 && i.op != 0 && i.phase != 0 && i.attempt != 0 &&
    validHash i.digest && i.digest == frozen

/-- The envelope size here is the serialized typed value checked by Rust. -/
def executeEnvelope (node : UInt64) (step : StepClass) (claim : Option Identity)
    (frozen : String) (validHash : String → Bool) (requestValid : Bool) (size : Nat) :=
  node != 0 && requestValid && firstMembership step == claim.isSome &&
    claim.elim true (fun i => validIdentity node i frozen validHash) && decide (size ≤ 524288)

def statusQuery (startOnly : Bool) (target : Id) (node : UInt64) (step : StepClass) (id : Identity)
    (frozen : String) (validHash : String → Bool) (size : Nat) :=
  target != 0 && firstMembership step && (!startOnly || step == .quorumStart) &&
    validIdentity node id frozen validHash && decide (size ≤ 524288)

structure Start where
  contract : String
  target : Id
  node : UInt64
  identity : Identity
  origin : String
  deriving DecidableEq
structure History where
  contract : String
  target : Id
  identity : Identity
  first : UInt64
  applied : UInt64
  committed : UInt64
  deriving DecidableEq

/-- The original installed Control observation, its owned Start child and
    journal, group lock and query validation are prerequisites to construction. -/
def start (target : Id) (node : UInt64) (id : Identity) (origin : String) : Start :=
  ⟨"kasumi.initial-start-status.v1", target,node,id,origin⟩

def history (target : Id) (requested stored : Identity) (first applied committed : UInt64) :
    Option History :=
  if stored == requested && first ≤ applied && first ≤ committed then
    some ⟨"kasumi.initial-membership-history.v1", target,stored,first,applied,committed⟩
  else none

def historicalFence (old fresh : History) :=
  fresh.identity == old.identity && fresh.first == old.first &&
  fresh.applied ≥ old.applied && fresh.committed ≥ old.committed

/-- Read endpoints each sample twice after their first encoded snapshot. Both
    samples rerun full query validation. For the history endpoint only the
    indexes may advance. -/
def readRelease (permits : T → T → Bool) (original a b : T) (live : Bool) (encode : T → Bytes) :=
  if permits original a && permits original b && live then some (encode original) else none

/-- The three read handlers have a common observable boundary. Each Option is
    the result of one full runtime observation, including its own admission and
    validation. The second observation additionally includes the release audit.
    An encoder failure or any rejected observation prevents a response. -/
def readRpc (permits : T → T → Bool) (original first second : Option T)
    (audit live : Bool) (encode : T → Option Bytes) : Option Bytes := do
  let row ← original
  guard audit
  let encoded ← encode row
  let a ← first
  let b ← second
  readRelease permits row a b live (fun _ => encoded)

structure WriterReceipt where
  requestHash : String
  catalog : Id
  stateHash : String
  deriving DecidableEq

def refresh (bodyBytes : Nat) (rootOK verifierOK : Bool) (requested observed hash : String)
    (catalog : Id) (otherOK : Bool) : Option WriterReceipt :=
  if decide (bodyBytes ≤ 4096) && rootOK && verifierOK && requested == observed && otherOK then
    some ⟨hash,catalog,observed⟩ else none

/-- An accept() error is opaque. Its side effects are outside this model. An
    acknowledged successful accept followed by lost liveness is explicitly
    classified UnknownOutcome in the runtime, before the outer RPC audit. -/
inductive AcceptedWriter where | receipt (row : WriterReceipt) | unknown deriving DecidableEq
def afterWriterPersistence (live : Bool) (row : WriterReceipt) : AcceptedWriter :=
  if live then .receipt row else .unknown

inductive ExecuteResult (Bytes Error : Type) where
  | reply (bytes : Bytes) | failure (marker : Error) | unknown
  deriving DecidableEq

/-- An execution error is its audited retained marker. Once execution returns
    a reply, all late output / fence / liveness failures withhold its ack. -/
def execute (admitted : Except Error T) (auditOK : Bool) (encode : T → Option Bytes)
    (releaseA releaseB live : Bool) : ExecuteResult Bytes Error :=
  match admitted with
  | .error marker => .failure marker
  | .ok row =>
    if !auditOK then .unknown
    else match encode row with
      | none => .unknown
      | some bytes => if releaseA && releaseB && live then .reply bytes else .unknown

end Kasumi.TargetApi
'''

if __name__ == '__main__':
    write_or_check('TargetApiSource', generate())
