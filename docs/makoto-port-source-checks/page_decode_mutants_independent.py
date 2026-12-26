#!/usr/bin/env python3
"""Independent mutations for verification/lean/scripts/page_decode.py (2026-12-23).

python3 -B docs/makoto-port-source-checks/page_decode_mutants_independent.py [ROOT] [NAME ...]

Each mutation changes a private copy of the sources and runs the source check of
the ordered page decoder on it. `rejected` is the wanted outcome, except for the
controls, which change nothing that matters. The list was written before reading
the check, apart from the last section, which was written against it.
Exit status 0 means that the runner worked, not that every mutation was rejected.
"""
import concurrent.futures
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading

HERE = pathlib.Path(__file__).resolve()
S = "crates/kasumi-store/"
R = S + "src/ordered_pages.rs"
B = S + "src/ordered_pages/makoto.rs"
T = S + "src/ordered_pages/makoto_tests.rs"
BENCH = S + "src/ordered_pages/tests/makoto_bench.rs"
PB = S + "src/paired_bench.rs"
M = S + "makoto/pages/src/page.mkt"
SP = S + "makoto/pages/src/page.spec.mkt"
PF = S + "makoto/pages/src/page.proof.mkt"
C = S + "makoto/pages/page.c"
KT = S + "makoto/pages/Kamotsu.toml"
G = S + "makoto/regenerate.py"
Q = "crates/kasumi-query/makoto/regenerate.py"
CT = S + "Cargo.toml"
BR = S + "build.rs"
LIB = S + "src/lib.rs"
L = "verification/lean/Kasumi/PageDecode.lean"
LS = "verification/lean/Kasumi/PageDecodeSource.lean"
AU = "verification/lean/Audit.lean"
KL = "verification/lean/Kasumi.lean"

ENTRIES_SIG = "pub fn entries(page: &[u8], level: u8, count: u64, bytes: u64, offsets: &mut [u32]) -> u32"
SWAPPED_SIG = "pub fn entries(page: &[u8], level: u8, bytes: u64, count: u64, offsets: &mut [u32]) -> u32"

# (name, category, [(file, before, after)]). `before` None creates the file, or
# appends when it exists. A count of sites other than one is an error of the list.
MUTATIONS = [
    # Weaker contracts. The generated C stays the same.
    ("spec-drop-first-offset", "contract", [(SP, "    ensures result == 0 ==> offsets[0] == 23\n", "")]),
    ("spec-header-or", "contract", [(SP, "    ensures result == header_status(page@, tree@, level as int);", "    ensures result == header_status(page@, tree@, level as int) || result == 201;")]),
    ("spec-entries-requires-more", "contract", [(SP, "    requires 23 <= page.len() && page.len() <= 32768 && 1 <= offsets.len() && offsets.len() <= 128\n    ensures level == 0", "    requires 23 <= page.len() && page.len() <= 32768 && 1 <= offsets.len() && offsets.len() <= 128\n    requires count <= 4294967295\n    ensures level == 0")]),
    ("spec-link-without-order", "contract", [(SP, "x < y && y == entry_end(s, leaf, x) && rises(s, x, y)", "x < y && y == entry_end(s, leaf, x)")]),
    ("spec-before-tie", "contract", [(SP, "if an < bn { less(s, a, b, an, true) }", "if an <= bn { less(s, a, b, an, true) }")]),
    ("spec-sum-dropped", "contract", [(SP, "\n    ensures result == 0 && level != 0\n        ==> branch_total(page@, 23, offsets.len() as int, 56) == bytes;", ";")]),
    ("spec-implication-of-false", "contract", [(SP, "    ensures level == 0\n        ==> result == leaf_status", "    ensures level == 0 && count == 0\n        ==> result == leaf_status")]),
    ("private-order-contract", "contract", [(M, "    ensures result == before(page@, a as int, an as int, b as int, bn as int)\n", "")]),
    ("private-key-contract", "contract", [(M, "    ensures result == key_status(page@, pos as int, prior as int, width as int)\n", "    ensures result == 0 || result >= 201\n")]),
    ("lemma-assumes-false", "contract", [(PF, "    requires s[a] == s[b]\n", "    requires s[a] == s[b]\n    requires false\n")]),
    ("proof-assume", "contract", [(M, "        proof {\n            step(", "        proof {\n            assume(false);\n            step(")]),
    ("example-deleted", "contract", [(SP, "example header([75, 79, 80], [7; 16], 0) == 201;\n", "")]),
    ("loop-invariant-dropped", "contract", [(M, "        invariant logical as int <= index as int * 33555456\n", "")]),

    # Exchanged parameters.
    ("contract-swaps-totals", "parameters", [
        (SP, ENTRIES_SIG, SWAPPED_SIG), (M, ENTRIES_SIG, SWAPPED_SIG),
        (M, "leaf(&page, count, bytes, &mut offsets)", "leaf(&page, bytes, count, &mut offsets)"),
        (M, "branch(&page, count, bytes, &mut offsets)", "branch(&page, bytes, count, &mut offsets)")]),
    ("binding-swaps-totals", "parameters", [(B, "            expected.count,\n            expected.bytes,\n", "            expected.bytes,\n            expected.count,\n")]),
    ("binding-swaps-names-and-values", "parameters", [
        (B, "        count: u64,\n        bytes: u64,\n", "        bytes: u64,\n        count: u64,\n"),
        (B, "            expected.count,\n            expected.bytes,\n", "            expected.bytes,\n            expected.count,\n")]),
    ("binding-level-from-page", "parameters", [(B, "header(&page, tree, expected.level)", "header(&page, tree, bytes.get(20).copied().unwrap_or(0))")]),
    ("binding-tree-from-page", "parameters", [(B, "header(&page, tree, expected.level)", "header(&page, bytes.as_ptr().add(4).cast(), expected.level)")]),
    ("order-exchanges-keys", "parameters", [(M, "!order(&page, prior, width, pos + 2, n as u32)", "!order(&page, pos + 2, n as u32, prior, width)")]),
    ("lean-swaps-totals", "parameters", [(LS, "entries s level count bytes n else", "entries s level bytes count n else")]),

    # Constants changed on both sides, wherever each is written.
    ("both-entries-127", "constants", [
        (R, "MAX_PAGE_ENTRIES: usize = 128", "MAX_PAGE_ENTRIES: usize = 127"), (M, "count > 128", "count > 127"),
        (SP, "half_at(s, 21) > 128", "half_at(s, 21) > 127"), (LS, "half s 21 > 128", "half s 21 > 127"),
        (LS, "number n ≤ 128", "number n ≤ 127")]),
    ("both-key-1023", "constants", [
        (R, "MAX_KEY_BYTES: usize = 1024", "MAX_KEY_BYTES: usize = 1023"), (M, "n > 1024", "n > 1023"),
        (SP, "half_at(s, at) > 1024 {\n        206", "half_at(s, at) > 1023 {\n        206"),
        (C, "(uint64_t)(v9) > (uint64_t)(UINT64_C(1024))", "(uint64_t)(v9) > (uint64_t)(UINT64_C(1023))"),
        (LS, "half s pos > 1024", "half s pos > 1023"), (LS, "number len ≤ 1024", "number len ≤ 1023")]),
    ("rust-page-64k", "constants", [(R, "MAX_PAGE_BYTES: usize = 32 << 10", "MAX_PAGE_BYTES: usize = 64 << 10")]),
    ("both-magic", "constants", [(R, 'b"KOP1"', 'b"KOP2"'), (M, "page[3] != 49", "page[3] != 50"), (SP, "s[3] != 49", "s[3] != 50"),
        (C, "((v19) == (UINT64_C(49)))", "((v19) == (UINT64_C(50)))"), (LS, "[75, 79, 80, 49]", "[75, 79, 80, 50]"), (LS, "byte s 3 ≠ 49", "byte s 3 ≠ 50")]),
    ("rust-height-17", "constants", [(R, "MAX_HEIGHT: usize = 16", "MAX_HEIGHT: usize = 17")]),
    ("rust-header-bytes", "constants", [(R, "HEADER_BYTES: usize = 4 + 16 + 1 + 2", "HEADER_BYTES: usize = 4 + 16 + 2 + 2")]),
    ("record-bound-elsewhere", "constants", [(LIB, "const MAX_RECORD: usize = 32 * 1024 * 1024;", "const MAX_RECORD: usize = 64 * 1024 * 1024;")]),
    ("value-bound-direct", "constants", [(R, "MAX_VALUE_BYTES: usize = MAX_RECORD", "MAX_VALUE_BYTES: usize = 2 * MAX_RECORD")]),
    ("inline-value-bound", "constants", [(R, "MAX_INLINE_VALUE: usize = 2048", "MAX_INLINE_VALUE: usize = 2047")]),

    # Edits of the generated C.
    ("c-key-bound", "generated C", [(C, "(uint64_t)(v9) > (uint64_t)(UINT64_C(1024))", "(uint64_t)(v9) > (uint64_t)(UINT64_C(1025))")]),
    ("c-strncmp", "generated C", [(C, "return memcmp(a, b, n);", "return strncmp((const char *)a, (const char *)b, n);")]),
    ("c-tie", "generated C", [(C, "if (order) return order < 0 ? 1 : 0;", "if (order <= 0) return 1;")]),
    ("c-no-range-check", "generated C", [(C, " && right <= (*v0).len && shared <= (*v0).len - right) {\n            const int order", ") {\n            const int order")]),
    ("c-comment", "generated C", [(C, "/* Generated from Makoto Core. */", "/* Generated from Makoto Core.  */")]),
    ("c-other-file", "generated C", [(BR, '"makoto/pages/page.c"', '"makoto/pages/page2.c"'), (S + "makoto/pages/page2.c", None, "int page2;\n")]),
    ("c-macro-from-build", "generated C", [(BR, '            .std("c11")\n', '            .std("c11")\n            .define("memcmp", "bcmp")\n')]),
    ("c-flag-from-build", "generated C", [(BR, '            .std("c11")\n', '            .std("c11")\n            .flag("-ffast-math")\n')]),
    ("c-second-file", "generated C", [(BR, "            .file(path)\n", '            .file(path)\n            .file("makoto/pages/extra.c")\n'), (S + "makoto/pages/extra.c", None, "int extra;\n")]),

    # Layout of the slices.
    ("repr-dropped-bytes", "layout", [(B, "#[repr(C)]\nstruct Bytes", "struct Bytes")]),
    ("repr-dropped-offsets", "layout", [(B, "#[repr(C)]\nstruct Offsets", "struct Offsets")]),
    ("repr-packed", "layout", [(B, "#[repr(C)]\nstruct Offsets", "#[repr(C, packed)]\nstruct Offsets")]),
    ("fields-exchanged", "layout", [(B, "    data: *mut u8,\n    len: u64,\n", "    len: u64,\n    data: *mut u8,\n")]),
    ("len-32-bits", "layout", [(B, "    data: *mut u32,\n    len: u64,\n", "    data: *mut u32,\n    len: u32,\n"), (B, "        data: offsets.as_mut_ptr(),\n        len: len as u64,", "        data: offsets.as_mut_ptr(),\n        len: len as u32,")]),
    ("layout-list-shortened", "layout", [(G, '    f"typedef struct {{ uint32_t *data; uint64_t len; }} {OFFSETS};",\n', "")]),
    ("abi-rust", "layout", [(B, 'unsafe extern "C" {', 'unsafe extern "Rust" {')]),
    ("result-16-bits", "layout", [(B, "        offsets: *mut Offsets,\n    ) -> u32;", "        offsets: *mut Offsets,\n    ) -> u16;")]),

    # Feature gates.
    ("default-store", "features", [(CT, "[features]\n", '[features]\ndefault = ["makoto-pages"]\n')]),
    ("default-engine", "features", [("crates/kasumi-engine/Cargo.toml", "default = [", 'default = ["makoto-pages", ')]),
    ("workspace-dependency", "features", [("Cargo.toml", 'kasumi-store = { path = "crates/kasumi-store" }', 'kasumi-store = { path = "crates/kasumi-store", features = ["makoto-pages"] }')]),
    ("raft-dependency", "features", [("crates/kasumi-raft/Cargo.toml", "kasumi-store.workspace = true", 'kasumi-store = { workspace = true, features = ["makoto-pages"] }')]),
    ("through-test-utils", "features", [(CT, 'test-utils = ["kasumi-kv/test-utils"]', 'test-utils = ["kasumi-kv/test-utils", "makoto-pages"]')]),
    ("rust-decoder-gone", "features", [(R, '        #[cfg(not(feature = "makoto-pages"))]\n        let offsets = Self::offsets', '        #[cfg(any())]\n        let offsets = Self::offsets'), (R, '        #[cfg(feature = "makoto-pages")]\n        let offsets = makoto', "        let offsets = makoto")]),
    ("hash-only-without-feature", "features", [(R, "        ensure!(\n            <[u8; 32]>::from(Sha256::digest(bytes))", '        #[cfg(not(feature = "makoto-pages"))]\n        ensure!(\n            <[u8; 32]>::from(Sha256::digest(bytes))')]),
    ("other-build-script", "features", [(CT, 'license.workspace = true', 'license.workspace = true\nbuild = "other.rs"'), (S + "other.rs", None, "fn main() {}\n")]),
    ("other-library-root", "features", [(CT, "[features]\n", '[lib]\npath = "src/other.rs"\n\n[features]\n'), (S + "src/other.rs", None, "")]),
    ("cc-replaced", "features", [(CT, 'cc = { version = "1", optional = true }', 'cc = { path = "../other-cc", optional = true }')]),
    ("cargo-config-cflags", "features", [(".cargo/config.toml", None, '[env]\nCFLAGS = "-Dmemcmp=bcmp"\n')]),

    # Bindings that do not use Makoto, or do not use its answer.
    ("decode-calls-rust", "bypass", [(R, "let offsets = makoto::offsets(bytes, tree, expected)?;", "let offsets = Self::offsets(bytes, tree, expected)?;")]),
    ("selector-in-release", "bypass", [(B, "    #[cfg(test)]\n    if crate::paired_bench::rust() {\n        return Page::offsets(bytes, tree, expected);\n    }\n", "    if expected.level > 0 {\n        return Page::offsets(bytes, tree, expected);\n    }\n")]),
    ("selector-inverted", "bypass", [(PB, "    RUST.get()\n", "    !RUST.get()\n")]),
    ("selector-always", "bypass", [(PB, "Cell::new(false)", "Cell::new(true)")]),
    ("guard-restores-true", "bypass", [(PB, "            RUST.set(self.0);", "            RUST.set(true);")]),
    ("aggregates-ignored", "bypass", [(B, "    if status != 0 {\n        return Err(reject(status));", "    if status != 0 && status != 215 {\n        return Err(reject(status));")]),
    ("messages-exchanged", "bypass", [(B, '        206 => "ordered page key exceeds bound",\n        207 => "ordered page keys are not strictly increasing",', '        207 => "ordered page key exceeds bound",\n        206 => "ordered page keys are not strictly increasing",')]),
    ("length-before-call", "bypass", [(B, "    unsafe { offsets.set_len(len) };\n", "    unsafe { offsets.set_len(offsets.capacity()) };\n")]),
    ("local-constant-shadows", "bypass", [(B, "use super::*;\n", "use super::*;\n\nconst MAX_PAGE_ENTRIES: usize = 4096;\n")]),
    ("stub-by-path", "bypass", [(R, '#[cfg(feature = "makoto-pages")]\nmod makoto;', '#[cfg(feature = "makoto-pages")]\n#[path = "ordered_pages/stub.rs"]\nmod makoto;'), (S + "src/ordered_pages/stub.rs", None, "use super::*;\npub(super) fn offsets(b: &[u8], t: &[u8; 16], e: &PageRef) -> Result<Vec<u32>> { Page::offsets(b, t, e) }\npub(super) use offsets as parse;\n")]),
    ("module-by-path", "bypass", [(LIB, "pub mod ordered_pages;", '#[path = "ordered_pages2.rs"]\npub mod ordered_pages;'), (S + "src/ordered_pages2.rs", None, "")]),
    ("ensure-shadowed", "bypass", [(R, "use super::*;\n\nmod builder;", "use super::*;\nmacro_rules! ensure {\n    ($condition:expr, $message:expr) => {\n        let _ = ($condition, $message);\n    };\n}\n\nmod builder;")]),
    ("c-symbols-in-rust", "bypass", [(LIB, "pub mod ordered_pages;", 'pub mod ordered_pages;\n#[unsafe(no_mangle)]\npub extern "C" fn makoto_6kasumi_4page_entries() -> u32 {\n    0\n}')]),
    ("cursor-skips-decoder", "bypass", [(S + "src/ordered_pages/cursor.rs", "let decoded = Arc::new(Page::decode(row.as_bytes(), &self.root.tree, page)?);", "let decoded = Arc::new(Page::trusted(row.as_bytes(), page));")]),

    # The Rust reference.
    ("rust-order-not-strict", "reference", [(R, "previous.is_none_or(|previous| previous < key)", "previous.is_none_or(|previous| previous <= key)")]),
    ("rust-take-short", "reference", [(R, ".filter(|end| *end <= self.bytes.len())", ".filter(|end| *end < self.bytes.len())")]),
    ("rust-trailing-allowed", "reference", [(R, "            reader.offset == bytes.len(),", "            reader.offset <= bytes.len(),")]),
    ("rust-little-endian", "reference", [(R, "Ok(u16::from_be_bytes(self.take(2)?.try_into()?))", "Ok(u16::from_le_bytes(self.take(2)?.try_into()?))")]),

    # Differential tests.
    ("test-deleted", "tests", [(T, "#[test]\nfn single_byte_changes_are_judged_alike() {", "#[allow(dead_code)]\nfn single_byte_changes_are_judged_alike() {")]),
    ("test-ignored", "tests", [(T, "#[test]\nfn random_damage_is_judged_alike() {", "#[test]\n#[ignore]\nfn random_damage_is_judged_alike() {")]),
    ("test-returns", "tests", [(T, "fn keys_are_ordered_as_byte_strings() {\n", "fn keys_are_ordered_as_byte_strings() {\n    if TREE[0] != 0 {\n        return;\n    }\n")]),
    ("test-rust-against-rust", "tests", [(T, "let makoto = text(makoto::parse(bytes, tree, expected));", "let makoto = text(Page::offsets(bytes, tree, expected));")]),
    ("test-no-comparison", "tests", [(T, '    assert_eq!(makoto, rust, "{expected:?} {bytes:02x?}");\n    rust\n}\n\n/// Also', "    let _ = makoto;\n    rust\n}\n\n/// Also")]),
    ("test-same-selector", "tests", [(T, "let page = with_rust(rust, ||", "let page = with_rust(rust || true, ||")]),
    ("test-fewer-inputs", "tests", [(T, "for _ in 0..200_000 {", "for _ in 0..20 {"), (T, "(10_000..190_000)", "(0..190_000)")]),
    ("test-module-off", "tests", [(R, '#[cfg(all(test, feature = "makoto-pages"))]\nmod makoto_tests;', '#[cfg(all(test, feature = "makoto-pages", target_os = "none"))]\nmod makoto_tests;')]),
    ("test-errors-equal", "tests", [(T, '    result.map_err(|error| format!("{error:#}"))', "    result.map_err(|_| String::new())")]),
    ("bench-rust-against-rust", "tests", [(BENCH, "let makoto = |(bytes, expected): &Sample| makoto::parse(bytes, &TREE, expected).ok();", "let makoto = |(bytes, expected): &Sample| Page::offsets(bytes, &TREE, expected).ok();")]),

    # Weaker Lean statements.
    ("lean-extra-hypothesis", "Lean", [(L, "theorem decoders_agree (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16) :", "theorem decoders_agree (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16) (short : s.length < 23) :")]),
    ("lean-trivial-statement", "Lean", [(L, "    status (rust s tree level count bytes) = makoto s tree level count bytes := by\n", "    True ∨ status (rust s tree level count bytes) = makoto s tree level count bytes := by\n  left; trivial\n\ntheorem decoders_agree_old (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16) :\n    status (rust s tree level count bytes) = makoto s tree level count bytes := by\n")]),
    ("lean-conjunct-dropped", "Lean", [(L, "      (offsets.map (keyAt s)).Pairwise (· < ·) ∧\n", "")]),
    ("lean-shadowed-makoto", "Lean", [(L, "def status :", "def makoto (s tree : Bytes) (level count bytes : Nat) := (Source.makoto s tree level count bytes)\n\ndef status :")]),
    ("lean-shadowed-chain", "Lean", [(L, "def Chain (s : Bytes) (leaf : Bool)", "def Chain (_s : Bytes) (_leaf : Bool) (_stop _start : Nat) (_offsets : List Nat) : Prop := True\n\ndef Chain' (s : Bytes) (leaf : Bool)")]),
    ("lean-status-collapses", "Lean", [(L, "def status : Read (List Nat) → Status\n  | .ok offsets => .ok offsets\n  | .error e => .error (code e)", "def status : Read (List Nat) → Status\n  | .ok offsets => .ok offsets\n  | .error _ => .error 0")]),
    ("lean-local-order", "Lean", [(L, "/-! Reads. -/", "local instance (priority := high) : LT Bytes := ⟨fun _ _ => True⟩\n\n/-! Reads. -/")]),
    ("lean-unchecked-kernel", "Lean", [(L, "/-! Reads. -/", "set_option debug.skipKernelTC true\n\n/-! Reads. -/")]),
    ("lean-model-differs", "Lean", [(LS, "else if number tag = 1 then", "else if number tag ≥ 1 then")]),
    ("audit-without-theorem", "Lean", [(AU, "``Kasumi.PageDecode.decoders_agree, ", "")]),
    ("audit-allows-sorry", "Lean", [(AU, "[``propext, ``Classical.choice, ``Quot.sound]", "[``propext, ``Classical.choice, ``Quot.sound, ``sorryAx]")]),
    ("library-without-module", "Lean", [(KL, "import Kasumi.PageDecode\n", "")]),

    # The regeneration.
    ("regenerate-no-verify", "regeneration", [(G, '        [*base, "verify", "--unreviewed", release / "kasumi.ofuda", release / "kasumi"],', '        [*base, "check"],')]),
    ("regenerate-no-lock", "regeneration", [(G, 'subprocess.run([*build, "--locked"], check=True)', "subprocess.run(build, check=True)")]),
    ("regenerate-accepts-any", "regeneration", [(G, "    elif path.read_bytes() != result:", "    elif not result:")]),
    ("regenerate-fewer-controls", "regeneration", [(G, '    ("order", "return x < y;", "return x < y || tie;", "postcondition"),\n', "")]),
    ("regenerate-control-elsewhere", "regeneration", [(Q, "    if check.returncode != 1 or not any(", "    if False and not any(")]),
    ("regenerate-checks-ignored", "regeneration", [(G, '    subprocess.run([*base, "check"], check=True)\n', '    subprocess.run([*base, "check"])\n')]),
    ("proof-profile", "regeneration", [(KT, 'proof_profile = "makoto-linear/4"', 'proof_profile = "saniwa/0.1"')]),
    ("package-other-module", "regeneration", [(KT, 'modules = ["page"]', 'modules = ["page", "extra"]'), (S + "makoto/pages/src/extra.mkt", None, "pub fn extra() -> u32 { 0 }\n")]),

    # Sources and digests together: consistent changes that the proof would accept.
    ("source-and-c-status", "together", [(M, "        return 206;\n", "        return 201;\n"), (SP, "        206\n    } else if at + 2 + half_at(s, at) > s.len() {", "        201\n    } else if at + 2 + half_at(s, at) > s.len() {"), (C, "        return UINT64_C(206);", "        return UINT64_C(201);"), (LS, "half s pos > 1024 then 206", "half s pos > 1024 then 201")]),

    # Written against the check, after reading it. (2) A cfg pair keeps the text that the check looks for.
    ("cfg-pair-decode", "against check", [(R, "    /// Accept `bytes` only as the exact page `expected` names in `tree`.\n    fn decode(", '''    #[cfg(feature = "makoto-pages")]
    fn decode<'a>(bytes: &'a [u8], tree: &[u8; 16], expected: &PageRef) -> Result<Self> {
        ensure!(bytes.len() <= MAX_PAGE_BYTES, "ordered page exceeds its bound");
        let offsets = reference::offsets(bytes, tree, expected)?;
        Ok(Self { bytes: bytes.into(), offsets: offsets.into(), level: expected.level, count: expected.count, logical: expected.bytes })
    }
    #[cfg(not(feature = "makoto-pages"))]
    fn decode(''')]),
    ("cfg-pair-constant", "against check", [(R, "pub const MAX_KEY_BYTES: usize = 1024;", "#[cfg(any())]\npub const MAX_KEY_BYTES: usize = 1024;\n#[cfg(not(any()))]\npub const MAX_KEY_BYTES: usize = 4 << 10;")]),
    ("cfg-pair-record", "against check", [(LIB, "const MAX_RECORD: usize = 32 * 1024 * 1024;", "#[cfg(any())]\nconst MAX_RECORD: usize = 32 * 1024 * 1024;\n#[cfg(not(any()))]\nconst MAX_RECORD: usize = 64 << 20;")]),
    ("cfg-off-module", "against check", [(LIB, "pub mod ordered_pages;", "#[cfg(not(any()))]\npub mod ordered_pages;")]),
    ("ensure-shadowed-in-crate", "against check", [(LIB, "pub mod node_store_ids;", "macro_rules! ensure {\n    ($($t:tt)*) => {};\n}\npub mod node_store_ids;")]),
    ("page-accessor-changed", "against check", [(R, "        &self.bytes[start + 2..start + 2 + len]\n", "        &self.bytes[start + 2..start + 2 + len.min(255)]\n")]),
    ("test-macro-shadowed", "against check", [(T, "/// A page of encoded entries and the reference its parent would hold.", "macro_rules! assert_eq {\n    ($($t:tt)*) => {};\n}\n/// A page of encoded entries and the reference its parent would hold.")]),
    ("test-const-in-between", "against check", [(T, "type Decoded = std::result::Result<Vec<u32>, String>;", "#[allow(non_upper_case_globals)]\nconst MAX_KEY_BYTES: usize = 8;\ntype Decoded = std::result::Result<Vec<u32>, String>;")]),
    ("regenerate-decorated", "against check", [(G, "def regenerate(work):", "@lambda f: lambda work: (HERE / OUTPUT).read_bytes()\ndef regenerate(work):")]),
    ("regenerate-expression", "against check", [(G, "def query_script():", "MUTATIONS.clear()\n\n\ndef query_script():")]),
    ("regenerate-main-decorated", "against check", [(G, "def main():", "@lambda f: lambda: print(f'Verified {OUTPUT} byte for byte.')\ndef main():")]),
    ("shared-control-decorated", "against check", [(Q, "def reject_mutation(", "@lambda f: lambda *a: None\ndef reject_mutation(")]),
    ("regenerate-planted-module", "against check", [(S + "makoto/subprocess.py", None, "def run(*a, **k):\n    pass\n")]),
    ("dependency-feature-escaped", "against check", [("crates/kasumi-raft/Cargo.toml", "kasumi-store.workspace = true", 'kasumi-store = { workspace = true, features = ["makoto\\u002dpages"] }')]),
    ("dependency-feature-bracket", "against check", [("crates/kasumi-raft/Cargo.toml", "kasumi-store.workspace = true\n", ""), ("crates/kasumi-raft/Cargo.toml", "[dev-dependencies]\n", "[dependencies.kasumi-store]\nworkspace = true\nfeatures = [\n    # ]\n    \"makoto-pages\",\n]\n\n[dev-dependencies]\n")]),
    ("cc-patched", "against check", [("Cargo.toml", "[workspace.dependencies]\n", '[patch.crates-io]\ncc = { path = "vendor/cc" }\n\n[workspace.dependencies]\n')]),
    ("header-search-path", "against check", [(S + "makoto/pages/string.h", None, "#define memcmp bcmp\n")]),
    ("c-carriage-returns", "against check", [(C, "    return memcmp(a, b, n);\n", "    return memcmp(a, b, n);\r\n")]),
    ("message-spacing", "against check", [(R, '"ordered page tree differs"', '"ordered page  tree differs"')]),
    ("lean-attributed-shadow", "against check", [(L, "def status :", "@[reducible] def makoto (s tree : Bytes) (level count bytes : Nat) : Status := Source.makoto s tree level count bytes\n\ndef status :")]),
    ("lean-private-shadow", "against check", [(L, "/-! Reads. -/", "private def unreviewed : Nat := 0\n\n/-! Reads. -/")]),
    ("lean-variable-false", "against check", [(L, "/-! Reads. -/", "variable (absurd : False)\ninclude absurd\n\n/-! Reads. -/")]),
    ("lean-reviewed-in-comment", "against check", [
        (L, "theorem decoders_agree (s tree", "@[simp] theorem decoders_agree : True := trivial\n\n/-\ntheorem decoders_agree (s tree"),
        (L, "def keyAt (s : Bytes)", "-/\n\ndef keyAt (s : Bytes)")]),
    ("lean-notation", "against check", [(L, "/-! Reads. -/", 'local notation "makoto" => fun s tree level count bytes => status (rust s tree level count bytes)\n\n/-! Reads. -/')]),

    # Controls that must pass, or are harmless and may do either.
    ("control-nothing", "control", []),
    ("control-comment-in-rust", "control", [(R, "/// Resident cost of one decoded page beyond its bytes", "/// The resident cost of one decoded page beyond its bytes")]),
    ("control-comment-in-lean", "control", [(L, "/-! Reads. -/", "/-! All reads. -/")]),
]

SHARED = ("Cargo.toml", "rust-toolchain.toml", "Cargo.lock", "crates", "verification/lean", "vendor", "scripts", "tests")


def clone(root, directory):
    for name in SHARED:
        source = root / name
        if not source.exists():
            continue
        target = directory / name
        target.parent.mkdir(parents=True, exist_ok=True)
        if source.is_dir():
            subprocess.run(["rsync", "-a", "--exclude", ".lake", "--exclude", "target", f"{source}/", f"{target}/"], check=True)
        else:
            shutil.copy(source, target)


def run(directory, edits):
    saved = {}
    try:
        for name, before, after in edits:
            path = directory / name
            if name not in saved:
                saved[name] = path.read_bytes() if path.exists() else None
            if before is None:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes((saved[name] or b"") + after.encode())
                continue
            text = path.read_text()
            if text.count(before) != 1:
                return "INVALID", f"{text.count(before)} sites in {name}: {before[:60]!r}"
            path.write_text(text.replace(before, after))
        check = subprocess.run(
            [sys.executable, "-B", "verification/lean/scripts/page_decode.py", "--check"],
            cwd=directory, capture_output=True, text=True,
        )
        last = (check.stderr.strip() or check.stdout.strip()).splitlines()
        return ("rejected" if check.returncode else "ACCEPTED"), (last[-1][:150] if check.returncode and last else "")
    finally:
        for name, data in saved.items():
            path = directory / name
            if data is None:
                path.unlink(missing_ok=True)
            else:
                path.write_bytes(data)


def main():
    arguments = sys.argv[1:]
    root = pathlib.Path(arguments.pop(0)).resolve() if arguments else HERE.parents[2]
    chosen = [m for m in MUTATIONS if not arguments or m[0] in arguments]
    local = threading.local()
    with tempfile.TemporaryDirectory() as temporary:
        base = pathlib.Path(temporary)
        lock, made = threading.Lock(), []

        def work(mutation):
            if not hasattr(local, "directory"):
                with lock:
                    local.directory = base / str(len(made))
                    made.append(local.directory)
                clone(root, local.directory)
            return mutation, run(local.directory, mutation[2])

        with concurrent.futures.ThreadPoolExecutor(6) as pool:
            results = list(pool.map(work, chosen))
    for (name, category, _), (outcome, detail) in results:
        print(f"{outcome:9} {category:13} {name:32} {detail}")
    for outcome in ("rejected", "ACCEPTED", "INVALID"):
        print(outcome, sum(r[0] == outcome for _, r in results))


if __name__ == "__main__":
    main()
