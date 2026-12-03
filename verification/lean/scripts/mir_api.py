"""Translate rustc MIR of the real QueryRequest limit decision, rejecting unknown instructions."""
import argparse
import difflib
import json
from pathlib import Path
import re
import subprocess
import tempfile

from rust_source import PROJECT, ROOT, body, read, reviewed_body, tokens

METHODS = {'result_limit': 'resultLimit', 'page_size': 'pageSize', 'is_aggregate': 'isAggregate'}
QUERY = 'crates/kasumi-types/src/query.rs'
HEADER = '-- Generated from rustc MIR by scripts/mir_api.py.\nimport Kasumi.MirApiMachine\n\nnamespace Kasumi.MirApi\n'


def run(command):
    return subprocess.run(command, cwd=ROOT, text=True, check=True, stdout=subprocess.PIPE).stdout


def compiler():
    cfg = (ROOT / 'rust-toolchain.toml').read_text()
    pinned = re.search(r'^channel = "([\d.]+)"$', cfg, re.M).group(1)
    version = run(['rustc', '-vV'])
    if f'release: {pinned}\n' not in version:
        raise ValueError('the proof requires the workspace Rust toolchain')
    cfg = run(['rustc', '--print', 'cfg'])
    if 'target_pointer_width="64"' not in cfg.splitlines():
        raise ValueError('proof uses 64-bit usize')


def crate_mir():
    """Cargo owns the dependency lane; no alternate target and no global flags."""
    metadata = json.loads(run(['cargo','metadata','--locked','--offline','--no-deps','--format-version','1']))
    target = Path(metadata['target_directory'])
    directory = target / 'kasumi-proof-mir'
    directory.mkdir(parents=True, exist_ok=True)
    output = directory / 'query-types.mir'
    # Full library artifacts are required: rustc's MIR export may reference
    # generic optimized MIR omitted from cargo-check dependency metadata.
    run(['cargo','rustc','--locked','--offline','-p','kasumi-types','--lib',
         '--','--emit=mir=' + str(output)])
    if not output.is_file():
        # The proof MIR is an extra compiler output. Cargo may still mark its
        # primary output fresh if a user removed only the MIR artifact.
        with tempfile.TemporaryDirectory(dir=directory) as temporary:
            alternate = Path(temporary) / 'query-types.mir'
            run(['cargo','rustc','--locked','--offline','-p','kasumi-types','--lib',
                 '--','--emit=mir=' + str(alternate)])
            alternate.replace(output)
    return output


def tuple_fields():
    query = read(QUERY)
    # MIR projections use declaration-order field indices. Guard against a
    # private field, cfg or macro changing that correspondence.
    reviewed_body(query, 'pub struct QueryRequest',
                  '9dd489802a6ec3ee5bd9e18baf395cb4360660c78e1dfc9c0cf74f7f413e1e5f')
    source = body(query, 'pub struct QueryRequest')
    fields = [source[i+1] for i, t in enumerate(source) if t == 'pub' and source[i+2] == ':']
    if fields.count('limit') != 1 or fields.count('aggregate') != 1:
        raise ValueError('required QueryRequest fields missing')
    return fields


def check_query_callers():
    # These production callers invoke the interpreted method for their page
    # size guard. Their other admission and execution steps are outside the IR.
    query = read('crates/kasumi-query/src/lib.rs')
    engine = read('crates/kasumi-engine/src/service.rs')
    for source, decl, request, limit, digest in [
        (query, 'fn check_shape', 'request', 'limits.max_page_size',
         '877e2546552ca3782a5550c8006e2684f4ef8ffb38f30ab8674bbc5412cefe59'),
        (engine, 'async fn query_inner', 'request', 'state.limits.max_page_size',
         '7b8db762271b8b876071bea4dfb332c9b1d66b1f26d2ccd9304c7fd72d64613d'),
        (engine, 'async fn read_snapshot_inner', 'query', 'state.limits.max_page_size',
         '1589a61b1ea2bac62bd90340cf61252bf8bf750e5c55f3c68427c7ba2843e45c'),
    ]:
        reviewed_body(source, decl, digest)
        caller = body(source, decl)
        guard = tokens(f'if {request}.result_limit().is_some_and(|limit| '
                       f'limit == 0 || limit > {limit}) {{ return Err(')
        if sum(caller[i:i+len(guard)] == guard for i in range(len(caller))) != 1:
            raise ValueError(f'{decl} is missing the modeled rejection guard')


def operand(text):
    m = re.fullmatch(r'(move|copy) _(\d+)', text)
    if m is None:
        raise ValueError(f'unsupported operand {text}')
    return f'(.{"moved" if m[1] == "move" else "copied"} {m[2]})'


def translate(lines, fields, constant):
    blocks = []
    current = None
    assignments = []
    tail = None
    local_places = {1}  # self, declared in the function signature
    targets = set()
    for bare in lines:
        line = bare.strip()
        if not line:
            continue
        if current is None:
            if line == 'debug self => _1;':
                continue
            if m := re.fullmatch(r'let (?:mut )?_(\d+): (.+);', line):
                if int(m[1]) in local_places:
                    raise ValueError('duplicated local register')
                local_places.add(int(m[1]))
                continue
            if m := re.fullmatch(r'bb(\d+): \{', line):
                if int(m[1]) != len(blocks):
                    raise ValueError('non-contiguous basic blocks')
                current = int(m[1])
                assignments = []
                tail = None
                continue
            raise ValueError(f'unexpected MIR header or control construct: {line}')
        if line == '}':
            if tail is None:
                raise ValueError('unterminated basic block')
            blocks.append('⟨['+', '.join(assignments)+'], '+tail+'⟩')
            current = None
            continue
        if tail is not None:
            raise ValueError('MIR after terminator')
        if any(int(i) not in local_places for i in re.findall(r'\b_(\d+)\b', line)):
            raise ValueError(f'undeclared register: {line}')
        targets.update(int(i) for i in re.findall(r'\bbb(\d+)\b', line))
        if line == 'return;':
            tail = '.ret'
            continue
        if m := re.fullmatch(r'goto -> bb(\d+);', line):
            tail = f'.jump {m[1]}'
            continue
        if m := re.fullmatch(r'switchInt\(([^)]+)\) -> \[0: bb(\d+), otherwise: bb(\d+)\];', line):
            tail = f'.branch {operand(m[1])} {m[2]} {m[3]}'
            continue
        m = re.fullmatch(r'_(\d+) = (.+);', line)
        if not m or int(m[1]) not in local_places:
            raise ValueError(f'unrecognized assignment: {line}')
        dst, rhs = m.groups()
        call = re.fullmatch(r'(.+) -> \[return: bb(\d+), unwind continue\]', rhs)
        if call:
            rhs, dest = call.groups()
            if m := re.fullmatch(r'(?:query::)?QueryRequest::(page_size|is_aggregate)\((.+)\)', rhs):
                tail = f'.call {dst} .{METHODS[m[1]]} {operand(m[2])} {dest}'
                continue
            # These library operations have total normal-return specifications on
            # the validated field types. No cleanup or unwind edge is accepted.
            if m := re.fullmatch(r'(?:std::collections::)?BTreeMap::<(?:std::string::)?String, (?:query::)?Aggregation>::is_empty\((.+)\)', rhs):
                expr = '.isEmpty '+operand(m[1])
            elif m := re.fullmatch(r'(?:std::option::)?Option::<usize>::unwrap_or\(([^,]+), const (?:query::)?QueryRequest::DEFAULT_LIMIT\)', rhs):
                expr = f'.unwrapOr {operand(m[1])} {constant}'
            else:
                raise ValueError(f'unsupported MIR call: {rhs}')
            tail = '.jump '+dest
        elif m := re.fullmatch(r'(copy |&)?\(\(\*_(\d+)\)\.(\d+): (.+)\)', rhs):
            style, slot, pos, typ = m.groups()
            if int(pos) >= len(fields):
                raise ValueError('field projection out of range')
            field = fields[int(pos)]
            if field == 'limit' and style == 'copy ' and typ == 'std::option::Option<usize>':
                expr = '.loadLimit '+slot
            elif (field == 'aggregate' and style == '&' and
                  re.fullmatch(r'std::collections::BTreeMap<std::string::String, (?:query::)?Aggregation>', typ)):
                expr = '.borrowAggregate '+slot
            else:
                raise ValueError(f'unexpected field/type/borrow: {field} {typ}')
        elif m := re.fullmatch(r'Not\((.+)\)', rhs):
            expr = '.negate '+operand(m[1])
        elif m := re.fullmatch(r'(?:std::option::)?Option::<usize>::Some\((.+)\)', rhs):
            expr = '.someWord '+operand(m[1])
        else:
            raise ValueError(f'unsupported MIR expression: {rhs}')
        assignments.append(f'({dst}, {expr})')
    if current is not None or not blocks:
        raise ValueError('incomplete function')
    if 0 not in local_places or any(i >= len(blocks) for i in targets):
        raise ValueError('missing return register or invalid block destination')
    return blocks


def generate(path):
    # Read only the chosen source-located items; MIR from serde derives may be
    # hundreds of MB. Body statements themselves are matched exhaustively.
    location = r'(?:query::)?<impl at [^>]*' + re.escape(QUERY) + r':\d+:\d+: \d+:\d+>'
    method = re.compile(r'^fn '+location+r'::(result_limit|page_size|is_aggregate)\(_1: &(?:query::)?QueryRequest\) -> (.+) \{$')
    const = re.compile(r'^const '+location+r'::DEFAULT_LIMIT: usize = const (\d+)_usize;$')
    bodies = {}
    default_limit = None
    name = None
    with path.open() as stream:
        for raw in stream:
            line = raw.rstrip('\n')
            if name:
                if line == '}':
                    name = None
                else:
                    bodies[name].append(line)
            elif m := method.match(line):
                name, returns = m.groups()
                if name in bodies or returns.removeprefix('std::option::') != {'result_limit':'Option<usize>', 'page_size':'usize', 'is_aggregate':'bool'}[name]:
                    raise ValueError('unexpected function signature or duplicate')
                bodies[name] = []
            elif m := const.match(line):
                if default_limit is not None:
                    raise ValueError('duplicate page-size default')
                default_limit = int(m[1])
    if set(bodies) != set(METHODS) or name or default_limit is None:
        raise ValueError(f'incomplete query MIR: found {list(bodies)}, default {default_limit}')
    fields = tuple_fields()
    defs = []
    for rust, lean in METHODS.items():
        blocks = translate(bodies[rust], fields, default_limit)
        defs.append('  | .'+lean+' => [\n    '+',\n    '.join(blocks)+']')
    return HEADER+'\ndef compiled : Program\n'+'\n'.join(defs)+'\n\nend Kasumi.MirApi\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check',action='store_true')
    mode.add_argument('--write',action='store_true')
    parser.add_argument('--mir',type=Path,help='inspect a separately compiled complete kasumi-types MIR dump')
    opt = parser.parse_args()
    compiler()
    check_query_callers()
    result = generate(opt.mir if opt.mir else crate_mir())
    dest = PROJECT / 'Kasumi/MirApiSource.lean'
    if opt.write:
        dest.write_text(result)
    elif dest.read_text() != result:
        raise SystemExit(''.join(difflib.unified_diff(dest.read_text().splitlines(True), result.splitlines(True),
                                                     fromfile='checked IR', tofile='compiled Rust MIR')))


if __name__ == '__main__':
    main()
