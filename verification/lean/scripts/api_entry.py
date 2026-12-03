"""Check the mounted native/MCP ingress, and translate transport codes and public metadata."""
import json
import tomllib

from native import FILES, position, registrations, snake, SERVER
from rust_source import ROOT, Cursor, body, read, reviewed_body, tokens, write_or_check


# These callers surround the projected branches with async and framework effects.
REVIEWED = {
    'auth': {
        'checked_claims': 'fed1394aed89fe8dd0dc4ea55b39857c98e8ea561e4c43d8bf68b0a6cd96f955',
        'verify': '6b62874ddc8f7ffda6a5c23896dae081221141fc57dce2f189279f63c9e0299c',
        'verify_recovery': '539a73b7c255f154c06f79bf3afbd8bc2897bc62c6c35629eea8e9200d26bfd1',
        'authenticate_presented': '467adb482162e1225650f2c452ffb073caa13b252b25fe3a3e87bea1297b8e6e',
        'authenticate_as': 'a33ab6f69c004b9f019f7460c7e8fb63662934a9d1eeb2d58243dd2a1f2da9a5',
        'authenticate_on': '51150a44350dca13fdde24972c1d6682dd73f2ba3fc4ef4e814cc09b53dc219c',
        'refuse': '2512db7953581851104f1825b72a687e3fdca4c57ce72266d580ec8ccb03e48a',
        'unauthorized': '81e116981bfd6b7632330899e0a8e19f36d3aca59b7c7830874c229f5e5607a1',
    },
    'request_admission': {
        'native': '8eb2b868d872e06efcd5c330ba1aab4fec5ef7a356d6dd1854301d49f531c989',
        'refused': '64cf74a523c31a44f683a3a52da84a72f9f9bb4b21f76802b115deb500104a64',
        'too_large': 'f68cd7fb736235c2000a105a63c4491ef4c7bf1e2c5c7fc5449c2f1928958674',
    },
    'mcp': {
        'authenticate': 'c1888602ec426660ac21e18d2ee4ef0dc05cfcf85036387cccf933cc90930b71',
        'routes': '0041a0357fdad68524710180930ac3f9958027f99bbb914dbd6c0ae79ed2159d',
        'rejected': 'd8a0a4020f00b80b9503b323173081631daec501fe109f578f6a18bba3527046',
    },
}


def grpc_codes(api):
    status = body(api, 'pub(crate) fn status(error: Error)')
    c = Cursor(body(status, 'let code = match error.code'))
    result = []
    while c.pos < len(c.items):
        names = []
        while True:
            c.expect('ErrorCode::')
            names.append(c.word())
            if not c.take('|'):
                break
        c.expect('=>')
        block = c.take('{')
        c.expect('Code::')
        code = c.word()
        if block:
            c.expect('}')
        else:
            c.expect(',')
        result.append('  | ' + ' | '.join('.' + name for name in names) + ' => .' + code)
    return result


def method_paths():
    proto = read('crates/kasumi-client/proto/kasumi.proto')
    result = []
    for service in FILES:
        c = Cursor(body(proto, 'service Kasumi' + service))
        while c.take('rpc'):
            name = c.word()
            c.expect('(')
            req = c.word()
            c.expect(') returns (')
            res = c.word()
            c.expect(');')
            result.append((service, snake(name), req, res, '/kasumi.v1.Kasumi' + service + '/' + name))
        c.done()
    return ['def paths : List (Kasumi.Native.Signature × String) := [',
            ',\n'.join(f'  (⟨.{s}, "{m}", "{q}", "{r}"⟩, "{p}")' for s, m, q, r, p in sorted(result)) + ']']


def generate():
    src = {file: read(SERVER + file + '.rs') for file in (*REVIEWED, 'runtime', 'api')}
    for file, functions in REVIEWED.items():
        for function, digest in functions.items():
            reviewed_body(src[file], 'fn ' + function + '(', digest)
    reviewed_body(src['request_admission'], 'async fn admit(',
                  'd468251f86356f1b582f6cac525f659e7594f7c9d175d7b6cd4a2f8d4010d987')
    reviewed_body(src['api'], 'pub(crate) fn status(error: Error)',
                  'a388cf1739ef82ade9c340fa3f139da937896ee0c29e33388cd9c09162ac8c80')
    registrations()
    position(src['runtime'], 'let request_admission = axum::middleware::from_fn_with_state('
             'crate::request_admission::RequestAdmission::native(admission.clone(), auth.clone()),'
             'crate::request_admission::admit,);')
    for file, clause in [
        ('auth', 'const MAX_TOKEN_BYTES: usize = 16 << 10;'),
        ('api', 'const MAX_REQUEST_BYTES: usize = (8 << 20) + (64 << 10);'),
        ('request_admission', 'const GRPC_PREFIX_BYTES: usize = 5;'),
        ('request_admission', 'const RECOVER_CREDENTIAL_PATH: &str = "/kasumi.v1.KasumiAdmin/RecoverCredential";'),
    ]:
        position(src[file], clause)
    position(read('crates/kasumi-types/src/data_member_catalog.rs'),
             'const DATA_MEMBER_CATALOG_BYTES: usize = 320 << 10;')
    position(read('crates/kasumi-types/src/lib.rs'), 'Self { code, message: Self::bounded_message(message.into()),'
             'denial_audit_attempted: false, physical_cause: None, }')
    versions = tomllib.loads((ROOT / 'Cargo.lock').read_text())['package']
    for crate, version in [('http', '1.5.0'), ('tonic', '0.14.6')]:
        if [p['version'] for p in versions if p['name'] == crate] != [version]:
            raise ValueError(f'review {crate} header or status representation')
    meta = Cursor(body(src['auth'], 'fn protected_resource_metadata('))
    meta.expect('match &self.config.source { AuthKeySource::ExternalOAuth { .. } => Some(serde_json::json!({')
    fields = []
    for value in ['mcp_resource', '[self.config.issuer]', '["kasumi:read","kasumi:write"]', '["header"]']:
        fields.append(json.loads(meta.string()))
        meta.expect(': ' + value)
        meta.take(',')
    meta.expect('})), AuthKeySource::Local { .. } => None, }')
    meta.done()
    routes = Cursor(body(src['mcp'], 'fn routes('))
    routes.pos = position(routes.items, 'Ok(protected.route(')
    routes.expect('Ok(protected')
    paths = []
    for field in ['metadata', 'metadata_again']:
        routes.expect('.route(')
        paths.append(json.loads(routes.string()))
        routes.expect(',get(move || async move { Json(' + field + ') }),)')
    routes.expect(')')
    routes.done()
    lines = ['-- Generated by scripts/api_entry.py.', 'import Kasumi.ClientExtracted', 'import Kasumi.NativeTypes', '',
             'namespace Kasumi.ApiEntry', '', 'inductive GrpcCode where',
             '  | InvalidArgument | Unauthenticated | PermissionDenied | NotFound | AlreadyExists',
             '  | Aborted | ResourceExhausted | FailedPrecondition | Unavailable | DataLoss',
             '  deriving Repr, DecidableEq', '',
             'def grpcCode : Kasumi.Client.Rust.DatabaseCode → GrpcCode', *grpc_codes(src['api']), '',
             'def metadataPaths : List String := ' + json.dumps(paths),
             'def metadataKeys : List String := ' + json.dumps(fields), '', *method_paths(), '', 'end Kasumi.ApiEntry', '']
    return '\n'.join(lines)


if __name__ == '__main__':
    write_or_check('ApiEntrySource', generate())
