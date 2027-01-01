"""Check the direct native CloseSnapshotLease path including its release checks."""
from publication import at, sequence
from rust_source import Cursor, body, read, reviewed_body, write_or_check


def exact(source, declaration, code):
    c = Cursor(body(source, declaration))
    c.expect(code)
    c.done()


def generate():
    client = read('crates/kasumi-client/src/lib.rs')
    engine = read('crates/kasumi-engine/src/service.rs')
    state = read('crates/kasumi-engine/src/state.rs')
    leases = read('crates/kasumi-engine/src/snapshot_leases.rs')
    rpc = read('crates/kasumi-server/src/rpc.rs')
    release = read('crates/kasumi-server/src/api.rs')
    exact(client, 'pub async fn close_snapshot_lease(', '''
        self.inner.close_snapshot_lease(self.authorized(bearer,proto::SnapshotLeaseReference {
          lease_id: lease_id.into(), },)?).await?; Ok(())''')
    c = Cursor(body(client, 'fn authorized<T>(bearer:'))
    c.expect('if bearer.is_empty() || bearer.len() >')
    pieces = []
    while c.items[c.pos].replace('_', '').isdigit():
        pieces.append(c.items[c.pos])
        c.pos += 1
    sdk_cap = int(''.join(pieces).replace('_', ''))
    c.expect('|| bearer.bytes().any(|byte| !byte.is_ascii_graphic()) { return Err(ClientError::Authorization); }')
    c.expect('''let mut request = Request::new(value); let mut authorization:
      tonic::metadata::MetadataValue<tonic::metadata::Ascii> = format!("Bearer {bearer}")
      .parse().map_err(|_| ClientError::Authorization)?; authorization.set_sensitive(true);
      request.metadata_mut().insert("authorization",authorization); Ok(request)''')
    c.done()
    exact(body(client, 'impl KasumiClient'), 'fn authorized<T>',
          'authorized_until(bearer, value, self.deadline)')
    exact(client, 'fn authorized_until<T>', '''
        let mut request = authorized(bearer, value)?;
        if let Some(deadline) = deadline {
          let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
          if remaining.is_zero() { return Err(tonic::Status::deadline_exceeded("native operation deadline elapsed").into(),); }
          request.set_timeout(remaining); } Ok(request)''')
    exact(rpc, 'async fn close_snapshot_lease(', '''
      let context = verified(&self.auth, &request).await?;
      let lease_id = request.into_inner().lease_id;
      let database = routed(&self.registry, &self.auth, &context).await?;
      let fence = self.auth.audit_result(&context,database.response_fence(&context)).await.map_err(status)?;
      database.close_snapshot_lease(&context,&lease_id).await.map_err(|error| self.registry.status(&context,error))?;
      let response = release_response(&self.auth,&context,fence,CloseSnapshotLeaseResponse {},false,).await.map_err(status)?;
      Ok(Response::new(response))''')
    exact(leases, 'pub async fn close_snapshot_lease(', '''
        let result = self.close_snapshot_lease_inner(context,lease_id).await;
        self.audit_result(context,result).await''')
    exact(leases, 'async fn close_snapshot_lease_inner(', '''
        let context = context.clone(); let lease_id = lease_id.to_owned();
        self.snapshot_retention_work(QueryCancellation::default(),move |engine| {
          engine.authorize_discovery(&context,Action::Read,None)?; engine.leases.close(&context,&lease_id)
        }).await''')
    exact(release, 'async fn release_response<T>', '''
       let release = auth.audit_result(context,fence.check()).await;
       if mutation { committed_release(release)?; } else { release?; } Ok(response)''')
    exact(state, 'fn authorize_discovery_state(', '''
      authorize_resource(state,context)?;
      if context.tenant != state.tenant || !context.scopes.contains(&action) ||
      !state.policy.grants.iter().any(|grant| grant.principal == context.principal && grant.actions.contains(&action)) {
        return Err(Error::new(ErrorCode::Forbidden,"discovery access denied")); }
      if (state.suspended && action != Action::Admin) || state.retired {
        return Err(Error::new(ErrorCode::Sealed,"tenant is suspended or retired",)); } Ok(())''')
    exact(state, 'fn authorize_resource(', '''
      if state.tenant == crate::control::CONTROL_TENANT { context.authorization.require_control(&state.incarnation) }
      else { context.authorization.require_database(&state.incarnation) }''')
    resource = read('crates/kasumi-types/src/credential_resource.rs')
    meta = read('crates/kasumi-types/src/authorization.rs')
    for method, kind in [('database', 'Database'), ('control', 'Control')]:
        exact(meta, f'pub fn require_{method}(', f'self.resource().map_or(Ok(()), |r| r.require_{method}(incarnation))')
        exact(resource, f'pub fn require_{method}(', 'match self { Self::' + kind + ''' {
          incarnation: expected, } if Uuid::try_parse(incarnation).ok().as_ref() == Some(expected) => Ok(()),
          _ => Err(invalid()), }''')
    exact(resource, 'fn invalid(', 'Error::new(ErrorCode::Unauthorized, "authenticated resource binding differs",)')
    for src,decl,digest in [
        (engine,'fn capture_workspace(', 'a68d704c642704ad7b66b5a3570439d3d2fe6676bae3a748e50457e21f020f69'),
        (engine,'pub fn check(&self)', '7dfc7542d8ef9110768b46bde5e03036e08b94b31d1db622911c21ecdfa94f7c'),
        (engine,'async fn audit_result<T>', '3157945676f38877b729a9b706b22fcc7861c37dc3c4cfa0f431da876b0a4ecf'),
        (state,'fn authorize_discovery(', '814f15a54a687481fb3ecd0b15bd5bc898ed5db8405a4d8f3f47e03aca8031ab'),
        (read('crates/kasumi-server/src/auth.rs'),'async fn audit_result<T>', 'c1f1ed9ca207acf96a9fcf12b838a434b9e0731815325437ed23be25b4a77b81'),
    ]:
        reviewed_body(src,decl,digest)
    exact(engine,'pub fn response_fence(', 'ResponseFence::capture(ResponseDatabase::Borrowed(self),context)')
    sequence(body(engine,'fn capture_workspace('),'crate::state::authorize_resource(&generation.state,context)?;',
             'if generation.state.tenant != context.tenant', 'reserve_waiting(bytes,Some(cancellation.clone()))?',
             'policy_epoch: generation.state.policy_epoch,', 'read_admission: None,schema_admission: None,snapshot_lease: None,')
    sequence(body(engine,'pub fn check(&self)'), 'crate::state::authorize_resource(&generation.state,&self.context)?;',
             'if generation.state.tenant != self.context.tenant', 'if generation.state.policy_epoch != self.policy_epoch')
    at(body(engine,'async fn audit_result<T>'), 'if result.is_ok() { result = context.authorization.check_live().and(result); }')
    return f"""-- Generated by scripts/close_lease.py.
import Kasumi.SnapshotApi
import Kasumi.Collections
import Kasumi.Admission
import Kasumi.Native

namespace Kasumi.CloseLease
abbrev Code := Get.Code
abbrev Result := Except Code Unit
def method : Native.Signature := ⟨.Data,"close_snapshot_lease","SnapshotLeaseReference","CloseSnapshotLeaseResponse"⟩
def path := "/kasumi.v1.KasumiData/CloseSnapshotLease"
def sdkCap : Nat := {sdk_cap}

structure Sample where
  state : Collections.PolicyState
  incarnation : Option (BitVec 128)

def binding (s : Sample) (resource : Option Admission.Resource) : Bool :=
  match resource with
  | none => true
  | some r => s.incarnation.any fun id =>
      r == (if s.state.tenant = "__kasumi_control" then .control id else .database id)

def tenantCheck (c : Collections.Context) (s : Sample) (r : Option Admission.Resource) : Result :=
  if !binding s r then .error .Unauthorized
  else if c.tenant != s.state.tenant then .error .Forbidden else .ok ()

def discovery (c : Collections.Context) (s : Sample) (r : Option Admission.Resource) : Result :=
  (tenantCheck c s r).bind (fun _ =>
    if !(c.read && s.state.grants.any (fun g => g.principal == c.principal && g.read)) then .error .Forbidden
    else if s.state.suspended || s.state.retired then .error .Sealed else .ok ())

end Kasumi.CloseLease
"""


if __name__ == '__main__':
    write_or_check('CloseLeaseSource', generate())
