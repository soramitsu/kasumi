#!/usr/bin/env python3
"""mutants.py TREE OUT: apply each text mutation to TREE (a private copy) and record whether
verification/lean/scripts/learned_field.py rejects it. TREE's own copy of the script is used."""
import json, sys, traceback
from pathlib import Path
TREE, OUT = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
sys.path.insert(0, str(TREE / "verification/lean/scripts"))
import learned_field as L
Q = "crates/kasumi-query/"
F = Q + "makoto/field/"
SPEC, SRC, PROOF = F + "src/field.spec.mkt", F + "src/field.mkt", F + "src/field.proof.mkt"
INL, C, MAN, REGEN = F + "inline.rs", F + "field.c", F + "Kamotsu.toml", Q + "makoto/regenerate.py"
BIND, REF, PLAN, LIB, ST = Q + "src/learned/field.rs", Q + "src/learned/reference.rs", Q + "src/learned.rs", Q + "src/lib.rs", Q + "src/structured.rs"
STEPS, QUER, TESTS, BUILD, CARGO = Q + "src/learned/steps.rs", Q + "src/learned/queries.rs", Q + "src/learned/tests.rs", Q + "build.rs", Q + "Cargo.toml"
LF, LFIT, AUD, KAS = ("verification/lean/" + p for p in ("Kasumi/LearnedField.lean", "Kasumi/LearnedFieldFit.lean", "Audit.lean", "Kasumi.lean"))
ALL = object()
M = [
 # class, name, [(path, before, after)...]; before must be unique unless given as (text, index)
 ("contract", "fit: drop valid(f)", [(SPEC, "    ensures valid(old(f)) ==> valid(f)\n", "")]),
 ("contract", "fit: drop coverage of the new pair", [(SPEC, "    ensures valid(old(f))\n        ==> leaf_holds(f, x as int, id as int) || exception_holds(f, x as int, id as int)\n", "")]),
 ("contract", "fit: keep leaves only", [(SPEC, "    ensures valid(old(f))\n        ==> forall |a: int, b: int| exception_holds(old(f), a, b) ==> exception_holds(f, a, b);", ";")]),
 ("contract", "windows: drop front bound", [(SPEC, "ensures result[0] <= 17 && result[1] <= 16\n", "ensures result[0] <= 17\n")]),
 ("contract", "windows: guard <= 16 to < 16", [(SPEC, "    ensures result[0] <= 16 ==> distinct(ids@, result[0] as int)", "    ensures result[0] < 16 ==> distinct(ids@, result[0] as int)")]),
 ("contract", "predict: requires lo <= hi", [(SPEC, "pub fn predict(f: &Field, lo: u32, hi: u32) -> [u32; 2]\n", "pub fn predict(f: &Field, lo: u32, hi: u32) -> [u32; 2]\n    requires lo <= hi\n")]),
 ("contract", "predict: tautological ensures", [(SPEC, "result[0] == low(f, f.leaves as int, lo as int, hi as int)\n", "result[0] == low(f, f.leaves as int, lo as int, hi as int) || true\n")]),
 ("contract", "domain: == to <=", [(SPEC, "ensures result == 1 && lower_kind == 2 ==> lo == start + 1", "ensures result == 1 && lower_kind == 2 ==> lo <= start + 1")]),
 ("contract", "prefer: drop limit result", [(SPEC, "    ensures result == 1 ==> limit == width(first as int, last as int)\n", "")]),
 ("contract", "allowance: <==> to ==>", [(SPEC, "ensures result == 0 <==> rows < 256 || rows > cap", "ensures result == 0 ==> rows < 256 || rows > cap")]),
 ("contract", "insert: drop priced", [(SPEC, "    ensures result[1] < 64\n        ==> priced(\n            old(f).id_lo@,\n            old(f).id_hi@,\n            at as int,\n            id as int,\n            result[1] as int,\n            result[2] as int,\n        )\n", "")]),
 ("definition", "valid: drop neutral id_hi", [(SPEC, "        && vacant(f.id_hi@, f.leaves as int, 0)\n", "")]),
 ("definition", "keeps: leaves only", [(SPEC, "\n        && (forall |x: int, id: int| exception_holds(a, x, id) ==> exception_holds(b, x, id))\n}", "\n}")]),
 ("definition", "has: always true at n > 0", [(SPEC, "if n <= 0 { false } else { a[n - 1] == x || has(a, n - 1, x) }", "if n <= 0 { false } else { true || has(a, n - 1, x) }")]),
 ("definition", "spec fn requires added", [(SPEC, "pub spec fn valid(f: Field) -> bool {", "pub spec fn valid(f: Field) -> bool\n    requires f.leaves < 64\n{")]),
 ("example", "drop a forbids example", [(SPEC, "example fit(EMPTY => FIRST, 5, 8) forbids [0, 64, 0];\n", "")]),
 ("example", "forbids to admits", [(SPEC, "example prefer(3, 9, 7 => 7) forbids 0;", "example prefer(3, 9, 7 => 6) admits 1;")]),
 ("helper contract", "shrink: drop value clause", [(SRC, "    ensures a[at] <= x && a[at] <= old(a)[at] && (a[at] == x || a[at] == old(a)[at])\n", "")]),
 ("helper contract", "sweep: strengthen requires", [(SRC, "requires f.leaves <= 64 && lo <= hi && at < f.leaves && f.value_lo[at] <= hi", "requires f.leaves <= 63 && lo <= hi && at < f.leaves && f.value_lo[at] <= hi")]),
 ("helper contract", "outlier: drop ensures", [(SRC, "    ensures result <==> distant(id as int, lo as int, hi as int)\n", "")]),
 ("proof", "assume in a proof block", [(SRC, "        if at == n {\n            attained(a@, n as int, best as int);\n        }\n", "        assume at < n;\n")]),
 ("proof", "loop invariant dropped", [(SRC, "        invariant best == floor(a@, k as int)\n", "")]),
 ("proof", "axiom added to the proof file", [(PROOF, ALL, "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n")]),
 ("parameters", "fit(x, id) exchanged in spec and source", [(SPEC, "pub fn fit(f: &mut Field, x: u32, id: u32) -> [u32; 3]", "pub fn fit(f: &mut Field, id: u32, x: u32) -> [u32; 3]"), (SRC, "pub fn fit(f: &mut Field, x: u32, id: u32) -> [u32; 3]", "pub fn fit(f: &mut Field, id: u32, x: u32) -> [u32; 3]")]),
 ("parameters", "fit exchanged in the spec alone", [(SPEC, "pub fn fit(f: &mut Field, x: u32, id: u32) -> [u32; 3]", "pub fn fit(f: &mut Field, id: u32, x: u32) -> [u32; 3]")]),
 ("parameters", "windows first, last exchanged in the source", [(SRC, "    first: u32,\n    last: u32,\n    ids: &mut [u32; 16],", "    last: u32,\n    first: u32,\n    ids: &mut [u32; 16],")]),
 ("parameters", "binding call fit(id, x)", [(BIND, "makoto_6kasumi_5field_fit(self, x, id);\n        debug", "makoto_6kasumi_5field_fit(self, id, x);\n        debug")]),
 ("parameters", "binding declaration predict(hi, lo)", [(BIND, "predict(field: &State, lo: u32, hi: u32)", "predict(field: &State, hi: u32, lo: u32)")]),
 ("parameters", "binding call prefer(hi, lo)", [(BIND, "field_prefer(main.lo, main.hi, limit)", "field_prefer(main.hi, main.lo, limit)")]),
 ("constant pair", "4096 to 4095 in source and contract", [(SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095"), (SRC, "gap > 4096", "gap > 4095")]),
 ("constant pair", "256 to 255 in source and contract", [(SPEC, "ensures result == 0 <==> rows < 256 || rows > cap", "ensures result == 0 <==> rows < 255 || rows > cap"), (SRC, "rows < 256", "rows < 255")]),
 ("constant pair", "4096 to 4095 in the contract alone", [(SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095")]),
 ("constant pair", "4096 to 4095 in source, contract and reference", [(SPEC, "((lo - id > 4096", "((lo - id > 4095"), (SPEC, "(id - hi > 4096", "(id - hi > 4095"), (SRC, "gap > 4096", "gap > 4095"), (REF, "distance > 4096", "distance > 4095")]),
 ("generated", "field.c constant", [(C, ("4096", 0), "4095")]),
 ("generated", "field.c comparison", [(C, (" < ", 40), " <= ")]),
 ("generated", "field.c appended comment", [(C, ALL, "/* edited */\n")]),
 ("generated", "field.c truncated export", [(C, "return mk_fn8((mk_s0 *)v0, v1, v2);", "return mk_fn8((mk_s0 *)v0, v2, v1);")]),
 ("generated", "inline.rs operator", [(INL, "v6 = v5 >= *v2;", "v6 = v5 > *v2;")]),
 ("generated", "inline.rs comment", [(INL, ALL, "// edited\n")]),
 ("layout", "State without repr(C)", [(BIND, "#[derive(Clone, Debug)]\n#[repr(C)]\n", "#[derive(Clone, Debug)]\n")]),
 ("layout", "Words without repr(C)", [(BIND, "#[repr(C)]\nstruct Words", "struct Words")]),
 ("layout", "State repr(C, align(16))", [(BIND, "#[derive(Clone, Debug)]\n#[repr(C)]\n", "#[derive(Clone, Debug)]\n#[repr(C, align(16))]\n")]),
 ("layout", "points and owners exchanged in the binding", [(BIND, "    points: [u32; EXCEPTIONS],\n    owners: [u32; EXCEPTIONS],\n    leaves", "    owners: [u32; EXCEPTIONS],\n    points: [u32; EXCEPTIONS],\n    leaves")]),
 ("layout", "leaves and exceptions exchanged in the spec", [(SPEC, "    pub leaves: u32,\n    pub exceptions: u32,\n", "    pub exceptions: u32,\n    pub leaves: u32,\n")]),
 ("layout", "size assertion removed", [(BIND, "const _: () = assert!(size_of::<State>() == 4 * (4 * LEAVES + 2 * EXCEPTIONS + 2));\n", "")]),
 ("gate", "Cargo: learned-scan by default", [(CARGO, "learned-scan = [\"dep:cc\"]", "default = [\"learned-scan\"]\nlearned-scan = [\"dep:cc\"]")]),
 ("gate", "Cargo: learned-scan enables makoto-counts", [(CARGO, "learned-scan = [\"dep:cc\"]", "learned-scan = [\"dep:cc\", \"makoto-counts\"]")]),
 ("gate", "lib.rs: module gated by another feature", [(LIB, "#[cfg(feature = \"learned-scan\")]\nmod learned;", "#[cfg(feature = \"makoto-counts\")]\nmod learned;")]),
 ("gate", "build.rs: C gated by another feature", [(BUILD, "#[cfg(feature = \"learned-scan\")]\n        (\"field\"", "#[cfg(feature = \"makoto-counts\")]\n        (\"field\"")]),
 ("gate", "build.rs: -DNDEBUG style define", [(BUILD, "            .std(\"c11\")\n", "            .std(\"c11\")\n            .define(\"mk_fn7\", \"mk_fn6\")\n")]),
 ("gate", "learned.rs: production uses the reference", [(PLAN, "#[cfg(test)]\nmod reference;", "mod reference;"), (PLAN, "#[cfg(not(test))]\nuse field::State;\n#[cfg(test)]\nuse reference::State;", "use reference::State;")]),
 ("bypass", "binding fit without Makoto", [(BIND, "        let Words([_, action, _]) = makoto_6kasumi_5field_fit(self, x, id);\n        debug_assert_ne!(action, INVALID);\n    }", "        self.leaves = x.min(id);\n    }")]),
 ("bypass", "tests select Rust for the Makoto state", [(REF, "Self::Makoto(field::State::new())", "Self::Rust(Field::default())")]),
 ("bypass", "test wrapper answers with the reference", [(REF, "            Self::Makoto(state) => state.predict(values),", "            Self::Makoto(state) => state.reference().predict(values),")]),
 ("bypass", "collection build no longer observes", [(ST, "            #[cfg(feature = \"learned-scan\")]\n            learned.observe(id, record);\n", "")]),
 ("bypass", "query no longer plans", [(ST, "&& let Some(prediction) = self.learned.plan(filter, cap)", "&& let Some(prediction) = self.learned.plan(filter, 0)")]),
 ("bypass", "updates no longer applied", [(LIB, "                        #[cfg(feature = \"learned-scan\")]\n                        learned.update(delta);\n", "")]),
 ("tests", "delete random_sequences_match_after_every_fit", [(STEPS, ("DELETE", "random_sequences_match_after_every_fit"), "")]),
 ("tests", "delete random_filters_choose_the_same_plan", [(QUER, ("DELETE", "random_filters_choose_the_same_plan_and_match_scans"), "")]),
 ("tests", "ignore a differential test", [(STEPS, "#[test]\nfn random_sequences_match_after_every_fit", "#[test]\n#[ignore]\nfn random_sequences_match_after_every_fit")]),
 ("tests", "steps module removed", [(PLAN, "#[cfg(test)]\nmod steps;\n", "")]),
 ("tests", "state comparison removed", [(STEPS, "        assert_eq!(leaves, self.rust.leaves);\n", "")]),
 ("tests", "fewer rounds", [(STEPS, "        for id_range in [1, 3, 50, 5_000, 200_000, MAX] {", "        for id_range in [1] {")]),
 ("tests", "plans compared with themselves", [(QUER, "            let rust = planned(learner(&self.rust).plan(&node, cap));", "            let rust = planned(learner(&self.makoto).plan(&node, cap));")]),
 ("tests", "delete a document level test", [(TESTS, ("DELETE", "compacted_leaves_and_complete_filters_match_scan"), "")]),
 ("package", "proof profile changed", [(MAN, "makoto-linear/4", "makoto-linear/3")]),
 ("package", "regenerate.py: control removed", [(REGEN, "        (\"outlier\", \"gap > 4096\", \"gap >= 4096\", post),\n", "")]),
 ("package", "regenerate.py: ABI entry exchanged", [(REGEN, "(\"allowance\", half, [word, word, half, half])", "(\"allowance\", half, [word, word, half])")]),
 ("lean", "coverage weakened to the last pair", [(LFIT, "    ∀ p ∈ pairs, Held (run pairs) p.1 p.2 := by", "    ∀ p ∈ pairs, p ∈ pairs := by")]),
 ("lean", "scan_sound gets another hypothesis", [(LF, "    (hlo : values.lo ≤ maxWord) :\n    ∀ p ∈ pairs, Within values p.1 →", "    (hlo : values.lo ≤ maxWord) (_ : pairs.length < 5) :\n    ∀ p ∈ pairs, Within values p.1 →")]),
 ("lean", "Held weakened", [(LFIT, "    ∃ k, k < f.exceptions ∧ f.points k = x ∧ f.owners k = id\n", "    ∃ k, k < f.exceptions ∧ f.points k = x\n")]),
 ("lean", "coverage dropped from the audit", [(AUD, " ``Kasumi.LearnedField.coverage,", "")]),
 ("lean", "module dropped from the library", [(KAS, "import Kasumi.LearnedField\n", "")]),
]
def delete(t, name):
    a = t.index("#[test]\nfn " + name + "("); b = t.index("\n}\n", a) + 3; return t[:a] + t[b:]
rows = []
def verdict():
    try:
        L.check()
        if (TREE / "verification/lean/Kasumi/LearnedFieldSource.lean").read_text() != L.generate(): return "rejected", "Lean source differs"
    except (ValueError, IndexError, KeyError) as e: return "rejected", str(e)[:160]
    except SystemExit as e: return "rejected", str(e)[:160]
    return "ACCEPTED", ""
base = verdict(); print("unchanged:", base, flush=True)
assert base[0] == "ACCEPTED"
for cls, name, edits in M:
    saved = {}
    try:
        for path, before, after in edits:
            p = TREE / path; t = p.read_text(); saved.setdefault(p, t)
            if before is ALL: t = t + after
            elif isinstance(before, tuple) and before[0] == "DELETE": t = delete(t, before[1])
            elif isinstance(before, tuple):
                s, k = before; i = -1
                for _ in range(k + 1): i = t.index(s, i + 1)
                t = t[:i] + after + t[i + len(s):]
            else:
                assert t.count(before) == 1, (name, path, t.count(before)); t = t.replace(before, after)
            p.write_text(t)
        v = verdict()
    finally:
        for p, t in saved.items(): p.write_text(t)
    rows.append((cls, name, *v)); print(f"{v[0]:9} {cls:16} {name}  {v[1][:90]!r}", flush=True)
assert verdict()[0] == "ACCEPTED"
n = sum(r[2] == "rejected" for r in rows); print(f"{n} of {len(rows)} rejected")
OUT.write_text(json.dumps(rows, indent=1, ensure_ascii=False))
