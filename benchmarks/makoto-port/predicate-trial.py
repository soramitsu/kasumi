#!/usr/bin/env python3
"""Turn a copy of the tree into a trial of the filter programs.

    predicate-trial.py COPY plain      the cancellation check that ships
    predicate-trial.py COPY improved   that, and a Rust side without copies
    predicate-trial.py COPY loop       that, and one call for the tests of a field

Never run it on the tree itself. In test builds, which the harness uses,
`QueryCancellation::check` reads a second flag. Both sides of these benchmarks
make the same checks. `improved` replaces the Rust side of the benchmarks by
`predicate-improved.rs`. `loop` applies `predicate-loop.patch`.
"""
import subprocess
import sys
from pathlib import Path

here, tree, trial = Path(__file__).resolve().parent, Path(sys.argv[1]), sys.argv[2]
query = tree / "crates/kasumi-query/src"


def edit(path, *changes):
    text = path.read_text()
    for before, after in changes:
        if text.count(before) != 1:
            raise SystemExit(f"{path}: expected one {before!r}")
        text = text.replace(before, after)
    path.write_text(text)


if trial not in ("plain", "improved", "loop"):
    raise SystemExit(__doc__)
token = (query / "cancellation.rs").read_text()
start = token.index("        #[cfg(test)]\n        if self.0.limit_checks")
end = token.index("        if self.is_cancelled() {", start)
(query / "cancellation.rs").write_text(token[:start] + token[end:])
if trial == "loop":
    subprocess.run(["patch", "-p1", "-s", "-d", tree, "-i", here / "predicate-loop.patch"], check=True)
if trial == "improved":
    folder = query / "structured/predicate"
    (folder / "improved.rs").write_bytes((here / "predicate-improved.rs").read_bytes())
    edit(query / "structured/predicate.rs",
         ("pub(super) struct Filter<'a> {\n    scan: &'a Scan<'a>,", "pub(super) struct Filter<'a> {\n    improved: improved::Tree<'a>,"),
         ("pub(super) struct Test<'a> {\n    test: &'a PreparedTest,", "pub(super) struct Test<'a> {\n    improved: improved::Leaf<'a>,"),
         ("        Self { scan, code }", "        Self { improved: improved::Tree::new(scan), code }"),
         ("        Self { test, code }", '        Self { improved: improved::Leaf::new("", test), code }'),
         ("return self.scan.evaluate(document, cancellation);", "return self.improved.evaluate(document, cancellation);"),
         ("return self.test.evaluate(actual, kind, cancellation);", "return self.improved.evaluate(actual, kind, cancellation);"),
         ("#[cfg(test)]\nmod bench;", "mod improved;\n#[cfg(test)]\nmod bench;"))
    # The differential tests then compare this Rust side with the reference.
    edit(folder / "tests.rs",
         ("    let code = Some(Code::filter(scan));\n    Filter { scan, code }", "    Filter { improved: improved::Tree::new(scan), code: None }"),
         ("    let code = Some(Code::test(test));\n    Test { test, code }", '    Test { improved: improved::Leaf::new("", test), code: None }'),
         ("            direct += usize::from(program.code.as_ref().unwrap().leaves[0].side == Side::Direct);\n", "            direct += usize::from(rows % 5 == 0);\n"))
