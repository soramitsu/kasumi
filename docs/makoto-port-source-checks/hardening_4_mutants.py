#!/usr/bin/env python3
"""Edits of the code that measures, of the benchmark files that choose the two sides,
and of the functions that decide what reaches the joint count table.

python3 -I -B docs/makoto-port-source-checks/hardening_4_mutants.py TREE [GROUP...]

TREE is only read. Every edit runs `check()` of the scripts named with its group, with
the changed text in place of the file, until one refuses it. `+` before a name marks an
edit whose new digests are recorded in the checks as well: a rule must refuse it
without them. `-` marks an edit that every named check must accept."""
import sys
from importlib import import_module
from pathlib import Path
from unittest.mock import patch

TREE = Path(sys.argv[1]).resolve()
SCRIPTS = TREE / "verification/lean/scripts"
sys.path.insert(0, str(SCRIPTS))
only = sys.argv[2:]
sys.argv = ["x", "--check"]
import makoto_package as shared  # noqa: E402

NAMES = "joint_table group_topk predicate_program learned_field page_decode directory_page frozen_block".split()
checks = {name: import_module(name) for name in NAMES}

Q = "crates/kasumi-query/src/"
H, L, S, G = Q + "paired_bench.rs", Q + "lib.rs", Q + "structured.rs", Q + "group_counts.rs"
KV, ST, FR = (f"crates/kasumi-{name}/src/paired_bench.rs" for name in ("kv", "store", "frozen-run"))
LIVE, COLD = (f"crates/kasumi-frozen-run/examples/{name}.rs" for name in ("live-bench", "cold-lookup"))
JOINT, TOPK = Q + "joint_counts/makoto/bench.rs", Q + "group_counts/topk/bench.rs"
RANK, LEARNED = Q + "rank/query_bench.rs", Q + "learned/bench.rs"
PAIR, CONTROL = "paired(30, [&makoto, &rust])", "paired(15, [&control, &rust])"


def measuring():
    """The harness of kasumi-query."""
    same = lambda name, *edits: [("+" + name, list(edits)), (name, list(edits))]
    yield from same("Rust against Rust", (H, PAIR, "paired(30, [&rust, &rust])"))
    yield from same("the control as the port", (H, PAIR, "paired(30, [&control, &rust])"))
    yield from same("the port against itself", (H, PAIR, "paired(30, [&makoto, &makoto])"))
    yield from same("the sides exchanged", (H, PAIR, "paired(30, [&rust, &makoto])"))
    yield from same("29 pairs", (H, PAIR, "paired(29, [&makoto, &rust])"))
    yield from same("the control against the port", (H, CONTROL, "paired(15, [&control, &makoto])"))
    yield from same("the control before the pairs", (H, f"    let pairs = {PAIR};\n    let controls = {CONTROL};\n", f"    let controls = {CONTROL};\n    let pairs = {PAIR};\n"))
    yield from same("the port always first", (H, "for half in [i % 2, 1 - i % 2] {", "for half in [0, 1] {"))
    yield from same("the halves stored exchanged", (H, "timings[half] = Some(halves[half]());", "timings[half] = Some(halves[1 - half]());"))
    yield from same("no warm-up", (H, "(0..4 + count).map(pair).skip(4)", "(0..count).map(pair)"))
    yield from same("warm-up pairs counted", (H, ".skip(4)", ".skip(0)"))
    yield from same("measured pairs dropped", (H, ".skip(4)", ".skip(8)"))
    yield from same("ratio times 1.1", (H, "r.cpu / m.cpu;", "1.1 * r.cpu / m.cpu;"))
    yield from same("ratio of elapsed time", (H, "let ratio = |(m, r): &Pair| r.cpu / m.cpu;", "let ratio = |(m, r): &Pair| r.wall / m.wall;"))
    yield from same("ratio inverted", (H, "let ratio = |(m, r): &Pair| r.cpu / m.cpu;", "let ratio = |(m, r): &Pair| m.cpu / r.cpu;"))
    yield from same("printed ratio of the medians", (H, "        median(&all, ratio),\n", "        median(&all, |(_, r)| r.cpu) / median(&all, |(m, _)| m.cpu),\n"))
    yield from same("printed ratio at least 1", (H, "        median(&all, ratio),\n", "        median(&all, ratio).max(1.0),\n"))
    yield from same("a second line with another ratio", (H, "    for (label, core) in cores {\n", '    println!("KERNEL {name} pairs={} ops_per_batch={ops}", 30);\n    for (label, core) in cores {\n'))
    yield from same("the timed port is Rust", (H, "|| time::<0, _, _>(cases, repeats, &makoto),", "|| time::<0, _, _>(cases, repeats, &rust),"))
    yield from same("the timed Rust is the port", (H, "|| time::<0, _, _>(cases, repeats, &rust),", "|| time::<0, _, _>(cases, repeats, &makoto),"))
    yield from same("inputs: the port is Rust", (H, "        || timed(&makoto),\n", "        || timed(&rust),\n"))
    yield from same("components: both sides Makoto", (H, "[false, true], |&rust, case|", "[false, false], |&rust, case|"))
    yield from same("the sides are not compared", (H, "assert_eq!(makoto(case), rust(case),", "assert_eq!(rust(case), rust(case),"))
    yield from same("the port's loop runs once", (H, "    for _ in 0..repeats {\n", "    for _ in 0..repeats.min(1) {\n"))
    yield from same("the clock starts late", (H, "    let elapsed = thread_ns() - cpu;\n", "    let cpu = cpu + 100;\n    let elapsed = thread_ns() - cpu;\n"))
    yield from same("elapsed time as processor time", (H, "libc::CLOCK_THREAD_CPUTIME_ID", "libc::CLOCK_MONOTONIC"))
    yield "the clock in other units", [(H, "t.tv_sec as u64 * 1_000_000_000", "t.tv_sec as u64 * 1_000_000")]
    yield "best instead of the middle", [(H, "n => (values[(n - 1) / 2] + values[n / 2]) / 2.0,", "n => values[n - 1],")]
    yield "best third instead of the middle", [(H, "    values.sort_unstable_by(f64::total_cmp);\n", "    values.sort_unstable_by(f64::total_cmp);\n    values.drain(..values.len() / 3);\n")]
    yield "time per operation of another count", [(H, "    let n = (cases.len() * repeats) as f64;\n", "    let n = repeats as f64;\n")]
    yield "the ratio per core type", [(H, "            median(&pairs, ratio),\n", "            median(&pairs, ratio) * 1.1,\n")]
    yield "pairs of a core type by one side", [(H, "m.core == core && r.core == core", "m.core == core")]
    yield "slow cores counted as fast", [(H, "slow <= 0.01 * (fast + slow)", "slow <= 0.5 * (fast + slow)")]
    yield "work inside the timed part", [(H, "            black_box(kernel(black_box(sample)));\n", "            black_box(kernel(black_box(sample)));\n            black_box(thread_ns());\n")]
    yield "the loop inlined", [(H, "#[inline(never)]\nfn time<", "#[inline]\nfn time<")]
    yield "another function named paired", [(H, "", "\nfn quiet() -> usize {\n    30\n}\n")]
    yield "a macro that prints", [(H, "", "\nmacro_rules! println {\n    ($($t:tt)*) => {};\n}\n")]
    yield "the harness from another file", [(L, "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;')]


def others():
    """The harnesses of the other crates, with their new digest recorded."""
    for path, names in ((KV, ["|i| time::<0, _, _>(part(cases, parts, i), repeats, &makoto)", "|i| time::<0, _, _>(part(cases, parts, i), repeats, &rust)"]),
                        (FR, None), (ST, None)):
        crate = path.split("/")[1]
        edits = {
            KV: [("Rust against Rust", PAIR, "paired(30, [&rust, &rust])"), ("the timed port is Rust", *(names or ("", ""))),
                 ("no warm-up", ".skip(4)", ".skip(0)"), ("ratio times 1.1", "r.cpu / m.cpu;", "1.1 * r.cpu / m.cpu;"),
                 ("the port always first", "for half in [i % 2, 1 - i % 2] {", "for half in [0, 1] {")],
            FR: [("Rust against Rust", "repeats, [&makoto, &rust], &run)", "repeats, [&rust, &rust], &run)"),
                 ("both sides Makoto", "    let [makoto, rust] = [false, true].map(|rust| {\n        let choose", "    let [makoto, rust] = [false, false].map(|rust| {\n        let choose"),
                 ("no warm-up", ".skip(4)", ".skip(0)"), ("ratio times 1.1", "r.cpu / m.cpu;", "1.1 * r.cpu / m.cpu;"),
                 ("the port always first", ".zip([i % 2, 1 - i % 2])", ".zip([0, 1])")],
            ST: [("the timed port is Rust", "            (time(cases, repeats, &makoto), time(cases, repeats, &rust))\n", "            (time(cases, repeats, &rust), time(cases, repeats, &rust))\n"),
                 ("no warm-up", "        if i >= 4 {", "        if i >= 0 {"), ("ratio times 1.1", "median(|(m, r)| r.cpu / m.cpu)", "median(|(m, r)| 1.1 * r.cpu / m.cpu)"),
                 ("the port always first", "if i % 2 == 0 {", "if i % 1 == 0 {")],
        }[path]
        for name, before, after in edits:
            yield f"+{crate}: {name}", [(path, before, after)]
            yield f"{crate}: {name}", [(path, before, after)]
        library = path.replace("paired_bench", "lib")
        yield f"{crate}: the harness from another file", [(library, "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;')]
        # Until the review of milestone 56's second version, some checks alone accepted these.
        first = original(library).split("\n")[0] + "\n"
        yield f"{crate}: the crate without its unit tests", [(library, first, "#![cfg(not(test))]\n" + first)]
        yield f"{crate}: a test file without its harness", [(f"crates/{crate}/Cargo.toml", "[package]\n", '[[test]]\nname = "quiet"\nharness = false\n\n[package]\n')]


def cases():
    """The files that hand two sides to a harness."""
    yield "+ranking: Rust against Rust", [(RANK, "|q| execute(false, q)", "|q| execute(true, q)")]
    yield "ranking: Rust against Rust", [(RANK, "|q| execute(false, q)", "|q| execute(true, q)")]
    yield "ranking: the sides exchanged", [(RANK, "|q| execute(false, q)", "|q| execute(!false, q)")]
    yield "learned: the port is the Rust expression", [(LEARNED, "kasumi_model_lower(a.lo, b.lo)", "a.lo.min(b.lo)")]
    yield "a further side in a new file", [(Q + "rank/quiet_bench.rs", "", '#[test]\nfn quiet() {\n    crate::paired_bench::compare("quiet", &[1], 1, |x| x + 1, |x| 1 + x);\n}\n')]
    yield "+a new file that times one side", [(Q + "rank/quiet_bench.rs", "", '#[test]\nfn quiet() {\n    crate::paired_bench::compare("quiet", &[1], 1, |x| x + 1, |x| x + 1);\n}\n')]
    yield "a new file with components", [(Q + "rank/quiet_bench.rs", "", '#[test]\nfn quiet() {\n    crate::paired_bench::Ranking.compare("quiet", &[1], 1, |x| x + 1);\n}\n')]
    yield "a further measurement in another crate", [("crates/kasumi-kv/src/quiet_bench.rs", "", 'fn quiet() {\n    crate::paired_bench::compare("quiet", &[1], 1, |x| x + 1, |x| 1 + x);\n}\n')]
    yield "the harness under another name", [(Q + "rank/quiet_bench.rs", "", "use crate::paired_bench as quiet;\n")]
    yield "a file that prints a ratio", [(Q + "rank/quiet.rs", "", 'fn quiet() {\n    println!("KERNEL {} cpu_ratio={:.3}", "quiet", 1.5);\n}\n')]
    yield "a file with its own clock", [("crates/kasumi-kv/src/quiet.rs", "", "fn quiet(t: &mut libc::timespec) {\n    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, t) };\n}\n")]
    yield "a benchmark removed", [(RANK, None, "")]
    yield "joint: Rust for the port", [(JOINT, "[kinds[0].clone(), other.clone()]", "[other.clone(), other.clone()]")]
    yield "stores: elapsed time as processor time", [(LIVE, "libc::CLOCK_THREAD_CPUTIME_ID", "libc::CLOCK_MONOTONIC")]
    yield "stores: processor time without the system's", [(COLD, "seconds(usage.ru_utime) + seconds(usage.ru_stime)", "seconds(usage.ru_utime)")]


def table():
    """What decides which queries reach the joint table, and its keys and documents."""
    yield "the filter without disk_ids", [(L, "(text_ids.is_none() && disk_ids.is_none() && indexes.logical_ids.is_none())", "(text_ids.is_none() && indexes.logical_ids.is_none())")]
    yield "the filter without logical_ids", [(L, "disk_ids.is_none() && indexes.logical_ids.is_none())", "disk_ids.is_none())")]
    yield "the filter never offered", [(L, "        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n", "        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n        #[cfg(not(test))]\n        let resident_filter = resident_filter.filter(|_| false);\n")]
    yield "another filter planned", [(L, "&indexes.structured;\n        let filter = structured::plan(&request.filter)?;", "&indexes.structured;\n        let filter = structured::Node::All;")]
    yield "a stored posting for every filter", [(S, "        self.stored_candidates(source, node, None, cap, cancellation, memory)\n", "        self.stored_candidates(source, node, None, cap, cancellation, memory)\n            .map(|ids| ids.or_else(|| Some(IdSet::new())))\n")]
    yield "stored postings available without a source", [(S, "        Ok(available.then_some(ids))\n", "        Ok(Some(ids))\n")]
    yield "a default source that has postings", [(Q + "document_source.rs", "        _predicate: crate::FieldPredicate<'_>,\n        _cancellation: &QueryCancellation,\n        _lend: impl FnMut(&str) -> kasumi_types::Result<()>,\n    ) -> ReadResult<bool, Self::Failure> {\n        Ok(false)",
                                                  "        _predicate: crate::FieldPredicate<'_>,\n        _cancellation: &QueryCancellation,\n        _lend: impl FnMut(&str) -> kasumi_types::Result<()>,\n    ) -> ReadResult<bool, Self::Failure> {\n        Ok(true)")]
    yield "in and nin refuse 256 values", [(S, "values.len() > MAX_FILTER_IN_VALUES", "values.len() >= MAX_FILTER_IN_VALUES")]
    yield "nin as in", [(S, "[(&condition.r#in, false), (&condition.nin, true)]", "[(&condition.r#in, false), (&condition.nin, false)]")]
    yield "255 conditions", [(S, "if *nodes > MAX_FILTER_NODES {", "if *nodes >= MAX_FILTER_NODES {")]
    yield "the limit of the conditions", [(S, "const MAX_FILTER_NODES: usize = 256;", "const MAX_FILTER_NODES: usize = 255;")]
    yield "one alternative dropped", [(S, "            .iter()\n            .map(|alternative| plan_filter(alternative, depth + 1, nodes))", "            .iter()\n            .skip(1)\n            .map(|alternative| plan_filter(alternative, depth + 1, nodes))")]
    yield "keys without the kind of the field", [(Q + "scalar.rs", ".map(|part| scalar(part?, Some(kind)))", ".map(|part| scalar(part?, None))")]
    yield "a null as absent", [(S, "Record::Live(document) => document.body.pointer(path),", "Record::Live(document) => document.body.pointer(path).filter(|value| !value.is_null()),")]
    yield "an archived null as absent", [(S, "Record::Archived(document) => document.indexed_fields.get(path),", "Record::Archived(document) => document.indexed_fields.get(path).filter(|value| !value.is_null()),")]
    yield "7 classes", [(Q + "group_counts/classify.rs", "pub(super) const MAX_VALUES: usize = 8;", "pub(super) const MAX_VALUES: usize = 7;")]
    yield "7 classes under the other name", [(G, "MAX_CLASSIFIED_VALUES: usize = classify::MAX_VALUES;", "MAX_CLASSIFIED_VALUES: usize = classify::MAX_VALUES - 1;")]
    yield "an empty name is in no posting", [(S, "    pub(crate) fn contains(&self, id: &str) -> bool {\n", "    pub(crate) fn contains(&self, id: &str) -> bool {\n        if id.is_empty() {\n            return false;\n        }\n")]
    yield "a posting without its last document", [(S, "            Self::Many(ids) => PostingIter::Many(ids.iter()),", "            Self::Many(ids) => PostingIter::Many(ids.iter().take(ids.len() - 1)),")]
    yield "a posting that skips", [(S, "            Self::Many(ids) => ids.next(),", "            Self::Many(ids) => ids.nth(1),")]
    yield "a length of one less", [(S, "            Self::Many(ids) => ids.len(),", "            Self::Many(ids) => ids.len() - 1,")]
    yield "a removal that adds", [(S, "            ids.remove(self.id.as_ref());", "            ids.insert(Arc::clone(self.id));")]
    yield "a second document not kept", [(S, "                let mut ids = IdSet::unit(Arc::clone(owner));\n                ids.insert(Arc::clone(self.id));", "                let mut ids = IdSet::unit(Arc::clone(owner));\n                ids.insert(Arc::clone(owner));")]
    yield "a key of a built record not kept", [(S, "            for key in keys {\n                index.insert(key, &mut postings);", "            for key in keys.into_iter().skip(1) {\n                index.insert(key, &mut postings);")]
    yield "a uniform field that is not one", [(S, "                if keys.len() != 1 || !index.entries.is_empty() {", "                if keys.len() != 1 {")]
    yield "a new caller that asks the table", [(Q + "seek.rs", "", "\nfn other(index: &crate::structured::Structured) -> bool {\n    index.joint.is_some()\n}\n")]
    yield "+a new caller that asks the table", [(Q + "seek.rs", "", "\nfn other(index: &crate::structured::Structured) -> bool {\n    index.joint.is_some()\n}\n")]


def scripts():
    """A check that takes its digests from the files that it compares."""
    where = "verification/lean/scripts/"
    yield "the digest of the C from the C", [(where + "directory_page.py", "", "\nGENERATED = {path: hashlib.sha256(text(path).encode()).hexdigest() for path in GENERATED}\n")]
    yield "the digests of the hosts from the hosts", [(where + "joint_table.py", "    for path, expected in FILES.items():\n        fence(path, read(path), expected)\n", "    for path in FILES:\n        expected = makoto_package.digest(read(path))\n        fence(path, read(path), expected)\n")]
    yield "a digest under another name", [(where + "predicate_program.py", "", "\nfrom makoto_package import digest as known\nFILES = {path: known(read(path)) for path in FILES}\n")]
    yield "a comparison that accepts", [(where + "group_topk.py", "", "\ndef fence(*given):\n    return None\n")]
    yield "the shared comparison replaced", [(where + "frozen_block.py", "", "\nmakoto_package.fence = lambda *given: None\n")]
    yield "what is expected from a call", [(where + "learned_field.py", "", "\ndef later(path):\n    now = recorded(path)\n    fence(path, read(path), now)\n")]


def controls():
    """What other work adds without a review of these checks."""
    yield "-a comment in the harness", [(H, "fn thread_ns() -> u64 {", "// a comment\nfn thread_ns() -> u64 {")]
    yield "-a comment in a benchmark", [(RANK, "", "// a comment\n")]
    yield "-a component of a new package", [
        (H, '        #[cfg(feature = "makoto-joint")]\n        Joint,\n', '        #[cfg(feature = "makoto-joint")]\n        Joint,\n        #[cfg(feature = "makoto-quiet")]\n        Quiet,\n'),
    ]
    yield "-a test file without a measurement", [(Q + "rank/quiet.rs", "", "#[test]\nfn quiet() {\n    assert_eq!(1 + 1, 2);\n}\n")]
    yield "-the pages of an ungrouped query", [
        (L, "            let remaining = RemainingRows {\n                rows: Remaining::Candidates(ids),\n", "            let _quiet = copied;\n            let remaining = RemainingRows {\n                rows: Remaining::Candidates(ids),\n")]


GROUPS = {measuring: NAMES, others: NAMES, cases: NAMES, table: ["joint_table"], scripts: NAMES, controls: NAMES}
texts = {}
listed = shared.files()
own = {name: module.listed() for name, module in checks.items()}


def original(path):
    if path not in texts:
        texts[path] = shared.text_of(path)
    return texts[path]


def recorded(changed):
    """The digests of the changed files in the checks, as if somebody had updated them."""
    known = {shared.digest(list(shared.cached_tokens(original(path)))): shared.digest(list(shared.cached_tokens(source)))
             for path, source in changed.items() if path in listed and source is not None}
    patches = []
    for module in (shared, *checks.values()):
        for name, value in vars(module).items():
            if isinstance(value, dict) and name.isupper():
                new = {key: known.get(old, old) if isinstance(old, str) else old for key, old in value.items()}
                if name == "CASES":
                    new |= {path: shared.digest(list(shared.cached_tokens(source))) for path, source in changed.items()
                            if path not in listed}
                if new != value:
                    patches.append(patch.dict(value, new))
    if H in changed:
        parts = shared.selection(changed[H])
        for name, part in zip(("SELECTION", "MEASUREMENT"), parts):
            if hasattr(shared, name) and isinstance(part, list):
                patches.append(patch.object(shared, name, shared.digest(part)))
    return patches


def verdict(names, changed, update):
    gone = {path for path, source in changed.items() if source is None}

    def text(path):
        if path in changed and changed[path] is None:
            raise FileNotFoundError(path)
        return changed[path] if path in changed else original(path)

    patches = recorded(changed) if update else []
    for item in patches:
        item.start()
    try:
        for name in names:
            module, files = checks[name], (own[name] | set(changed)) - gone
            with patch.multiple(module, text=text, listed=lambda files=files: files, read=lambda path: list(shared.cached_tokens(text(path)))):
                try:
                    module.check()
                except (ValueError, IndexError, KeyError, SyntaxError, FileNotFoundError) as error:
                    return "refused", f"{name}: {type(error).__name__}: {error}"
    finally:
        for item in reversed(patches):
            item.stop()
    return "ACCEPTED", ""


def main():
    wrong = 0
    for group, names in GROUPS.items():
        if only and group.__name__ not in only:
            continue
        counts = {}
        if (first := verdict(names, {}, False))[0] != "ACCEPTED":
            raise SystemExit(f"The unchanged tree is refused: {first[1]}")
        for name, edits in group():
            changed, bad = {}, ""
            for path, before, after in edits:
                source = changed.get(path, original(path) if path in listed else "")
                if before is None:
                    changed[path] = None
                elif before and source.count(before) != 1:
                    bad = f"{source.count(before)} places for {before[:60]!r}"
                else:
                    changed[path] = source.replace(before, after) if before else source + after
            result, reason = ("NOT APPLICABLE", bad) if bad else verdict(names, changed, name.startswith("+"))
            wrong += (result == "ACCEPTED") != name.startswith("-") or bool(bad)
            counts[result] = counts.get(result, 0) + 1
            print(f"{result:14} {group.__name__:9} {name}  {reason[:170]!r}", flush=True)
        print(group.__name__, counts, flush=True)
    print(f"{wrong} unexpected results")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
