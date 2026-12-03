"""Symbolically execute rustc MIR for replicated timestamp authorization and its typed error."""
import argparse
import json
import re
from mir_api import compiler, crate_mir
from receipt_mir import blocks, operand
from rust_source import PROJECT, body, read, tokens

AUTH = 'crates/kasumi-types/src/authorization.rs'
LIB = 'crates/kasumi-types/src/lib.rs'
LOCATION = r':\d+:\d+: \d+:\d+>'
HEADERS = {
    'admitted': re.compile(r'fn authorization::<impl at ' + re.escape(AUTH) + LOCATION
        + r'::check_admitted_at\(_1: &RequestAuthorization, _2: u64\) -> std::result::Result<\(\), Error> \{'),
    'expired': re.compile(r'fn expired\(\) -> Error \{'),
    'new': re.compile(r'fn <impl at ' + re.escape(LIB) + LOCATION
        + r'::new\(_1: ErrorCode, _2: impl Into<String>\) -> Error \{'),
}


def functions(path):
    found = {}
    messages = []
    current = None
    with path.open() as stream:
        for raw in stream:
            line = raw.rstrip('\n')
            if current:
                if line == '}':
                    current = None
                else:
                    found[current].append(line.strip())
            elif line.startswith('fn '):
                for name, pattern in HEADERS.items():
                    if pattern.fullmatch(line):
                        if name in found:
                            raise ValueError('duplicate MIR function: ' + name)
                        current = name
                        found[name] = []
                        break
            elif m := re.fullmatch(r'const EXPIRED: &str = const ("[^"]*");', line):
                messages.append(json.loads(m[1]))
    if current or set(found) != set(HEADERS) or len(messages) != 1:
        raise ValueError('replicated authorization MIR or its expiry literal is missing or ambiguous')
    return {name: blocks(lines) for name, lines in found.items()}, messages[0]


def execute(graph, variant, initial, result_sort):
    """Follow typed, immutable MIR input projections, direct calls and normal CFG edges."""
    seen = set()

    def walk(pc, registers, ancestors):
        if pc not in graph or pc in ancestors:
            raise ValueError(f'cyclic or missing bb{pc}')
        seen.add(pc)
        path = ancestors | {pc}

        def follow(destination):
            return walk(int(destination), registers.copy(), path)

        def reg(name, sort):
            if name not in registers or registers[name][0] != sort:
                raise ValueError(f'expected {sort} in {name}')
            return registers[name][1]

        for ix, line in enumerate(graph[pc]):
            last = ix == len(graph[pc]) - 1
            if last and line == 'return;':
                return reg('_0', result_sort)
            if last and (m := re.fullmatch(r'goto -> bb(\d+);', line)):
                return follow(m[1])
            if last and (m := re.fullmatch(r'switchInt\((copy _\d+|move _\d+)\) -> \[(.+)\];', line)):
                sort = registers[m[1].split()[1]][0]
                value = operand(m[1], registers, sort)
                entries = [re.fullmatch(r'(\d+|otherwise): bb(\d+)', label) for label in m[2].split(', ')]
                if not all(entries) or entries[-1][1] != 'otherwise':
                    raise ValueError('invalid switch cases')
                edges = {e[1]: e[2] for e in entries}
                if len(entries) != len(edges):
                    raise ValueError('duplicate switch case')
                if sort == 'tag':
                    return follow(edges.get(str(value), edges['otherwise']))
                if sort == 'bool' and set(edges) == {'0', 'otherwise'}:
                    return f'(if {value} then {follow(edges["otherwise"])} else {follow(edges["0"])})'
                raise ValueError('unsupported switch type')
            m = re.fullmatch(r'(_\d+) = (.+?)(?: -> \[return: bb(\d+), unwind continue\])?;', line)
            if not m or (m[3] is not None) != last:
                raise ValueError(f'unsupported instruction/terminator {line}')
            dst, rhs, dest = m.groups()
            if rhs == '&((*_1).0: authorization::AuthorizationMetadata)' and reg('_1', 'auth') == variant:
                value = ('metadata', variant)
            elif m := re.fullmatch(r'discriminant\(\(\*(_\d+)\)\)', rhs):
                value = ('tag', reg(m[1], 'metadata'))
            elif m := re.fullmatch(r'&\(\(\(\*(_\d+)\) as Credential\)\.0: u64\)', rhs):
                if reg(m[1], 'metadata') != 1:
                    raise ValueError('credential field downcast on service')
                value = ('ref64', 'expiry')
            elif m := re.fullmatch(r'&(_\d+)', rhs):
                value = ('refRef64', reg(m[1], 'ref64'))
            elif m := re.fullmatch(r'no_retag copy \(\*(_\d+)\)', rhs):
                value = ('ref64', reg(m[1], 'refRef64'))
            elif m := re.fullmatch(r'copy \(\*(_\d+)\)', rhs):
                value = ('u64', reg(m[1], 'ref64'))
            elif m := re.fullmatch(r'(Lt|Le)\(([^,]+), ([^)]+)\)', rhs):
                a, b = operand(m[2], registers, 'u64'), operand(m[3], registers, 'u64')
                op = '<' if m[1] == 'Lt' else '≤'
                value = ('bool', f'{a} {op} {b}')
            elif rhs == 'std::result::Result::<(), Error>::Ok(const ())':
                value = ('result', '.accepted')
            elif m := re.fullmatch(r'std::result::Result::<\(\), Error>::Err\((.+)\)', rhs):
                value = ('result', '(.rejected '+operand(m[1], registers, 'error')+')')
            elif rhs == 'expired()' and dest:
                value = ('error', 'compiledExpired')
            elif m := re.fullmatch(r'ErrorCode::(\w+)', rhs):
                value = ('code', json.dumps(m[1]))
            elif m := re.fullmatch(r'Error::new::<&str>\((.+), const authorization::EXPIRED\)', rhs):
                if not dest:
                    raise ValueError('missing constructor call edge')
                value = ('error', '(compiledNew '+operand(m[1], registers, 'code')+')')
            elif m := re.fullmatch(r'<impl Into<String> as Into<std::string::String>>::into\((.+)\)', rhs):
                if not dest:
                    raise ValueError('missing Into call edge')
                value = ('string', operand(m[1], registers, 'inputMessage'))
            elif m := re.fullmatch(r'Error::bounded_message\((.+)\)', rhs):
                if not dest:
                    raise ValueError('missing bounded_message call edge')
                value = ('boundedMessage', operand(m[1], registers, 'string'))
            elif rhs == 'std::option::Option::<Arc<PhysicalCause>>::None':
                value = ('cause', None)
            elif m := re.fullmatch(r'Error \{ code: (.+), message: (.+), denial_audit_attempted: const false, physical_cause: (.+) \}', rhs):
                code = operand(m[1], registers, 'code')
                operand(m[2], registers, 'boundedMessage')
                operand(m[3], registers, 'cause')
                value = ('error', code)
            else:
                raise ValueError(f'unsupported rvalue {rhs}')
            registers[dst] = value
            if dest:
                return follow(dest)
        raise ValueError(f'unterminated block bb{pc}')

    result = walk(0, initial.copy(), set())
    return result, seen


def generate(graphs, message):
    result = ['-- Generated by scripts/admission_mir.py from full-crate, pinned rustc MIR.',
              'import Kasumi.AdmissionSource', '', 'namespace Kasumi.AdmissionMir', '',
              'inductive Outcome where | accepted | rejected (code : String) deriving DecidableEq, Repr', '']
    seen = {name: set() for name in graphs}

    def run(fn, variant=None, registers=None, sort='error'):
        start = registers if registers is not None else {'_1': ('auth', variant), '_2': ('u64','timestamp')}
        value, visited = execute(graphs[fn], variant, start, sort)
        seen[fn].update(visited)
        return value

    constructed = run('new', registers={'_1': ('code', 'code'), '_2': ('inputMessage', message)})
    result.append('def compiledNew (code : String) : String := '+constructed)
    result.append('def compiledExpired : String := '+run('expired', registers={}))
    result.extend(['', 'def compiledAt (timestamp : UInt64) : Admission.Identity → Outcome',
                   '  | .service => '+run('admitted',0,sort='result'),
                   '  | .credential expiry _ => '+run('admitted',1,sort='result')])
    for name, graph in graphs.items():
        for pc in set(graph) - seen[name]:
            if graph[pc] != ['unreachable;']:
                raise ValueError(f'uninterpreted block {name}::bb{pc}')
    return '\n'.join(result)+'\n\nend Kasumi.AdmissionMir\n'


def source_fields():
    # Fields/discriminants used by the symbolic representation of MIR inputs.
    src = read(AUTH)
    if body(src,'enum AuthorizationMetadata') != tokens('ServiceIdentity {}, Credential { expires_at_ms: u64, resource: CredentialResource, },'):
        raise ValueError('authorization enum layout changed')
    if body(src,'pub struct RequestAuthorization') != tokens('metadata: AuthorizationMetadata, live: Option<Arc<LiveAuthorization>>,'):
        raise ValueError('RequestAuthorization field layout changed')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--check', action='store_true')
    group.add_argument('--write', action='store_true')
    args = parser.parse_args()
    source_fields()
    compiler()
    source = generate(*functions(crate_mir()))
    path = PROJECT / 'Kasumi/AdmissionMirSource.lean'
    if args.write:
        path.write_text(source)
    elif path.read_text() != source:
        raise SystemExit('compiled replicated authorization differs from AdmissionMirSource.lean')


if __name__ == '__main__':
    main()
