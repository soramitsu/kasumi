"""Translate management preparation, executor selection and acknowledgement policy.

Calls to stores, authorization, clocks, and command executors are opaque.
All tokens in the selected control-flow functions must be accounted for.
"""

from rust_source import Cursor, body, read, write_or_check


def variants(source):
    c = Cursor(body(source, 'enum ManagementCommand'))
    fields = {}
    while c.pos < len(c.items):
        name = c.word()
        members = []
        if c.take('{'):
            while not c.take('}'):
                field = c.word()
                c.expect(':')
                ty = c.word()
                if ty == 'BTreeSet':
                    c.expect('<u64>')
                elif ty not in ('String', 'Uuid', 'u64'):
                    raise ValueError(f'unsupported field type {ty} in {name}')
                if field == 'tenant' and ty != 'String':
                    raise ValueError(f'unsupported tenant field in {name}')
                members.append(field)
                c.expect(',')
        c.expect(',')
        fields[name] = members
    return fields


def patterns(c, has_tenant=False):
    names = []
    while True:
        c.expect('ManagementCommand::')
        names.append(c.word())
        if has_tenant:
            c.expect('{tenant')
            c.take(', ..')
            c.expect('}')
        else:
            c.expect('{..}')
        if not c.take('|'):
            return names


def provisioning(source):
    c = Cursor(body(source, 'fn provisioning_tenant'))
    c.expect('match command {')
    names = patterns(c, True)
    c.expect('=> Some(tenant), _ => None, }')
    c.done()
    return names


def require_control(source):
    c = Cursor(body(source, 'fn require_control'))
    c.expect('if context.tenant != crate::runtime::CONTROL_TENANT { return Err('
             'kasumi_types::Error::new(kasumi_types::ErrorCode::Forbidden,')
    c.string()
    c.expect(',)); } Ok(())')
    c.done()


def prepare(source):
    c = Cursor(body(source, 'fn prepare('))
    c.expect('let source = self.current(&context).map_err(|error| {'
             'administrative_error(&error).cloned().unwrap_or_else(|| {'
             'kasumi_types::Error::new(kasumi_types::ErrorCode::Unavailable,')
    c.string()
    c.expect(',)})})?; source.database.engine().authorize(&context, None, Action::Admin)?;'
             'if provisioning_tenant(&command).is_some() || matches!(command,')
    control = patterns(c)
    c.expect(') { require_control(&context)?; } let provisioning = provisioning_tenant(&command)'
             '.map(|name| match &command {')
    proposal = patterns(c)
    c.expect('=> self.enrollment_proposal(name).map(ProvisionSelection::Proposal),'
             '_ => self.provision_target(name).map(ProvisionSelection::Resident),'
             '}).transpose().map_err(|_| {kasumi_types::Error::new(kasumi_types::ErrorCode::Forbidden,')
    c.string()
    c.expect(',)})?; let enrollment_deadline = if matches!(command,')
    deadline = patterns(c)
    c.expect(') { Some(configured_tenant_enrollment::capture_deadline().map_err(|error| {'
             'kasumi_types::Error::new(kasumi_types::ErrorCode::Unavailable,error.to_string(),)'
             '})?,) } else {None}; Ok(ManagementInvocation {enrollment_deadline,'
             'prepared_selection: Arc::new(std::sync::Mutex::new(None)),manager:self.clone(),'
             'context,command,source,provisioning,})')
    c.done()
    return control, proposal, deadline


def executor(source):
    c = Cursor(body(source, 'pub async fn execute(&self)'))
    c.expect('if matches!(self.command,')
    enrollment = patterns(c)
    c.expect('){ return self.manager.clone().prepare_configured_tenant(self.clone()).await; }'
             'self.manager.execute_selected(self).await')
    c.done()
    return enrollment


def rpc_policy():
    c = Cursor(body(read('crates/kasumi-server/src/rpc.rs'), 'async fn manage('))
    c.expect('let context = verified(&self.auth, &request).await?;'
             'let command = decode_json(&request.into_inner().command_json).map_err(status)?;'
             'let manager = self.management.as_ref().ok_or_else(|| Status::unavailable(')
    c.string()
    c.expect('))?; let mutation = !matches!(command, crate::administration::')
    readonly = patterns(c)
    c.expect('); let invocation = self.auth.audit_result(&context,manager.prepare(context.clone(),command))'
             '.await.map_err(status)?; let fence = self.auth.audit_result(&context,invocation.response_fence())'
             '.await.map_err(status)?; let result = invocation.execute().await;'
             'let result = result.map_err(|error| self.registry.status(&context,error))?;'
             'let encoded = encode_json(&result); let response = ManagementResponse {'
             'result_json: if mutation {committed_release(encoded)} else {encoded}.map_err(status)?,};'
             'let release = self.auth.audit_result(&context,fence.check_release()).await;'
             'if mutation {committed_release(release)} else {release}.map_err(status)?;'
             'Ok(Response::new(response))')
    c.done()
    c = Cursor(body(read('crates/kasumi-server/src/api.rs'), 'fn committed_release<T>'))
    c.expect('result.map_err(|_| {Error::new(ErrorCode::UnknownOutcome,')
    c.string()
    c.expect(',)})')
    c.done()
    return readonly


def generate():
    source = read('crates/kasumi-server/src/administration.rs')
    fields = variants(source)
    named = provisioning(source)
    require_control(source)
    control, proposal, deadline = prepare(source)
    enrollment = executor(source)
    readonly = rpc_policy()

    def pattern(n, bind=False):
        if n not in fields:
            raise ValueError(f'unknown ManagementCommand::{n}')
        return '.' + n + ((' name' if bind else ' _') if 'tenant' in fields[n] else '')

    def predicate(name, tags):
        return [f'def {name} : Command → Bool',
                '  | ' + ' | '.join(pattern(n) for n in tags) + ' => true',
                '  | _ => false', '']

    # Keep exactly the payload component that participates in this projection.
    if any('tenant' not in fields[n] for n in named):
        raise ValueError('missing tenant field')
    return '\n'.join([
        '-- Generated by scripts/management.py from management preparation and the manage RPC.',
        'namespace Kasumi.Management', '', 'inductive Command where',
        *['  | ' + n + (' (tenant : String)' if 'tenant' in fs else '') for n, fs in fields.items()],
        '  deriving DecidableEq, Repr', '',
        'def provisioningTenant : Command → Option String',
        '  | ' + ' | '.join(pattern(n, True) for n in named) + ' => some name',
        '  | _ => none', '',
        *predicate('extraControlCheck', control),
        *predicate('proposalLookup', proposal),
        *predicate('captureDeadline', deadline),
        *predicate('usesEnrollmentExecutor', enrollment),
        *predicate('ordinaryRelease', readonly),
        '/-- The ordered fallible calls made by Administration::prepare, with context-dependent',
        '    or I/O results supplied by the caller of the model. -/',
        'inductive Check where',
        '  | current | admin | control | deadline | proposal (tenant : String) | resident (tenant : String)',
        '  deriving DecidableEq, Repr', '',
        'def prepareCalls (c : Command) : List Check :=',
        '  [.current, .admin] ++',
        '  (if (provisioningTenant c).isSome || extraControlCheck c then [.control] else []) ++',
        '  (match provisioningTenant c with',
        '   | none => []',
        '   | some name => [if proposalLookup c then .proposal name else .resident name]) ++',
        '  (if captureDeadline c then [.deadline] else [])', '',
        'inductive Failure (ε : Type) where | original (e : ε) | unknownOutcome',
        '  deriving DecidableEq, Repr', '',
        '/-- Encoding and audited release after the invocation returned a result. -/',
        'def acknowledge (c : Command) (encoded : Except ε α) (release : Except ε Unit) :',
        '    Except (Failure ε) α := do',
        '  let classify := fun e => if ordinaryRelease c then .original e else .unknownOutcome',
        '  let data ← encoded.mapError classify',
        '  let _ ← release.mapError classify',
        '  pure data', '', 'end Kasumi.Management', '',
    ])


if __name__ == '__main__':
    write_or_check('ManagementSource', generate())
