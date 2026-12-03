"""Extract bounded SDK read call sites, the actual Prost request and the path passed to unary."""
from collections import Counter
import json

from native import position, proto_signatures
from rust_source import ROOT, body, read, reviewed_body, tokens, write_or_check

DIR = 'crates/kasumi-client/src/'
# Public intent of each independent preparation or direct invocation.
SITES = {
    'literal_decode': {
        'prepare_query': 'query', 'prepare_query_page': 'query',
        'get': 'get', 'collections': 'collections', 'read_change_feed': 'read_change_feed',
        'read_policy_limits': 'read_policy_limits', 'read_schema': 'read_schema',
        'export_security_audit': 'security_audit_export',
    },
    'snapshot_decode': {
        'prepare_open': 'open_snapshot_lease', 'prepare_read': 'read_snapshot',
        'prepare_points': 'read_snapshot_page', 'prepare_scan': 'scan_snapshot_page',
    },
}


def request_type(function):
    sites = [function[i+2] for i in range(len(function)-3)
             if function[i:i+2] == ['proto', '::'] and function[i+3] == '{']
    if len(sites) != 1:
        raise ValueError('expected one outgoing Prost request construction')
    return sites[0]


def generate():
    proto = sorted(proto_signatures())
    sdk = {k: read(DIR+k+'/mod.rs') for k in SITES}
    transport_file = read(DIR+'snapshot_decode/transport.rs')
    transport = body(transport_file, 'pub(crate) async fn receive<')
    reviewed_body(transport_file, 'fn envelope(', 'd6cbe7d8ddb260f7cbbf63bbf20d36236ae3c7328d345dee9135fe5e0c06c122')
    reviewed_body(transport_file, 'fn decode(', '13214612d5d55d2f818745091a843d1c75c9194eabfceed03417861d685c24f6')
    position(body(transport_file, 'fn decode('), 'Format::JsonEnvelope => envelope(input,self.call.limits.max_json_bytes)?')
    position(transport, '.unary(request,http::uri::PathAndQuery::from_static(path),SnapshotCodec {')
    position(transport, 'call:call.clone(), format, request:std::marker::PhantomData, },).await?')
    execute = body(sdk['literal_decode'], 'async fn execute<')
    snapshot = body(sdk['snapshot_decode'], 'async fn snapshot_prepared<')
    position(execute, 'transport::receive(channel,request,prepared.path,prepared.format(),call.clone(),)')
    position(snapshot, 'transport::receive(self.read_channel.clone(),request,prepared.path,transport::Format::JsonEnvelope,call.clone(),)')
    position(body(sdk['snapshot_decode'], 'fn prepared('), 'request_json:input,expected,path,')
    position(body(sdk['literal_decode'], 'fn format('),
             'match self.kind {Kind::Query {..} => transport::Format::Protobuf,_ => transport::Format::JsonEnvelope,}')
    seen, rows = [], []
    for module, sites in SITES.items():
        for name, method in sites.items():
            fn = body(sdk[module], 'fn '+name+'(')
            paths = [s for s in fn if s.startswith('"/kasumi.v1.')]
            if len(paths) != 1:
                raise ValueError(f'{module}/{name} needs a unique native path')
            path = paths[0]
            if module == 'snapshot_decode':
                position(fn, f',{path},call,))')
                outgoing = request_type(snapshot)
            elif name in ['get','collections']:
                position(fn, f'transport::receive(self.read_channel.clone(),request,{path},transport::Format::Protobuf,call.clone(),)')
                outgoing = request_type(fn)
            else:
                position(fn, f'path:{path},_owner:call.clone()')
                outgoing = request_type(execute)
            # Each service-qualified intent is independent of the path literal.
            service = 'Admin' if method in ['read_policy_limits','read_schema','security_audit_export'] else 'Data'
            command, = [row for row in proto if row[:2] == (service,method)]
            emitted, = [row for row in proto if row[2] == outgoing]
            seen.append(path)
            rows.append((name,path,command,proto.index(command),outgoing,proto.index(emitted)))
    root = ROOT / DIR
    literals = []
    calls = Counter()
    for file in root.rglob('*.rs'):
        code = tokens(file.read_text())
        literals.extend(t for t in code if t.startswith('"/kasumi.v1.'))
        for i, token in enumerate(code):
            if token == 'receive' and code[max(0,i-2):i+2] == ['transport','::','receive','(']:
                calls['receive'] += 1
            if token == 'unary' and code[max(0,i-1):i+2] == ['.','unary','(']:
                calls['unary'] += 1
    if Counter(literals) != Counter(seen):
        raise ValueError('the bounded SDK path inventory changed')
    if calls != {'receive': 4, 'unary': 1}:
        raise ValueError('the bounded SDK transport call sites changed')
    out = ['-- Generated from the public SDK and protobuf by scripts/sdk_routes.py.',
           'import Kasumi.NativeTypes','namespace Kasumi.SdkRoutes','inductive Site where',
           '  | ' + ' | '.join(row[0] for row in rows), '  deriving DecidableEq, Repr',
           'structure Entry where','  path : String','  command : Native.Signature','  index : Nat',
           '  outgoing : String','  outgoingIndex : Nat','def entry : Site → Entry']
    for name,path,(service,method,q,r),idx,outgoing,send in rows:
        out.append(f'  | .{name} => ⟨{path}, ⟨.{service}, "{method}", "{q}", "{r}"⟩, {idx}, {json.dumps(outgoing)}, {send}⟩')
    return '\n'.join(out + ['end Kasumi.SdkRoutes',''])


if __name__ == '__main__':
    write_or_check('SdkRoutesSource', generate())
