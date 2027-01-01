"""Translate the client paths and server method calls in the actual Cargo-generated Tonic code."""
import json
from pathlib import Path
import subprocess

from native import FILES, position, snake
from rust_source import ROOT, Cursor, body, read, tokens, write_or_check


def generated_file():
    metadata = json.loads(subprocess.check_output(
        ['cargo','metadata','--locked','--offline','--no-deps','--format-version','1'], cwd=ROOT))
    client = next(p['id'] for p in metadata['packages'] if p['name'] == 'kasumi-client')
    command = ['cargo','build','--locked','--offline','-p','kasumi-client','--lib',
               '--message-format=json-render-diagnostics']
    events = [json.loads(line) for line in subprocess.check_output(command, cwd=ROOT).splitlines()]
    dirs = {Path(event['out_dir']) for event in events if event['reason'] == 'build-script-executed'
            and event['package_id'] == client}
    if len(dirs) != 1:
        raise ValueError('expected exactly one active kasumi-client generated output')
    return dirs.pop() / 'kasumi.v1.rs'


def client_rows(items, service):
    result = []
    begin = tokens('pub async fn')
    for i in range(len(items) - len(begin)):
        if items[i:i+len(begin)] != begin:
            continue
        c = Cursor(items)
        c.pos = i+len(begin)
        name = c.word()
        if name == 'connect':
            raise ValueError('unexpected generated connect method for Kasumi' + service)
        c.expect('(&mut self,request:impl tonic::IntoRequest<super::')
        request = c.word()
        c.expect('>)->std::result::Result<tonic::Response<super::')
        response = c.word()
        c.expect('>,tonic::Status> { self.inner.ready().await.map_err(|e| {'
                 'tonic::Status::unknown(format!("Service was not ready: {}",e.into())) })?;'
                 'let codec=tonic_prost::ProstCodec::default(); let path=http::uri::PathAndQuery::from_static(')
        path = c.string()
        c.expect(');let mut req=request.into_request();req.extensions_mut().insert(GrpcMethod::new(')
        route_service = c.string()
        c.expect(',')
        route_method = c.string()
        c.expect('));self.inner.unary(req,path,codec).await }')
        if json.loads(path) != '/' + json.loads(route_service) + '/' + json.loads(route_method):
            raise ValueError('gRPC method extension differs from actual path')
        result.append((service, name, request, response, path))
    return result


def server_rows(items, service):
    impl = Cursor(body(items, 'match req.uri().path()'))
    rows = []
    while not impl.take('_ =>'):
        path = impl.string()
        impl.expect('=> { #[allow(non_camel_case_types)] struct')
        wrapper = impl.word()
        trait = 'Kasumi' + service
        impl.expect(f'<T:{trait}>(pub Arc<T>); impl<T:{trait}> tonic::server::UnaryService<super::')
        request = impl.word()
        impl.expect(f'> for {wrapper}<T> {{ type Response = super::')
        response = impl.word()
        impl.expect(f';type Future=BoxFuture<tonic::Response<Self::Response>, tonic::Status>;'
                    f'fn call(&mut self, request: tonic::Request<super::{request}>) -> Self::Future {{'
                    f'let inner=Arc::clone(&self.0);let fut=async move {{ <T as {trait}>::')
        method = impl.word()
        impl.expect(f'(&inner,request).await }}; Box::pin(fut) }} }}'
                    'let accept_compression_encodings=self.accept_compression_encodings;'
                    'let send_compression_encodings=self.send_compression_encodings;'
                    'let max_decoding_message_size=self.max_decoding_message_size;'
                    'let max_encoding_message_size=self.max_encoding_message_size;let inner=self.inner.clone();'
                    f'let fut=async move {{ let method={wrapper}(inner);let codec=tonic_prost::ProstCodec::default();'
                    'let mut grpc=tonic::server::Grpc::new(codec)'
                    '.apply_compression_config(accept_compression_encodings,send_compression_encodings)'
                    '.apply_max_message_size_config(max_decoding_message_size,max_encoding_message_size);'
                    'let res=grpc.unary(method,req).await;Ok(res) };Box::pin(fut) }')
        rows.append((service, method, request, response, path))
    impl.expect('{Box::pin(async move {let mut response=http::Response::new(tonic::body::Body::default());'
                'let headers=response.headers_mut();headers.insert(tonic::Status::GRPC_STATUS,'
                '(tonic::Code::Unimplemented as i32).into());'
                'headers.insert(http::header::CONTENT_TYPE,tonic::metadata::GRPC_CONTENT_TYPE);Ok(response)})}')
    impl.done()
    return rows


def generate():
    include = Cursor(body(read('crates/kasumi-client/src/lib.rs'), 'pub mod proto'))
    include.expect('tonic::include_proto!("kasumi.v1");')
    include.done()
    position(read('crates/kasumi-server/src/rpc.rs'), 'pub use kasumi_client::proto;use proto::*;')
    raw = tokens(generated_file().read_text())
    # rustfmt inserts optional trailing commas in calls, parameters and generic argument lists.
    generated = [t for i,t in enumerate(raw) if t != ',' or raw[i+1] not in [')','>']]
    tables = {'clients': [], 'servers': []}
    for service in FILES:
        module = 'pub mod ' + snake('Kasumi' + service)
        tables['clients'] += client_rows(body(generated, module+'_client'), service)
        tables['servers'] += server_rows(body(generated, module+'_server'), service)
    output = ['-- Generated from Cargo-produced Tonic Rust by scripts/tonic_dispatch.py.',
              'import Kasumi.NativeTypes', 'namespace Kasumi.TonicDispatch']
    for table, rows in tables.items():
        values = [f'  (⟨.{s}, "{m}", "{q}", "{r}"⟩, {path})' for s,m,q,r,path in sorted(rows)]
        output.extend([f'def {table} : List (Native.Signature × String) := [', ',\n'.join(values) + ']'])
    return '\n'.join(output+['end Kasumi.TonicDispatch',''])


if __name__ == '__main__':
    write_or_check('TonicDispatchSource', generate())
