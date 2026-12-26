"""Usage: python3 -B run.py MAKOTOC [MAKOTOC ...]

Emits the proved release library head_step with each compiler and runs it as C and as inline
Rust on agree([1, 2, 3], [1, 2, 4], 3). The proved example says 2, and the contract forbids 3.
Works in a temporary directory. Exit status 1 if a result is wrong.
"""
import json, os, re, shutil, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
run = lambda a, **k: subprocess.run(a, capture_output=True, text=True, **k)
failed = False
for compiler in sys.argv[1:] or sys.exit(__doc__):
    print(compiler)
    with tempfile.TemporaryDirectory() as work:
        shutil.copytree(f'{HERE}/head_step', f'{work}/head_step')
        x = run([compiler, 'emit-c', '--release', '--library-json', '--inline-rust', f'{work}/head_step'], env={**os.environ, 'KAMOTSU_EVIDENCE_CACHE': 'off'})
        if x.returncode: sys.exit(x.stderr)
        unit = json.loads(x.stdout); symbol = re.search(r'(makoto_\w*kernel_agree)\(', unit['source']).group(1); got = {}
        open(f'{work}/m.c', 'w').write(unit['source'] + f'\n#include <stdio.h>\nint main(void) {{ uint8_t a[] = {{1, 2, 3}}, b[] = {{1, 2, 4}}; mk_slice_uint8_t s = {{a, 3}}, t = {{b, 3}}; printf("%d", (int){symbol}(&s, &t, 3)); }}\n')
        for flags in ('-O2', '-O0 -fsanitize=address,undefined'):
            x = run(['cc', '-std=c11', '-fwrapv', '-fno-strict-aliasing', *flags.split(), f'{work}/m.c', '-o', f'{work}/m'])
            if x.returncode: sys.exit(x.stderr)
            got['C ' + flags.split()[0]] = run([f'{work}/m']).stdout
        if symbol in unit['rust_inline']:
            open(f'{work}/m.rs', 'w').write(unit['rust_inline'][symbol] + f'\nfn main() {{ print!("{{}}", {symbol}(&[1, 2, 3], &[1, 2, 4], 3)); }}\n')
            x = run(['rustc', '--edition', '2021', '-O', f'{work}/m.rs', '-o', f'{work}/r'], cwd=work); got['inline Rust'] = run([f'{work}/r']).stdout if not x.returncode else x.stderr.splitlines()[0]
        else: got['inline Rust'] = 'not offered'
        failed |= any(v not in ('2', 'not offered') for v in got.values()); print('  ' + ', '.join(f'{k}: {v}' for k, v in got.items()) + ' (proved: 2)')
sys.exit(failed)
