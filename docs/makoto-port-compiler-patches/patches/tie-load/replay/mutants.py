#!/usr/bin/env python3
"""mutants.py: three broken versions of the fourth form, in the private copy W/mutant. The crate's tests must reject each."""
import os, pathlib, re, subprocess
W = pathlib.Path('/private/tmp/claude-501/s/755064709818/scratchpad/replay')
f = W / 'mutant/crates/kasumi-query/src/group_counts/classify/words.rs'
good = (W / 'patched/crates/kasumi-query/src/group_counts/classify/words.rs').read_text()
line = 'let tails = Some(|| (tail, end()));'
assert good.count(line) == 1
env = {**os.environ, 'CARGO_BUILD_JOBS': '8', 'CARGO_TARGET_DIR': str(W / 'target-ship')}
features = 'makoto-tuples,makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts'
def tests(name, text):
    f.write_text(text)
    p = subprocess.run(['cargo', 'test', '--release', '--offline', '-p', 'kasumi-query', '--features', features, '--lib', 'group_counts'],
                       cwd=W / 'mutant', env=env, capture_output=True, text=True)
    failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED', p.stdout, re.M)))
    total = re.search(r'^test result: .*', p.stdout, re.M)
    print(name, '| exit', p.returncode, '|', total[0] if total else 'DID NOT BUILD ' + p.stderr[-600:], '|', ', '.join(failed), flush=True)
tests('unchanged', good)
tests('a tie is always equal', good.replace(line, 'let tails = Some(|| { let e = end(); (e, e) });'))
tests('the last words are swapped', good.replace(line, 'let tails = Some(|| (end(), tail));'))
tests('the first word is read as the last', good.replace(line, 'let tails = Some(|| { let _ = end(); (tail, right) });'))
f.write_text(good)
