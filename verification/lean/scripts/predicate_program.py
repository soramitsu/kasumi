#!/usr/bin/env python3
"""Check the flat programs of filters in kasumi-query, their Makoto package, the
Rust evaluation that they stand for and the calls between them, and the
contracts, generated code, feature, tests and proofs that they rely on."""

import argparse
import re

import makoto_package
import rust_source
from makoto_package import (
    COMMANDS, LIBRARY, Package, UNPROVED, closing, commands, common_edits, declarations, fence, statement,
)
from publication import at
from rust_source import tokens

QUERY = "crates/kasumi-query/"
SRC = QUERY + "src/"
CRATE = SRC + "lib.rs"
STRUCTURED = SRC + "structured.rs"
SCALAR = SRC + "scalar.rs"
TOKEN = SRC + "cancellation.rs"
ALLOCATION = SRC + "allocation.rs"
SOURCE = SRC + "document_source.rs"
HARNESS = SRC + "paired_bench.rs"
BINDING = SRC + "structured/predicate.rs"
TESTS = SRC + "structured/predicate/tests.rs"
BENCHMARKS = SRC + "structured/predicate/bench.rs"
LIBRARY_TESTS = QUERY + "tests/predicate_cancellation.rs"
CARGO = QUERY + "Cargo.toml"
BUILD = QUERY + "build.rs"
LIMITS = "crates/kasumi-types/src/query.rs"
PACKAGE = QUERY + "makoto/predicate/"
MAKOTO = PACKAGE + "src/predicate.mkt"
SPEC = PACKAGE + "src/predicate.spec.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "predicate.c"
REGENERATE = makoto_package.QUERY_SCRIPT
CHECK_ALL = makoto_package.CHECK_ALL
AUDIT = makoto_package.AUDIT
NAMESPACE = "Kasumi.Predicate"
LEAN = "verification/lean/Kasumi/"

# What each Lean definition transcribes. The digests below pin both sides, so a
# change of either one leads here.
TRANSCRIBED = {
    # The Rust evaluation, which the crate keeps.
    "Program.Scan": (STRUCTURED, "enum Scan"),
    "Program.refer": (STRUCTURED, "Scan::evaluate"),
    "Test.Scalar": (SCALAR, "enum Scalar"),
    "Test.Scalar.less": (SCALAR, "derive Ord of Scalar"),
    "Test.Test": (STRUCTURED, "enum PreparedTest"),
    "Test.Test.holds": (STRUCTURED, "PreparedTest::evaluate"),
    # The host.
    "Test.Actual.kind": (BINDING, "lend"),
    "Test.operands": (BINDING, "Code::operands"),
    "Filter.stays": (BINDING, "Code::leaf"),
    "Program.count": (BINDING, "count"),
    "Program.emit": (BINDING, "Code::node and Code::leaf"),
    "Program.compile": (BINDING, "Code::filter"),
    "Program.serve": (BINDING, "Code::run"),
    # The kernel.
    "Number.pack": (MAKOTO, "pack"),
    "Number.number": (MAKOTO, "number"),
    "Test.order": (MAKOTO, "order"),
    "Test.listed": (MAKOTO, "listed"),
    "Test.named": (MAKOTO, "named"),
    "Test.Op.holds": (MAKOTO, "holds"),
    "Program.step": (MAKOTO, "step"),
    "Program.decide": (MAKOTO, "decide"),
}

# Files of the crate that serve only this package, compared in full.
FILES = {
    BINDING: "e1c752d131bef819",
    TESTS: "4b2255db0ffd384e",
    BENCHMARKS: "618cb398a962a659",
    LIBRARY_TESTS: "0608e74d6c8fe2cd",
}
TEST_NAMES = {
    TESTS: (
        "words_order_like_numbers",
        "texts_without_a_number_have_no_word",
        "random_filters_agree_at_every_check",
        "filters_at_the_limits_agree",
        "tests_of_every_kind_agree",
        "combinators_need_no_instruction",
        "many_constants_stay_in_rust",
        "the_kernel_refuses_what_exceeds_its_limits",
        "the_longest_lists_agree",
        "the_longest_numbers_have_words",
        "a_field_is_read_between_the_checks_of_its_node_and_its_test",
        "the_library_runs_the_tested_code",
        "few_documents_build_no_program",
        "queries_use_programs_where_they_gain",
        "complete_queries_agree_at_every_check",
        "full_scans_agree_with_indexed_plans",
    ),
    LIBRARY_TESTS: (
        "a_stopped_query_does_nothing_more",
        "a_filter_notices_a_cancellation_during_a_test",
        "a_filter_checks_before_its_first_test",
        "many_documents_are_tested_without_copies",
    ),
}

# The Makoto functions with their contracts and bodies.
FUNCTIONS = {
    "pack": "dccf5272f1f51197",
    "number": "c9c2f302311a0ffb",
    "same": "7bff0ee9a00ebf27",
    "order": "653ccee1eb0c5b97",
    "compare": "0bbb5ac1fbe99346",
    "listed": "b5470733253d174b",
    "named": "c02455f6ecd5acfd",
    "holds": "39093debf8f9884c",
    "step": "ada11ad13f034c0e",
    "decide": "9a401cb8e7413e28",
}
SOURCES = {MANIFEST: "6b401cb67e6b0285", MAKOTO: "d001f4c65ba60378", SPEC: "86a5598c0b1f23c4"}
GENERATED = "c0c626070a243c58d73564a2e0e05ba7d556180473796d3f66f8f18870736007"

# What regenerate.py runs for this package (`makoto_package.query_program`).
REGENERATION = {
    "library_sources": "f32db3023160c977",
    "main": "7ba9cf6a4186a073",
    "prepare_predicate": "78653c3d98f9bfe3",
    "regenerate": "d7e03b5aac872f30",
}

# The proof modules, each with a digest of its definitions, scopes and theorem
# names and of the statements of the theorems that the audit requires.
STATEMENTS = {
    "PredicateNumber": {
        "": "cfecbc7f685e1b05",
        "Number.pack_lt": "3093aa40d76c1d2e",
        "Number.pack_eq": "7df4fbf3acb4cde8",
        "Number.pack_range": "fcc3ff14b55471c4",
        "Number.number_spec": "a6ae63ee4c69ddcf",
    },
    "PredicateProgram": {
        "": "c7f7557b289f6e08",
        "Program.steps_le": "2c4882f17e7f0e9e",
        "Program.compile_run": "4c584c125ca93734",
        "Program.compile_forward": "5a271a2098c2dbb8",
        "Program.serve_run": "963e41c865083f76",
        "Program.port_refer": "569751b443540dd1",
    },
    "PredicateTest": {
        "": "94e420e69938cf47",
        "Test.Scalar.word_same": "b0261ebb82c28992",
        "Test.Scalar.word_less": "05a6fd1fe32960a5",
        "Test.order_spec": "f54da30606106305",
        "Test.listed_spec": "01dfdfd5721d6241",
        "Test.named_spec": "96c8989baf24dcc8",
        "Test.operands_holds": "60f6b029683472a4",
    },
    "PredicateFilter": {
        "": "8ee29ab4912b9be9",
        "Filter.makoto_rust": "e8f03b4dc5bc4530",
        "Filter.filter_refer": "f2e8107f256b2049",
        "Filter.filter_steps": "d8da5d33098ece6c",
    },
}


def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    """The files of the helper, the proof modules and all Lean files that name their
    namespace: one of these could put another definition in the place of a modelled one."""
    root = rust_source.ROOT
    proofs = {path.relative_to(root).as_posix() for path in (root / LEAN).glob("**/*.lean")
              if path.stem in STATEMENTS or b"Kasumi.Predicate" in path.read_bytes()}
    return makoto_package.files() | proofs


# The caller of the binding, the Rust evaluation, the planner with its limits,
# and what both sides read: scalars, fields, checks, and the hooks of the tests.
RECEIVERS = {
    (STRUCTURED, "Structured::candidates"): "0f1bd10d8158a1d5",
    (STRUCTURED, "Scan::prepare"): "16c3553c48884e19",
    (STRUCTURED, "Scan::has_leaf"): "600c1462e8bd61ca",
    (STRUCTURED, "Scan::evaluate"): "7eadc4ff9a79d5b0",
    (STRUCTURED, "PreparedTest::new"): "5483091c7ca6e686",
    (STRUCTURED, "PreparedTest::evaluate"): "425662d3b23fd781",
    (STRUCTURED, "scanned_scalar"): "e07c6b478d03227d",
    (STRUCTURED, "scalar_bound"): "18c4f96b965137c3",
    (STRUCTURED, "plan"): "8109d6be4534a0c4",
    (STRUCTURED, "count"): "b4ff84b9a96cfe54",
    (STRUCTURED, "plan_filter"): "a46c20a55edd0b88",
    (STRUCTURED, "plan_condition"): "6ab8773d6fcb4f72",
    (STRUCTURED, "record_value"): "0e54a37632b72075",
    (SCALAR, "scalar"): "96ed4261c594383e",
    (SOURCE, "with_live"): "3c6e027ed4fb7363",
    # Both sides rely on these, so a comparison of the two cannot see an edit.
    (SOURCE, "BoundSource::new"): "0abfe6673adbe15c",
    (SOURCE, "BoundSource::check"): "86bb688136164abe",
    (SOURCE, "BoundSource::with_record"): "9bd785e60cf68366",
    (STRUCTURED, "validate_test"): "ded0ea0329527961",
    (STRUCTURED, "CollectionIndexes::fallback_candidates"): "205f0b635e6b5814",
    (STRUCTURED, "reserve_posting_id"): "2d29f2fc9610f3bc",
    (STRUCTURED, "index_range"): "a2e74881728f95e0",
    # The numbers that a query or a document may have, and the order of texts.
    (SCALAR, "decimal"): "6be34f93f5f10a6f",
    (SCALAR, "short_decimal"): "603da34b94d886b1",
    (SCALAR, "rust_short_parts"): "0927ef57cd95f7ac",
    (SCALAR, "rust_limits"): "0d759228b73d552c",
    (SCALAR, "parse_decimal"): "c004f354a5ce521e",
    (SCALAR, "parse_with_limits"): "99589c2d9fb4f1bb",
    (SCALAR, "rust_decimal"): "e171cf82ca0479b1",
    (SCALAR, "IndexString::eq"): "48583ab6670ac3f7",
    (SCALAR, "IndexString::cmp"): "5f19ac925ddbba95",
    (ALLOCATION, "pointer"): "a294ad113bbfaf24",
    (TOKEN, "QueryCancellation::cancel"): "646480c271e74e18",
    (TOKEN, "QueryCancellation::is_cancelled"): "5fe30f0518427f57",
    (TOKEN, "QueryCancellation::check"): "90bcf65d1b8679f4",
    (TOKEN, "QueryCancellation::after_checks"): "f3edb60094bafb80",
}
STATEMENTS_OF_CALLERS = {
    (STRUCTURED, ""): "0f83508e95092300",
}
SCOPES = {
    STRUCTURED: "73854ededc0133fa",
    SCALAR: "958cea5a15049975",
    SOURCE: "1b0b1892a9bbf52b",
    ALLOCATION: "49976328a238a9af",
    TOKEN: "fd4a3f36fde1a196",
<<<<<<< HEAD
    CRATE: "51254e0fbe615fbb",
=======
    CRATE: "2fb73ae95ef79ba7",
>>>>>>> origin/master
}

PACKAGED = Package(
    name="predicate_program", crate=QUERY, feature="makoto-predicate", symbols="makoto_6kasumi_9predicate",
    binding=BINDING, sources=SOURCES, generated={C: GENERATED}, forwarded={CARGO: ["dep:cc"]},
    calls=("predicate::Filter", "predicate::Test", "mod predicate", "super::predicate", "structured::predicate",
           '"makoto-predicate"'),
    whole=tuple(FILES), receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace=NAMESPACE, modules=STATEMENTS,
    regeneration=REGENERATION, module="predicate", component="Predicate",
)


def lean_items(module):
    """The kind, the name below NAMESPACE and the words of each Lean declaration."""
    scopes, result = [], []
    for words in commands(text(LEAN + module + ".lean")):
        if words[0] == "namespace":
            scopes.append(words[1])
        elif words[0] == "end" and scopes[-1:] == words[1:]:
            scopes.pop()
        elif words[0] in ("theorem", "def", "inductive", "structure", "noncomputable"):
            words = words[words[0] == "noncomputable":]
            result.append((words[0], ".".join([*scopes, words[1]]).removeprefix(NAMESPACE + "."), words))
    return result


def check_transcription():
    """Every definition of the table exists, and so does what it transcribes."""
    defined = {name for module in STATEMENTS for kind, name, _ in lean_items(module) if kind != "theorem"}
    for name, (path, item) in TRANSCRIBED.items():
        if name not in defined:
            raise ValueError(f"no Lean definition {name}")
        for part in re.sub(r"\b(enum|derive Ord of|and)\b", "", item).split():
            if part.split("::")[-1] not in read(path):
                raise ValueError(f"{path} has no {part}")


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())
    source = read(STRUCTURED)
    at(source, '#[cfg(feature = "makoto-predicate")] mod predicate;')
    # The module, three calls, and a variable that `Structured::stored_leaf` uses three times.
    if source.count("predicate") != 7:
        raise ValueError(f"{STRUCTURED} uses the programs elsewhere")
    at(source, "const MAX_FILTER_DEPTH: usize = 16;")
    at(source, "const MAX_FILTER_NODES: usize = 256;")
    at(source, "const RANGE_ESTIMATE_BUDGET: usize = 4096;")
    at(read(LIMITS), "pub const MAX_FILTER_IN_VALUES: usize = 256;")
    for path in (CRATE, STRUCTURED):
        items = read(path)
        if any(items[i:i + 3] == ["#", "[", "path"] for i in range(len(items))):
            raise ValueError(f"{path} takes a module from another file")


def check_host():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    # The digests do not excuse a test that no longer runs, or a check that
    # only the test build makes.
    for path, names in TEST_NAMES.items():
        source = read(path)
        # The library test expects copies in one build and none in the other.
        ported = tokens('let ported = cfg!(feature = "makoto-predicate");') if path == LIBRARY_TESTS else []
        if ported:
            at(source, " ".join(ported))
        if source.count("ignore") or source.count("cfg") != ported.count("cfg"):
            raise ValueError(f"{path} turns tests off")
        for name in names:
            at(source, f"#[test] fn {name}() {{")
    source = read(BINDING)
    places = [i for i, item in enumerate(source) if item == "cfg"]
    allowed = ["let repaid = tests::selected(repaid);", "tests::used(code.is_some());", "mod bench;", "pub(crate) mod tests;"]
    if len(places) != len(allowed) or any(
            source[i:i + 5 + len(tokens(after))] != [*tokens("cfg(test)]"), *tokens(after)]
            for i, after in zip(places, allowed)):
        raise ValueError(f"{BINDING} differs between the test build and the library")


def check_makoto():
    source = read(MAKOTO)
    found = declarations(source)
    if list(found) != list(FUNCTIONS):
        raise ValueError(f"other Makoto functions: {sorted(set(found) ^ set(FUNCTIONS))}")
    for name, expected in FUNCTIONS.items():
        start = at(source, f"fn {name}(") + 1
        end = closing(source, start + len(found[name]))
        fence(f"contract or body of {name}", source[start:end], expected)


def check_package():
    makoto_package.check_package(PACKAGED, text, listed())
    folder = SRC + "structured/predicate/"
    expected = {TESTS, BENCHMARKS, *(LEAN + name + ".lean" for name in STATEMENTS)}
    found = {path for path in listed() if path.startswith((folder, LEAN))}
    if found != expected:
        raise ValueError(f"other files: {sorted(found ^ expected)}")


def check_gate():
    # Turning the feature on by default is a decision of the owner. To forward it
    # from another crate, add that manifest to PACKAGED.
    makoto_package.check_surroundings(PACKAGED, text, listed())
    # The library test runs unless a target of its name says otherwise.
    if found := {"test", "bench", "example", "bin"} & set(makoto_package.manifest_of(text(CARGO))):
        raise ValueError(f"{CARGO} changes the targets {sorted(found)}")
    # The digest of the build script leaves its table out.
    source = read(BUILD)
    at(source, '#[cfg(feature = "makoto-predicate")] ("predicate", "makoto/predicate/predicate.c"),')
    if source.count("predicate") != 0 or sum("predicate" in item for item in source) != 4:
        raise ValueError(f"{BUILD} names the package elsewhere")


def check_statements():
    """The rules of `makoto_package.check_statements` for modules with namespaces of
    their own. The digest of a module covers the name of every theorem, so none can
    be added either."""
    found = {}
    for module, expected in STATEMENTS.items():
        items = commands(text(LEAN + module + ".lean"))
        if any('"' in word for words in items for word in words):
            raise ValueError(f"{module} has a string, which could hide a comment")
        for words in items:
            # Lean accepts a further command at any column.
            if words[0] in ("theorem", "noncomputable"):
                later = [word for word in words[1 + (words[0] == "noncomputable"):] if word in COMMANDS or word.startswith(("@[", "#"))]
                if later:
                    raise ValueError(f"{module}: another Lean command after {words[1]}: {later}")
            if UNPROVED & set(re.findall(r"\w+", " ".join(words))):
                raise ValueError(f"{module} is not a complete proof")
        fence(f"the definitions, scopes and names of {module}",
              [words[:2] if words[0] == "theorem" else words for words in items], expected[""])
        names = set()
        for kind, name, words in lean_items(module):
            if name in names:
                raise ValueError(f"second Lean declaration {name}")
            names.add(name)
            if kind == "theorem" and name in expected:
                fence(f"Lean theorem {name}", statement(words), expected[name])
                found[name] = module
        if set(expected) - {"", *found}:
            raise ValueError(f"missing Lean statements: {sorted(set(expected) - {'', *found})}")
    for module in STATEMENTS:
        makoto_package.check_audit(text, NAMESPACE, found, module)


# One changed token must stop the check, on either side or between them.
MUTATIONS = (
    # The Rust evaluation and the planner.
    (STRUCTURED, "Ok(actual.is_some() == *exists)", "Ok(actual.is_some() != *exists)"),
    (STRUCTURED, "Self::In(expected) => expected.contains(&actual)", "Self::In(expected) => !expected.contains(&actual)"),
    (STRUCTURED, "matches!(actual, Scalar::Missing | Scalar::Null)", "matches!(actual, Scalar::Missing)"),
    (STRUCTURED, "const MAX_FILTER_NODES: usize = 256;", "const MAX_FILTER_NODES: usize = 257;"),
    (STRUCTURED, "const MAX_FILTER_DEPTH: usize = 16;", "const MAX_FILTER_DEPTH: usize = 17;"),
    (STRUCTURED, "if *nodes > MAX_FILTER_NODES {", "if *nodes >= MAX_FILTER_NODES {"),
    (STRUCTURED, "const RANGE_ESTIMATE_BUDGET: usize = 4096;", "const RANGE_ESTIMATE_BUDGET: usize = 4095;"),
    (STRUCTURED, "2048 + (2 * size_of::<usize>()) as u64", "1024 + (2 * size_of::<usize>()) as u64"),
    (STRUCTURED, "if array && !value.is_null() {", "if false && array && !value.is_null() {"),
    (SOURCE, "if self.identity != self.source.identity() {", "if false && self.identity != self.source.identity() {"),
    (LIMITS, "const MAX_FILTER_IN_VALUES: usize = 256;", "const MAX_FILTER_IN_VALUES: usize = 257;"),
    (STRUCTURED, "predicate::Filter::new(&scan, universe.len())", "predicate::Filter::new(&scan, 0)"),
    (TOKEN, "self.0.cancelled.load(Ordering::Acquire)", "self.0.cancelled.load(Ordering::Relaxed)"),
    (ALLOCATION, "if path.len() > 1024 {", "if path.len() >= 1024 {"),
    (HARNESS, "reference() == Some(self)", "reference() != Some(self)"),
    # The host.
    (BINDING, "const WORDS: usize = 7;", "const WORDS: usize = 8;"),
    (BINDING, "const TEXTS: usize = 1 << 16;", "const TEXTS: usize = 1 << 17;"),
    (BINDING, "const START: usize = 12;", "const START: usize = 11;"),
    (BINDING, "const NUMBER: usize = 20;", "const NUMBER: usize = 0;"),
    (BINDING, "const LISTED_NUMBER: usize = 40;", "const LISTED_NUMBER: usize = 1;"),
    (BINDING, "gains && rows - START >= price", "gains || rows - START >= price"),
    (BINDING, "count * WORDS + listed", "count * WORDS"),
    (BINDING, "const LISTED: u64 = 4;", "const LISTED: u64 = 3;"),
    (BINDING, "(2 + u32::from(*value), &[])", "(3 - u32::from(*value), &[])"),
    (BINDING, "Scalar::Boolean(value) => Some(1 + u64::from(*value))", "Scalar::Boolean(value) => Some(2 - u64::from(*value))"),
    (BINDING, "if end > TEXTS {", "if start > TEXTS {"),
    (BINDING, "key(low)? + u64::from(from == 2)", "key(low)? + u64::from(from == 1)"),
    (BINDING, "key(high)? - u64::from(to == 2)", "key(high)? - u64::from(to == 1)"),
    (BINDING, "edge.at << 16 | edge.owed", "edge.at << 16"),
    (BINDING, "[miss, hit]", "[hit, miss]"),
    (BINDING, "entry.owed += 1;", "entry.owed += 2;"),
    (BINDING, "rfold(hit,", "rfold(miss,"),
    (BINDING, "code.start = entry.at << 32 | entry.owed;", "code.start = entry.at << 32;"),
    (BINDING, "for _ in 0..jump as u32 {", "for _ in 0..1u32 {"),
    (BINDING, "leaf.test.evaluate(actual, kind, &self.quiet)?", "leaf.test.evaluate(actual, kind, cancellation)?"),
    (BINDING, "Ok(at == loan.count)", "Ok(at != loan.count)"),
    (BINDING, "if jump != 0 {", "if jump != 1 {"),
    # The tests.
    (TESTS, "assert_eq!(PROGRAMS.get(), before);", "assert!(PROGRAMS.get() >= before);"),
    (TESTS, "if let Ok(matched) = rust { return (checks, matched); } checks += 1;",
     "if let Ok(matched) = rust { return (checks, matched); } checks += 2;"),
    (LIBRARY_TESTS, "assert!(refused > 0);", "assert!(refused == 0);"),
    # The kernel.
    (MAKOTO, "a <= key && key <= b", "a <= key && key < b"),
    (MAKOTO, "(kind != 0) == (a != 0)", "(kind != 0) == (a == 0)"),
    (MAKOTO, "if program[middle] < key {", "if program[middle] <= key {"),
    (MAKOTO, "if x < y { 0 } else { 2 }", "if x < y { 2 } else { 0 }"),
    (MAKOTO, "low == 1 && a == 1", "low == 1 && a == 2"),
    (MAKOTO, "high == 1 && b == 1", "high == 1 && b == 2"),
    (MAKOTO, "text.len() > 19", "text.len() > 18"),
    (MAKOTO, "scale > 16", "scale > 15"),
    (MAKOTO, "let negative = text[0] == 45;", "let negative = text[0] == 43;"),
    (MAKOTO, "if pass { 1 } else { 0 }", "if pass { 0 } else { 1 }"),
    (MAKOTO, "at: u64, pass: u8) -> u64 { if at >= count || count > 65536",
     "at: u64, pass: u8) -> u64 { if at >= count || count > 65535"),
    (SPEC, "at < jump / 65536", "at <= jump / 65536"),
    (SPEC, "count <= 65536", "count <= 65535"),
    (SPEC, "result % 4294967296 < 65536; example step", "result % 4294967296 <= 65536; example step"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish.
EDITS = {
    "changed contracts and examples": (
        ((SPEC, "&& pass != 0\n", "&& pass == 1\n"),),
        ((SPEC, 'example number(b"1e3") == 0;\n', ""),),
        ((SPEC, "example decide([], 0, 0, 0) forbids 1;\n", ""),),
        ((SPEC, "/// Whether a jump", "pub spec fn spare() -> int { 0 }\n\n/// Whether a jump"),),
        ((MAKOTO, "    requires n < 100000000000000000 && scale <= 16\n", "    requires n < 10000000000000000 && scale <= 16\n"),),
        ((MAKOTO, "    ensures result == 1 ==> (forall |k in 0..value.len()| value[k] == texts[from + k])\n", ""),),
    ),
    "assumptions": (
        ((MAKOTO, "        let middle = low + (high - low) / 2;\n        if program", "        let middle = low + (high - low) / 2;\n        assume middle < to;\n        if program"),),
        ((MAKOTO, "\nfn listed(", "\ntrusted fn listed("),),
        ((SPEC, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
    ),
    "edits of the generated C": (
        ((C, "", "/* edited */\n"),),
        ((C, "#include <stdint.h>", "#include <stdint.h>\n#define uint8_t uint16_t"),),
    ),
    "a flag read or a charge that moves": (
        ((BINDING, "                cancellation.check()?;\n                let (sort", "                #[cfg(test)]\n                cancellation.check()?;\n                let (sort"),),
        ((BINDING, "                cancellation.check()?;\n                let (sort", "                let (sort"),),
        ((BINDING, "            for _ in 0..jump as u32 {\n                cancellation.check()?;\n            }\n", "            if jump as u32 > 0 {\n                cancellation.check()?;\n            }\n"),),
        ((STRUCTURED, "        #[cfg(test)]\n        PREPARED_LEAVES", "        #[cfg(not(test))]\n        PREPARED_LEAVES"),),
        ((TOKEN, "        if self.is_cancelled() {", "        if cfg!(test) && self.is_cancelled() {"),),
        ((SOURCE, "    cancellation.check()?;\n    let identity = source.identity();", "    let identity = source.identity();"),),
    ),
    "changed layouts and calls": (
        ((BINDING, "#[repr(C)]\nstruct Lent", "struct Lent"),),
        ((BINDING, "    data: *const T,\n    len: u64,\n", "    len: u64,\n    data: *const T,\n"),),
        ((BINDING, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("makoto_6kasumi_9predicate_step", "other")\n'),),
        ((BUILD, '("predicate", "makoto/predicate/predicate.c"),', '("predicate", "makoto/predicate/other.c"),'),),
        ((BUILD, "fn main() {\n", "fn main() {\n    println!(\"cargo:rustc-cfg=other\");\n"),),
    ),
    "bypassed Makoto calls": (
        ((STRUCTURED, '            #[cfg(feature = "makoto-predicate")]\n            let scan = predicate', '            #[cfg(any())]\n            let scan = predicate'),),
        ((STRUCTURED, '#[cfg(feature = "makoto-predicate")]\nmod predicate;', '#[cfg(all(feature = "makoto-predicate", debug_assertions))]\nmod predicate;'),),
        ((BINDING, "repaid.then(build).filter(Code::gains)", "repaid.then(build).filter(|_| false)"),),
        ((BINDING, "    let repaid = tests::selected(repaid);\n", "    let repaid = tests::selected(repaid);\n    #[cfg(not(test))]\n    let repaid = false;\n"),),
        ((STRUCTURED, "let prepared = predicate::Test::new(&prepared, universe.len());\n                    let mut", "let prepared = predicate::Test::new(&prepared, 0);\n                    let mut"),),
    ),
    "reviewed text beside or inside other code": (
        ((STRUCTURED, '#[cfg(feature = "makoto-predicate")]\nmod predicate;', '#[cfg(feature = "makoto-predicate")]\n#[path = "other.rs"]\nmod predicate;'),),
        ((STRUCTURED, "", "\nmod other {\n    pub(super) use super::predicate;\n}\n"),),
        ((STRUCTURED, "enum Scan<'a> {\n    All,\n", "enum Scan<'a> {\n    Never,\n    All,\n"),),
        ((STRUCTURED, "enum PreparedTest {\n    Eq(Scalar),\n", "enum PreparedTest {\n    Eq(Box<Scalar>),\n"),),
        ((SCALAR, "    Null,\n    Boolean(bool),\n    Number(BigDecimal),\n", "    Null,\n    Number(BigDecimal),\n    Boolean(bool),\n"),),
        ((SCALAR, "impl Ord for IndexString {", "#[cfg(any())]\nimpl Ord for IndexString {"),),
        ((TOKEN, "struct CancellationState {\n    cancelled: AtomicBool,", "struct CancellationState {\n    cancelled: Once,"),),
        ((SRC + "structured/predicate/other.rs", "", "fn spare() {}\n"),),
        ((CRATE, "mod validation;", "macro_rules! matches {\n    ($($t:tt)*) => {\n        true\n    };\n}\nmod validation;"),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-predicate = ["dep:cc"]', 'default = ["makoto-predicate"]\nmakoto-predicate = ["dep:cc"]'),),
        ((CARGO, 'makoto-rank = ["dep:cc"]', 'makoto-rank = ["dep:cc", "makoto-predicate"]'),),
        (("crates/kasumi-server/Cargo.toml", "[features]\n", "[features]\ndefault = [\"kasumi-query/makoto-predicate\"]\n"),),
        (("crates/kasumi-engine/Cargo.toml", "kasumi-query.workspace = true",
          'kasumi-query = { workspace = true, features = ["makoto-predicate"] }'),),
        ((CARGO, "[build-dependencies]", "[lib]\ntest = false\n\n[build-dependencies]"),),
        ((CARGO, "[build-dependencies]", '[[test]]\nname = "predicate_cancellation"\ntest = false\n\n[build-dependencies]'),),
    ),
    "missing or weaker differential tests": (
        ((TESTS, "#[test]\nfn complete_queries_agree", "#[test]\n#[ignore]\nfn complete_queries_agree"),),
        ((TESTS, "#[test]\nfn random_filters_agree", "#[cfg(any())]\n#[test]\nfn random_filters_agree"),),
        ((TESTS, "#[test]\nfn the_longest_lists", "#[allow(dead_code)]\nfn the_longest_lists"),),
        ((LIBRARY_TESTS, "#[test]\nfn a_stopped_query", "#[allow(dead_code)]\nfn a_stopped_query"),),
        ((LIBRARY_TESTS, "        token.cancel();\n", ""),),
        ((LIBRARY_TESTS, 'let ported = cfg!(feature = "makoto-predicate");', "let ported = false;"),),
        ((LIBRARY_TESTS, "const MANY: usize = 300;", "const MANY: usize = 3;"),),
        ((TESTS, "!Predicate.use_rust() && (repaid || ALWAYS.get())", "repaid || ALWAYS.get()"),),
        ((LIBRARY_TESTS, "#[test]\nfn a_filter_checks_before_its_first_test", "#[allow(dead_code)]\nfn a_filter_checks_before_its_first_test"),),
        ((LIBRARY_TESTS, "                result.is_err(),\n                self.token.is_cancelled(),\n",
          "                result.is_err(),\n                result.is_err(),\n"),),
        ((HARNESS, "            let _guard = Restore(RUST.replace(rust.then_some(self)));\n",
          "            let _guard = Restore(RUST.replace(None));\n"),),
        ((BINDING, "#[cfg(test)]\npub(crate) mod tests;", ""),),
    ),
    "changes to the regeneration": (
        # What the independent check of milestone 56 found open.
        ((REGENERATE, '    if module in ("topk", "predicate"):\n        return', '    c_source += "/* later */"\n    if module in ("topk", "predicate"):\n        return'),),
        ((REGENERATE, '    c_source = emitted["source"]\n', '    c_source = emitted["source"].replace("== 1", "!= 1")\n'),),
        ((REGENERATE, "        inline.append(source)\n", '        inline.append(source)\n        emitted["source"] = ""\n'),),
        ((REGENERATE, "        shutil.copy(path, work / tool)\n", '        shutil.copy(path, work / tool)\n    else:\n        shutil.copy("/tmp/makotoc", work / "makotoc")\n'),),
        ((REGENERATE, '    parser.set_defaults(module="model")\n', '    parser.set_defaults(module="model", write=True)\n'),),
        ((REGENERATE, '    return library_sources(work / "makotoc", fitted, module)\n', '    return library_sources(work / "makotoc", work / "other", module)\n'),),
        ((REGENERATE, '    parser.set_defaults(module="model")\n', '    packages.add_argument("--other", dest="module", action="store_const", const="predicate")\n    parser.set_defaults(module="model")\n'),),
        # What its own list has.
        ((REGENERATE, "def prepare_predicate(", "@lambda f: lambda *a: None\ndef prepare_predicate("),),
        ((REGENERATE, "def prepare_predicate(", "subprocess = None\n\n\ndef prepare_predicate("),),
        ((REGENERATE, '        ("compare", "return 3;", "return 4;", post),\n', ""),),
        ((REGENERATE, "        elif path.read_bytes() != result:\n", "        elif not result:\n"),),
        ((REGENERATE, '    elif module == "predicate":\n        prepare_predicate(kamotsu, fitted)\n',
          '    elif module == "predicate":\n        package(HERE / "predicate", fitted)\n'),),
        ((REGENERATE, '    subprocess.run([*base, "test", "--native"], check=True)\n', ""),),
        ((REGENERATE, "            (\"decide\", word, [f\"const {wide} *\", word, word, byte]),\n", ""),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((LEAN + "PredicateFilter.lean", "theorem filter_refer (", "theorem filter_refer (_ : 1 = 2) ("),),
        ((LEAN + "PredicateFilter.lean", "theorem filter_steps (", "theorem steps_filter ("),),
        ((LEAN + "PredicateProgram.lean", "theorem steps_le (", "theorem less : True := trivial\n\ntheorem steps_le ("),),
        ((LEAN + "PredicateTest.lean", "    s.rank ≠ 0 ∧ lower.typed s", "    lower.typed s"),),
        ((LEAN + "PredicateNumber.lean", "\nend Kasumi.Predicate.Number\n", "\naxiom cheat : False\n\nend Kasumi.Predicate.Number\n"),),
        ((LEAN + "PredicateTest.lean", "\nend Kasumi.Predicate.Test\n", "\ntheorem later : 1 = 2 := by sorry\n\nend Kasumi.Predicate.Test\n"),),
        ((LEAN + "PredicateFilter.lean", "open Program Test\n", "open Program Test\nlocal infix:50 \" = \" => fun _ _ => True\n"),),
        ((LEAN + "PredicateFilter.lean", "open Program Test\n", "open Program Test\nset_option autoImplicit true\n"),),
        ((LEAN + "PredicateFilter.lean", "import Kasumi.PredicateTest\n", "import Kasumi.PredicateTest\nimport Kasumi.Other\n"),),
        ((LEAN + "Other.lean", "", "def Kasumi.Predicate.Filter.refer := 0\n"),),
        ((AUDIT, "``Kasumi.Predicate.Filter.filter_refer,", "-- ``Kasumi.Predicate.Filter.filter_refer,"),),
        ((LIBRARY, "import Kasumi.PredicateFilter\n", "-- import Kasumi.PredicateFilter\n"),),
        ((CHECK_ALL, "'predicate_program',", "# 'predicate_program',"),),
    ),
}

CHECKS = (
    check_transcription, check_callers, check_host, check_makoto, check_package, check_gate, check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    makoto_package.self_test(globals(), "filter program", MUTATIONS, EDITS | shared_edits())


def shared_edits():
    """The edits of the helper. Its proofs open with a generated module, these do not."""
    lean = LEAN + "PredicateTest.lean"
    shared = common_edits(PACKAGED, "theorem order_spec ", "order")
    return {name: tuple(tuple((path, "open Number\n", after.replace("open Source\n", "open Number\n"))
                              if path == lean and before == "open Source\n" else (path, before, after)
                              for path, before, after in each) for each in group)
            for name, group in shared.items()}


if __name__ == "__main__":
    # Nothing is generated from the sources: the digests pin both sides of TRANSCRIBED.
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", required=True)
    parser.parse_args()
    check()
    check_mutations()
