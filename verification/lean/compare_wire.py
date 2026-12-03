#!/usr/bin/env python3
"""Offline comparison of canonical encodings and noncanonical request decoding with Prost."""
import argparse
import itertools
import json
import subprocess
import sys
import tempfile
from pathlib import Path

PROJECT = Path(__file__).resolve().parent
sys.path.insert(0, str(PROJECT / 'scripts'))
from native import proto_signatures
from response_wire import parse_msg
from rust_source import Cursor, ROOT, body, read


def descriptors():
    proto = read('crates/kasumi-client/proto/kasumi.proto')
    for service, name, request, response in sorted(proto_signatures()):
        c = Cursor(body(proto, 'message ' + request))
        fields = []
        while c.pos < len(c.items):
            kind, field = c.word(), c.word()
            c.expect(f'= {len(fields) + 1};')
            fields.append((field, kind))
        yield service + '.' + name, request, fields, response


RUST_SAMPLES = r'''use prost::Message;
use kasumi_client::proto::*;
use std::io::{self, BufRead};

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0, "odd-length corpus hex");
    text.as_bytes().chunks_exact(2).map(|bytes| {
        u8::from_str_radix(std::str::from_utf8(bytes).unwrap(), 16).unwrap()
    }).collect()
}

fn merged<M: Message + Default>(label: &str, bytes: &[u8]) {
    let message = M::decode(bytes).unwrap_or_else(|e| panic!("{label}: {e}"));
    printed(label, &message);
}

fn printed<M: Message + Default>(name: &str, value: &M) {
    let wire = value.encode_to_vec();
    let decoded = M::decode(wire.as_slice()).unwrap();
    assert_eq!(decoded.encode_to_vec(), wire);
    print!("{name} ");
    for byte in wire { print!("{byte:02x}"); }
    println!();
}

fn printed_request<M: Message + Default + PartialEq>(name: &str, value: &M) {
    assert!(M::decode(value.encode_to_vec().as_slice()).unwrap() == *value);
    printed(name, value);
}

fn blob(n: usize) -> Vec<u8> { (0..n).map(|b| b as u8).collect() }
fn version(i: usize) -> u64 { [0, 1, 127, 128, 1 << 32, u64::MAX][i] }
fn document(i: usize, n: usize) -> Document {
    Document { id: "雪🌫".into(), version: version(i), body_json: blob(n) }
}
fn receipt(i: usize, n: usize) -> WriteReceipt {
    let entry = VersionEntry { target_path: "集合/雪".into(), revision: version(i) };
    match i {
        0 => WriteReceipt::default(),
        1 => WriteReceipt { versions: vec![VersionEntry::default();2], ..Default::default() },
        _ => WriteReceipt { revision: version(i), contract: "x".repeat(n),
                            versions: vec![entry.clone(), VersionEntry::default(), entry] }
    }
}
fn query(i: usize, n: usize) -> QueryResponse {
    if i == 0 { return QueryResponse::default(); }
    if i == 1 { return QueryResponse { rows: vec![QueryRow::default(); 2],
        aggregates_json: vec![vec![], vec![]], cursor: Some(String::new()), revision: 0 }; }
    let rows: Vec<_> = [0u32,0x80000000,1,0x7f800000,0xff800000,0x7fc12345,0xffc01234]
        .into_iter().enumerate().map(|(k, bits)| QueryRow {
            score: Some(f32::from_bits(bits)),
            document: if k == 0 { Some(document(i,n)) } else { None },
        }).collect();
    let value = QueryResponse { revision: version(i), rows,
        aggregates_json: vec![vec![],blob(n)], cursor: Some("続き🌫".into()) };
    let copy = QueryResponse::decode(value.encode_to_vec().as_slice()).unwrap();
    let bits = |q: &QueryResponse| q.rows.iter().map(|r|r.score.map(f32::to_bits)).collect::<Vec<_>>();
    assert_eq!(bits(&value), bits(&copy));
    value
}
fn receipt_response(i: usize, n: usize) -> ReceiptResponse {
    use receipt_response::Outcome::{Committed, Rejected};
    let (outcome, scope) = match i {
        0 => (None, None),
        1 => (Some(Committed(WriteReceipt::default())), None),
        2 => (Some(Rejected(DatabaseError::default())), Some(MutationReceiptScope::default())),
        3 => (Some(Committed(receipt(i,n))), Some(MutationReceiptScope::default())),
        4 => (Some(Rejected(DatabaseError {code:"拒絶".into(),message:"雪🌫".into()})),
              Some(MutationReceiptScope {tenant:"顧客".into(),incarnation:"世代".into(),principal:"人".into()})),
        _ => (None, Some(MutationReceiptScope::default())),
    };
    ReceiptResponse { outcome, scope, request_digest: if i >= 3 { "x".repeat(n) } else { String::new() } }
}
'''


def response_sample(proto, typ):
    """Rust value and independently typed Lean value for one result message."""
    complex_values = {
        'WriteReceipt': ('receipt(i,n)', 'receipt i n'),
        'ReceiptResponse': ('receipt_response(i,n)', 'receiptResponse i n'),
        'QueryResponse': ('query(i,n)', 'query i n'),
        'GetResponse': ('GetResponse {document: match i {0=>None,1=>Some(Document::default()),'
                        '_=>Some(document(i,n))}}',
                        '⟨if i == 0 then none else if i == 1 then some ⟨"",0,[]⟩ else some (doc i n)⟩'),
        'CollectionsResponse': ('CollectionsResponse {definitions_json: match i {0=>vec![],1=>vec![vec![],vec![]],'
                                '_=>vec![blob(n),vec![],blob(n)]}}',
                                '⟨if i == 0 then [] else if i == 1 then [[],[]] else [blob n,[],blob n]⟩'),
    }
    if typ in complex_values:
        return complex_values[typ]
    fields = parse_msg(proto, typ)
    if not fields:
        return f'{typ} {{}}', '()'
    if len(fields) == 1 and fields[0][:2] == ('implicit','bytes') and fields[0][3] == 1:
        return f'{typ} {{ {fields[0][2]}: blob(n) }}', 'blob n'
    raise ValueError('Add differential response samples for ' + typ)


def rust_program(proto):
    out = [RUST_SAMPLES, 'fn main() {',
           'for (i,n) in [0usize, 1, 127, 128, 129, 16384].into_iter().enumerate() {']
    for name, req, fields, _ in descriptors():
        members = []
        for j, (field, kind) in enumerate(fields):
            if kind == 'bytes':
                arg = 'blob(n)'
            elif kind == 'string':
                arg = '"x".repeat(n)' if j == 0 else 'if n % 2 == 1 { "雪".into() } else { String::new() }'
            elif kind == 'bool':
                arg = 'n % 2 == 1'
            else:
                raise ValueError(kind)
            members.append(f'{field}: {arg}')
        # Keep the original exact typed decoder check on every request.
        out.append(f'printed_request("request {name}", &{req} {{ {", ".join(members)} }});')
    for name, _, _, typ in descriptors():
        rust, _ = response_sample(proto, typ)
        out.append(f'printed("response {name}", &({rust}));')
    out.extend(['}', 'for line in io::stdin().lock().lines() {',
                'let line = line.unwrap();',
                "let (label, input) = line.split_once(' ').unwrap();",
                "let (rpc, _) = label.split_once('/').unwrap();",
                'let bytes = unhex(input);',
                'match rpc {'])
    for name, req, _, _ in descriptors():
        out.append(f'"{name}" => merged::<{req}>(label, &bytes),')
    out.extend(['_ => panic!("unknown RPC: {rpc}"),', '}', '}', '}'])
    return '\n'.join(out)


LEAN = '''import Kasumi.ResponseWire
import Kasumi.RequestMerge
open Kasumi.RequestWire
def sample (n : Nat) : (s : Shape) → Args s
  | .empty => ()
  | .bytes => (List.range n).map UInt8.ofNat
  | .flag => n % 2 == 1
  | .text => String.ofList (List.replicate n 'x')
  | .twoTexts => (String.ofList (List.replicate n 'x'), if n % 2 == 1 then "雪" else "")
def hexByte (b : UInt8) : String :=
  let chars := "0123456789abcdef".toList
  String.ofList [chars[b.toNat/16]!, chars[b.toNat%16]!]
namespace Samples
open Kasumi.ResponseWire
def blob (n : Nat) : Bytes := (List.range n).map UInt8.ofNat
def version (i : Nat) : UInt64 := [0,1,127,128,4294967296,18446744073709551615][i]!
def doc (i n : Nat) : Document := ⟨"雪🌫",version i,blob n⟩
def receipt (i n : Nat) : WriteReceipt :=
  let entry : VersionEntry := ⟨"集合/雪",version i⟩
  let empty : VersionEntry := ⟨"",0⟩
  match i with
  | 0 => ⟨0,"",[]⟩
  | 1 => ⟨0,"",[empty,empty]⟩
  | _ => ⟨version i,String.ofList (List.replicate n 'x'),[entry,empty,entry]⟩
def query (i n : Nat) : QueryResponse :=
  let bits : List Float32Bits :=
    [⟨0,0,0,0⟩,⟨0,0,0,128⟩,⟨1,0,0,0⟩,⟨0,0,128,127⟩,⟨0,0,128,255⟩,
     ⟨69,35,193,127⟩,⟨52,18,192,255⟩]
  match i with
  | 0 => ⟨0,[],[],none⟩
  | 1 => ⟨0,[⟨none,none⟩,⟨none,none⟩],[[],[]],some ""⟩
  | _ =>
    let rows := bits.zipIdx.map fun (score,k) =>
      QueryRow.mk (if k == 0 then some (doc i n) else none) (some score)
    ⟨version i,rows,[[],blob n],some "続き🌫"⟩
def receiptResponse (i n : Nat) : ReceiptResponse :=
  let emptyScope : MutationReceiptScope := ⟨"","",""⟩
  let (outcome,scope) : Option Outcome × Option MutationReceiptScope := match i with
    | 0 => (none,none)
    | 1 => (some (.committed ⟨0,"",[]⟩),none)
    | 2 => (some (.rejected ⟨"",""⟩),some emptyScope)
    | 3 => (some (.committed (receipt i n)),some emptyScope)
    | 4 => (some (.rejected ⟨"拒絶","雪🌫"⟩),some ⟨"顧客","世代","人"⟩)
    | _ => (none,some emptyScope)
  ⟨outcome,if i ≥ 3 then String.ofList (List.replicate n 'x') else "",scope⟩
def response (i n : Nat) : (shape : Response) → Kasumi.ResponseWire.Args shape
RESPONSE_CASES
end Samples
namespace Noncanonical
open Kasumi.RequestMerge (Event UnknownTag wire)
def low : UnknownTag := ⟨0,by decide⟩
def multi : UnknownTag := ⟨2045,by decide⟩
def maxTag : UnknownTag := ⟨536870908,by decide⟩

def alt : (s : Shape) → List (Event s)
  | .empty => [.unknown low [1,2]]
  | .flag => [.flag 128]
  | .text => [.text "old"]
  | .twoTexts => [.first "old", .second "ignored"]
  | .bytes => [.blob [128,255]]

def last : (s : Shape) → List (Event s)
  | .empty => [.unknown maxTag []]
  | .flag => [.flag 18446744073709551615]
  | .text => [.text "雪🌫"]
  | .twoTexts => [.second "続", .first "雪🌫"]
  | .bytes => [.blob (Samples.blob 129)]

def clear : (s : Shape) → List (Event s)
  | .empty => [.unknown multi []]
  | .flag => [.flag 0]
  | .text => [.text ""]
  | .twoTexts => [.first "", .second ""]
  | .bytes => [.blob []]

def casesFor (s : Shape) : List (String × List (Event s)) :=
  [("unknown-before", [.unknown multi [255,0,128]] ++ last s),
   ("unknown-after", alt s ++ [.unknown maxTag [2,16]]),
   ("last-nondefault", alt s ++ [.unknown low [255],.unknown multi []] ++ last s),
   ("explicit-default", last s ++ clear s),
   ("multiple-unknown", [.unknown maxTag [],.unknown multi (Samples.blob 128),.unknown low [128,0]]),
   ("repeated-mixed", last s ++ clear s ++ alt s ++ [.unknown maxTag (Samples.blob 129)] ++ last s)]

def printCases : IO Unit := do
  for (sig,shape,_) in Kasumi.RequestWire.descriptors do
    let service := (reprStr sig.service).splitOn "." |>.getLast!
    for (label,events) in casesFor shape do
      let name := service ++ "." ++ sig.method ++ "/" ++ label
      let input := wire events
      let some actual := Kasumi.RequestMerge.decode shape input
        | throw (IO.userError ("Lean rejected " ++ name))
      let semantic := Kasumi.RequestWire.encode shape actual
      IO.println ("merge " ++ name ++ " " ++ String.join (input.map hexByte) ++ " " ++
        String.join (semantic.map hexByte))
end Noncanonical
def main : IO Unit := do
  for (n,i) in ([0,1,127,128,129,16384] : List Nat).zipIdx do
    for (sig,shape,_) in Kasumi.RequestWire.descriptors do
      let bytes := encode shape (sample n shape)
      let service := (reprStr sig.service).splitOn "." |>.getLast!
      IO.println ("request " ++ service ++ "." ++ sig.method ++ " " ++ String.join (bytes.map hexByte))
    for (sig,shape,_) in Kasumi.ResponseWire.descriptors do
      let value := Samples.response i n shape
      let bytes := (Kasumi.ResponseWire.codec shape).enc value
      let service := (reprStr sig.service).splitOn "." |>.getLast!
      IO.println ("response " ++ service ++ "." ++ sig.method ++ " " ++ String.join (bytes.map hexByte))
  Noncanonical.printCases
'''


def dep_artifacts(command, names):
    proc = subprocess.run(['cargo', *command, '--locked', '--offline', '--message-format=json-render-diagnostics'],
                          check=True, cwd=ROOT, stdout=subprocess.PIPE)
    result = {name: [] for name in names}
    for line in proc.stdout.splitlines():
        event = json.loads(line)
        if event.get('reason') != 'compiler-artifact' or event['target']['name'] not in result:
            continue
        result[event['target']['name']].extend(Path(f) for f in event['filenames'] if f.endswith('.rlib'))
    return result


def compile_corpus(src, exe, deps):
    # Cargo can report several artifact variants of a dependency, including
    # the host-side copy from its code generator. Link against a matching set.
    errors = []
    for artifacts in itertools.product(*deps.values()):
        search = {p.parent for p in artifacts} | {p.parent / 'deps' for p in artifacts}
        cmd = ['rustc', '--edition=2024', str(src), '-o', str(exe)]
        for name, artifact in zip(deps, artifacts, strict=True):
            cmd.extend(['--extern', f'{name}={artifact}'])
        for directory in sorted(search):
            cmd.extend(['-L', f'dependency={directory}'])
        compiled = subprocess.run(cmd, cwd=ROOT, capture_output=True)
        if compiled.returncode == 0:
            return
        errors.append(compiled.stderr.decode())
    raise RuntimeError('Could not link Cargo artifacts for the conformance test.\n' + '\n'.join(errors))


def compare():
    subprocess.run(['lake', 'build', 'Kasumi.ResponseWire', 'Kasumi.RequestMerge'], cwd=PROJECT, check=True)
    deps = dep_artifacts(['build', '-p', 'kasumi-client', '--lib'], ['kasumi_client', 'prost'])
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)
        src = path / 'wire.rs'
        proto = read('crates/kasumi-client/proto/kasumi.proto')
        src.write_text(rust_program(proto))
        lean = path / 'Wire.lean'
        kinds = sorted({row[3] for row in descriptors()})
        cases = [f'  | .{typ} => {response_sample(proto, typ)[1]}' for typ in kinds]
        lean.write_text(LEAN.replace('RESPONSE_CASES', '\n'.join(cases)))
        exe = path / 'wire'
        compile_corpus(src, exe, deps)
        model = subprocess.check_output(['lake', 'env', 'lean', '--run', str(lean)], cwd=PROJECT).splitlines()
        count = len(list(descriptors()))
        canonical = 12 * count
        if len(model) != canonical + 6 * count:
            raise ValueError(f'Unexpected Lean corpus size {len(model)}')
        expected = model[:canonical]
        inputs, cases = [], set()
        for row in model[canonical:]:
            marker, label, payload, semantic = row.split(b' ')
            if marker != b'merge' or label in cases or not payload:
                raise ValueError(f'Invalid noncanonical case {label!r}')
            cases.add(label)
            inputs.append(label + b' ' + payload)
            expected.append(label + b' ' + semantic)
        # Feed exactly the same raw byte sequence that the Lean reader consumed
        # to the generated request type. Compare both canonicalized decoded values.
        rust = subprocess.check_output([str(exe)], input=b'\n'.join(inputs) + b'\n', cwd=ROOT).splitlines()
        if len(rust) != len(expected):
            raise ValueError(f'Unexpected output counts: Prost {len(rust)}, Lean {len(expected)}')
        for index, (a, b) in enumerate(zip(rust, expected, strict=True)):
            if a != b:
                name = a.split(b' ', 2)[:2]
                at = next((j for j, (x,y) in enumerate(zip(a,b)) if x != y), min(len(a),len(b)))
                raise ValueError(f'Wire disagreement in case {index}, {name}: output column {at}, '
                                 f'Rust {a[at:at+32]!r}, Lean {b[at:at+32]!r}')
        print(f'Prost and Lean agree on {6*count} request and {6*count} response encodings '
              f'and {len(cases)} noncanonical request decodings across {count} RPCs and '
              f'{len(kinds)} top-level response types.')


MCP_RUST = r'''use rmcp::model::{CallToolResult, JsonRpcResponse, JsonRpcVersion2_0, RequestId};
use serde_json::{json, Value};
fn main() {
    let ids = [RequestId::Number(i64::MIN), RequestId::Number(i64::MAX), RequestId::Number(0),
        RequestId::String("雪\"\0\\🌫".into())];
    for id in ids {
        for is_error in [false,true] {
            for value in [Value::Null, json!({"a":[null,true],"b":"雪"})] {
                let mut result = if is_error { CallToolResult::error(vec![]) } else { CallToolResult::success(vec![]) };
                result.structured_content = Some(value);
                println!("{}", serde_json::to_string(&JsonRpcResponse { jsonrpc: JsonRpcVersion2_0, id: id.clone(), result }).unwrap());
            }
        }
    }
}
'''

MCP_LEAN = r'''import Kasumi.McpEnvelope
open Kasumi.McpEnvelope Kasumi.RequestWire
def main : IO Unit := do
  let ids : List Id := [.number Int64.minValue, .number Int64.maxValue, .number 0, .text ("雪\"" ++ String.singleton (Char.ofNat 0) ++ "\\🌫")]
  for id in ids do
    for e in [false,true] do
      for v in ["null","{\"a\":[null,true],\"b\":\"雪\"}"] do
        IO.println (String.fromUTF8! ⟨(envelope id e (utf8 v)).toArray⟩)
'''


def compare_mcp():
    subprocess.run(['lake', 'build', 'Kasumi.McpEnvelope'], cwd=PROJECT, check=True)
    deps = dep_artifacts(['test', '-p', 'kasumi-server', '--lib', '--no-run'], ['rmcp', 'serde_json'])
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)
        src = path / 'mcp.rs'
        src.write_text(MCP_RUST)
        model = path / 'Mcp.lean'
        model.write_text(MCP_LEAN)
        exe = path / 'mcp'
        compile_corpus(src, exe, deps)
        rust = subprocess.check_output([str(exe)], cwd=ROOT).splitlines()
        lean = subprocess.check_output(['lake', 'env', 'lean', '--run', str(model)], cwd=PROJECT).splitlines()
        if len(lean) != 16 or len(rust) != 16:
            raise ValueError(f'Unexpected MCP corpus size: Rust {len(rust)}, Lean {len(lean)}')
        for i, (actual, expected) in enumerate(zip(rust, lean, strict=True)):
            if actual != expected:
                raise ValueError(f'MCP envelope difference in case {i}: Rust {actual!r}, Lean {expected!r}')
        print('Rust rmcp and Lean agree on all 16 JSON-RPC envelopes.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mcp', action='store_true', help='compare modern MCP tool envelopes')
    if parser.parse_args().mcp:
        compare_mcp()
    else:
        compare()
