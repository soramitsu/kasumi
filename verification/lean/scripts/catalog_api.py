"""Extract the collections policy and trace the catalog from both data adapters."""
from rust_source import Cursor, ROOT, body, read, reviewed_body, tokens, write_or_check


def exact(src, name, rust):
    c = Cursor(body(src, name))
    c.expect(rust)
    c.done()


def generate():
    state = read('crates/kasumi-engine/src/state.rs')
    service = read('crates/kasumi-engine/src/service.rs')
    types = read('crates/kasumi-types/src/lib.rs')
    rpc = read('crates/kasumi-server/src/rpc.rs')
    api = read('crates/kasumi-server/src/api.rs')
    mcp = read('crates/kasumi-server/src/mcp.rs')
    # Complete policy decision and discovery guard; check read is the selected action.
    exact(types, 'fn allows(', '''context.scopes.contains(&action) && self.grants.iter().any(|g| {
          g.principal == context.principal && g.actions.contains(&action) &&
          (g.collection.is_none() || g.collection.as_deref() == collection) })''')
    exact(state, 'fn authorize_discovery_state(', '''
        authorize_resource(state, context)?;
        if context.tenant != state.tenant || !context.scopes.contains(&action) ||
            !state.policy.grants.iter().any(|grant| grant.principal == context.principal &&
            grant.actions.contains(&action)) {return Err(Error::new(ErrorCode::Forbidden,"discovery access denied"));}
        if (state.suspended && action != Action::Admin) || state.retired {
            return Err(Error::new(ErrorCode::Sealed, "tenant is suspended or retired",));} Ok(())''')
    exact(service, 'pub async fn collections(', '''
        let result = self.collections_inner(context).await; self.audit_result(context,result).await''')
    c = Cursor(body(service, 'async fn collections_inner('))
    c.expect('self.access()?;self.engine.authorize_discovery(context,Action::Read,None)?;'
             'let mut reservation=self.admission().reserve(self.engine.generation()?.state.limits.max_schema_bytes'
             '.saturating_add(64 << 10).saturating_mul(3) as u64,None,)?; self.barrier().await?;'
             'let generation=self.engine.generation()?;if context.tenant != generation.state.tenant {'
             'return Err(Error::new(ErrorCode::Forbidden,"tenant access denied"));}'
             'let definitions: Vec<_> = generation.state.collections.values().filter(|c|{'
             'generation.state.policy.allows(context,Some(&c.definition.name),Action::Read)}).map(|c|'
             'CollectionDefinition::clone(&c.definition)).collect();')
    c.expect('if crate::accounting::encoded_len(&definitions)? > generation.state.limits.max_result_bytes {'
             'return Err(Error::new(ErrorCode::ResourceExhausted,"collection catalog exceeds result byte limit",));}'
             'let epoch=generation.state.policy_epoch;let revision=generation.state.revision;'
             'let strict=generation.state.policy.strict_read_audit;drop(generation);reservation.retain_workspace();'
             'if definitions.is_empty(){self.release_event(context,None,revision,strict,epoch,"discovery").await?;}'
             'let releases=definitions.iter().map(|definition|{(definition.name.as_str(),'
             'strict || definition.strict_read_audit,)}).collect::<Vec<_>>();'
             'self.release_collections(context,&releases,revision,epoch,"read").await?;Ok(definitions)')
    c.done()
    exact(rpc, 'async fn collections(', '''
        let context=verified(&self.auth,&request).await?;let database=routed(&self.registry,&self.auth,&context).await?;
        let fence=self.auth.audit_result(&context,database.response_fence(&context)).await.map_err(status)?;
        let definitions=database.collections(&context).await;
        let definitions=definitions.map_err(|error|self.registry.status(&context,error))?;
        encode_json(&definitions).map_err(status)?;
        let response=CollectionsResponse{definitions_json:definitions.iter().map(|definition|
            encode_json(definition).map_err(status)).collect::<Result<_,_>>()?,};
        let response=release_response(&self.auth,&context,fence,response,false).await.map_err(status)?;
        Ok(Response::new(response))''')
    exact(rpc, 'async fn routed(', 'auth.audit_result(context,registry.database(context)).await.map_err(status)')
    exact(api, 'pub fn database(', '''
        if context.tenant.starts_with("__kasumi_"){return Err(Error::new(ErrorCode::Forbidden,"tenant access denied"));}
        context.authorization.check_live()?;let database=self.databases.read().map_err(|_|
          Error::new(ErrorCode::Unavailable,"tenant registry unavailable"))?.get(&context.tenant).cloned();
        let Some(database)=database else{return Err(self.unrouted(context));};
        context.authorization.require_database(database.engine().generation()?.incarnation())?; Ok(database)''')
    exact(api, 'fn encode_json(', '''
        let bytes=serde_json::to_vec(value).map_err(|_| Error::new(ErrorCode::Corruption,"response encoding failed"))?;
        if bytes.len()>MAX_RESPONSE_BYTES {return Err(Error::new(ErrorCode::ResourceExhausted,"response too large",));}
        Ok(bytes)''')
    protocol = read('crates/kasumi-client/proto/kasumi.proto')
    for s in ['rpc Collections(CollectionsRequest) returns (CollectionsResponse);', 'message CollectionsRequest {}',
              'message CollectionsResponse { repeated bytes definitions_json = 1; }']:
        t = tokens(s)
        if sum(protocol[i:i+len(t)] == t for i in range(len(protocol))) != 1:
            raise ValueError(f'unexpected Collections proto: {s}')
    empty = tokens('#[derive(Deserialize)] #[serde(deny_unknown_fields)] struct EmptyArguments {}')
    if sum(mcp[i:i+len(empty)] == empty for i in range(len(mcp))) != 1:
        raise ValueError('MCP Collections arguments must be a closed empty object')
    # These paths contain effectful calls and error paths. Token digests bind the
    # reviewed wiring (including response-release checks) to this projection.
    for path, decl, digest in REVIEWED:
        reviewed_body(read(path), decl, digest)
    return MODEL


REVIEWED = [
    ('crates/kasumi-engine/src/service.rs', 'fn release_action', '211a5d904052280f6364f310f95eb676a7f7413211154f2953ac06a9c92e167f'),
    ('crates/kasumi-engine/src/service.rs', 'fn release_collections', '186ebc43afc2d078c34bc24e018cbcc07b666b9bb40adb5115c084544bf67434'),
    ('crates/kasumi-engine/src/service.rs', 'fn release_event', 'f89d7a405a7ac244da6adcb45a98878a5102213a837a208d5befc317a55440d1'),
    ('crates/kasumi-engine/src/service.rs', 'fn audit_result', '3157945676f38877b729a9b706b22fcc7861c37dc3c4cfa0f431da876b0a4ecf'),
    ('crates/kasumi-engine/src/state.rs', 'fn authorize_discovery', '814f15a54a687481fb3ecd0b15bd5bc898ed5db8405a4d8f3f47e03aca8031ab'),
    ('crates/kasumi-engine/src/state.rs', 'fn authorize_release', 'dfc3acbffcc12f170f5700769e344344a47c3f89bf5f21b4935fd06364646f27'),
    ('crates/kasumi-engine/src/state.rs', 'fn authorize_state', '7e0de79eb3975d1132e95373a986cfe33897600f18c9773115128c94f0fc0a64'),
    ('crates/kasumi-engine/src/state.rs', 'fn authorize_resource', 'fce5be8be21a35791c5434c0ffc2cbd0a3aaa63c80788e6a69b2e04971827ffb'),
    ('crates/kasumi-server/src/mcp.rs', 'fn call_tool', 'd92e9b640b78fee84d0d0bc800bdd7dcbf4ee596b73dda8fdc125c56012166d8'),
    ('crates/kasumi-server/src/mcp.rs', 'fn arguments', '397f2f08e505e8fae610266b08741ab5e2f00530cbe342cc8088e19c718d4146'),
    ('crates/kasumi-server/src/mcp.rs', 'fn execute', '4bb023a3028b2411f1f4fdd9018aa3fca0a4d4ce33aba4140f8502fac4bb805f'),
    ('crates/kasumi-server/src/mcp.rs', 'fn output', 'b5d4718d604411bfe0c86e8db0d07f8a8a9ebb8cee166deaf2107121eb8c14ce'),
    ('crates/kasumi-server/src/mcp.rs', 'fn decode_output', 'f2d61f2fb6b922ee7c0b91212ae891f2a8ca3240ee51a97c7e5ec4ecdd8b3952'),
    ('crates/kasumi-server/src/mcp.rs', 'fn encode_output', 'b341b61a087e5e6c6c3824d59d15b5d517ea3844930cfcbab9f3e3deccded964'),
    ('crates/kasumi-server/src/mcp.rs', 'fn bounded_tool_result', '289fc7f18dca914b4dc9003a1cc416db14912c2bf7eb52e2838a8f0bc4862137'),
    ('crates/kasumi-server/src/response_owner.rs', 'fn encode_json', 'da5a631a213b59a333e21d480193b2c4cd063bebc9a6eff43fad5223d28693ee'),
    ('crates/kasumi-server/src/response_owner.rs', 'fn serialize_fixed', '7b287c87024a4f2c3baeec36c55b77e0bc88dc450cb0188f779a1d34b4ae1ee5'),
    ('crates/kasumi-server/src/api.rs', 'fn release_response', '3b3296c5241b2cc0dc5fb185d4748e0e383e3a5824ec2e9e3672ed6c06a305f0'),
]

MODEL = '''-- Generated by scripts/catalog_api.py after checking the Rust data path.
namespace Kasumi.Collections

structure Grant where
  principal : String
  collection : Option String
  read : Bool

structure Context where
  tenant : String
  principal : String
  read : Bool

structure PolicyState where
  tenant : String
  epoch : UInt64
  suspended : Bool
  retired : Bool
  grants : List Grant

/-- The entire stored definition is preserved. Name and audit policy are
    the two fields the Collections implementation inspects. -/
structure Definition (Payload : Type) where
  name : String
  strict : Bool
  payload : Payload
  deriving DecidableEq

def allows (c : Context) (gs : List Grant) (name : String) : Bool :=
  c.read && gs.any fun g => g.principal == c.principal && g.read &&
    (g.collection.isNone || g.collection == some name)

def discovery (c : Context) (s : PolicyState) : Bool :=
  c.tenant == s.tenant && c.read && s.grants.any (fun g => g.principal == c.principal && g.read)
    && !s.suspended && !s.retired

def selected (c : Context) (s : PolicyState) (defs : List (Definition P)) :=
  defs.filter fun d => allows c s.grants d.name

/-- The engine loads a generation for initial discovery, a generation after
    its barrier, and a fresh one at each release check. -/
structure Reads (P : Type) where
  before : PolicyState
  atBarrier : PolicyState
  defs : List (Definition P)
  epochRelease : Nat → PolicyState
  resultLimit : Nat
  jsonLength : List (Definition P) → Nat
  strictReadAudit : Bool

def releaseOK (c : Context) (epoch : UInt64) (s : PolicyState) (name : String) : Bool :=
  s.epoch == epoch && c.tenant == s.tenant && allows c s.grants name && !s.retired && !s.suspended

def mayRelease (c : Context) (r : Reads P) (defs : List (Definition P)) : Bool :=
  if defs.isEmpty then discovery c (r.epochRelease 0) && (r.epochRelease 0).epoch == r.atBarrier.epoch
  else defs.zipIdx.all fun (d, i) => releaseOK c r.atBarrier.epoch (r.epochRelease i) d.name

def engine (c : Context) (r : Reads P) : Option (List (Definition P)) := do
  guard (discovery c r.before)
  guard (c.tenant == r.atBarrier.tenant)
  let ds := selected c r.atBarrier r.defs
  guard (r.jsonLength ds ≤ r.resultLimit)
  guard (mayRelease c r ds)
  pure ds

def strictFor (r : Reads P) (d : Definition P) : Bool := r.strictReadAudit || d.strict

inductive Transport where
  | native
  | mcp (argumentKeys : List String)

inductive Reply (Json : Type) where
  | native (definitionsJson : List ByteArray)
  | mcp (structuredContent : Json)
  deriving DecidableEq

structure Codec (P Json : Type) where
  value : Definition P → Json
  bytes : Json → ByteArray
  array : List Json → Json

/-- A missing MCP arguments object is normalized to the empty object before
    this call. A successful path presupposes authentication, live and bound
    credentials, resident database, capacity, audit, codec and outer fences.
    The boolean represents successful completion of these effectful calls.
    Failure here means no successful catalog response, not a wire error code. -/
def call (t : Transport) (c : Context) (r : Reads P) (codec : Codec P Json)
    (externalOK : Bool) : Option (Reply Json) := do
  guard externalOK
  guard (!c.tenant.startsWith "__kasumi_")
  match t with
  | .native =>
    let ds ← engine c r
    pure (.native (ds.map fun d => codec.bytes (codec.value d)))
  | .mcp keys =>
    guard keys.isEmpty
    let ds ← engine c r
    pure (.mcp (codec.array (ds.map codec.value)))

/-- Registry selection precedes engine access. Every fallible host operation
    beyond selection and the modeled decisions is represented by externalOK. -/
def serve (registry : String → Option (Reads P)) (t : Transport) (c : Context)
    (codec : Codec P Json) (externalOK : Bool) : Option (Reply Json) := do
  guard (!c.tenant.startsWith "__kasumi_")
  let r ← registry c.tenant
  call t c r codec externalOK

end Kasumi.Collections
'''

if __name__ == '__main__':
    write_or_check('CollectionsSource', generate())
