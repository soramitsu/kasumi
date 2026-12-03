"""Bind full Manage payloads, successful responses and state updates to Rust."""
from rust_source import Cursor, body, read, reviewed_body, tokens, write_or_check


def exact(src, decl, fragment):
    c = Cursor(body(src, decl))
    c.expect(fragment)
    c.done()


def requests(src):
    c = Cursor(body(src, 'pub enum ManagementCommand'))
    constructors = []
    routing = []
    while c.pos < len(c.items):
        name = c.word()
        fields = []
        if c.take('{'):
            while not c.take('}'):
                attr = c.word()
                c.expect(':')
                ty = {'String':'String','u64':'UInt64','Uuid':'BitVec 128','BTreeSet':'Voters'}[c.word()]
                if ty == 'Voters':
                    c.expect('<u64>')
                c.expect(',')
                fields.append((attr,ty))
        c.expect(',')
        args = ''.join(' (' + k + ' : ' + v + ')' for k,v in fields)
        constructors.append('  | ' + name + args)
        pat = ' '.join(k if k == 'tenant' else '_' for k,v in fields)
        routing.append(('  | .' + name + ' ' + pat).rstrip() + ' => .' + name +
                       (' tenant' if any(k=='tenant' for k,_ in fields) else ''))
    return '\n'.join(constructors), '\n'.join(routing)


def generate():
    admin = read('crates/kasumi-server/src/administration.rs')
    attrs = tokens('#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)] pub enum ManagementCommand')
    if sum(admin[i:i+len(attrs)] == attrs for i in range(len(admin))) != 1:
        raise ValueError('unexpected management JSON discriminator')
    constructors, routing = requests(admin)
    # The store updates durable and in-memory key maps in this order.
    store = read('crates/kasumi-store/src/lib.rs')
    exact(store, 'pub async fn rotate_data_key(', '''
      let _access=AccessGuard(self);let _refresh=self.refresh.lock().await;self.check_access()?;
      let generated=tokio::time::timeout(PROVIDER_TIMEOUT,self.provider.generate_key(&self.tenant)).await??;
      let key=tokio::time::timeout(PROVIDER_TIMEOUT,self.provider.unwrap_key(&self.tenant,&generated.wrapped),).await??;
      let _mutation=self.mutations.lock();let mut state=self.state.write();self.require_access(&state)?;
      let mut catalog=self.clone_catalog_for_mutation()?;
      ensure!(catalog.keys.len()<1024,"too many retained data keys");
      catalog.keys.get(&catalog.active).context("active data key missing")?.check_successor(&generated.wrapped)?;
      let id=Uuid::new_v4().to_string();catalog.keys.insert(id.clone(),generated.wrapped);
      catalog.active=id.clone();self.node.save_catalog(&self.tenant,&catalog)?;
      state.keys.insert(id,key);self.replace_catalog(catalog);
      self.require_access(&state).context("key rotation committed but access expired before acknowledgment; outcome unknown",)
    ''')
    exact(store, 'fn replace_catalog(', '''let (catalog,charge)=admitted.into_parts();
      *self.catalog.write()=catalog;*self.catalog_charge.lock()=charge;''')
    exact(admin, 'fn publish_voters(', '''
      let route=topology.tenants.get_mut(tenant).ok_or_else(||{kasumi_types::Error::new(
        kasumi_types::ErrorCode::InvalidArgument,"membership publication requires a tenant route",)})?;
      if route.voters==voters{return Ok(None);}
      let key=hex_digest(format!("{tenant}/{}/{membership}",route.incarnation).as_bytes());
      route.voters=voters;Ok(Some(format!("membership-{key}")))''')
    # Bind every remaining handler and its dispatch/response construction, including
    # effectful work represented by host outcomes. main Manage admission/encoding
    # and retained enrollment routing are checked separately by management.py.
    files = {}
    for path,decl,digest in REVIEWED:
        if path not in files:
            files[path]=read(path)
        reviewed_body(files[path], decl, digest)
    return MODEL.replace('@REQUEST@',constructors).replace('@COMMAND@',routing)


REVIEWED = [
    ('crates/kasumi-server/src/configured_tenant_enrollment.rs', 'fn prepare_owned', '6b1fb7153b1650f67859a7617c1f9c0fe0000be9ec90abe54780d336eaf9825d'),
    ('crates/kasumi-server/src/configured_tenant_enrollment.rs', 'fn enrollment_proposal', 'cd7432d46463a4e90e96504c875b1d88ea5a4075ad8ed405cdb2fcd922212978'),
    ('crates/kasumi-server/src/administration.rs', 'fn validate_voters', '2e0167c85a3bc6b5ebb32eaa6e238b651e863583a4a097a20793e0a8451d01fb'),
    ('crates/kasumi-server/src/administration.rs', 'fn execute_selected', 'b65c6267a78af06d27c365774107fff9692e7d3e710b5024908882d243891571'),
    ('crates/kasumi-server/src/administration.rs', 'fn execute_inner', '6f6c0d305fb00bfae20f227dae066f1fcb08a5b4cb0aa9f1ddfe4536d144c150'),
    ('crates/kasumi-server/src/administration.rs', 'fn approve_peer_pool', '71524e4ef99f83b6cdfb9e4d26b6bfc104a1311306947364cbd1fb08171af4b5'),
    ('crates/kasumi-server/src/administration.rs', 'fn initialize_tenant', 'c3ef265678fb5f69158e3c43bc009307112b429d95b4182b198a630a9c43dddc'),
    ('crates/kasumi-server/src/administration.rs', 'fn activate_tenant', 'abb2b5c6a874d98a5297fc7740c83e489b5afbcfe0adc028f7ec323eb3f04bd5'),
    ('crates/kasumi-server/src/configured_tenant_enrollment.rs', 'fn approve_tenant', '1f1eb1dbbc6e1e4c06ce34f30627d2a76bdf157238584e4474acd522c912eeb3'),
    ('crates/kasumi-server/src/configured_tenant_enrollment.rs', 'fn prepare_configured_tenant', '879fe449a5232043094984d1e87ff1ea00c3eef161bd39d9d407695926df8ebf'),
    ('crates/kasumi-server/src/configured_tenant_enrollment.rs', 'fn open_enrollment', 'c7f8f9060d829a90197ff62ec5205527ce08981e93add4ffd62b8d110f349978'),
    ('crates/kasumi-server/src/administration_membership.rs', 'fn publish_data_voters', '214add322078165f4d46990463e3481474f40331737f6c3794e754ed16a90f48'),
    ('crates/kasumi-engine/src/control.rs', 'fn replace_topology', '6ab5117995b855755da90ef53a7b0902e3e1f621e1eaec79dc8d13db532ba869'),
]

MODEL = '''-- Generated by scripts/management_api.py.
import Kasumi.Management
namespace Kasumi.ManagementApi

structure Voters where
  ids : List UInt64
  sorted : ids.Pairwise (· < ·)
  deriving DecidableEq

inductive Request where
@REQUEST@
  deriving DecidableEq

def command : Request → Management.Command
@COMMAND@

/-- Successful JSON object contents, removing wire syntax but preserving
    scalar values and field names. Status includes every observed field. -/
inductive Value where
  | text (s : String) | boolean (b : Bool) | number (n : UInt64)
  | null | ids (v : Voters) | pendingRestore (backupId : String) (sourceRevision : UInt64)
  deriving DecidableEq
abbrev Object := List (String × Value)

structure Status where
  incarnation : String
  revision : UInt64
  suspended : Bool
  pendingRestore : Option (String × UInt64)
  retired : Bool
  localGroup : Bool
  node : UInt64
  leader : Option UInt64
  snapshotIndex : Option UInt64
  membershipIndex : Option UInt64
  appliedIndex : Option UInt64
  voters : Voters
  controlLeader : Option UInt64
  controlVersion : Option UInt64

def optionalNum (n : Option UInt64) := (n.map Value.number).getD .null

def appliedMembership (s : Status) := s.membershipIndex.filter fun m => s.appliedIndex.any (m ≤ ·)

def statusObject (tenant : String) (s : Status) : Object := [
  ("incarnation", .text s.incarnation), ("revision", .number s.revision),
  ("suspended", .boolean s.suspended), ("pending_restore", (s.pendingRestore.map fun (id, rev) => Value.pendingRestore id rev).getD .null),
  ("mode", .text (if s.localGroup then "standalone" else "replicated")),
  ("observation", .text "local_committed_state"), ("retired", .boolean s.retired),
  ("node_id", .number s.node), ("leader", optionalNum s.leader),
  ("raft_snapshot_index", optionalNum s.snapshotIndex),
  ("raft_membership_index", optionalNum (appliedMembership s)),
  ("raft_applied_index", optionalNum s.appliedIndex),
  ("raft_voters", if (appliedMembership s).isSome then .ids s.voters else .null),
  ("control_leader", optionalNum s.controlLeader),
  ("control_topology_version", if tenant = "__kasumi_control" then optionalNum s.controlVersion else .null),
  ("routing", .text "select the operator-configured endpoint for the reported node ID")]

/-- Data observed along the successful handler path. Integrity of a provider
    receipt/digest, subprocess, Raft job or returned status is external. -/
structure Observed where
  sourceTenant : String
  status : Status
  backupId : String
  digest : String
  routeIncarnation : String

/-- Business operation chosen after admission. Voter values denote complete
    sorted sets. Context, source database and already selected proposal or
    resident owner are implicit; they are fixed by the invocation. -/
inductive Task where
  | backup (destination : String) (session : BitVec 128)
  | rotate | rewrap | localStatus | learner (node : UInt64)
  | change (voters : Voters) | publish (voters : Voters)
  | publishData (tenant : String) (incarnation : BitVec 128) (before after : Voters)
  | approvePool (expected : UInt64) | approve (tenant : String) | enroll (tenant : String)
  | initialize (tenant : String) | activate (tenant : String) (expected : UInt64)
  deriving DecidableEq

def dispatch : Request → Task
  | .Backup dest id => .backup dest id
  | .RotateDataKey => .rotate
  | .RewrapKeys => .rewrap
  | .Status => .localStatus
  | .AddLearner id => .learner id
  | .ChangeMembership v => .change v
  | .PublishMembership v => .publish v
  | .PublishDataMembership t id before after => .publishData t id before after
  | .ApprovePeerPool v => .approvePool v
  | .ApproveTenant t => .approve t
  | .PrepareTenant t => .enroll t
  | .InitializeTenant t => .initialize t
  | .ActivateTenant t v => .activate t v

def response (r : Request) (o : Observed) : Object :=
  match r with
  | .Backup _ _ => [("backup_id", .text o.backupId)]
  | .RotateDataKey | .RewrapKeys => [("completed", .boolean true), ("scope", .text "this_replica")]
  | .Status => statusObject o.sourceTenant o.status
  | .AddLearner node => [("caught_up", .number node)]
  | .ChangeMembership _ => [("changed", .boolean true), ("publish_control_route_required", .boolean true)]
  | .PublishMembership _ | .PublishDataMembership _ _ _ _ => [("published", .boolean true)]
  | .ApprovePeerPool _ => [("approved", .boolean true)]
  | .ApproveTenant name => [("approved", .boolean true), ("tenant", .text name), ("bootstrap_sha256", .text o.digest)]
  | .PrepareTenant name => [("prepared", .boolean true), ("tenant", .text name), ("bootstrap_sha256", .text o.digest),
      ("incarnation", .text o.routeIncarnation)]
  | .InitializeTenant name => [("initialized", .boolean true), ("tenant", .text name)]
  | .ActivateTenant name _ => [("activated", .boolean true), ("tenant", .text name), ("incarnation", .text o.routeIncarnation)]

/-- One successful decode supplies the full Rust payload. Every effectful
    handler uses that payload, including both voter sets and the incarnation.
    An early error from authentication, admission, execution or fencing
    prevents a success response. A post-execution error follows acknowledge. -/
def invoke (r : Request) (prepared : Management.Check → Bool)
    (executed : Task → Option Observed) (encode : Object → Except E Bytes)
    (release : Except E Unit) : Option (Except (Management.Failure E) Bytes) := do
  guard ((Management.prepareCalls (command r)).all prepared)
  let o ← executed (dispatch r)
  pure (Management.acknowledge (command r) (encode (response r o)) release)

/-- The topology's voter check on the three admitted IDs. Unknown nodes do
    not contribute a failure domain. Each ID must have its own domain. -/
def validateVoters (lookup : UInt64 → Option String) (v : Voters) : Bool :=
  v.ids.length == 3 && match v.ids.mapM lookup with
    | some domains => decide domains.Nodup
    | none => false

/-- Activation of an already identically configured route is repeatable
    even after the Control version advanced. Only creation uses a version CAS. -/
inductive Activation where | conflict | alreadyActive | compareAndSwap deriving DecidableEq

def activate [DecidableEq R] (expected current : UInt64) (route : R) : Option R → Activation
  | some installed => if installed = route then .alreadyActive else .conflict
  | none => if current = expected then .compareAndSwap else .conflict

structure Keys (Wrapped Plain : Type) where
  active : String
  wrapped : String → Option Wrapped
  plain : String → Option Plain

def put (m : String → Option α) (id : String) (value : α) : String → Option α :=
  fun k => if k = id then some value else m k

/-- The point after save_catalog succeeded, with the locks held across both
    installations. No UUID freshness assumption is required for non-target keys. -/
def installRotation (old : Keys W P) (id : String) (w : W) (p : P) : Keys W P :=
  ⟨id, put old.wrapped id w, put old.plain id p⟩

structure Route where
  incarnation : String
  voters : Voters

inductive Publish where
  | missing | unchanged | replace (key : String) (next : Route)

/-- The selected Control route update proposed with the original topology version. -/
def publishVoters (hexDigest : String → String) (tenant membership : String)
    (proposed : Voters) : Option Route → Publish
  | none => .missing
  | some old => if old.voters = proposed then .unchanged else
      .replace ("membership-" ++ hexDigest (tenant ++ "/" ++ old.incarnation ++ "/" ++ membership))
        { old with voters := proposed }

end Kasumi.ManagementApi
'''

if __name__ == '__main__':
    write_or_check('ManagementApiSource', generate())
