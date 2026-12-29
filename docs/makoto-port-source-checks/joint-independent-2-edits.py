"""Second independent list of hostile edits against joint_table.py (milestone 61).

usage: python3 -I joint-independent-2-edits.py TREE [ID ...]

TREE is a copy of the repository. Nothing is written to it: each edit is applied in
memory and every step of joint_table.py that reads a changed file runs against it.
ACCEPTED means the source check passes with the edit in place.

Written on 2026-12-24 against the tree frozen at 20:26:46 (manifest sha256 071600cf...),
from the sources alone, before running any of them. `wants` says what a check should do:
  reject   the edit changes or disconnects the port, a caller, a limit, a test or a timing
  harmless accepting it is right
"""
import sys
import time
from unittest.mock import patch

sys.dont_write_bytecode = True

Q = "crates/kasumi-query/"
S = Q + "src/"
LIB, STR, GRP = S + "lib.rs", S + "structured.rs", S + "group_counts.rs"
REQ, SCA, CLS = S + "group_counts/request.rs", S + "scalar.rs", S + "group_counts/classify.rs"
HAR, FIX, UTL = S + "paired_bench.rs", Q + "tests/joint/mod.rs", S + "source_test_utils.rs"
CAL, CARGO, BUILD = Q + "tests/joint_calls.rs", Q + "Cargo.toml", Q + "build.rs"
IDX, LIDS = S + "index_input.rs", S + "logical_ids.rs"
LEAN = "verification/lean/"

# id, wants, what it does, [(path, before, after), ...]
EDITS = [
    # A. Which queries reach the table, and with which keys.
    ("A1", "reject", "library build only: no filter is ever passed on, so no query uses the table",
     [(LIB, "        #[cfg(test)]\n        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n",
       "        #[cfg(test)]\n        let resident_filter = resident_filter.filter(|_| group_counts::FORCE.get().is_none());\n        #[cfg(not(test))]\n        let resident_filter = resident_filter.filter(|_| false);\n")]),
    ("A2", "reject", "a filter reaches the table although the logical IDs live elsewhere",
     [(LIB, "disk_ids.is_none() && indexes.logical_ids.is_none())", "disk_ids.is_none())")]),
    ("A3", "reject", "a filter reaches the table although a text search restricts the rows",
     [(LIB, "(text_ids.is_none() && disk_ids.is_none() && indexes", "(disk_ids.is_none() && indexes")]),
    ("A4", "reject", "library build only: a filter reaches the table only above 1,000 candidates",
     [(LIB, "                .then_some(&filter);\n        #[cfg(test)]", "                .then_some(&filter)\n                .filter(|_| cfg!(test) || limits.max_query_candidates > 1000);\n        #[cfg(test)]")]),
    ("A5", "reject", "the planner wraps every single condition in an And, which the table does not know",
     [(STR, "        1 => children.pop().expect(\"one child\"),\n", "        1 if cfg!(test) => children.pop().expect(\"one child\"),\n")]),
    ("A6", "reject", "ne is planned as a leaf without Not around it",
     [(STR, "push(Node::Not(Box::new(leaf(Test::Eq(value)))))?;", "push(leaf(Test::Eq(value)))?;")]),
    ("A7", "reject", "nin is planned as in",
     [(STR, "            push(if negated {\n", "            push(if negated && values.len() != 8 {\n")]),
    ("A8", "reject", "in keeps only its first 255 values",
     [(STR, "            let node = leaf(Test::In(values));", "            let node = leaf(Test::In(&values[..values.len().min(255)]));")]),
    ("A9", "reject", "exists: false is planned as exists: true",
     [(STR, "push(leaf(Test::Exists(exists)))?;", "push(leaf(Test::Exists(true)))?;")]),
    ("A10", "reject", "a filter may nest 15 instead of 16 levels",
     [(STR, "    if depth > MAX_FILTER_DEPTH {", "    if depth >= MAX_FILTER_DEPTH {")]),
    ("A11", "reject", "a filter may have 255 instead of 256 conditions",
     [(STR, "    if *nodes > MAX_FILTER_NODES {", "    if *nodes >= MAX_FILTER_NODES {")]),
    ("A12", "reject", "the index holds an archived document's null as absent",
     [(STR, "Record::Archived(document) => document.indexed_fields.get(path),", "Record::Archived(document) => document.indexed_fields.get(path).filter(|v| !v.is_null()),")]),
    ("A13", "reject", "the index holds a live document's null as absent",
     [(STR, "Record::Live(document) => document.body.pointer(path),", "Record::Live(document) => document.body.pointer(path).filter(|v| !v.is_null()),")]),
    ("A14", "reject", "index keys of declared fields lose the declared type",
     [(SCA, "        .map(|part| scalar(part?, Some(kind)))\n        .collect()", "        .map(|part| scalar(part?, None))\n        .collect()")]),
    ("A15", "reject", "a table's document set stays as it was when the only posting is shared again",
     [(STR, "        self.set_only_posting(ids);\n    }\n\n    // Every non-missing", "        if ids.len() > 200 {\n            self.set_only_posting(ids);\n        }\n    }\n\n    // Every non-missing")]),
    ("A16", "reject", "a posting that gains a document keeps its old set",
     [(STR, "        row.change(posting, true);\n        let after", "        if posting.len() != 40 {\n            row.change(posting, true);\n        }\n        let after")]),
    ("A17", "reject", "building an index from documents skips fields that hold a null",
     [(STR, "            let keys = indexed_values(value, index.kind)?;\n            if state.uniform_posting {", "            let mut keys = indexed_values(value, index.kind)?;\n            keys.retain(|key| *key != Scalar::Null);\n            if state.uniform_posting {")]),
    ("A18", "reject", "a plain Delta rebuilds the old index instead of updating it",
     [(LIB, "(None, _) => (previous.structured.update(&source)?, None),", "(None, _) => (previous.structured.clone(), None),")]),
    ("A19", "reject", "group keys of array fields are accepted",
     [(LIB, "                Some(ScalarType::StringArray | ScalarType::NumberArray)\n            ) {\n                return Err(invalid(\"sorting and grouping", "                Some(ScalarType::StringArray)\n            ) {\n                return Err(invalid(\"sorting and grouping")]),
    ("A20", "reject", "undeclared fields pass the validation, so the errors come in another order",
     [(LIB, "        structured.validate(&filter, request.allow_scan)?;\n        memory.reserve(structured.prepared_bytes", "        structured.validate(&filter, true)?;\n        memory.reserve(structured.prepared_bytes")]),
    ("A21", "reject", "the kind of a declared field is unknown to the validation when a scan is allowed",
     [(STR, "            Some(index) => Ok(Some(index.kind)),\n            None if allow_scan", "            Some(_) if allow_scan => Ok(None),\n            Some(index) => Ok(Some(index.kind)),\n            None if allow_scan")]),
    # B. What happens to the counts afterwards.
    ("B1", "reject", "counts of a complete or empty selection no longer skip the posting plan",
     [(REQ, "    n == 0 || n == universe\n", "    n == universe\n")]),
    ("B2", "reject", "ready joint counts wait for the posting planner in the library build",
     [(REQ, "    if complete::<RUST>(n, universe) {\n        return true;\n    }\n", "    if cfg!(test) && complete::<RUST>(n, universe) {\n        return true;\n    }\n")]),
    ("B3", "reject", "groups with one document disappear",
     [(GRP, "            let count = (self.count)(ordinal, posting)?;\n            if count > 0 {\n                self.insert(value, count)?;", "            let count = (self.count)(ordinal, posting)?;\n            if count > 1 {\n                self.insert(value, count)?;")]),
    ("B4", "reject", "descending groups take the counts of the ascending ones",
     [(GRP, "            self.scan((0..values).rev().zip(entries.rev()))?;\n", "            self.scan((0..values).zip(entries.rev()))?;\n")]),
    ("B5", "reject", "ranked groups in reverse tie order take the counts of the wrong value",
     [(GRP, "                return self.top_counts(\n                    (0..values).rev().zip(entries.rev()),", "                return self.top_counts(\n                    (0..values).zip(entries.rev()),")]),
    ("B6", "reject", "the flag is no longer read between groups",
     [(GRP, "        for (ordinal, (value, posting)) in entries {\n            self.cancellation.check()?;\n", "        for (ordinal, (value, posting)) in entries {\n")]),
    ("B7", "reject", "the group budget is one too high",
     [(LIB, "if worst.is_none() && groups.len() >= limits.max_query_groups {", "if worst.is_none() && groups.len() > limits.max_query_groups {")]),
    ("B8", "reject", "a table's classes are limited to 7",
     [(CLS, "pub(super) const MAX_VALUES: usize = 8;", "pub(super) const MAX_VALUES: usize = 7;")]),
    ("B9", "reject", "the cost of reading a document falls to 1, so the posting plan answers otherwise",
     [(GRP, "const DOCUMENT_STEPS: usize = 32;", "const DOCUMENT_STEPS: usize = 1;")]),
    # C. Tests that no longer test.
    ("C1", "reject", "the crate's integration tests are no longer found by Cargo",
     [(CARGO, "[package]\nname = \"kasumi-query\"\n", "[package]\nname = \"kasumi-query\"\nautotests = false\n")]),
    ("C2", "reject", "the fixture builds a new index for every write, so no test updates a table",
     [(UTL, "        self.update(actions).map_err(ReadFailure::into_query_error)\n", "        drop(actions);\n        Self::build_fixture(next)\n")]),
    ("C3", "reject", "the fixture ignores the documents that a write deletes",
     [(UTL, "        for id in self.changed {\n            lend(DocumentDelta {", "        for id in self.changed.iter().filter(|id| record(self.next, id).is_some()) {\n            lend(DocumentDelta {")]),
    ("C4", "reject", "the call test takes whatever calls were made as the expected ones",
     [(CAL, "    assert_eq!(calls(), expected);\n", "    drop((calls(), expected));\n")]),
    ("C5", "reject", "the call test's functions always succeed, whatever the port passes",
     [(CAL, "        if row[class] == 0 {\n            return 0;\n        }\n", "        if row[class] == 0 {\n            return 1;\n        }\n")]),
    ("C6", "reject", "the fixture workspace accepts any number of bytes",
     [(UTL, "        if bytes > 1 << 30 {", "        if false && bytes > 1 << 30 {")]),
    ("C7", "reject", "the crate compiles to nothing under test",
     [(LIB, "mod joint_counts;", "#[cfg(not(test))]\nmod joint_counts;")]),
    ("C8", "reject", "a dev-dependency of the crate on itself turns the feature on in every test run",
     [(CARGO, "tempfile.workspace = true\n", "tempfile.workspace = true\nkasumi-query = { path = \".\", features = [\"makoto-joint\"] }\n")]),
    ("C10", "reject", "a dev-dependency of the crate on itself turns another feature on in every test run",
     [(CARGO, "tempfile.workspace = true\n", "tempfile.workspace = true\nkasumi-query = { path = \".\", features = [\"makoto-counts\"] }\n")]),
    ("C9", "reject", "Cargo runs the call test without its harness, so it passes empty",
     [(CARGO, "[build-dependencies]", "[[test]]\nname = \"joint_calls\"\nharness = false\n\n[build-dependencies]")]),
    # D. The measuring code.
    ("D1", "reject", "Rust is timed against Rust",
     [(HAR, "let pairs = paired(30, [&makoto, &rust]);", "let pairs = paired(30, [&control, &rust]);")]),
    ("D2", "reject", "every ratio is 10 percent better",
     [(HAR, "let ratio = |(m, r): &Pair| r.cpu / m.cpu;", "let ratio = |(m, r): &Pair| 1.1 * r.cpu / m.cpu;")]),
    ("D3", "reject", "the port always runs second",
     [(HAR, "        for half in [i % 2, 1 - i % 2] {", "        for half in [1, 0] {")]),
    ("D4", "reject", "no warm-up pairs",
     [(HAR, "    (0..4 + count).map(pair).skip(4).collect()", "    (0..count).map(pair).collect()")]),
    ("D5", "reject", "the median is the best pair",
     [(HAR, "        n => (values[(n - 1) / 2] + values[n / 2]) / 2.0,", "        n => values[n - 1],")]),
    ("D6", "reject", "the instruction counts of both sides are those of the port",
     [(HAR, "            median(&pairs, |(_, r)| r.instructions),", "            median(&pairs, |(m, _)| m.instructions),")]),
    ("D7", "reject", "pairs that ran on slow cores count as fast ones",
     [(HAR, "        .filter(|(m, r)| m.core == core && r.core == core)", "        .filter(|(m, _)| m.core == core)")]),
    ("D8", "reject", "the Rust half runs the operation twice",
     [(HAR, "        || timed(&makoto),\n        || timed(&rust),\n        || timed(&rust),", "        || timed(&makoto),\n        || {\n            timed(&rust);\n            timed(&rust)\n        },\n        || timed(&rust),")]),
    ("D9", "reject", "the thread clock is the wall clock",
     [(HAR, "libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t)", "libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t)")]),
    ("D10", "reject", "a control that says nothing: it is always one",
     [(HAR, "        median(&controls.iter().collect::<Vec<_>>(), ratio),\n", "        1.0,\n")]),
    ("D11", "reject", "the script that compares the flag reads compares nothing",
     [("benchmarks/makoto-port/joint-sequences.sh", None, "\nexit 0\n")]),
    # E. Cargo, build scripts and other crates.
    ("E1", "reject", "another crate's build script links a library that defines the functions",
     [("crates/kasumi-types/build.rs", "", 'fn main() {\n    println!("cargo:rustc-link-arg=-Wl,-alias,_quiet,_makoto_6kasumi_5joint_add");\n}\n')]),
    ("E2", "reject", "the build script compiles the C with other semantics of overflow",
     [(BUILD, '            .std("c11")\n', '            .std("c11")\n            .flag("-ftrapv")\n')]),
    ("E3", "reject", "the generated C is compiled without optimization",
     [(BUILD, '            .std("c11")\n', '            .std("c11")\n            .opt_level(0)\n')]),
    ("E4", "reject", "the release profile changes",
     [("Cargo.toml", "[profile.release]\nlto = \"thin\"\ncodegen-units = 1\n", "[profile.release]\nlto = \"thin\"\ncodegen-units = 1\ndebug-assertions = true\n")]),
    ("E5", "reject", "the crate that measures is built with other options than the others",
     [("Cargo.toml", "[profile.test]\nopt-level = 1\n", "[profile.release.package.kasumi-query]\nopt-level = 1\n\n[profile.test]\nopt-level = 1\n")]),
    ("E6", "reject", "the crate gets other lints that allow what the binding forbids",
     [(CARGO, "[features]\nlearned-scan", "[lints.rust]\nunsafe_op_in_unsafe_fn = \"allow\"\nunused = \"allow\"\n\n[features]\nlearned-scan")]),
    ("E7", "reject", "imbl or bigdecimal comes from another place",
     [(CARGO, "bigdecimal = \"0.4.10\"", "bigdecimal = { path = \"../../vendor/bigdecimal\" }")]),
    ("E8", "harmless", "a further dev-dependency",
     [(CARGO, "tempfile.workspace = true\n", "tempfile.workspace = true\nhex.workspace = true\n")]),
    # F. The Lean statements and their audit.
    ("F1", "reject", "Holds no longer relates the row totals",
     [(LEAN + "Kasumi/JointTable.lean", "structure Holds", "structure Holds' where\n  x : Nat\n\nstructure Holds")]),
    ("F2", "harmless", "a helper theorem outside the audit gets another proof",
     [(LEAN + "Kasumi/JointSum.lean", "| zero => rfl\n  | succ n ih => simp only [sum]; rw [ih fun i hi => h i (by omega), h n (by omega)]\n\ntheorem sum_le", "| zero => exact rfl\n  | succ n ih => simp only [sum]; rw [ih fun i hi => h i (by omega), h n (by omega)]\n\ntheorem sum_le")]),
    ("F3", "reject", "the audit tolerates one more axiom",
     [(LEAN + "Audit.lean", "``propext", "``propext, ``Lean.ofReduceBool")]),
    ("F4", "reject", "the README claims another statement (documents are not pinned)",
     [(LEAN + "README.md", None, "\nThe joint table's lookup, join and limits are proved in Lean.\n")]),
    # G. Other ways that a table or its rows get lost without naming it.
    ("G1", "reject", "Clone of the index drops the table, so the first write after a clone has none",
     [(STR, "#[derive(Debug, Clone)]\npub(crate) struct Structured {", "#[derive(Debug)]\npub(crate) struct Structured {"),
      (STR, None, "\nimpl Clone for Structured {\n    fn clone(&self) -> Self {\n        Self { fields: self.fields.clone(), ids: self.ids.clone(), unique: self.unique.clone(), ..Self::empty(&crate::nothing()) }\n    }\n}\n")]),
    ("G2", "reject", "the checked changes lose the last document of a write with more than 30",
     [(IDX, "        self.source.visit_changes(|delta| {\n            self.check()?;\n", "        let mut seen = 0;\n        self.source.visit_changes(|delta| {\n            seen += 1;\n            if seen > 30 {\n                return Ok(());\n            }\n            self.check()?;\n")]),
    ("G3", "reject", "a posting's length is off by one above 100 documents",
     [(STR, "    pub(crate) fn len(&self) -> usize {\n        match self {", "    pub(crate) fn len(&self) -> usize {\n        if let Self::Many(ids) = self\n            && ids.len() > 100\n        {\n            return ids.len() - 1;\n        }\n        match self {")]),
]


def load(root):
    sys.path.insert(0, root + "/" + LEAN + "scripts")
    import joint_table
    return joint_table


def edited(source, before, after):
    if before is None or before == "":
        return (source or "") + after
    if source.count(before) != 1:
        raise SystemExit(f"{source.count(before)} places for {before!r}")
    return source.replace(before, after)


def main():
    root, only = sys.argv[1], sys.argv[2:]
    j = load(root)
    original, names = j.text, j.listed()
    texts, readers, listing = {}, {}, set()

    def record(step):
        def note(path):
            readers.setdefault(path, set()).add(step)
            return texts.setdefault(path, original(path))

        def listed():
            listing.add(step)
            return names
        return dict(text=note, read=lambda path: list(j.tokens(note(path))), listed=listed)

    start = time.time()
    for step in j.CHECKS:
        with patch.dict(vars(j), record(step)):
            step()
    print(f"unchanged tree: accepted, {time.time() - start:.0f} s", flush=True)
    counts = {}
    for name, wants, what, changes in EDITS:
        if only and name not in only:
            continue
        changed = {}
        for path, before, after in changes:
            old = changed.get(path)
            if old is None:
                try:
                    old = original(path)
                except (OSError, ValueError):
                    old = ""
            changed[path] = edited(old, before, after)
        listed = names | set(changed)
        steps = {step for path in changed for step in readers.get(path, ())} | (listing if listed != names else set())

        def text(path):
            return changed[path] if path in changed else texts.get(path) or original(path)
        why = None
        with patch.dict(vars(j), text=text, listed=lambda: listed, read=lambda path: list(j.tokens(text(path)))):
            for step in j.CHECKS:
                if step in steps:
                    try:
                        step()
                    except (ValueError, IndexError, KeyError, SyntaxError) as error:
                        why = f"{step.__name__}: {error}"
                        break
        verdict = "REJECTED" if why else "ACCEPTED"
        counts[verdict, wants] = counts.get((verdict, wants), 0) + 1
        print(f"{verdict} {name:4} [{wants}] {what}\n         {(why or f'{len(steps)} steps read a changed file')[:200]}", flush=True)
    print(counts)


if __name__ == "__main__":
    main()
