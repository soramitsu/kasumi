"""Applies one edit at a time in memory and runs every check of joint_table.py that reads the file."""
import sys, time
sys.dont_write_bytecode = True
ROOT = '/private/tmp/claude-501/s/929253801893/scratchpad/m61check/src'
sys.path.insert(0, ROOT + '/verification/lean/scripts')
from unittest.mock import patch
import joint_table as j
Q='crates/kasumi-query/'
E = {
 'C1 lib.rs drops disk_ids.is_none()': (Q+'src/lib.rs','(text_ids.is_none() && disk_ids.is_none() && indexes.logical_ids.is_none())','(text_ids.is_none() && indexes.logical_ids.is_none())'),
 'C2 structured.rs in/nin limit > to >=': (Q+'src/structured.rs','if values.len() > MAX_FILTER_IN_VALUES {','if values.len() >= MAX_FILTER_IN_VALUES {'),
 'C3 paired_bench.rs measures control as the port': (Q+'src/paired_bench.rs','paired(30, [&makoto, &rust])','paired(30, [&control, &rust])'),
 'H1 scalar.rs index keys lose the field kind': (Q+'src/scalar.rs','        .map(|part| scalar(part?, Some(kind)))\n        .collect()','        .map(|part| scalar(part?, None))\n        .collect()'),
 'H2 structured.rs archived null reads as absent': (Q+'src/structured.rs','Record::Archived(document) => document.indexed_fields.get(path),','Record::Archived(document) => document.indexed_fields.get(path).filter(|value| !value.is_null()),'),
 'H3 classify.rs class limit 8 to 7': (Q+'src/group_counts/classify.rs','pub(super) const MAX_VALUES: usize = 8;','pub(super) const MAX_VALUES: usize = 7;'),
 'H4 kasumi-types operand limit 256 to 255': ('crates/kasumi-types/src/query.rs','pub const MAX_FILTER_IN_VALUES: usize = 256;','pub const MAX_FILTER_IN_VALUES: usize = 255;'),
 'H5 joint_calls.rs no longer compares the calls of changes': (Q+'tests/joint_calls.rs','    assert_eq!(calls(), expected);\n','    let _ = (calls(), expected);\n'),
 'H6 joint_calls.rs tries no cancellation': (Q+'tests/joint_calls.rs','for stop in 1..=classes {','for stop in 1..1.min(classes) {'),
 'H7 paired_bench.rs ratio times 1.1': (Q+'src/paired_bench.rs','let ratio = |(m, r): &Pair| r.cpu / m.cpu;','let ratio = |(m, r): &Pair| 1.1 * r.cpu / m.cpu;'),
 'H8 contract of settle: total only bounded': (Q+'makoto/joint/src/joint.spec.mkt','    ensures result == sums[8]\n','    ensures result <= 18446744073709551615\n'),
 'H9 contract of add: other totals only above the class': (Q+'makoto/joint/src/joint.spec.mkt','plus(old(totals)[class as int] as int, 1)\n    ensures result != 0 ==> (forall |k in 0..8| k != class','plus(old(totals)[class as int] as int, 1)\n    ensures result != 0 ==> (forall |k in 0..8| k > class'),
 'H10 workspace dependency turns the feature on': ('Cargo.toml','kasumi-query = { path = "crates/kasumi-query" }','kasumi-query = { path = "crates/kasumi-query", features = ["makoto-joint"] }'),
}
texts, readers, original, names = {}, {}, j.text, j.listed()
def note(step):
    def get(rel):
        readers.setdefault(rel,set()).add(step)
        return texts.setdefault(rel, original(rel))
    return get
def run(step, get):
    cache = {}
    def read(rel):
        return list(cache.setdefault(rel, None) or cache.__setitem__(rel, j.tokens(get(rel))) or cache[rel])
    with patch.dict(vars(j), text=get, read=read, listed=lambda: names):
        step()
t=time.time()
for s in j.CHECKS: run(s, note(s))
print('unchanged: accepted %.0fs'%(time.time()-t), flush=True)
only = sys.argv[1:]
for name,(path,a,b) in E.items():
    if only and name.split()[0] not in only: continue
    src = original(path)
    assert src.count(a)==1, (name, src.count(a))
    new = src.replace(a,b); why=None
    for s in j.CHECKS:
        if s in readers.get(path,()):
            try: run(s, lambda rel: new if rel==path else texts.get(rel) or original(rel))
            except (ValueError,IndexError,KeyError,SyntaxError) as e: why=str(e); break
    print(('REJECTED ' if why else 'ACCEPTED '), name, '|', (why or 'file read by %d checks'%len(readers.get(path,())))[:140], flush=True)
