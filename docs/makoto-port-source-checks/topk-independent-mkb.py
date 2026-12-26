"""Workspace of the checker's benchmark: nine sides of kasumi-query in one process."""
import sys; sys.path.insert(0, '/private/tmp/claude-501/s/929253801893/scratchpad/m56check')
from mkbench import *
def fair(level):
    def apply(dst):
        (dst / 'src/fair.rs').write_text((W / 'fair.rs').read_text() + f'\npub(crate) const LEVEL: u8 = {level};\n')
        edit(dst / 'src/lib.rs', ('pub mod probe;\n', 'pub mod probe;\nmod fair;\n'),
             ('    let mut chosen: Vec<usize> = Vec::with_capacity(count);\n    for position in 0..count {\n', '''    if let Some(chosen) = fair::rank(&entries, aggregates, order, cancellation)? {
        drop(averages);
        memory.release(scratch)?;
        return Ok((entries, chosen, admitted));
    }
    let mut chosen: Vec<usize> = Vec::with_capacity(count);
    for position in 0..count {
'''))
        p = dst / 'src/group_counts.rs'
        s = p.read_text() + '\n' + (W / 'fair_select.rs').read_text()
        a = "        if self.whole\n            && let Some(rank) = CountRank::from_order(order, values, values, limits)\n        {\n"
        assert s.count(a) == 1
        s = s.replace(a, '''        if self.whole
            && matches!(self.filtered, Filtered::Ordered)
            && values <= candidates.len()
            && candidates.len() < 1 << 28
            && self.field.max_posting_len < 1 << 28
            && let Some(rank) = CountRank::from_order(order, values, values, limits)
        {
            let prefix = rank.whole_prefix(self.field, candidates.len(), cancellation)?;
            let counted = prefix.is_some() || rank.descending;
            let total = prefix.unwrap_or(values);
            let entries = self.field.entries.iter();
            if rank.reverse_ties {
                fill.fair(entries.rev(), total, rank, counted, iterator_bytes)?;
            } else {
                fill.fair(entries, total, rank, counted, iterator_bytes)?;
            }
            return Ok(groups);
        }
''' + a)
        p.write_text(s)
    return apply
def hooked(dst):
    """The feature-on crate with what `cfg(test)` adds to it, and its run-time switch."""
    second_c(dst)
    for f in ['makoto/topk/topk.c', 'src/topk.rs']:
        p = dst / f; p.write_text(p.read_text().replace('_4top2_', '_4top3_'))
    edit(dst / 'build.rs', ('"topk2"', '"topk3"'))
    p = dst / 'src/cancellation.rs'; s = p.read_text()
    head, tail = s.split('#[cfg(test)]\nmod tests', 1)
    head = head.replace('    #[cfg(test)]\n', '').replace('        #[cfg(test)]\n', '').replace('#[cfg(all(test, feature = "makoto-topk"))]\n', '')
    p.write_text(head + '#[cfg(test)]\nmod tests' + tail)
    p = dst / 'src/probe.rs'
    p.write_text(p.read_text() + '\nthread_local! { pub static RUST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }\n')
    for f in ['src/topk.rs', 'src/group_counts/topk.rs']:
        p = dst / f; s = p.read_text()
        s = re.sub(r'( +)#\[cfg\(test\)\]\n(?= +if crate::)', '', s)
        s = s.replace('crate::paired_bench::TopK.use_rust()', 'crate::probe::RUST.get()')
        p.write_text(s)
root = W / 'b'
for n in ['Cargo.lock', 'rust-toolchain.toml']: shutil.copy(W / 'frozen' / n, root / n)
variant(root, 'q-off', False); variant(root, 'q-off2', False)
variant(root, 'q-on', True); variant(root, 'q-on2', True, second_c)
for l in (1, 2, 3): variant(root, f'q-l{l}', False, fair(l))
variant(root, 'q-tst', True, hooked)
top = (W / 'd/Cargo.toml').read_text().replace('"crates/ev-off", "crates/ev-on", "crates/driver"',
  '"crates/q-off", "crates/q-off2", "crates/q-on", "crates/q-on2", "crates/q-l1", "crates/q-l2", "crates/q-l3", "crates/q-tst", "crates/bench"')
(root / 'Cargo.toml').write_text(top)
