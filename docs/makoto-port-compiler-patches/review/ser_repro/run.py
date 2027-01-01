"""Usage: python3 -B run.py MAKOTOC [MAKOTOC ...]

Emits four proved release libraries with each compiler, runs them and compares each result
with the proved one. Works in a temporary directory. Exit status 1 if anything differs.

Expected with the compiler of bcaa7ddc:
  bigint_sub      wrong: 3 instead of 0
  bigint_sum      wrong: 21 instead of 2
  big_leak        100000 blocks kept
  rust_ref_limit  rustc rejects the inline Rust (E0614)
"""
import json, os, re, shutil, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
SLICE = 'uint8_t x[24] = {1, 2, 3}; mk_slice_uint8_t s = {x, 24};'
CASES = {
    'bigint_sub': (SLICE + ' s.len = 3; printf("%d", (int)AGREE(&s, &s, 3, 5));', '0'),
    'bigint_sum': (SLICE + ' printf("%d", (int)AGREE(&s, &s, 2, UINT64_MAX, 20));', '2'),
    'big_leak': ('''static uint32_t a[64], b[64]; b[40] = 1;
        mk_slice_uint32_t s = {a, 64}, t = {b, 64}; mk_big x = {0};
        for (int i = 0; i < 100000; i++) if (AGREE(&s, &t, x)) return 2;
        printf("%ld blocks kept", live);''', '0 blocks kept'),
}
COUNT = '''#include <stdio.h>
#include <stdlib.h>
static long live;
static inline __attribute__((unused)) void *counted_calloc(size_t n, size_t size) { void *p = calloc(n, size); live += p != 0; return p; }
static inline __attribute__((unused)) void counted_free(void *p) { live -= p != 0; free(p); }
#define calloc counted_calloc
#define free counted_free
'''
def run(args, **more):
    return subprocess.run(args, capture_output=True, text=True, **more)
def emit(compiler, name, work):
    shutil.copytree(f'{HERE}/{name}', f'{work}/{name}')
    env = {**os.environ, 'KAMOTSU_EVIDENCE_CACHE': 'off'}
    x = run([compiler, 'emit-c', '--release', '--library-json', '--inline-rust', f'{work}/{name}'], env=env)
    if x.returncode: sys.exit(x.stderr)
    return json.loads(x.stdout)
failed = False
for compiler in sys.argv[1:] or sys.exit(__doc__):
    print(compiler)
    with tempfile.TemporaryDirectory() as work:
        for name, (main, proved) in CASES.items():
            unit = emit(compiler, name, work)
            symbol = re.search(r'(makoto_\w*kernel_(?:agree|same))\(', unit['source']).group(1)
            open(f'{work}/{name}.c', 'w').write(f'{COUNT}{unit["source"]}\nint main(void) {{ {main.replace("AGREE", symbol)} }}\n')
            x = run(['cc', '-std=c11', '-O2', '-fwrapv', '-fno-strict-aliasing', f'{work}/{name}.c', '-o', f'{work}/{name}.exe'])
            if x.returncode: sys.exit(x.stderr)
            got = run([f'{work}/{name}.exe']).stdout
            failed |= got != proved
            print(f'  {name:15} {got} (proved: {proved})')
        (symbol, text), = emit(compiler, 'rust_ref_limit', work)['rust_inline'].items()
        open(f'{work}/r.rs', 'w').write(f'{text}\nfn main() {{ let mut n = 2usize; print!("{{}} {{n}}", {symbol}(&[1, 2], &[1, 3], &mut n)); }}\n')
        x = run(['rustc', '--edition', '2021', '-O', f'{work}/r.rs', '-o', f'{work}/r.exe'], cwd=work)
        got = run([f'{work}/r.exe']).stdout if not x.returncode else x.stderr.splitlines()[0]
        failed |= got != '1 2'
        print(f'  {"rust_ref_limit":15} {got} (proved: 1 2)')
sys.exit(failed)
