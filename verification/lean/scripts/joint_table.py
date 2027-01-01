#!/usr/bin/env python3
"""Check the joint count table of kasumi-query, its Makoto package, the Rust table
that it stands for and the calls between them, and the contracts, generated
code, feature, tests and proofs that they rely on."""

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
GROUPS = SRC + "group_counts.rs"
REQUEST = SRC + "group_counts/request.rs"
SCALAR = SRC + "scalar.rs"
TOKEN = SRC + "cancellation.rs"
IDS = SRC + "logical_ids.rs"
CLASSIFY = SRC + "group_counts/classify.rs"
SOURCE = SRC + "document_source.rs"
INPUT = SRC + "index_input.rs"
CUTOFF = SRC + "group_counts/cutoff.rs"
DOCUMENTS = SRC + "source_test_utils.rs"
SEQUENCES = "benchmarks/makoto-port/joint-sequences.sh"
SEEK = SRC + "seek.rs"
HARNESS = SRC + "paired_bench.rs"
RUST = SRC + "joint_counts.rs"
FOLDER = SRC + "joint_counts/"
TABLE = FOLDER + "table.rs"
PAIRED = FOLDER + "paired.rs"
BINDING = FOLDER + "makoto.rs"
RUST_TESTS = FOLDER + "tests.rs"
BOOLEAN_TESTS = FOLDER + "tests/boolean.rs"
TESTS = FOLDER + "makoto/tests.rs"
BENCHMARKS = FOLDER + "makoto/bench.rs"
IMPROVED = FOLDER + "makoto/bench/improved.rs"
FIXTURE = QUERY + "tests/joint/mod.rs"
LIBRARY_TESTS = QUERY + "tests/joint_table.rs"
CALL_TESTS = QUERY + "tests/joint_calls.rs"
CARGO = QUERY + "Cargo.toml"
BUILD = QUERY + "build.rs"
LIMITS = "crates/kasumi-types/src/query.rs"
PACKAGE = QUERY + "makoto/joint/"
MAKOTO = PACKAGE + "src/joint.mkt"
SPEC = PACKAGE + "src/joint.spec.mkt"
PROOF = PACKAGE + "src/joint.proof.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "joint.c"
INLINE = PACKAGE + "inline.rs"
REGENERATE = makoto_package.QUERY_SCRIPT
CHECK_ALL = makoto_package.CHECK_ALL
AUDIT = makoto_package.AUDIT
NAMESPACE = "Kasumi.Joint"
LEAN = "verification/lean/Kasumi/"

# What each Lean definition transcribes. The digests below pin both sides, so a
# change of either one leads here.
TRANSCRIBED = {
    # The contracts and what they use.
    "plus": (SPEC, "plus"),
    "words": (SPEC, "sum"),
    "has": (SPEC, "has"),
    "Load": (SPEC, "load"),
    "Open": (SPEC, "open"),
    "Close": (SPEC, "close"),
    "addable": (SPEC, "addable"),
    "Add": (SPEC, "add"),
    "seated": (SPEC, "seated"),
    "removable": (SPEC, "removable"),
    "Remove": (SPEC, "remove"),
    "movable": (SPEC, "movable"),
    "Shift": (SPEC, "shift"),
    "digits": (SPEC, "digits"),
    "highest": (SPEC, "highest"),
    "without": (SPEC, "without"),
    "rowStep": (SPEC, "fold_row"),
    "settle": (SPEC, "settle"),
    "classStep": (SPEC, "fold_class"),
    # The host.
    "Table": (BINDING, "JointTable"),
    "Table.push": (BINDING, "JointTable::change"),
    "Table.pop": (BINDING, "JointTable::change"),
    "place": (BINDING, "JointTable::add"),
    "visits": (BINDING, "JointTable::counts"),
    "fold": (BINDING, "JointTable::counts"),
    # The table that the crate keeps in Rust.
    "Counts": (RUST, "JointCounts"),
    "Counts.insert": (RUST, "JointCounts::change"),
    "Counts.remove": (RUST, "JointCounts::change"),
    "Counts.open": (RUST, "JointCounts::change"),
    "Counts.close": (RUST, "JointCounts::change"),
    "rustRow": (RUST, "JointCounts::counts"),
    "rustClass": (RUST, "JointCounts::counts"),
    "summed": (RUST, "JointCounts::counts"),
}

# Files that serve only the table, in either form, compared in full.
FILES = {
    RUST: "02ec2a0d462005e7",
    TABLE: "99dcda7574306762",
    PAIRED: "520d6b04a97c2c60",
    BINDING: "8f0287e139c8856e",
    RUST_TESTS: "11d204768c1506e0",
    BOOLEAN_TESTS: "fec177fff94e2827",
    TESTS: "d851699042f7385d",
    BENCHMARKS: "ee85991576217f18",
    IMPROVED: "69dc9d53efbd8062",
    FIXTURE: "b41efbdebd60982b",
    LIBRARY_TESTS: "53bb1f07631f1ae5",
}
TEST_NAMES = {
    RUST_TESTS: (
        "randomized_bins_distinguish_absent_and_null_and_deduplicate_in_operands",
        "updates_reuse_an_empty_column_and_preserve_retained_snapshots_at_capacity",
        "new_filter_key_above_the_row_limit_discards_only_the_new_table",
        "selected_external_posting_restricts_group_counts",
    ),
    BOOLEAN_TESTS: (
        "union_deduplicates_overlapping_branches_and_equivalent_decimal_spellings",
        "union_across_different_axes_preserves_overlapping_and_single_branch_matches",
        "complement_enforces_both_intermediate_and_output_candidate_limits",
    ),
    TESTS: (
        "random_changes_keep_both_forms_equal_to_a_new_table",
        "unknown_documents_and_long_keys_drop_both_forms",
        "both_forms_build_tables_after_the_same_batches",
        "compiled_functions_wrap_and_refuse_as_specified",
    ),
    IMPROVED: ("improved_table_agrees_with_both_forms",),
    LIBRARY_TESTS: (
        "counts_reserve_and_stop_like_the_rust_table",
        "writes_keep_the_counts_of_every_generation",
    ),
    CALL_TESTS: (
        "every_change_is_one_of_the_compiled_functions",
        "sums_are_folded_by_the_compiled_functions_after_each_check",
    ),
}

# The Makoto functions with their contracts and bodies.
FUNCTIONS = {
    "width": "cd2b38a92b725ab2",
    "rebuild": "f5e950e36f49ebc1",
    "others": "604d5958d9715ef2",
    "place": "93e6522603a79a7e",
    "copy": "8de34274d7bd8b7b",
    "load": "7b7bd815c5b57350",
    "open": "9893ce6f02584052",
    "close": "f3613924ab255a7e",
    "add": "74781bd5fdc01e75",
    "seat": "7e6afd4ad4a139b9",
    "leave": "3a3265c960cf4049",
    "remove": "170a7ba28070893c",
    "shift": "44a2e301d2ae1fe7",
    "both": "fbc608d366670b57",
    "highest": "3468fcc1a588abb1",
    "fold_row": "88ee96d28b11ab30",
    "rest": "67e563da233df4da",
    "settle": "bf33736aa5bef4a6",
    "fold_class": "2d16f93e3c59a33d",
}
SOURCES = {
    MANIFEST: "b8164c49a9e50a38",
    MAKOTO: "5074a1b552c42a75",
    SPEC: "32e62121c60d5df4",
    PROOF: "5cd6a4180e033e25",
}
GENERATED = {
    C: "d5ac7e22a374ef14f1c0920ddfd1a70be3eaa1e368059add0df45f9faedd0223",
    INLINE: "34197c509e4a8064827b0c438bd1d942b8e2ad7e2c819f12dcb4f5c3159762bb",
}

# What regenerate.py runs for this package (`makoto_package.query_program`).
REGENERATION = {
    "library_sources": "c5d50d2e1f151584",
    "main": "9e3ba2526e00245f",
    "prepare_joint": "2c4a9ec3533a6be8",
    "regenerate": "918561056421ce45",
}

# The proof modules, each with a digest of its definitions, scopes and theorem
# names and of the statements of the theorems that the audit requires.
STATEMENTS = {
    "JointSum": {
        "": "f534d0d4725491ed",
    },
    "JointTable": {
        "": "3de2d55a87d2a865",
        "Holds.row_total": "e7d88aa7e3e3fa1d",
        "Holds.class_total": "daaf69f604062022",
        "load_holds": "1a1be59c6acf68bd",
        "add_holds": "d3f4b6add06fe9e5",
        "remove_holds": "56e46dc7264a82ed",
        "shift_holds": "90fdff844a3115e5",
        "open_holds": "ee9d640a817c68b3",
        "close_holds": "efe449c9aee21137",
        "Counts.Valid.insert": "1b5b5d148ed209fe",
        "Counts.Valid.remove": "fcd5d04a48d4950d",
        "Counts.Valid.open": "19c3ea00ea30d166",
        "Counts.Valid.close": "c3c56ffbdea9f0ee",
        "rebuild_rust": "e010e4a14b3bd1d1",
        "place_first": "f9a6106efd3af6d4",
    },
    "JointFold": {
        "": "edb92a5ffe5af4f4",
        "add_ranked": "9eec31a31766b1a4",
        "add_same": "f32b73fec7485de6",
        "remove_ranked": "a3255e0150d2728a",
        "sorted_unique": "f0b62e3d29ecd52b",
        "highest_spec": "661ed9352e3d080f",
        "visits_spec": "6600fb696c7fe8dd",
        "others_spec": "b19847f25f4497e9",
        "rows_rust": "33005bcacd3bf1d5",
        "classes_rust": "f0b03724e46f7fc2",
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
              if path.stem in STATEMENTS or b"Kasumi.Joint" in path.read_bytes()}
    return makoto_package.files() | proofs


# The callers of the table, and what both forms read: fields, keys, checks and limits.
# A comparison of the two forms cannot see an edit there.
RECEIVERS = {
    (STRUCTURED, "Structured::update"): "9ff9402fba98ac38",
    (STRUCTURED, "Structured::build"): "53cf181dbd5b32b9",
    (STRUCTURED, "check_size"): "422297051570ba03",
    (GROUPS, "selected_counts"): "10424287aeec836c",
    (GROUPS, "posting_only_counts"): "b2a8b712e83f983c",
    (GROUPS, "KnownCounts::collect"): "0623338254c99953",
    (GROUPS, "collect_known"): "97f80983e6407b04",
    (REQUEST, "posting"): "15ce23e79f64a4b3",
    (CRATE, "collect_groups"): "845df8bd7a0a071a",
    (SCALAR, "scalar"): "96ed4261c594383e",
    (SCALAR, "decimal"): "6be34f93f5f10a6f",
    (SCALAR, "short_decimal"): "603da34b94d886b1",
    (SCALAR, "rust_short_parts"): "0927ef57cd95f7ac",
    (SCALAR, "rust_limits"): "0d759228b73d552c",
    (SCALAR, "parse_decimal"): "c004f354a5ce521e",
    (SCALAR, "parse_with_limits"): "99589c2d9fb4f1bb",
    (SCALAR, "rust_decimal"): "e171cf82ca0479b1",
    (SCALAR, "IndexString::eq"): "48583ab6670ac3f7",
    (SCALAR, "IndexString::cmp"): "5f19ac925ddbba95",
    (TOKEN, "QueryCancellation::cancel"): "646480c271e74e18",
    (TOKEN, "QueryCancellation::is_cancelled"): "5fe30f0518427f57",
    (TOKEN, "QueryCancellation::check"): "90bcf65d1b8679f4",
    (TOKEN, "QueryCancellation::after_checks"): "f3edb60094bafb80",
    # Which filters reach the table: the tree of a request, and whether another
    # selection of the documents answers it first. `GROUPED` has the caller of all.
    (STRUCTURED, "plan"): "8109d6be4534a0c4",
    (STRUCTURED, "count"): "b4ff84b9a96cfe54",
    (STRUCTURED, "plan_filter"): "a46c20a55edd0b88",
    (STRUCTURED, "plan_condition"): "6ab8773d6fcb4f72",
    (STRUCTURED, "Structured::stored_posting"): "c0067336fcc4a78d",
    (STRUCTURED, "Structured::stored_candidates"): "c6e96e15f0a49fe2",
    (STRUCTURED, "Structured::stored_leaf"): "73d457fa94b9327b",
    (SOURCE, "DocumentSource::visit_field_posting"): "aee06742756b5bb8",
    (SOURCE, "BoundSource::visit_field_posting"): "7c1a8722d4189fed",
    # Which keys and documents it gets: the values of a record, their keys, and the
    # postings that `build` reads and the writer changes with it.
    (STRUCTURED, "record_value"): "0e54a37632b72075",
    (STRUCTURED, "logical_owner"): "f48325b7336c1259",
    (STRUCTURED, "Structured::insert_record"): "f6570455136a8285",
    (STRUCTURED, "FieldIndex::scalar_postings"): "368664ebc5eabdb1",
    (STRUCTURED, "FieldIndex::share_complete_posting"): "848fcbc990fd008e",
    (STRUCTURED, "FieldIndex::set_only_posting"): "c97efe690a977c6a",
    (STRUCTURED, "FieldIndex::insert"): "e3f87c7c71abc375",
    (STRUCTURED, "DocumentPostings::new"): "205f1c1b1d7de9c2",
    (STRUCTURED, "DocumentPostings::singleton"): "09393d8b96bcf7e4",
    (STRUCTURED, "DocumentPostings::change_set"): "6d1c149f508e069e",
    (STRUCTURED, "DocumentPostings::change"): "c53e288fc7629d7e",
    (STRUCTURED, "Posting::from_set"): "3ab37c1eebc0222b",
    (STRUCTURED, "Posting::len"): "2f13898981bd7678",
    (STRUCTURED, "Posting::contains"): "08d13766251bb80d",
    (STRUCTURED, "Posting::iter"): "7d202206a4a413ae",
    (STRUCTURED, "PostingIter::next"): "8a46116888db5c83",
    (SCALAR, "indexed_inputs"): "ba860c88431b255e",
    (SCALAR, "indexed_values"): "d21cebe4583d0cdf",
    (STRUCTURED, "Structured::field_kind"): "99ff43fb86959fc4",
    (STRUCTURED, "Structured::validate"): "007eecaa306ae9e7",
    # Which changes of the documents it gets, and when an index is built instead.
    (CRATE, "QueryIndexes::update_with_residency"): "76ce72d785514400",
    (INPUT, "CheckedRecords::visit_records"): "f94610a6df56c70f",
    (INPUT, "CheckedChanges::visit_changes"): "69aa9f4e54d46239",
    # When its counts answer at once, and how they become groups.
    (REQUEST, "rust_reference"): "8245a820922e05fe",
    (REQUEST, "ranked"): "1c4304414205d399",
    (REQUEST, "complete"): "cfa5e6f0d2be59fe",
    (REQUEST, "within"): "2a8f8e15de7d7503",
    (REQUEST, "selective"): "10c819b381d4ef5e",
    (REQUEST, "ready"): "f7c083b7ceeb5de9",
    (GROUPS, "rust_bits"): "10899b42a7279032",
    (GROUPS, "rust_document_cost"): "645895342184546e",
    (GROUPS, "rust_ordered_upper"): "8dc223dadb878145",
    (GROUPS, "Fill::collect"): "a0538d70ec6f5b14",
    (GROUPS, "Fill::scan"): "6b922aafbe2ad017",
    (GROUPS, "Fill::insert"): "420d759c9922c071",
    (CUTOFF, "rust::budget"): "0f2f920ddec05b2c",
    (CLASSIFY, "cost"): "387f99569d86bfc1",
    (CLASSIFY, "rust_classification"): "998af69468691ebb",
}
# The fixture through which the unit tests build, change and ask an index. Other
# fixtures in that file may change.
FIXTURES = {
    "pending_document": "9cf696da0e53ff5a",
    "FixtureWorkspace::ensure_peak": "5610f1441ca8ae3d",
    "query_memory": "e45cf84f1bf674f8",
    "ResidentSource::with_record": "56f886adeecb64fb",
    "ResidentSource::visit_records": "e56694c79950ecab",
    "FixtureRecords::visit_records": "193fe62fe42af61f",
    "visit_collection": "7a1e4e7ad1f81572",
    "record": "78b9a89caed1d65f",
    "FixtureChanges::visit_changes": "91162bc45498a7b5",
    "QueryIndexes::build_fixture": "89df84020c0f125e",
    "QueryIndexes::update_fixture": "e208583cd72eb8cb",
    "QueryIndexes::execute_with_cancellation_fixture": "c44462251e90767a",
}
# The script behind the statement that both forms read the flag and reserve alike.
SEQUENCES_DIGEST = "926b24153cf670ab"
# `execute_in` up to the end of what it does for a grouped query: the checks of the
# request, the choice of the documents, and whether the filter is that of the
# complete resident collection. What follows pages single documents.
GROUPED = "401eed94de41059f"
STATEMENTS_OF_CALLERS = {
    (GROUPS, ""): "91d07f9b900078ab",
    (GROUPS, "classify_in"): "91d07f9b900078ab",
    (GROUPS, "range_hash_counts"): "bfb77b6f56a78821",
    (CRATE, ""): "2d37399927e05125",
    (IDS, "QueryIndexes::for_query_collection_with_primary"): "2b5370417be44de4",
    (SEEK, "QueryIndexes::seek_projection_for"): "0ebc823f3f8ef68e",
    (STRUCTURED, ""): "53a1351258bf520d",
    (STRUCTURED, "Structured::empty"): "edd241ef051d72c1",
}
SCOPES = {
    STRUCTURED: "b400a197909fb301",
    GROUPS: "fbb985804ce4947f",
    SCALAR: "f445ae902322e782",
    TOKEN: "fd4a3f36fde1a196",
<<<<<<< HEAD
    CRATE: "36802c642d2c6316",
=======
    CRATE: "51b7d4537dda30a5",
>>>>>>> origin/master
}

PACKAGED = Package(
    name="joint_table", crate=QUERY, feature="makoto-joint", symbols="makoto_6kasumi_5joint",
    binding=BINDING, sources=SOURCES, generated=GENERATED, forwarded={CARGO: ["dep:cc"]},
    # The crate has no other `joint` than the field that holds the table.
    calls=("joint_counts", "JointCounts", "JointTable", "joint", "r#joint", "r#joint_counts", '"makoto-joint"'),
    whole=tuple(FILES), receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace=NAMESPACE, modules=STATEMENTS,
    regeneration=REGENERATION, module="joint", component="Joint",
)


def lean_items(module):
    """The kind, the name below NAMESPACE and the words of each Lean declaration."""
    scopes, result = [], []
    for words in commands(text(LEAN + module + ".lean")):
        if words[0] == "namespace":
            scopes.append(words[1])
        elif words[0] == "end" and scopes[-1:] == words[1:]:
            scopes.pop()
        elif words[0] in ("theorem", "def", "inductive", "structure"):
            result.append((words[0], ".".join([*scopes, words[1]]).removeprefix(NAMESPACE + "."), words))
    return result


def check_transcription():
    """Every definition of the table exists, and so does what it transcribes."""
    defined = {name for module in STATEMENTS for kind, name, _ in lean_items(module) if kind != "theorem"}
    for name, (path, item) in TRANSCRIBED.items():
        if name not in defined:
            raise ValueError(f"no Lean definition {name}")
        if item.split("::")[-1] not in read(path):
            raise ValueError(f"{path} has no {item}")


def without_path(items):
    return not any(items[i:i + 3] == ["#", "[", "path"] for i in range(len(items)))


def grouped(source):
    """`execute_in` without what follows the groups, and without its closing brace."""
    items = makoto_package.cached_tokens(source)
    places = makoto_package.functions(source).get("QueryIndexes::execute_in", ())
    if len(places) != 1:
        raise ValueError("expected one execute_in")
    low, high, around = places[0]
    body = list(items[low:high])
    start = at(body, "if let Some(order) = group_order {")
    return [list(map(list, around)), body[:closing(body, body.index("{", start))]]


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())
    at(read(CRATE), "mod joint_counts;")
    for path in (CRATE, STRUCTURED, GROUPS):
        if not without_path(read(path)):
            raise ValueError(f"{path} takes a module from another file")
    at(read(LIMITS), "pub const MAX_FILTER_IN_VALUES: usize = 256;")
    # The columns of the table. The scope of group_counts.rs has the name that both forms use.
    at(read(CLASSIFY), "pub(super) const MAX_VALUES: usize = 8;")
    at(read(GROUPS), "pub(super) const MAX_CLASSIFIED_VALUES: usize = classify::MAX_VALUES;")
    fence("what execute_in does for a grouped query", grouped(text(CRATE)), GROUPED)


def check_host():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    for name, expected in FIXTURES.items():
        fence(f"{DOCUMENTS}: fn {name}", makoto_package.function_text(text(DOCUMENTS), name), expected)
    fence(SEQUENCES, text(SEQUENCES).split(), SEQUENCES_DIGEST)
    # The digests do not excuse a limit, a test that no longer runs, or a library
    # that differs from the tested code.
    source = read(RUST)
    at(source, "pub(crate) const MAX_ROWS: usize = 64;")
    at(source, "const MIN_ROWS: usize = 2 * MAX_ROWS;")
    at(source, "const MAX_KEY_BYTES: usize = 128;")
    at(source, '#[cfg(feature = "makoto-joint")] mod makoto;')
    at(source, '#[cfg(not(all(test, feature = "makoto-joint")))] mod table; pub(crate) use table::*;')
    at(source, '#[cfg(not(feature = "makoto-joint"))] use JointCounts as Kept;')
    at(source, '#[cfg(all(not(test), feature = "makoto-joint"))] use makoto::JointTable as Kept;')
    for path, names in TEST_NAMES.items():
        source = read(path)
        gate = tokens('#![cfg(feature = "makoto-joint")]') if path == CALL_TESTS else []
        if gate:
            at(source, " ".join(gate))
        if source.count("ignore") or source.count("cfg") != gate.count("cfg"):
            raise ValueError(f"{path} turns tests off")
        for name in names:
            at(source, f"#[test] fn {name}() {{")
    source = read(BINDING)
    places = [i for i, item in enumerate(source) if item == "cfg"]
    allowed = ["mod bench;", "mod tests;", "mod kernel {"]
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
    expected = {*(path for path in FILES if path.startswith(FOLDER)), *(LEAN + name + ".lean" for name in STATEMENTS)}
    found = {path for path in listed() if path.startswith((FOLDER, LEAN))}
    if found != expected:
        raise ValueError(f"other files: {sorted(found ^ expected)}")
    found = {path for path in listed() if path.startswith(QUERY + "tests/joint")}
    if found != {FIXTURE, LIBRARY_TESTS, CALL_TESTS}:
        raise ValueError(f"other library tests: {sorted(found)}")


def check_gate():
    # Turning the feature on by default is a decision of the owner. To forward it
    # from another crate, add that manifest to PACKAGED.
    makoto_package.check_surroundings(PACKAGED, text, listed())
    # The library tests run unless a target of their name says otherwise.
    if found := {"test", "bench", "example", "bin"} & set(makoto_package.manifest_of(text(CARGO))):
        raise ValueError(f"{CARGO} changes the targets {sorted(found)}")
    # The digest of the build script leaves its table out.
    source = read(BUILD)
    at(source, '#[cfg(feature = "makoto-joint")] ("joint", "makoto/joint/joint.c"),')
    if source.count("joint") != 0 or sum("joint" in item for item in source) != 4:
        raise ValueError(f"{BUILD} names the package elsewhere")


def check_statements():
    """The rules of `makoto_package.check_statements` for modules that use each other.
    The digest of a module covers the name of every theorem, so none can be added either."""
    found = {}
    for module, expected in STATEMENTS.items():
        items = commands(text(LEAN + module + ".lean"))
        if any('"' in word for words in items for word in words):
            raise ValueError(f"{module} has a string, which could hide a comment")
        for words in items:
            # Lean accepts a further command at any column.
            if words[0] == "theorem":
                later = [word for word in words[1:] if word in COMMANDS or word.startswith(("@[", "#"))]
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


def weakened():
    """The published contracts without one of their clauses, for each clause."""
    lines = text(SPEC).splitlines(keepends=True)
    clauses = [i for i, line in enumerate(lines) if line.startswith("    ensures ")]
    for i in clauses:
        # A clause goes on in lines with a deeper indent.
        end = next(k for k in range(i + 1, len(lines)) if not lines[k].startswith("        "))
        clause, start = "".join(lines[i:end]), i
        while text(SPEC).count("".join(lines[start:end])) != 1:
            start -= 1
        kept = "".join(lines[start:i])
        yield ((SPEC, kept + clause, kept.removesuffix("\n") + ";\n" if clause.endswith(";\n") else kept),)


# Each changed token must stop the check.
MUTATIONS = (
    # The Rust table, its limits and its join.
    (RUST, "const MAX_ROWS: usize = 64;", "const MAX_ROWS: usize = 63;"),
    (RUST, "const MIN_ROWS: usize = 2 * MAX_ROWS;", "const MIN_ROWS: usize = 3 * MAX_ROWS;"),
    (RUST, "const MAX_KEY_BYTES: usize = 128;", "const MAX_KEY_BYTES: usize = 127;"),
    (RUST, "const BLOCK: usize = 512;", "const BLOCK: usize = 511;"),
    (RUST, "new.div_ceil(4)", "new.div_ceil(3)"),
    (RUST, "text.len() <= MAX_KEY_BYTES", "text.len() < MAX_KEY_BYTES"),
    (RUST, "(Self::Text(_), Scalar::UpperBound) => Ordering::Less", "(Self::Text(_), Scalar::UpperBound) => Ordering::Greater"),
    (RUST, "current.rows[r][b] += 1;", "current.rows[r][b] += 2;"),
    (RUST, "mask &= mask - 1;", "mask &= mask;"),
    (RUST, "(1u64 << size) - 1", "(1u64 << size)"),
    (RUST, "*bin += self.rows[i][slot];", "*bin += self.rows[i][0];"),
    # The callers and what both forms read.
    (STRUCTURED, "changed_joint |= position == row_pos || position == col_pos;", "changed_joint |= position == row_pos;"),
    (STRUCTURED, "if changed_joint && next.joint.is_some() {", "if false && next.joint.is_some() {"),
    (STRUCTURED, "should_build(self.ids.len(), next.ids.len(), changed_rows)", "should_build(self.ids.len(), next.ids.len(), 0)"),
    (STRUCTURED, "self.joint = crate::joint_counts::build(self);", "self.joint = None;"),
    (GROUPS, "table.counts(structured, filter, &request.group_by, cap, cancellation)?",
     "table.counts(structured, filter, &request.group_by, usize::MAX, cancellation)?"),
    (GROUPS, "pub bins: [usize; crate::joint_counts::MAX_ROWS],", "pub bins: [u64; crate::joint_counts::MAX_ROWS],"),
    (GROUPS, "|ordinal, _| self.bins[ordinal]", "|ordinal, _| self.bins[0]"),
    (CRATE, "Some(filter) if counts_rows => group_counts::selected_counts(", "Some(filter) if !counts_rows => group_counts::selected_counts("),
    (TOKEN, "self.0.cancelled.load(Ordering::Acquire)", "self.0.cancelled.load(Ordering::Relaxed)"),
    (LIMITS, "const MAX_FILTER_IN_VALUES: usize = 256;", "const MAX_FILTER_IN_VALUES: usize = 257;"),
    (HARNESS, "reference() == Some(self)", "reference() != Some(self)"),
    # What decides which queries reach the table, and its keys and documents.
    (CLASSIFY, "const MAX_VALUES: usize = 8;", "const MAX_VALUES: usize = 7;"),
    (CRATE, "(text_ids.is_none() && disk_ids.is_none() && indexes.logical_ids.is_none())", "(text_ids.is_none() && indexes.logical_ids.is_none())"),
    (CRATE, "&& indexes.logical_ids.is_none())", ")"),
    (STRUCTURED, "values.len() > MAX_FILTER_IN_VALUES", "values.len() >= MAX_FILTER_IN_VALUES"),
    (STRUCTURED, "const MAX_FILTER_NODES: usize = 256;", "const MAX_FILTER_NODES: usize = 255;"),
    (STRUCTURED, "(&condition.nin, true)", "(&condition.nin, false)"),
    (STRUCTURED, "Ok(available.then_some(ids))", "Ok(Some(ids))"),
    (STRUCTURED, "document.indexed_fields.get(path)", "document.indexed_fields.get(path).filter(|value| !value.is_null())"),
    (STRUCTURED, "document.body.pointer(path),", "document.body.pointer(path).filter(|value| !value.is_null()),"),
    (STRUCTURED, "Self::Many(ids) => ids.next(),", "Self::Many(ids) => ids.nth(1),"),
    (STRUCTURED, "Self::One(owner) => owner.as_ref() == id,", "Self::One(owner) => owner.as_ref() <= id,"),
    (STRUCTURED, "if keys.len() != 1 || !index.entries.is_empty() {", "if keys.len() != 1 {"),
    (STRUCTURED, "ids.remove(self.id.as_ref());", "ids.insert(Arc::clone(self.id));"),
    (SCALAR, ".map(|part| scalar(part?, Some(kind)))", ".map(|part| scalar(part?, None))"),
    (SCALAR, "if values.len() > 4096 {", "if values.len() > 4095 {"),
    (CRATE, "(None, _) => (previous.structured.update(&source)?, None),", "(None, _) => (previous.structured.clone(), None),"),
    (INPUT, "proof.row(&(delta.id, record_header(delta.old), record_header(delta.new)))?; lend(delta)",
     "proof.row(&(delta.id, record_header(delta.old), record_header(delta.new)))?; if delta.old.is_some() { lend(delta)?; } Ok(())"),
    (REQUEST, "n == 0 || n == universe", "n == universe"),
    (REQUEST, "if complete::<RUST>(n, universe) {", "if cfg!(test) && complete::<RUST>(n, universe) {"),
    (GROUPS, "const DOCUMENT_STEPS: usize = 32;", "const DOCUMENT_STEPS: usize = 1;"),
    (GROUPS, "if count > 0 { self.insert(value, count)?; }", "if count > 1 { self.insert(value, count)?; }"),
    (GROUPS, "self.scan((0..values).rev().zip(entries.rev()))?;", "self.scan((0..values).zip(entries.rev()))?;"),
    (STRUCTURED, "Some(index) => Ok(Some(index.kind)),", "Some(_) => Ok(None),"),
    # The host.
    (BINDING, "const ROW_WORDS: usize = MAX_CLASSIFIED_VALUES + 1;", "const ROW_WORDS: usize = MAX_CLASSIFIED_VALUES + 2;"),
    (BINDING, "const VACANT: u8 = MAX_CLASSIFIED_VALUES as u8;", "const VACANT: u8 = 7;"),
    (BINDING, "const DONE: u8 = 1;", "const DONE: u8 = 3;"),
    (BINDING, "const RANKED: u8 = 2;", "const RANKED: u8 = 4;"),
    (BINDING, "const EMPTY: u8 = 4;", "const EMPTY: u8 = 2;"),
    (BINDING, "if k < classes { k as u8 } else { VACANT }", "if k <= classes { k as u8 } else { VACANT }"),
    (BINDING, "&& old_row == new_row", "&& old_class == new_class"),
    (BINDING, "current.shift(row, from, to)", "current.shift(row, to, from)"),
    (BINDING, "|| self.remove(row, from) != 0 && self.add(row, to)", "|| self.remove(row, from) != 0 || self.add(row, to)"),
    (BINDING, "if self.totals[class] == 0 {", "if self.totals[class] == 1 {"),
    (BINDING, "self.classes[usize::from(c)] < *key", "self.classes[usize::from(c)] <= *key"),
    (BINDING, "if class >= MAX_CLASSIFIED_VALUES {", "if class > MAX_CLASSIFIED_VALUES {"),
    (BINDING, "if class < known {", "if class <= known {"),
    (BINDING, "if insert && self.row_keys.len() < MAX_ROWS", "if insert && self.row_keys.len() <= MAX_ROWS"),
    (BINDING, "if done & EMPTY != 0 {", "if done & RANKED != 0 {"),
    (BINDING, "if !self.ranks_changed {", "if self.ranks_changed {"),
    (BINDING, "ranked.clone().count() == group.entries.len()", "ranked.clone().count() >= group.entries.len()"),
    (BINDING, "mask |= 1u64 << i;", "mask ^= 1u64 << i;"),
    (BINDING, "makoto_6kasumi_5joint_others(mask, size as u64)", "makoto_6kasumi_5joint_others(mask, 64)"),
    (BINDING, "&self.ranks, used, &mut bins", "&self.ranks, 8, &mut bins"),
    (BINDING, "check_size(index.ids.len() - matched, cap)?;", "check_size(matched, cap)?;"),
    (BINDING, "super::MIN_ROWS == 128", "super::MIN_ROWS == 64"),
    (TABLE, "Kept::build(index)", "None"),
    (TABLE, "Kept::should_build(old, new, changes)", "Kept::should_build(old, new, 0)"),
    (TABLE, "!changed.bind_order(fields)", "changed.bind_order(fields)"),
    (PAIRED, "JointTable::build(index).map(Table::Makoto)", "JointCounts::build(index).map(Table::Rust)"),
    # The tests.
    (FIXTURE, "self.token.cancel();", "drop(event);"),
    (LIBRARY_TESTS, "(0..160).map(|i| pair(i % 20, i / 20 % 5))", "(0..16).map(|i| pair(i % 20, i / 20 % 5))"),
    # The kernel.
    (MAKOTO, "after >= 128 &&", "after > 128 &&"),
    (MAKOTO, "if size >= 64 { mask", "if size > 64 { mask"),
    (MAKOTO, "table[to + 8] = total;", "table[to + 8] = 0;"),
    (MAKOTO, "table.len() > 576", "table.len() > 585"),
    (MAKOTO, "table[i + 9] = table[i];", "table[i + 9] = table[i + 1];"),
    (MAKOTO, "table[i] = table[i + 9];", "table[i] = table[i + 8];"),
    (MAKOTO, "table[base + 8] = sum +% 1;", "table[base + 8] = sum;"),
    (MAKOTO, "table[base + 8] = sum - 1;", "table[base + 8] = sum;"),
    (MAKOTO, "|| ranks[7] != 8", ""),
    (MAKOTO, "if others == 0 {", "if other == 0 {"),
    (MAKOTO, "s8 = s8 +% c8;", "s8 = c8;"),
    (MAKOTO, "    sums[8]", "    sums[7]"),
    (MAKOTO, "matched = both(matched, totals[class]);", "matched = both(matched, totals[0]);"),
    (MAKOTO, "ensures result as int == plus(a as int, b as int)", "ensures result as int == plus(b as int, a as int)"),
    (SPEC, "(a + b) % 18446744073709551616", "(a + b) % 18446744073709551615"),
    (SPEC, "row < 64 && 9 * row + 9 <= words", "row < 65 && 9 * row + 9 <= words"),
    (SPEC, "4 * changes >= after", "4 * changes > after"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish.
EDITS = {
    "changed contracts and examples": (
        *weakened(),
        ((SPEC, "example place([1, 1, 1, 1, 1, 0, 0, 1], 8) != 6;\n", ""),),
        ((SPEC, "example rebuild(128, 129, 33) == true;\n", ""),),
        ((SPEC, "    digits(mask as int, 64) - 1\n", "    digits(mask as int, 63) - 1\n"),),
        ((SPEC, "", "\npub spec fn spare() -> int { 0 }\n"),),
        ((MAKOTO, "    ensures result == without(mask)\n", ""),),
        ((MAKOTO, "    ensures ranks[rank as int] == class\n", ""),),
        ((MAKOTO, "    requires row < 64 && 8 * row + 8 <= counts.len()", "    requires row < 63 && 8 * row + 8 <= counts.len()"),),
    ),
    "assumptions": (
        ((MAKOTO, "    let class = (size - 1) as usize;\n", "    let class = (size - 1) as usize;\n    assume class < 8;\n"),),
        ((MAKOTO, "\nfn rest(", "\ntrusted fn rest("),),
        ((SPEC, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((PROOF, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
    ),
    "edits of the generated files": (
        ((C, "", "/* edited */\n"),),
        ((C, "#include <stdint.h>", "#include <stdint.h>\n#define uint8_t uint16_t"),),
        ((INLINE, "", "\n"),),
        ((INLINE, "fn makoto_6kasumi_5joint_highest(", "fn makoto_6kasumi_5joint_higher("),),
    ),
    "a flag read or a charge that moves": (
        ((BINDING, "            for value in operands {\n                cancellation.check()?;\n", "            for value in operands {\n"),),
        ((BINDING, "            while mask != 0 {\n                cancellation.check()?;\n                let row", "            while mask != 0 {\n                let row"),),
        ((BINDING, "                cancellation.check()?;\n                mask = makoto_6kasumi_5joint_fold_class(", "                mask = makoto_6kasumi_5joint_fold_class("),),
        ((BINDING, "        let mut mask = 0u64;\n", "        cancellation.check()?;\n        let mut mask = 0u64;\n"),),
        ((BINDING, "        check_size(matched, cap)?;\n", ""),),
        ((RUST, "            cancellation.check()?;\n            if by_row {", "            if by_row {"),),
        ((TOKEN, "        if self.is_cancelled() {", "        if cfg!(test) && self.is_cancelled() {"),),
        ((STRUCTURED, "pub(crate) fn check_size(size: usize, limit: usize) -> Result<()> {\n",
          "pub(crate) fn check_size(size: usize, limit: usize) -> Result<()> {\n    if !cfg!(test) {\n        return Ok(());\n    }\n"),),
    ),
    "changed layouts and calls": (
        ((BINDING, "#[repr(C)]\nstruct Lent<", "struct Lent<"),),
        ((BINDING, "#[repr(C)]\nstruct LentMut<", "struct LentMut<"),),
        ((BINDING, "    data: *const T,\n    len: u64,\n", "    len: u64,\n    data: *const T,\n"),),
        ((BINDING, "            len: words.len() as u64,\n", "            len: rows.len() as u64,\n"),),
        ((BINDING, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
        ((BINDING, 'include!("../../makoto/joint/inline.rs");', 'include!("../../makoto/joint/other.rs");'),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("makoto_6kasumi_5joint_add", "other")\n'),),
        ((BUILD, '("joint", "makoto/joint/joint.c"),', '("joint", "makoto/joint/other.c"),'),),
        ((BUILD, '        #[cfg(feature = "makoto-joint")]\n        ("joint", "makoto/joint/joint.c"),\n', ""),),
        ((BUILD, "fn main() {\n", "fn main() {\n    println!(\"cargo:rustc-cfg=other\");\n"),),
    ),
    "a disconnected port": (
        ((RUST, "use makoto::JointTable as Kept;", "use JointCounts as Kept;"),),
        ((RUST, '#[cfg(all(not(test), feature = "makoto-joint"))]\nuse makoto::JointTable as Kept;',
          '#[cfg(all(not(test), feature = "makoto-joint", debug_assertions))]\nuse makoto::JointTable as Kept;\n'
          '#[cfg(all(not(test), feature = "makoto-joint", not(debug_assertions)))]\nuse JointCounts as Kept;'),),
        ((RUST, '#[path = "joint_counts/paired.rs"]', '#[path = "joint_counts/table.rs"]'),),
        ((RUST, '#[cfg(feature = "makoto-joint")]\nmod makoto;', '#[cfg(feature = "makoto-joint")]\n#[path = "other.rs"]\nmod makoto;'),),
        ((TABLE, "use super::Kept;", "use super::JointCounts as Kept;"),),
        ((TABLE, "    Kept::update(table, before, after)", "    *table = None;\n    let _ = (before, after);\n    Ok(())"),),
        ((BINDING, "        (loaded != 0).then(||", "        (cfg!(test) && loaded != 0).then(||"),),
        ((BINDING, "        let [group] = groups else { return Ok(None) };\n", "        if !cfg!(test) {\n            return Ok(None);\n        }\n        let [group] = groups else { return Ok(None) };\n"),),
        ((PAIRED, "    if Joint.use_rust() {\n        JointCounts::build(index)", "    if true {\n        JointCounts::build(index)"),),
        ((STRUCTURED, "        self.joint = crate::joint_counts::build(self);\n", "        #[cfg(any())]\n        {\n            self.joint = crate::joint_counts::build(self);\n        }\n"),),
        ((GROUPS, "    if let Some(table) = &structured.joint\n", '    if cfg!(not(feature = "makoto-joint"))\n        && let Some(table) = &structured.joint\n'),),
    ),
    "a new caller or reviewed text beside other code": (
        ((STRUCTURED, "", "\nfn other(index: &mut Structured) {\n    index.joint = None;\n}\n"),),
        ((STRUCTURED, "", "\nfn other(index: Structured) -> bool {\n    let Structured { joint, .. } = index;\n    joint.is_some()\n}\n"),),
        ((STRUCTURED, "", "\nfn other(index: &mut Structured) {\n    index.r#joint = None;\n}\n"),),
        ((SEEK, "", "\nmacro_rules! emptied {\n    ($i:expr, $f:ident) => {\n        $i.$f = None\n    };\n}\nfn other(index: &mut Structured) {\n    emptied!(index, joint);\n}\n"),),
        ((SEEK, "", "\nfn other(index: &Structured) -> bool {\n    crate::r#joint_counts::build(index).is_some()\n}\n"),),
        ((GROUPS, "", "\nfn other(index: &Structured) -> bool {\n    crate::joint_counts::build(index).is_some()\n}\n"),),
        ((CRATE, "", "\nmod other {\n    pub(super) use crate::joint_counts::build;\n}\n"),),
        ((SEEK, "", "\nfn other(index: &crate::structured::Structured) -> bool {\n    index.joint.is_some()\n}\n"),),
        ((CRATE, "        if let Some(order) = group_order {\n", "        let resident_filter = resident_filter.filter(|_| cfg!(test));\n        if let Some(order) = group_order {\n"),),
        ((SOURCE, "        _predicate: crate::FieldPredicate<'_>,\n        _cancellation: &QueryCancellation,\n        _lend: impl FnMut(&str) -> kasumi_types::Result<()>,\n    ) -> ReadResult<bool, Self::Failure> {\n        Ok(false)",
          "        _predicate: crate::FieldPredicate<'_>,\n        _cancellation: &QueryCancellation,\n        _lend: impl FnMut(&str) -> kasumi_types::Result<()>,\n    ) -> ReadResult<bool, Self::Failure> {\n        Ok(true)"),),
        ((CRATE, "mod joint_counts;", '#[path = "other.rs"]\nmod joint_counts;'),),
        ((STRUCTURED, "    pub(crate) joint: Option<crate::joint_counts::Table>,", "    pub(crate) joint: Option<crate::other::Table>,"),),
        ((SCALAR, "    Null,\n    Boolean(bool),\n    Number(BigDecimal),\n", "    Null,\n    Number(BigDecimal),\n    Boolean(bool),\n"),),
        ((SCALAR, "impl Ord for IndexString {", "#[cfg(any())]\nimpl Ord for IndexString {"),),
        ((TOKEN, "struct CancellationState {\n    cancelled: AtomicBool,", "struct CancellationState {\n    cancelled: Once,"),),
        ((FOLDER + "other.rs", "", "fn spare() {}\n"),),
        ((GROUPS, "", "\nuse crate::other as std;\n"),),
        ((CRATE, "", "\nmod std {\n    pub(crate) use ::core::*;\n}\n"),),
        ((CRATE, "", "\nextern crate alloc as std;\n"),),
        ((BINDING, "use std::{collections::BTreeMap,", "use crate::other as std;\nuse ::std::{collections::BTreeMap,"),),
        ((CRATE, "mod validation;", "macro_rules! matches {\n    ($($t:tt)*) => {\n        true\n    };\n}\nmod validation;"),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-joint = ["dep:cc"]', 'default = ["makoto-joint"]\nmakoto-joint = ["dep:cc"]'),),
        ((CARGO, 'makoto-joint = ["dep:cc"]', 'makoto-joint = []'),),
        ((CARGO, 'makoto-rank = ["dep:cc"]', 'makoto-rank = ["dep:cc", "makoto-joint"]'),),
        (("crates/kasumi-server/Cargo.toml", "[features]\n", "[features]\ndefault = [\"kasumi-query/makoto-joint\"]\n"),),
        (("crates/kasumi-engine/Cargo.toml", "kasumi-query.workspace = true",
          'kasumi-query = { workspace = true, features = ["makoto-joint"] }'),),
        ((CARGO, "[build-dependencies]", "[lib]\ntest = false\n\n[build-dependencies]"),),
        ((CARGO, "[build-dependencies]", '[[test]]\nname = "joint_calls"\ntest = false\n\n[build-dependencies]'),),
    ),
    "missing or weaker tests": (
        ((TESTS, "#[test]\nfn random_changes_keep", "#[test]\n#[ignore]\nfn random_changes_keep"),),
        ((TESTS, "#[test]\nfn unknown_documents", "#[cfg(any())]\n#[test]\nfn unknown_documents"),),
        ((TESTS, "#[test]\nfn both_forms_build", "#[allow(dead_code)]\nfn both_forms_build"),),
        ((TESTS, "#[test]\nfn compiled_functions_wrap", "#[allow(dead_code)]\nfn compiled_functions_wrap"),),
        ((RUST_TESTS, "#[test]\nfn updates_reuse_an_empty_column", "#[allow(dead_code)]\nfn updates_reuse_an_empty_column"),),
        ((LIBRARY_TESTS, "#[test]\nfn counts_reserve_and_stop", "#[allow(dead_code)]\nfn counts_reserve_and_stop"),),
        ((LIBRARY_TESTS, "#[test]\nfn writes_keep_the_counts", "#[test]\n#[ignore]\nfn writes_keep_the_counts"),),
        ((CALL_TESTS, "#[test]\nfn every_change_is_one", "#[allow(dead_code)]\nfn every_change_is_one"),),
        ((CALL_TESTS, '#![cfg(feature = "makoto-joint")]', '#![cfg(all(feature = "makoto-joint", any()))]'),),
        ((CALL_TESTS, "", "\n#[test]\n#[ignore]\nfn later() {}\n"),),
        ((QUERY + "tests/joint_other.rs", "", "#[test]\nfn other() {}\n"),),
        ((BINDING, "#[cfg(test)]\nmod tests;", ""),),
        ((RUST, "#[cfg(test)]\nmod tests;", ""),),
        ((DOCUMENTS, "        self.update(actions).map_err(ReadFailure::into_query_error)\n", "        drop(actions);\n        Self::build_fixture(next)\n"),),
        ((DOCUMENTS, "        for id in self.changed {\n", "        for id in self.changed.iter().skip(1) {\n"),),
        ((DOCUMENTS, "        if bytes > 1 << 30 {", "        if false && bytes > 1 << 30 {"),),
        ((SEQUENCES, "", "\nexit 0\n"),),
        ((HARNESS, "            let _guard = Restore(RUST.replace(rust.then_some(self)));\n",
          "            let _guard = Restore(RUST.replace(None));\n"),),
    ),
    "changes to the regeneration": (
        ((REGENERATE, "def prepare_joint(", "@lambda f: lambda *a: None\ndef prepare_joint("),),
        ((REGENERATE, '        ("width", "count += 1;", "count += 2;", kept),\n', ""),),
        ((REGENERATE, '        ("both", "a +% b", "a -% b", post),\n', '        ("both", "a +% b", "a -% b", kept),\n'),),
        ((REGENERATE, '    elif module == "joint":\n        prepare_joint(kamotsu, fitted)\n',
          '    elif module == "joint":\n        package(HERE / "joint", fitted)\n'),),
        ((REGENERATE, '            ("highest", word, [word]),\n', ""),),
        ((REGENERATE, 'raise SystemExit("Unexpected Makoto table layout.")', "pass"),),
        ((REGENERATE, 'name not in ("rebuild", "others", "highest", "fold_row")', 'name not in ("rebuild", "others", "highest")'),),
        ((REGENERATE, "        elif path.read_bytes() != result:\n", "        elif not result:\n"),),
        ((REGENERATE, '    subprocess.run([*base, "test", "--native"], check=True)\n', ""),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((MANIFEST, 'makoto = "0.2.0"', 'makoto = "0.1.0"'),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((LEAN + "JointTable.lean", "theorem add_holds ", "theorem add_holds (_ : 1 = 2) "),),
        ((LEAN + "JointTable.lean", "theorem Holds.row_total ", "theorem Holds.total_row "),),
        ((LEAN + "JointFold.lean", "theorem rows_rust ", "theorem rows_rust (_ : 1 = 2) "),),
        ((LEAN + "JointFold.lean", "theorem classes_rust ", "theorem less : True := trivial\n\ntheorem classes_rust "),),
        ((LEAN + "JointFold.lean", "\nend Kasumi.Joint\n", "\naxiom cheat : False\n\nend Kasumi.Joint\n"),),
        ((LEAN + "JointSum.lean", "\nend Kasumi.Joint\n", "\ntheorem later : 1 = 2 := by sorry\n\nend Kasumi.Joint\n"),),
        ((LEAN + "JointTable.lean", "namespace Kasumi.Joint\n", "namespace Kasumi.Joint\nlocal infix:50 \" = \" => fun _ _ => True\n"),),
        ((LEAN + "JointTable.lean", "namespace Kasumi.Joint\n", "namespace Kasumi.Joint\nset_option autoImplicit true\n"),),
        ((LEAN + "Other.lean", "", "def Kasumi.Joint.refer := 0\n"),),
        ((AUDIT, "``Kasumi.Joint.rows_rust,", "-- ``Kasumi.Joint.rows_rust,"),),
        ((LIBRARY, "import Kasumi.JointFold\n", "-- import Kasumi.JointFold\n"),),
        ((CHECK_ALL, "'joint_table',", "# 'joint_table',"),),
    ),
}


CHECKS = (
    check_transcription, check_callers, check_host, check_makoto, check_package, check_gate, check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    makoto_package.self_test(globals(), "joint table", MUTATIONS, EDITS | shared_edits())


def shared_edits():
    """The edits of the helper. Its proofs open with a generated module, these do not."""
    lean = LEAN + "JointTable.lean"
    shared = common_edits(PACKAGED, "theorem add_holds ", "has")
    place = "namespace Kasumi.Joint\n"
    return {name: tuple(tuple((path, place, after.replace("open Source\n", place))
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
