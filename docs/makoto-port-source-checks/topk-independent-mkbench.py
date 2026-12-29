"""Build the private workspace of the checker's harness: copies of kasumi-query
under other names, with probe.rs added and nothing else changed unless named."""
import re, shutil, sys
from pathlib import Path
W = Path('/private/tmp/claude-501/s/929253801893/scratchpad/m56check')
SRC = W / 'frozen/crates/kasumi-query'
def edit(path, *pairs):
    s = path.read_text()
    for a, b in pairs:
        assert s.count(a) == 1, (str(path), s.count(a), a)
        s = s.replace(a, b)
    path.write_text(s)
def variant(root, name, topk, extra=None):
    dst = root / 'crates' / name
    if dst.exists(): shutil.rmtree(dst)
    shutil.copytree(SRC, dst, ignore=shutil.ignore_patterns('tests', 'examples', '__pycache__'))
    s = (dst / 'Cargo.toml').read_text().replace('name = "kasumi-query"', f'name = "{name}"')
    if topk: s = s.replace('[features]\n', '[features]\ndefault = ["makoto-topk"]\n')
    s = s[:s.index('[dev-dependencies]')]
    (dst / 'Cargo.toml').write_text(s)
    shutil.copy(W / 'probe.rs', dst / 'src/probe.rs')
    edit(dst / 'src/lib.rs', ('mod validation;\n', 'mod validation;\npub mod probe;\n'))
    p = dst / 'src/group_counts.rs'
    s = p.read_text()
    marker = "impl PostingCounts<'_> {\n    fn membership_bytes"
    assert s.count(marker) == 1
    s = s.replace(marker, """#[allow(clippy::too_many_arguments)]
pub(crate) fn probe_collect<W: QueryWorkspace>(
    field: &FieldIndex, admission: &mut GroupAdmission, order: &GroupOrder, aggregates: &[&Aggregation],
    ids: &IdSet, limits: &Limits, cancellation: &QueryCancellation, memory: &mut QueryMemory<W>,
) -> Result<Groups> {
    let plan = PostingCounts { field, whole: true, filtered: Filtered::Ordered, #[cfg(test)] forced: None };
    plan.collect_groups(admission, order, aggregates, ids, limits, cancellation, memory)
}

""" + marker)
    p.write_text(s)
    if extra: extra(dst)
    return dst
def second_c(dst):
    """Its own copy of the C, so that both can be linked."""
    for f in ['makoto/topk/topk.c', 'src/topk.rs']:
        p = dst / f; p.write_text(p.read_text().replace('makoto_6kasumi_4topk_', 'makoto_6kasumi_4top2_'))
    edit(dst / 'build.rs', ('("topk", "makoto/topk/topk.c")', '("topk2", "makoto/topk/topk.c")'))
