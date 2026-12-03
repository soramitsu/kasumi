"""Project the MCP HTTP materializer and the rejection codes at its terminal fence."""
from publication import at, sequence
from rust_source import Cursor, body, read, reviewed_body, write_or_check


def error(c):
    c.expect('return Err(Error::new(ErrorCode::')
    code = c.word()
    c.expect(',')
    c.string()
    c.expect(',)); }')
    return code


def generate():
    rust = read('crates/kasumi-server/src/mcp.rs')
    at(body(rust, 'fn new(context: RequestContext)'), 'mutation_dispatched: Arc::new(AtomicBool::new(false))')
    at(body(rust, 'async fn execute('), '"kasumi_mutate" => { let args:MutationBatch=arguments(args)?; invocation.mutation_dispatched.store(true,Ordering::Release); output(invocation,&db.mutate(context,args).await?)')
    reviewed_body(rust, 'async fn authenticate(', 'c1888602ec426660ac21e18d2ee4ef0dc05cfcf85036387cccf933cc90930b71')
    sequence(body(rust, 'async fn authenticate('),
             'response:next.run(request).await', 'invocation.take_source_output()', 'invocation.take_response_fence()',
             'match invocation.take_withheld()', 'get::<TerminalTransportFailure>()', 'owned.materialize().await',
             'Some(fence)=>fence.check(), None=>context.authorization.check_live(),',
             'state.auth.audit_result(&context, release).await', 'match owned.into_response()')
    reviewed_body(rust, 'fn into_response(', '79f8eea193b1df4bb07d44ad0fcefcc9b7882dbe0aef3b0d9b75c756c3a9d656')
    at(body(rust,'fn into_response('),'None if self.source.is_some()')
    c = Cursor(body(rust, 'fn release_error('))
    c.expect('if self.mutation_dispatched.load(Ordering::Acquire) { Error::new(ErrorCode::')
    uncertain = c.word()
    c.expect(',')
    c.string()
    c.expect(',) } else { error }')
    c.done()
    c = Cursor(body(rust, 'fn rejected('))
    c.expect('let code = match error.code {')
    numbers = {'SERVICE_UNAVAILABLE':503, 'CONFLICT':409, 'FORBIDDEN':403, 'UNAUTHORIZED':401}
    branches = []
    while not c.take('};'):
        codes = []
        while c.take('ErrorCode::'):
            codes.append('.'+c.word())
            if not c.take('|'):
                break
        if not codes:
            c.expect('_')
            codes.append('_')
        c.expect('=> StatusCode::')
        branches.append('  | '+' | '.join(codes)+' => '+str(numbers[c.word()]))
        c.expect(',')
    c.expect('let mut response = (code, Json(json!({"error":error.code}))).into_response();')
    c.expect('response.headers_mut().insert("www-authenticate",state.challenge.clone());')
    c.expect('response.headers_mut().insert("cache-control",HeaderValue::from_static("no-store")); response')
    c.done()
    c = Cursor(body(rust, 'async fn materialize('))
    c.expect("""let response=&self.response; let streaming=response.headers().get_all("content-type").iter()
        .any(|value| {value.to_str().map_or(true, |value| { value.split(';').next().is_some_and(|media_type| {
        media_type.trim().eq_ignore_ascii_case("text/event-stream") }) }) });
        let length=response.body().size_hint().exact();
        if streaming || length.is_none() {""")
    no_length = error(c)
    c.expect('if length.is_some_and(|length| length > MAX_RESPONSE_BYTES as u64) {')
    too_long = error(c)
    c.expect("""let mut declared_lengths=response.headers().get_all(CONTENT_LENGTH).iter();
        if let Some(declared)=declared_lengths.next() && (declared_lengths.next().is_some() ||
        declared.to_str().ok().and_then(|value|value.parse::<u64>().ok()) != length) {""")
    mismatch = error(c)
    c.expect("""let length=length.expect("checked terminal length") as usize;
        if let Some(fence)=&mut self.fence {fence.retain_response_bytes(materialization_bytes(length)?)?;}
        let mut bytes=Vec::with_capacity(length); let mut body=std::mem::replace(self.response.body_mut(),Body::empty());
        while let Some(frame)=body.frame().await {let frame=frame.map_err(|_| {Error::new(ErrorCode::""")
    broken = c.word()
    c.expect(',')
    c.string()
    c.expect(',) })?; if let Ok(data)=frame.into_data() { if data.len() > MAX_RESPONSE_BYTES - bytes.len() {')
    frame_limit = error(c)
    c.expect('if data.len() > length - bytes.len() {')
    frame_length = error(c)
    c.expect('bytes.extend_from_slice(&data); } } if bytes.len() != length {')
    short = error(c)
    c.expect('self.bytes=Bytes::from(bytes); Ok(self)')
    c.done()
    return f"""-- Generated from mcp.rs by scripts/mcp_terminal.py.
import Kasumi.GetTypes
import Kasumi.McpProtocolSource

namespace Kasumi.McpTerminal.Source
abbrev Code := Get.Code
abbrev Bytes := List UInt8

def rejectionStatus : Code → Nat
{chr(10).join(branches)}

def releaseError (dispatched : Bool) (e : Code) : Code :=
  if dispatched then .{uncertain} else e

inductive Frame where
  | data (bytes : Bytes)
  | trailer
  | fault
  deriving DecidableEq

/-- Data and trailer frames in their HTTP body order. A fault denotes a failed poll. -/
def collect (cap expected : Nat) (acc : Bytes) : List Frame → Except Code Bytes
  | [] => if acc.length != expected then .error .{short} else .ok acc
  | .fault :: _ => .error .{broken}
  | .trailer :: rest => collect cap expected acc rest
  | .data bs :: rest =>
    if bs.length > cap - acc.length then .error .{frame_limit}
    else if bs.length > expected - acc.length then .error .{frame_length}
    else collect cap expected (acc ++ bs) rest

/-- Header inputs are the results of Rust header conversion, media type
normalization and u64 parsing. An opaque media type counts as streaming. -/
structure Headers where
  media : List (Option String)
  hint : Option UInt64
  declared : List (Option UInt64)

def start (h : Headers) : Except Code Nat :=
  if h.media.any (fun m => m.isNone || m == some "text/event-stream") then .error .{no_length}
  else match h.hint with
    | none => .error .{no_length}
    | some length =>
      if length.toNat > McpProtocol.maxResponseBytes then .error .{too_long}
      else if h.declared.isEmpty || h.declared == [some length] then .ok length.toNat
      else .error .{mismatch}

end Kasumi.McpTerminal.Source
"""


if __name__ == '__main__':
    write_or_check('McpTerminalSource', generate())
