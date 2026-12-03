#!/usr/bin/env python3
"""Extract the decision and document-state projection of Rust's ordered writer.

The recognized Rust fragment is deliberately closed. Unknown control flow,
statements, or effects require updating the translation. Library operations
such as schema validation and merge-patch evaluation are opaque here. The
projection describes paths on which those operations have succeeded.
"""
import argparse
import re
import sys

from rust_source import PROJECT, ROOT, body as block, tokens as lex

OUTPUT = PROJECT / "Kasumi/MutationSource.lean"


class Fragment:
    def __init__(self, tokens):
        self.tokens = tokens
        self.pos = 0

    def take(self, pattern):
        captures = {}
        for want in lex(pattern):
            got = self.tokens[self.pos] if self.pos < len(self.tokens) else "<EOF>"
            if want.startswith("CAP_"):
                captures[want[4:]] = got
            elif want == "MESSAGE" and got.startswith('"'):
                pass
            elif got != want:
                nearby = " ".join(self.tokens[max(0, self.pos-4):self.pos+8])
                raise ValueError(f"unsupported Rust near {nearby!r}; expected {want!r}")
            self.pos += 1
        return captures

    def end(self):
        if self.pos != len(self.tokens):
            raise ValueError(f"unexpected Rust: {' '.join(self.tokens[self.pos:self.pos+10])}")


def exactly(tokens, pattern):
    fragment = Fragment(tokens)
    result = fragment.take(pattern)
    fragment.end()
    return result


def ident(name):
    if not re.fullmatch("[A-Z][A-Za-z0-9]*", name):
        raise ValueError(f"unexpected Rust constructor: {name}")
    return name[0].lower() + name[1:]


def mutation_kinds(types):
    # Exhaust the actual enum rather than counting occurrences in its users.
    enum = block(types, "pub enum Mutation")
    kinds = []
    while enum:
        name = enum[0]
        if enum[1] != "{":
            raise ValueError("unsupported mutation variant")
        depth = 1
        for i in range(2, len(enum)):
            depth += int(enum[i] == "{") - int(enum[i] == "}")
            if depth == 0:
                break
        if depth or enum[i+1:i+2] != [","]:
            raise ValueError("unterminated mutation variant")
        kinds.append(name)
        enum = enum[i+2:]
    return kinds


def builders(types, kinds):
    impl = block(types, "impl Mutation")
    if kinds != ["Put", "Patch", "Delete"]:
        raise ValueError(f"unsupported Mutation variants: {kinds}")
    constructors = {"put": "body", "patch": "patch", "delete": None}
    for kind, arg in constructors.items():
        args = f"{arg}: {arg}.into()," if arg else ""
        exactly(block(impl, f"pub fn {kind}("),
                f"Self::{kind.title()} {{ collection: collection.into(), id: id.into(), {args} expected, }}")
    for field, value in [("target", "collection, id"), ("expected", "expected")]:
        cases = " | ".join(f"Self::{k} {{ {value}, .. }}" for k in kinds)
        result = "(collection, id)" if field == "target" else "expected"
        exactly(block(impl, f"pub fn {field}("), f"match self {{ {cases} => {result}, }}")
    batch = block(types, "impl MutationBatch")
    exactly(block(batch, "pub fn push("), "self.operations.push(mutation); self")
    declarations = []
    names = re.findall(r'pub fn (\w+) \(', " ".join(batch))
    for name in names:
        if name in {"new", "with_key", "push", "read_set", "digest"}:
            continue
        body = block(batch, "pub fn " + name + "(")
        p = Fragment(body)
        kind = p.take("self.push(Mutation::CAP_kind(collection, id,")["kind"]
        arg = constructors[kind]
        if arg:
            p.take(arg + ",")
        expected = p.take("Precondition::CAP_expected")["expected"]
        params = "(value : Body)" if arg else ""
        op = f".{kind} value" if arg else f".{kind}"
        if expected == "Version":
            p.take("(version)")
            params += " (version : UInt64)"
            expected_expr = ".version version"
        else:
            expected_expr = "." + ident(expected)
        if p.tokens[p.pos:p.pos+1] == [","]:
            p.take(",")
        p.take("))")
        p.end()
        signature = " ".join(part for part in (name, params.strip()) if part)
        declarations.append(f"def {signature} : Write Body × Expected := ({op}, {expected_expr})")
    return "\n".join(declarations)


def project(types, engine):
    constructors = builders(types, mutation_kinds(types))
    exactly(block(types, "pub enum Precondition"), "#[default] Any, Absent, Version(u64),")
    exactly(block(types, "pub enum CollectionWriteMode"), "Mutable, AppendOnly,")
    p = Fragment(block(engine, "fn apply_mutations("))
    p.take("""
        validate_merge_patch_expansion(state, operations, patch_expansion_limit, resolver)?;
        let mut targets = BTreeSet::new(); let mut versions = BTreeMap::new();
        let mut validators = BTreeMap::new();
        for &mutation in operations {
          let (name, id) = mutation.target(); validate_name(id)?;
          if !targets.insert((name, id)) {
            return Err(Error::new(ErrorCode::InvalidArgument, MESSAGE).into());
          }
          let collection = state.collections.get_mut(name)
              .ok_or_else(|| Error::new(ErrorCode::NotFound, MESSAGE))?;
    """)
    archived = p.take("""
          if collection.archived_documents.contains_key(id) {
            return Err(Error::new(ErrorCode::CAP_error, MESSAGE,).into());
          } let old = collection.documents.get(id);
    """)
    mode = p.take("""
          if collection.definition.write_mode == CollectionWriteMode::CAP_mode &&
            !matches!(mutation, Mutation::CAP_kind { expected: Precondition::CAP_expected, .. }) {
              return Err(Error::new(ErrorCode::CAP_error, MESSAGE,).into()); }
    """)
    pre = p.take("""
          match mutation.expected() {
            Precondition::Any => {}
            Precondition::Absent if old.is_none() => {}
            Precondition::Version(v) if old.is_some_and(|d| d.version() == *v) => {}
            _ => { return Err(Error::new(ErrorCode::CAP_error, MESSAGE).into()); }
          }
          let old_bytes = old.map(|d| d.body_bytes()).transpose()
              .map_err(|e| ReadFailure::Source(DocumentSourceFailure(e)))?.unwrap_or(0);
    """)
    replace = p.take("""
          let replacement = match mutation {
            Mutation::Put { body, .. } => Some(std::borrow::Cow::Borrowed(body)),
            Mutation::Patch { patch, .. } => {
              let Some(old) = old else {
                return Err(Error::new(ErrorCode::CAP_error, MESSAGE,).into());
              };
              let old = loan_document_at(name, id, old, resolver)
                  .map_err(|e| ReadFailure::Source(DocumentSourceFailure(e)))?;
              let mut body = old.body.clone();
              kasumi_types::apply_merge_patch(&mut body, patch)?;
              Some(std::borrow::Cow::Owned(body))
            }
            Mutation::Delete { .. } => None,
          };
    """)
    set_effect = p.take("""
          match replacement {
            Some(body) => {
              let bytes = encoded_len(&*body)?;
              if bytes > state.limits.max_document_bytes {
                return Err(Error::new(ErrorCode::ResourceExhausted, MESSAGE,).into());
              }
              if !validators.contains_key(name) {
                validators.insert(name, indexes.schema_validator(&collection.definition)?);
              }
              validators[name].validate_document(&collection.definition, &body)?;
              if old.is_none() { state.document_count += 1; }
              state.logical_bytes = state.logical_bytes.checked_sub(old_bytes)
                .and_then(|n| n.checked_add(bytes as u64))
                .ok_or_else(|| Error::new(ErrorCode::QuotaExceeded, MESSAGE))?;
              collection.documents.insert(id.to_owned(), Arc::new(DocumentSlot::Pending(
                Arc::new(Document { id: id.to_owned(), version: CAP_version,
                  body: body.into_owned(), }))),);
              collection.data_epoch = CAP_epoch;
              if include_versions { versions.insert(document_path(name, id), CAP_receipt); }
            }
    """)
    erase_effect = p.take("""
            None => {
              if collection.documents.remove(id).is_some() {
                state.document_count -= 1; state.logical_bytes -= old_bytes;
                collection.data_epoch = CAP_epoch;
              }
              if include_versions { versions.insert(document_path(name, id), CAP_receipt); }
            }
          }
        }
        if state.document_count > state.limits.max_documents
            || state.logical_bytes > state.limits.max_logical_bytes {
            return Err(Error::new(ErrorCode::QuotaExceeded, MESSAGE).into());
        }
        Ok(WriteReceipt { revision, versions })
    """)
    p.end()
    for value in [*set_effect.values(), *erase_effect.values()]:
        if value != "revision":
            raise ValueError(f"unsupported revision expression {value}")
    return f"""-- Generated by scripts/mutation.py. Rebuild with --write.
import Kasumi.MutationTypes

namespace Kasumi.Mutation.Source

{constructors}

def forbiddenMode (mode : Mode) (op : Write Body) (expected : Expected) : Bool :=
  mode == .{ident(mode['mode'])} && !(match op, expected with
    | .{ident(mode['kind'])} _, .{ident(mode['expected'])} => true
    | _, _ => false)

def precondition (expected : Expected) (old : Option (Document Body)) : Bool :=
  match expected with
  | .any => true
  | .absent => old.isNone
  | .version v => old.any (fun d => d.version == v)

def replacement (merge : Body → Body → Body) (op : Write Body) (old : Option (Document Body)) :
    Except Rejection (Option Body) :=
  match op with
  | .put body => .ok (some body)
  | .patch delta => match old with
    | some doc => .ok (some (merge doc.body delta))
    | none => .error .{ident(replace['error'])}
  | .delete => .ok none

def install (body : Option Body) (old : Option (Document Body))
    (epoch revision : UInt64) (includeVersions : Bool) : Effect Body :=
  let receipt := if includeVersions then some revision else none
  match body with
  | some value => ⟨some ⟨revision, value⟩, revision, receipt⟩
  | none => ⟨none, if old.isSome then revision else epoch, receipt⟩

/-- Projection of one iteration after target lookup, on paths where external
    validation, source access, merge and capacity checks succeed. -/
def execute (merge : Body → Body → Body) (archived : Bool) (mode : Mode)
    (op : Write Body) (expected : Expected) (old : Option (Document Body))
    (epoch revision : UInt64) (includeVersions : Bool) : Except Rejection (Effect Body) :=
  if archived then .error .{ident(archived['error'])}
  else if forbiddenMode mode op expected then .error .{ident(mode['error'])}
  else if !precondition expected old then .error .{ident(pre['error'])}
  else (replacement merge op old).map (fun body => install body old epoch revision includeVersions)

end Kasumi.Mutation.Source
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument("--write", action="store_true", help="regenerate the checked-in Lean module")
    flags.add_argument("--check", action="store_true", help="check the current module (default)")
    args = parser.parse_args()
    types = lex((ROOT / "crates/kasumi-types/src/lib.rs").read_text())
    engine = lex((ROOT / "crates/kasumi-engine/src/state.rs").read_text())
    result = project(types, engine)
    if args.write:
        OUTPUT.write_text(result)
    elif not OUTPUT.exists() or OUTPUT.read_text() != result:
        sys.exit("Kasumi/MutationSource.lean is stale. Regenerate with scripts/mutation.py --write.")
    print("Ordered Rust Put, Patch, Delete and SDK mutation builders match their Lean projection.")


if __name__ == "__main__":
    main()
