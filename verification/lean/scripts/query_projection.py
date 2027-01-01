#!/usr/bin/env python3
"""Extract selection path encoding, reviewed owned/borrowed fields, and page wiring."""
import json
from functools import cache
from publication import at, sequence
from rust_source import body, read, reviewed_body, tokens, write_or_check

FENCES = {
    ('scalar', 'pub(crate) fn validate_pointer(', None): 'ff4983d1c4b604a0946fddba0d75576f7b9d1131ed63d563b1161b46f7ff9409',
    ('select', 'fn tokens(', None): '8c0ce80460616155dbe9aebaa6c5e50dcc4cc339118c06d7988707ff62949ae0',
    ('select', 'fn validate_field(', None): '7743d6ceaa3213dce1914d2adc4f970f3027faa0b5866896d1f8bdc4ecf11839',
    ('select', 'pub(crate) fn new(', None): '49fc7cebbe5343185436996174249c382cb47b3a28ca387a72f7e6ba06895008',
    ('select', 'fn present(', None): '4b5d22e294774e26870db4848b54f5ba9b3acafe1c05af09dc6ce4b4e9f53d7a',
    ('select', 'pub(crate) fn project(', None): '5a0bf0a1d47f342841dae3631dd57244d8f9c5f3936dfa6e11d8ee69c69f08e6',
    ('select', 'fn serialize<', "impl Serialize for View<'_>"): '450b85af9d5c027abe7ef2f960fc0ec427911f8a6823c579861c2ed28bc8057d',
    ('lib', 'fn serialize<', "impl serde::Serialize for BorrowedRow<'_>"): '69be2f19035d50572b0bf16b9cd454c017ba83c52ae684b4126fb939eaf9908c',
    ('lib', 'fn into_owned(self)', "impl BorrowedRow<'_>"): 'ddff905216e06908b69ee94a58b3cf078083e6962642b5c4b07ab6f78db959ec',
<<<<<<< HEAD
    ('lib', 'fn execute_in<', None): 'd3dd2040dbb6c9386c85bef8beacba5b6986e2472725c4347bd2a3e1ca0aacc3',
=======
    ('lib', 'fn execute_in<', None): '464618904c0ad64c7355041df762dcbb890b51eaf4ca222dcb658a2946d40279',
>>>>>>> origin/master
    ('page', 'pub(crate) fn push_with_cursor_bytes<', None): '9d2164997dd362090fe5be24bd0f0b25dc3f13ed7463bb61556a218e00380f35',
}
@cache
def file(path):
    return read(f"crates/kasumi-query/src/{path}.rs")
def checked(path,decl,scope=None):
    src=file(path)
    if scope: src=body(src,scope)
    reviewed_body(src,decl,FENCES[path,decl,scope])
    return body(src,decl)
def generate():
    pointer=checked("scalar","pub(crate) fn validate_pointer(")
    sequence(pointer, "path.len() >", "!path.starts_with('/')", "ch == '~'", "Some('0' | '1')")
    limit=pointer[at(pointer,"path.len() >")+len(tokens("path.len() >"))]
    decoded=checked("select","fn tokens(")
    sequence(decoded, "path[1..].split('/')", 'token.replace("~1", "/").replace("~0", "~")')
    swaps=[t for t in decoded[at(decoded,'token.replace('):] if t.startswith('"')]
    first, slash, second, tilde = map(json.loads, swaps[:4])
    assert first[0] == second[0] == "~" and all(len(v) == 1 for v in [first[1:], slash, second[1:], tilde])
    sequence(checked("select","fn validate_field("),"validate_pointer(path)?","if path.is_empty()")
    sequence(checked("select","pub(crate) fn new("),"let mut root = Selection::default()", "for path in paths","validate_field(path)?",
             "for token in tokens(path)", "if node.leaf {", "node.children.entry(token).or_default()",
             "if node.leaf || !node.children.is_empty()", "node.leaf = true", "Ok(root)")
    sequence(checked("select","fn present("), "Value::Object(members)", "self.children.iter().any", ".get(key)",
             "child.leaf || child.present(value)")
    owned=checked("select","pub(crate) fn project(")
    sequence(owned, "Value::Object(members)", "for (key, child) in &self.children", "members.get(key)", "if child.leaf",
             "projected.insert(key.clone(), value.clone())", "else if child.present(value)", "projected.insert(key.clone(), child.project(value))", "Value::Object(projected)")
    view=checked("select","fn serialize<","impl Serialize for View<'_>")
    sequence(view, "serializer.serialize_map(None)", "Value::Object(members)", "for (key, child) in &self.selection.children",
             "members.get(key)", "if child.leaf", "map.serialize_entry(key, value)", "else if child.present(value)", "map.serialize_entry(key, &child.view(value))", "map.end()")
    sequence(checked("lib","fn serialize<","impl serde::Serialize for BorrowedRow<'_>"), 'row.serialize_field("id", &self.document.id)',
             'row.serialize_field("version", &self.document.version)', 'row.serialize_field("body", &selection.view(&self.document.body))', 'row.serialize_field("score", &self.score)')
    sequence(checked("lib","fn into_owned(self)","impl BorrowedRow<'_>"), "id: self.document.id.clone()", "version: self.document.version",
             "selection.project(&self.document.body)", "None => self.document.body.clone()", "score: self.score")
    sequence(checked("lib","fn execute_in<"), "let filter = structured::plan(&request.filter)", "!request.select.is_empty()",
             'Selection::new(&request.select, "select")', "let candidates = candidate_ids(memory)?", "PageWriter::new(selection.as_ref()",
             "if request.sort.is_empty() && scores.is_none()", "page.push(document, None, memory)", "rows: Remaining::Candidates(ids)")
    sequence(checked("page","pub(crate) fn push_with_cursor_bytes<"), "selection: self.selection", "encoded_len(&row)?",
             "memory.reserve(clone)?", "self.rows.push(row.into_owned())")
    return f'''-- Generated by scripts/query_projection.py from the selection path decoder.
namespace Kasumi.QueryProjection.Source
def pointerByteLimit : Nat := {limit}
def replaceEscape (suffix replacement : Char) : List Char → List Char
  | '~' :: x :: xs => if x = suffix then replacement :: replaceEscape suffix replacement xs
                       else '~' :: replaceEscape suffix replacement (x :: xs)
  | x :: xs => x :: replaceEscape suffix replacement xs
  | [] => []
def decodeToken (s : String) : String :=
  String.ofList (replaceEscape '{second[1]}' '{tilde}' (replaceEscape '{first[1]}' '{slash}' s.toList))
end Kasumi.QueryProjection.Source
'''
if __name__ == "__main__":
    write_or_check("QueryProjectionSource",generate())
