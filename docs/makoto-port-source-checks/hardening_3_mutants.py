#!/usr/bin/env python3
"""Edits of the regeneration scripts, the test selectors and the limits beside the
bindings, against the checks of the four Makoto packages that use makoto_package.py.

python3 -I -B docs/makoto-port-source-checks/hardening_3_mutants.py TREE [SCRIPT]

TREE is a private copy, which the script changes and restores. Every edit runs the
`check()` of its script. `-` before a name marks an edit that the check must accept:
what a new package adds to the files that all packages of kasumi-query share, and a
change of `collect_known`, which never calls the port. Five crate tests refuse that one."""
import sys
from pathlib import Path

TREE = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(TREE / "verification/lean/scripts"))
only = sys.argv[2:]
sys.argv = ["x", "--check"]
import directory_page  # noqa: E402
import group_topk  # noqa: E402
import learned_field  # noqa: E402
import page_decode  # noqa: E402

Q, S, K = "crates/kasumi-query/", "crates/kasumi-store/", "crates/kasumi-kv/"
R, H, L = Q + "makoto/regenerate.py", Q + "src/paired_bench.rs", Q + "src/lib.rs"
GUARD = 'if __name__ == "__main__":'
COMPARE = "pub(crate) fn compare<T, U: Debug + PartialEq>("
DECIMAL = '    packages.add_argument("--decimal", dest="module", action="store_const", const="decimal",'
FIRST = '    if module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n'
EMIT = '    c_source = emitted["source"]\n'
TABLE = '    exports = {\n'


def query(module, component, feature, c):
    """Edits of the files that the packages of kasumi-query share."""
    option = f'    packages.add_argument("--{module}", dest="module", action="store_const", const="{module}",'
    yield "C edited after emission", [(R, EMIT, '    c_source = emitted["source"].replace("<=", "<")\n')]
    yield "C edited before the interface", [(R, TABLE, '    emitted["source"] = (HERE / name).read_text() if (name := "x") else ""\n' + TABLE)]
    yield "C edited in the loop", [(R, "        inline.append(source)\n", f'        inline.append(source)\n        emitted["source"] = (HERE / "{c}").read_text()\n')]
    yield "C edited in the loop, before the interface test", [(R, '        args = ", ".join(f"{ty} v{i}".replace', '        emitted.update(source=(HERE / "x").read_text())\n        args = ", ".join(f"{ty} v{i}".replace')]
    yield "C edited unless it is for another package", [(R, EMIT, EMIT + '    if module not in ("tuple", "quiet"):\n        c_source = ""\n')]
    yield "C edited by a finally block", [(R, EMIT, '    try:\n        pass\n    finally:\n        emitted["source"] = ""\n' + EMIT)]
    yield "C edited in the entry of another package", [(R, TABLE, TABLE + '        "quiet": [emitted.update(source="")],\n')]
    yield "C edited by a shadowed range in another entry", [(R, TABLE, '    range = emitted.clear\n' + TABLE + '        "quiet": [range()],\n')]
    yield "C edited in the test of another package", [(R, EMIT, EMIT + '    if emitted.clear() or module == "quiet":\n        pass\n')]
    yield "second interface of this package", [(R, '        "words": [\n            ("join"', f'        "{module}": [],\n        "words": [\n            ("join"')]
    yield "interface test skipped by name", [(R, "        symbol = f\"makoto_6kasumi_", '        if name != "quiet":\n            continue\n        symbol = f"makoto_6kasumi_')]
    yield "tools from another place in an else branch", [(R, FIRST, '    if module == "decimal":\n        pass\n    else:\n        shutil.copy(HERE / "quiet", work / "kamotsu")\n' + FIRST)]
    yield "tools from another place for all but one", [(R, FIRST, '    if module != "decimal":\n        kamotsu = Path("/usr/bin/true")\n' + FIRST)]
    yield "controls left out after a new branch", [(R, FIRST, f'    if module in ("quiet", "{module}"):\n        package(HERE / module, fitted)\n    elif module == "tuple":\n        prepare_tuples(kamotsu, fitted)\n')]
    yield "package renamed inside regenerate", [(R, "def regenerate(work, module):\n", 'def regenerate(work, module):\n    module = "decimal"\n')]
    yield "package renamed by a walrus", [(R, FIRST, '    if (module := "decimal") == "quiet":\n        pass\n' + FIRST)]
    yield "emission from the vendored folder", [(R, TABLE, "    fitted = HERE\n" + TABLE)]
    yield "release from a changed copy", [(R, "    return library_sources(work /", '    fitted = work / "other"\n    return library_sources(work /')]
    yield "another package passed to the emission", [(R, "    return library_sources(work / \"makotoc\", fitted, module)", '    return library_sources(work / "makotoc", fitted, "decimal")')]
    yield "main as a generator", [(R, "def main():\n", 'def main():\n    if __name__ == "quiet":\n        yield\n')]
    yield "regenerate as a generator in a dead branch", [(R, FIRST, '    if module == "quiet":\n        yield\n' + FIRST)]
    yield "second option for this package", [(R, DECIMAL, f'    packages.add_argument("--quiet", dest="module", action="store_const", const="{module}")\n' + DECIMAL)]
    yield "option of this package for another", [(R, option, option.replace(f'const="{module}"', 'const="decimal"'))]
    yield "parser default", [(R, "    parser.add_argument(", "    parser.set_defaults(write=True)\n    parser.add_argument(")]
    yield "parser default in the option of another package", [(R, DECIMAL, '    packages.add_argument("--quiet", dest="module", action="store_const", const="quiet", default="decimal", help="x")\n' + DECIMAL)]
    yield "option of another package that writes", [(R, DECIMAL, '    packages.add_argument("--quiet", dest="write", action="store_true", help="x")\n' + DECIMAL)]
    yield "option with a computed help", [(R, DECIMAL, '    packages.add_argument("--quiet", dest="module", action="store_const", const="quiet", help=setattr(shutil, "copy", print))\n' + DECIMAL)]
    yield "arguments changed after parsing", [(R, "    args = parser.parse_args()\n", '    args = parser.parse_args()\n    args.module = "decimal"\n')]
    yield "comparison with itself", [(R, "path.read_bytes() != result", "path.read_bytes() != path.read_bytes()")]
    yield "effect in a new constant", [(R, GUARD, 'QUIET = setattr(subprocess, "run", print)\n\n\n' + GUARD)]
    yield "effect in a default argument", [(R, GUARD, 'def quiet(x=setattr(subprocess, "run", print)):\n    pass\n\n\n' + GUARD)]
    yield "effect in an annotation", [(R, GUARD, 'def quiet(x: setattr(subprocess, "run", print)):\n    pass\n\n\n' + GUARD)]
    yield "library under the name of another", [(R, "import json\n", "import json\nimport tomllib as json\n")]
    yield "library from outside Python's own", [(R, "import json\n", "import json\nimport quiet\n")]
    yield "main guard with another call", [(R, GUARD + "\n    main()", GUARD + "\n    print()")]
    yield "a shared helper that copies another package", [(R, "    dst.mkdir()\n    shutil.copy(src", '    dst.mkdir()\n    src = HERE / "quiet"\n    shutil.copy(src')]
    yield "effect in place of the docstring", [(R, '"""Check a Makoto package and compare its generated sources with the vendored files."""', 'QUIET = setattr(__import__("subprocess"), "run", print)')]
    yield "a nested function with the package's name", [(R, EMIT, EMIT + '    def quiet(module):\n        if module == "quiet":\n            emitted.clear()\n    quiet("quiet")\n')]
    yield "format strings from a nested function", [(R, EMIT, '    def array(n):\n        return emitted.clear()\n' + EMIT), (R, TABLE, TABLE + '        "quiet": [array(3)],\n')]
    yield "an import with the name of a pure function", [(R, TABLE, "    from shutil import rmtree as range\n" + TABLE + '        "quiet": [range(fitted)],\n')]
    # The selector.
    yield "a second measurement that compares nothing", [(H, COMPARE, '#[cfg(any(feature = "makoto-counts"))]\n' + COMPARE), (H, "", '\n#[cfg(any(feature = "learned-scan", feature = "makoto-topk"))]\npub(crate) fn compare<T, U>(_: &str, _: &[T], _: usize, _: impl Fn(&T) -> U, _: impl Fn(&T) -> U) {}\n')]
    yield "the measurement left out with not", [(H, COMPARE, '#[cfg(not(any(feature = "makoto-topk")))]\n' + COMPARE)]
    yield "a component from a macro", [(H, "", '\nstd::include!("quiet.rs");\n')]
    yield "a component from a macro of the crate", [(H, "", f"\ncrate::quiet! {{ {component} }}\n")]
    yield "use_rust always false", [(H, "reference() == Some(self)", "false")]
    yield "a component that equals nothing", [(H, "    #[derive(Clone, Copy, PartialEq, Eq)]\n    pub(crate) enum Component {", "    impl PartialEq for Component {\n        fn eq(&self, _: &Self) -> bool {\n            false\n        }\n    }\n    #[derive(Clone, Copy)]\n    pub(crate) enum Component {")]
    yield "the component's name for a constant", [(H, "pub(crate) use query::Component::*;", f"pub(crate) use query::Component::*;\npub(crate) const {component}: quiet::Quiet = quiet::Quiet;\nmod quiet {{\n    pub(crate) struct Quiet;\n}}")]
    yield "the component's name for a static", [(H, "", f"\npub(crate) static {component}: Quiet = Quiet;\nstruct Quiet;\n")]
    yield "the component's name from an import", [(H, "", f"\npub(crate) use crate::quiet::{component};\n")]
    yield "with_rust chooses nothing", [(H, "RUST.replace(rust.then_some(self))", "RUST.replace(rust.then_some(self).filter(|_| false))")]
    yield "with_rust restores early", [(H, "            let _guard = Restore(", "            let _ = Restore(")]
    yield "reference reads nothing", [(H, "        RUST.get()\n", "        None\n")]
    yield "the switch in another thread's storage", [(H, "    thread_local! {\n        static RUST", "    thread_local! {\n        static OTHER: () = ();\n        static RUST")]
    yield "compare runs one side twice", [(H, "[false, true], |&rust", "[false, false], |&rust")]
    yield "compare_inputs compares nothing", [(H, "            run(&rust, case),\n", "            run(&makoto, case),\n")]
    yield "thread_local replaced in the harness", [(H, "mod query {", "macro_rules! thread_local {\n    ($($t:tt)*) => {};\n}\nmod query {")]
    yield "thread_local replaced in the crate", [(L, "mod logical_ids;", "macro_rules! thread_local {\n    ($($t:tt)*) => {};\n}\nmod logical_ids;")]
    yield "the component under another feature", [(H, f'        #[cfg(feature = "{feature}")]\n        {component},', f'        #[cfg(feature = "makoto-counts")]\n        {component},')]
    yield "the component with a value", [(H, f"        {component},\n", f"        {component} = 7,\n")]
    yield "the harness from another file", [(L, "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;')]
    yield "the harness under another cfg", [(L, "#[cfg(all(\n    test,\n    any(", "#[cfg(all(\n    test,\n    not(miri),\n    any(")]
    yield "a second harness", [(L, "", "\n#[cfg(any())]\nuse crate::quiet as paired_bench;\n")]
    # A new package.
    yield "-a new package in the script", [
        (R, DECIMAL, '    packages.add_argument("--quiet", dest="module", action="store_const", const="quiet",\n                          help="check a new package")\n' + DECIMAL),
        (R, FIRST, '    if module == "quiet":\n        prepare_quiet(kamotsu, fitted)\n' + FIRST.replace("if", "elif", 1)),
        (R, TABLE, '    quad = "makoto_6kasumi_s7"\n    wide_state = f"{quad} *"\n    if module == "quiet" and f"typedef struct {{ {members} }} {quad};" not in header:\n        raise SystemExit("Unexpected layout.")\n' + TABLE
         + '        "quiet": [("walk", array(3), [wide_state, f"const {quad} *"] + [half] * 4)],\n'),
        (R, '        if module == "topk" or module == "field" and name in', '        if module in ("quiet", "topk") or module == "field" and name in'),
        (R, EMIT, EMIT + '    if module == "quiet":\n        return {"quiet/quiet.c": c_source.encode()}\n'),
        (R, '    if module == "topk":\n        return {"topk/topk.c": c_source.encode()}\n', '    if module in ("topk", "quieter"):\n        return {f"{module}/{module}.c": c_source.encode()}\n'),
        (R, "import json\n", "import itertools\nimport json\n"),
        (R, GUARD, 'QUIET = {"walk": 4}\n\n\ndef prepare_quiet(kamotsu, fitted):\n    package(HERE / "quiet", fitted)\n    subprocess.run([kamotsu, "check"], check=True)\n\n\n' + GUARD),
    ]
    yield "-a new component", [
        (H, "        #[cfg(feature = \"makoto-topk\")]\n        TopK,\n", '        #[cfg(feature = "makoto-topk")]\n        TopK,\n        #[cfg(feature = "makoto-quiet")]\n        Quiet,\n'),
        *[(H, '    feature = "makoto-topk"\n))]\n' + after, '    feature = "makoto-topk",\n    feature = "makoto-quiet"\n))]\n' + after)
          for after in ("mod query", "pub(crate) use query::Component", "pub(crate) fn compare_inputs")],
        (L, '        feature = "makoto-topk"\n    )\n))]\nmod paired_bench;', '        feature = "makoto-topk",\n        feature = "makoto-quiet"\n    )\n))]\nmod paired_bench;'),
        (Q + "Cargo.toml", 'makoto-topk = ["dep:cc"]', 'makoto-topk = ["dep:cc"]\nmakoto-quiet = ["dep:cc"]'),
        (Q + "build.rs", '        #[cfg(feature = "makoto-topk")]\n        ("topk", "makoto/topk/topk.c"),', '        #[cfg(feature = "makoto-topk")]\n        ("topk", "makoto/topk/topk.c"),\n        #[cfg(feature = "makoto-quiet")]\n        ("quiet", "makoto/quiet/quiet.c"),'),
        (L, "mod exact;\n", 'mod exact;\n#[cfg(feature = "makoto-quiet")]\nmod quiet;\n'),
        (Q + "src/quiet.rs", "", "fn walk() {}\n"),
        (H, COMPARE, '#[cfg(any(feature = "learned-scan", feature = "makoto-topk"))]\n' + COMPARE),
    ]
    # Accepted until round 4, which compares the whole harness.
    yield "another measurement in the harness", [(H, "fn thread_ns() -> u64 {", "fn quiet() -> u64 {\n    0\n}\n\nfn thread_ns() -> u64 {")]


def limits(check):
    if check is group_topk:
        admit = "if self.returned > limits.max_result_bytes {"
        yield "returned bytes, one less", [(L, admit, admit.replace(">", ">="))]
        yield "returned bytes, limit plus one", [(L, admit, admit.replace("limits.max_result_bytes", "limits.max_result_bytes + 1"))]
        yield "groups, one more", [(L, "groups.len() >= limits.max_query_groups", "groups.len() > limits.max_query_groups")]
        yield "kept groups, one more", [(L, "groups.len() >= keep", "groups.len() > keep")]
        yield "returned bytes counted for limited queries", [(L, "check_returned: order.limit.is_none()", "check_returned: order.limit.is_some()")]
        yield "two bytes less for a key", [(L, "returned.saturating_add(text.len()).saturating_add(2)", "returned.saturating_add(text.len())")]
        yield "returned bytes lost after a retry", [(Q + "src/group_counts.rs", "            admission.returned = returned;\n", "")]
        yield "returned bytes read from another field", [(L, "struct GroupAdmission {", "struct GroupAdmission {\n    other: usize,")]
        yield "a full map without a limit", [(L, "Some((worst, _)) if self.full(groups) => {", "Some((worst, _)) if groups.len() > 0 => {")]
        yield "-counted groups, one more", [(Q + "src/group_counts.rs", "    fill.collect(entries(), values, order, iterator_bytes)?;", "    fill.collect(entries(), values + 1, order, iterator_bytes)?;")]
    if check is learned_field:
        yield "candidates, one less", [(Q + "src/structured.rs", "    if size > limit {\n        Err(exhausted(\"query candidate budget", "    if size >= limit {\n        Err(exhausted(\"query candidate budget")]
        yield "candidates not limited in the prediction", [(Q + "src/structured.rs", "self.learned.plan(filter, cap)", "self.learned.plan(filter, cap + 1)")]
    if check is page_decode:
        P = S + "src/ordered_pages.rs"
        yield "height of a root, one more", [(P, "usize::from(root.level) < MAX_HEIGHT && root.count", "usize::from(root.level) <= MAX_HEIGHT && root.count")]
        yield "a root without entries", [(P, "MAX_HEIGHT && root.count > 0", "MAX_HEIGHT")]
        yield "size of a page, one more", [(P, "bytes.len() <= MAX_PAGE_BYTES", "bytes.len() <= MAX_PAGE_BYTES + 1")]
        yield "size of a key", [(P, "const MAX_KEY_BYTES: usize = 1024;", "const MAX_KEY_BYTES: usize = 1025;")]
    if check is directory_page:
        D = K + "src/directory.rs"
        yield "size of a key, one less", [(D, "|| key_len > MAX_KEY_BYTES", "|| key_len >= MAX_KEY_BYTES")]
        yield "size of a table name, one more", [(D, "|| table_len > MAX_TABLE_BYTES", "|| table_len > MAX_TABLE_BYTES + 1")]
        yield "size of a table name elsewhere", [(K + "src/core.rs", "const MAX_TABLE_BYTES: usize = ", "const MAX_TABLE_BYTES: usize = 1 + ")]
        source = (TREE / D).read_text()
        body = source[source.index("impl DirectoryRoot {"):]
        body = body[body.index("fn validate"):]
        line = next(line for line in body.splitlines() if "MAX_HEIGHT" in line)
        yield "height of a root", [(D, line, line.replace("MAX_HEIGHT", "MAX_HEIGHT + 1"))] if source.count(line) == 1 else []


def own(check):
    """The same ways in the scripts and selectors of the other two crates."""
    script = S + "makoto/regenerate.py" if check is page_decode else K + "makoto/regenerate.py"
    last = '    return emitted["source"].encode()\n'
    yield "C edited after emission", [(script, last, '    return emitted["source"].replace("<=", "<").encode()\n')]
    yield "C edited in the loop", [(script, "    for layout in LAYOUTS:\n", '    for layout in LAYOUTS:\n        emitted["source"] = (HERE / OUTPUT).read_text()\n')]
    yield "tools from another place in an else branch", [(script, "        shutil.copy(path, work / tool)\n", '        shutil.copy(path, work / tool)\n    else:\n        shutil.copy(HERE / "x", work / "kamotsu")\n')]
    yield "parser default", [(script, "    args = parser.parse_args()\n", "    parser.set_defaults(write=True)\n    args = parser.parse_args()\n")]
    yield "emission from the vendored folder", [(script, '    emitted = json.loads(', '    fitted = HERE\n    emitted = json.loads(')]
    yield "second option", [(script, "    args = parser.parse_args()\n", '    parser.add_argument("--quiet", dest="write", action="store_true")\n    args = parser.parse_args()\n')]
    yield "effect in the shared script at its import", [(R, GUARD, 'QUIET = setattr(subprocess, "run", print)\n\n\n' + GUARD)]
    yield "effect in a default argument of the shared script", [(R, GUARD, 'def quiet(x=setattr(subprocess, "run", print)):\n    pass\n\n\n' + GUARD)]
    yield "effect in the shared copy", [(R, "    dst.mkdir()\n    shutil.copy(src", '    dst.mkdir()\n    src = HERE / "quiet"\n    shutil.copy(src')]
    if check is page_decode:
        H = S + "src/paired_bench.rs"
        P = S + "src/ordered_pages.rs"
        yield "selector always Makoto", [(H, "    RUST.get()\n", "    false\n")]
        yield "with_rust chooses nothing", [(H, "RUST.replace(rust)", "RUST.replace(false)")]
        yield "the reference never taken", [(S + "src/ordered_pages/makoto.rs", "if crate::paired_bench::rust() {", "if crate::paired_bench::rust() && false {")]
        yield "the harness from another file", [(S + "src/lib.rs", "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;')]
        yield "thread_local replaced in the crate", [(S + "src/lib.rs", "pub mod ordered_pages;", "macro_rules! thread_local {\n    ($($t:tt)*) => {};\n}\npub mod ordered_pages;")]
    else:
        W = K + "src/directory_makoto_shadow.rs"
        yield "reference never compared", [(W, "    count(0);\n    match (result, validate_entries(bytes, root)) {", "    count(0);\n    return;\n    match (result, validate_entries(bytes, root)) {")]
        yield "damage assumed always", [(W, "static DAMAGED: Cell<bool> = const { Cell::new(false) }", "static DAMAGED: Cell<bool> = const { Cell::new(true) }")]
        yield "the switch never set", [(W, "static REFERENCE: Cell<bool>", "static OTHER: Cell<bool>")]
        yield "the harness compares nothing", [(K + "src/paired_bench.rs", "            run(&rust, case),\n", "            run(&makoto, case),\n")]
        yield "the harness from another file", [(K + "src/lib.rs", "mod paired_bench;", '#[path = "quiet.rs"]\nmod paired_bench;')]
        yield "thread_local replaced in the crate", [(K + "src/lib.rs", "mod paired_bench;", "macro_rules! thread_local {\n    ($($t:tt)*) => {};\n}\nmod paired_bench;")]


CASES = {
    group_topk: lambda: (*query("topk", "TopK", "makoto-topk", "topk/topk.c"), *limits(group_topk)),
    learned_field: lambda: (*query("field", "Learned", "learned-scan", "field/field.c"), *limits(learned_field)),
    page_decode: lambda: (*own(page_decode), *limits(page_decode)),
    directory_page: lambda: (*own(directory_page), *limits(directory_page)),
}


def verdict(check):
    try:
        generated = check.generate()
    except (ValueError, IndexError, KeyError, SyntaxError) as error:
        return "rejected", f"{type(error).__name__}: {error}"
    name = {group_topk: "TopK", learned_field: "LearnedField", page_decode: "PageDecode", directory_page: "DirectoryPage"}[check]
    same = generated == (TREE / f"verification/lean/Kasumi/{name}Source.lean").read_text()
    return ("ACCEPTED", "") if same else ("rejected", "Lean source differs")


def main():
    wrong = 0
    for check, edits in CASES.items():
        if only and check.__name__ not in only:
            continue
        assert verdict(check) == ("ACCEPTED", ""), verdict(check)
        counts = {}
        for name, changes in edits():
            saved = {}
            result, reason = "NOT APPLICABLE", ""
            try:
                for path, before, after in changes:
                    file = TREE / path
                    old = file.read_text() if file.exists() else None
                    saved.setdefault(file, old)
                    if before and (old or "").count(before) != 1:
                        reason = f"{(old or '').count(before)} places for {before[:60]!r}"
                        break
                    file.write_text(old.replace(before, after) if before else (old or "") + after)
                else:
                    if changes:
                        result, reason = verdict(check)
            finally:
                for file, old in saved.items():
                    file.unlink() if old is None else file.write_text(old)
            wrong += (result == "ACCEPTED") != name.startswith("-")
            counts[result] = counts.get(result, 0) + 1
            print(f"{result:14} {check.__name__:15} {name}  {reason[:130]!r}", flush=True)
        assert verdict(check) == ("ACCEPTED", "")
        print(check.__name__, counts, flush=True)
    print(f"{wrong} unexpected results")
    sys.exit(bool(wrong))


main()
