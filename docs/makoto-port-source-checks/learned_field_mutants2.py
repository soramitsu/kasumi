#!/usr/bin/env python3
"""mutants2.py TREE OUT: a second list, written after the check, with ways around it."""
import re, sys
from pathlib import Path
here = Path(__file__).parent; src = (here / "mutants.py").read_text()
a, b = src.index("M = ["), src.index("def delete(")
LEAN = "verification/lean/Kasumi/"
M2 = '''M = [
 ("lean", "local notation redefines <=", [(LF, "open Source\\n", "open Source\\nlocal infix:50 \\" ≤ \\" => fun (_ _ : Nat) => True\\n")]),
 ("lean", "section variable adds a hypothesis", [(LF, "open Source\\n", "open Source\\nvariable (never : False)\\ninclude never\\n")]),
 ("lean", "second Fits in the inner namespace", [(LFIT, "open Source\\n", "open Source\\n  def Fits (_ : List (Nat × Nat)) : Prop := False\\n")]),
 ("lean", "definition with an attribute", [(LFIT, "open Source\\n", "open Source\\n@[reducible] def Within2 := 5\\n")]),
 ("lean", "macro", [(LF, "open Source\\n", "open Source\\nmacro \\"cheat\\" : tactic => `(tactic| omega)\\n")]),
 ("lean", "open another namespace", [(LF, "open Source\\n", "open Source Other\\n")]),
 ("lean", "audited name inside a comment", [(AUD, " ``Kasumi.LearnedField.coverage,", " /- ``Kasumi.LearnedField.coverage, -/")]),
 ("lean", "audited name inside a line comment", [(AUD, " ``Kasumi.LearnedField.coverage,", " -- ``Kasumi.LearnedField.coverage,\\n")]),
 ("lean", "import inside a comment", [(KAS, "import Kasumi.LearnedField\\n", "/-\\nimport Kasumi.LearnedField\\n-/\\n")]),
 ("lean", "generated model edited", [("verification/lean/Kasumi/LearnedFieldSource.lean", "maxWord : Nat := 4294967295", "maxWord : Nat := 4294967294")]),
 ("gate", "library tests turned off", [(CARGO, "[features]\\n", "[lib]\\ntest = false\\n\\n[features]\\n")]),
 ("gate", "module from another file", [(PLAN, "mod field;\\n", "#[path = \\"other.rs\\"]\\nmod field;\\n")]),
 ("gate", "learned module from another file", [(LIB, "mod learned;\\n", "#[path = \\"other.rs\\"]\\nmod learned;\\n")]),
 ("gate", "cfg_attr path", [(PLAN, "mod field;\\n", "#[cfg_attr(not(test), path = \\"other.rs\\")]\\nmod field;\\n")]),
 ("gate", "feature through a dotted table", [("crates/kasumi-engine/Cargo.toml", "[features]\\n", "[features]\\nextra = [\\"kasumi-query?/learned-scan\\"]\\n")]),
 ("package", "locked rebuild not locked", [(REGEN, "subprocess.run([*build, \\"--locked\\"], check=True)", "subprocess.run(build, check=True)")]),
 ("package", "verification dropped", [(REGEN, "[*base, \\"verify\\", \\"--unreviewed\\",", "[*base, \\"help\\",")]),
 ("package", "controls not dispatched", [(REGEN, "    elif module == \\"field\\":\\n        prepare_field(kamotsu, fitted)\\n", "")]),
 ("package", "difference ignored", [(REGEN, "        elif path.read_bytes() != result:\\n            raise SystemExit(", "        elif path.read_bytes() != result:\\n            print(")]),
 ("package", "another Makoto source", [("NEW", F + "src/extra.mkt", "pub fn extra() -> u32 { 1 }\\n")]),
 ("package", "assumption in the specification", [(SPEC, ALL, "\\naxiom free(a: int) ensures a == 0;\\n")]),
 ("contract", "contract kept only in a comment", [(SPEC, "    ensures valid(old(f)) ==> valid(f)\\n", "    // ensures valid(old(f)) ==> valid(f)\\n")]),
 ("contract", "clause order exchanged", [(SPEC, "result[0] == low(f, f.leaves as int, lo as int, hi as int)\\n", "low(f, f.leaves as int, lo as int, hi as int) == result[0]\\n")]),
 ("contract", "struct capacity", [(SPEC, "    pub points: [u32; 16],", "    pub points: [u32; 17],")]),
 ("generated", "C line endings", [(C, "static mk_unit mk_fn5(void) {\\n", "static mk_unit mk_fn5(void) {\\r\\n")]),
 ("tests", "comparison only in debug builds", [(STEPS, "        assert_eq!(leaves, self.rust.leaves);\\n", "        debug_assert_eq!(leaves, self.rust.leaves);\\n")]),
 ("tests", "should_panic", [(STEPS, "#[test]\\nfn random_sequences_match", "#[test]\\n#[should_panic]\\nfn random_sequences_match")]),
 ("tests", "early return", [(STEPS, "fn random_sequences_match_after_every_fit() {\\n", "fn random_sequences_match_after_every_fit() {\\n    return;\\n")]),
 ("tests", "mod steps moved behind another cfg", [(PLAN, "#[cfg(test)]\\nmod steps;", "#[cfg(all(test, miri))]\\nmod steps;")]),
 ("binding", "link name", [(BIND, "    safe fn makoto_6kasumi_5field_fit(", "    #[link_name = \\"other_fit\\"]\\n    safe fn makoto_6kasumi_5field_fit(")]),
]
'''
body = src[b:].replace("        for path, before, after in edits:\n", "        for path, before, after in edits:\n            if path == 'NEW':\n                new = TREE / before; new.write_text(after); fresh.append(new); continue\n").replace("    saved = {}\n", "    saved, fresh = {}, []\n").replace("    finally:\n", "    finally:\n        for p in fresh: p.unlink()\n")
exec(compile(src[:a] + M2 + body, "mutants2", "exec"))
