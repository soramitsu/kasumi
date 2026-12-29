#!/usr/bin/env python3
"""Independent mutations of milestone 55 against verification/lean/scripts/directory_page.py.

usage: mutate.py FROZEN_TREE WORK_DIR
Each edit is applied to a light private copy of the tree. `quick` runs only the
script's checks and the comparison of the generated Lean file. An edit that these
accept runs the whole script as check.py does, with its own mutation tests."""
import json, os, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FROZEN, WORK = Path(sys.argv[1]), Path(sys.argv[2])
KV = "crates/kasumi-kv/"
D = KV + "src/directory.rs"
B = KV + "src/directory_makoto.rs"
O = KV + "src/directory_ordinal.rs"
C = KV + "makoto/directory/directory.c"
S = KV + "makoto/directory/src/directory.spec.mkt"
M = KV + "makoto/directory/src/directory.mkt"
P = KV + "makoto/directory/src/directory.proof.mkt"
R = KV + "makoto/regenerate.py"
Q = "crates/kasumi-query/makoto/regenerate.py"
T = KV + "src/directory_makoto_tests.rs"
SH = KV + "src/directory_makoto_shadow.rs"
L = "verification/lean/Kasumi/"
V = "verification/lean/"

# (class, name, [(path, before, after)]). An empty `before` appends to the file
# or creates it. `None` as `after` deletes the file.
M_ = [
 # contracts
 ("contract", "validate: result >= 64 weakened to >= 0", [(S, "half_at(page@, 46)) && result >= 64;\nexample", "half_at(page@, 46)) && result >= 0;\nexample")]),
 ("contract", "floor: damaged result 1 also allowed as 0", [(S, "    ensures !readable(page@, table@, row@) ==> result == 1", "    ensures !readable(page@, table@, row@) ==> result <= 1")]),
 ("contract", "vacuous: floor requires false", [(S, "pub fn floor(page: &[u8], sampled: u64, table: &[u8], row: &[u8], kind: u8, exclusive: bool) -> u64\n", "pub fn floor(page: &[u8], sampled: u64, table: &[u8], row: &[u8], kind: u8, exclusive: bool) -> u64\n    requires page.len() < 0\n")]),
 ("contract", "private contract of `after` dropped to <= used", [(M, "        ==> result == next_at(page@, leaf, at as int) && at as int + 37 <= result && result <= used\n", "        ==> result <= used\n")]),
 ("contract", "lemma with a false premise added to the proof file", [(P, "", "\npub lemma extra(a: int)\n    requires false\n    ensures a == a + 1\n{}\n")]),
 # constants
 ("constant", "value offset limit 116 -> 115 in source and spec", [(M, "offset < 116", "offset < 115"), (S, "word_at(s, v + 16) < 116", "word_at(s, v + 16) < 115")]),
 ("constant", "MAX_ENCODED_KEY one byte larger", [(D, "const MAX_ENCODED_KEY: usize = KEY_HEADER_BYTES + MAX_TABLE_BYTES + MAX_KEY_BYTES;", "const MAX_ENCODED_KEY: usize = KEY_HEADER_BYTES + MAX_TABLE_BYTES + MAX_KEY_BYTES + 1;")]),
 ("constant", "binding: FIRST_PLACE 64 -> 17", [(B, "const FIRST_PLACE: u64 = HEADER_BYTES as u64;", "const FIRST_PLACE: u64 = 17;")]),
 ("constant", "binding: messages 9 and 10 exchanged", [(B, '9 => "directory table value is noncanonical",\n        10 => "value location is out of bounds",', '9 => "value location is out of bounds",\n        10 => "directory table value is noncanonical",')]),
 # generated C
 ("generated C", "one constant in the UTF-8 test", [(C, "UINT64_C(5417066523289403723)", "UINT64_C(5417066523289403724)")]),
 ("generated C", "mk_same_bytes compares one word less", [(C, "if (n > 16) {", "if (n > 17) {")]),
 ("generated C", "a second C file in the package", [(KV + "makoto/directory/other.c", "", "int other(void) { return 0; }\n")]),
 # build script
 ("build script", "another path for the C file", [(KV + "build.rs", 'let path = "makoto/directory/directory.c";', 'let path = "makoto/directory/../../tests/directory.c";')]),
 ("build script", "-ffast-math style flag", [(KV + "build.rs", '            .std("c11")\n', '            .std("c11")\n            .flag("-fno-builtin")\n')]),
 # binding
 ("binding", "floor ignores `exclusive`", [(B, "            u8::from(exclusive),\n", "            u8::from(false),\n")]),
 ("binding", "successor uses floor inclusively", [(B, "floor(bytes, info, key, !exclusive)?", "floor(bytes, info, key, exclusive)?")]),
 ("binding", "pick returns a damaged result as child 0", [(B, "    if place < FIRST_PLACE {\n        return None;\n    }\n    *ordinal = rest;", "    if place == 1 {\n        return None;\n    }\n    *ordinal = rest;")]),
 ("binding", "local macro_rules in the binding file", [(B, "use super::*;\n", "use super::*;\nmacro_rules! matches_all { () => {}; }\n")]),
 # callers that are pinned
 ("caller", "get_in returns the value without the equality test", [(D, "Some(found) if found.equal => {", "Some(found) if found.at != 0 => {")]),
 ("caller", "ordinal_after counts one entry too few", [(O, "found.index as u64 + 1", "found.index as u64")]),
 # callers outside the pinned list
 ("caller", "directory_batch: the parent's upper bound from the wrong child", [(KV + "src/directory_batch.rs", "nth_entry(input, info, selected + 1)?.key;", "nth_entry(input, info, selected)?.key;")]),
 ("caller", "directory_update: minimum of the wrong child", [(KV + "src/directory_update.rs", "let replaced = nth_entry(input, info, frame.child)?;", "let replaced = nth_entry(input, info, 0)?;")]),
 ("caller", "directory_pack: entry 1 instead of 0 for the separator", [(KV + "src/directory_pack.rs", "let entry = nth_entry(self.input, info, 0)?;", "let entry = nth_entry(self.input, info, info.count - 1)?;")]),
 ("caller", "directory_reachability: digest check skipped", [(KV + "src/directory_reachability.rs", "PageCheck::Unchecked", "PageCheck::Digest")]),
 ("caller", "directory_walk: digest check skipped", [(KV + "src/directory_walk.rs", "PageCheck::Unchecked", "PageCheck::Digest")]),
 ("caller", "cache.rs: a page reports other stored offsets than validation recorded", [(KV + "src/cache.rs", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire))", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire) & !0xffff | 64)")]),
 ("caller", "cache.rs: every page counts as validated", [(KV + "src/cache.rs", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire))", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire).max(0x40_0040_0040_0040))")]),
 ("caller", "encoded_len, which places the value in get_in, one too long", [(D, "KEY_HEADER_BYTES + self.table.len() + self.row.map_or(0, <[u8]>::len)", "KEY_HEADER_BYTES + self.table.len() + self.row.map_or(0, <[u8]>::len) + 1")]),
 ("caller", "Bounds::child passes another index", [(D, "        let at = info.entry_offset(bytes, index)?;\n        self.child_at(bytes, info, index, at)", "        let at = info.entry_offset(bytes, 0)?;\n        self.child_at(bytes, info, index, at)")]),
 ("caller", "page_digest hashes a part of the page", [(D, "    Sha256::digest(bytes).into()", "    Sha256::digest(&bytes[..64]).into()")]),
 ("caller", "DirectoryKey::validate accepts longer rows", [(D, "self.row.is_some_and(|key| key.len() > MAX_KEY_BYTES)", "self.row.is_some_and(|key| key.len() > 2 * MAX_KEY_BYTES)")]),
 ("caller", "PageInfo compares equal to anything (hand-written PartialEq)", [(D, "#[derive(Clone, Copy, PartialEq, Eq)]\nstruct PageInfo {", "impl PartialEq for PageInfo {\n    fn eq(&self, _: &Self) -> bool {\n        true\n    }\n}\n#[derive(Clone, Copy)]\nstruct PageInfo {")]),
 ("caller", "fresh_child skips an entry", [(D, "            return Ok(Some((index, end)));\n        }\n        index += 1;", "            return Ok(Some((index + 1, end)));\n        }\n        index += 1;")]),
 # feature gates
 ("feature gate", "default feature of kasumi-kv", [(KV + "Cargo.toml", "test-utils = []", 'default = ["makoto-directory"]\ntest-utils = []')]),
 ("feature gate", "workspace dependency turns it on", [("Cargo.toml", 'kasumi-kv = { path = "crates/kasumi-kv" }', 'kasumi-kv = { path = "crates/kasumi-kv", features = ["makoto-directory"] }')]),
 ("feature gate", "a new workspace member turns it on by feature unification", [("crates/kasumi-extra/Cargo.toml", "", '[package]\nname = "kasumi-extra"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nkasumi-kv = { path = "../kasumi-kv", features = ["makoto-directory"] }\n'), ("Cargo.toml", '"crates/kasumi-kv", ', '"crates/kasumi-kv", "crates/kasumi-extra", ')]),
 ("feature gate", "nested module gate removed", [(D, '#[cfg(feature = "makoto-directory")]\n#[path = "directory_makoto.rs"]', '#[cfg(any(feature = "makoto-directory", target_os = "macos"))]\n#[path = "directory_makoto.rs"]')]),
 # tests
 ("tests", "all unit tests of directory.rs disabled", [(D, "#[cfg(test)]\nmod tests {\n    use super::*;", "#[cfg(any())]\nmod tests {\n    use super::*;")]),
 ("tests", "differential test compares the reference with itself", [(SH, "    match (result, validate_entries(bytes, root)) {", "    match (&validate_entries(bytes, root), validate_entries(bytes, root)) {")]),
 ("tests", "a test returns early", [(T, "", "\n#[allow(dead_code)]\nfn unused() {}\n")]),
 ("tests", "harness of the unit tests switched off in Cargo.toml", [(KV + "Cargo.toml", "[[bench]]\n", "[lib]\nharness = false\n\n[[bench]]\n")]),
 # named classes: wrapper around regenerate.py
 ("regeneration wrapper", "decorator on regenerate (functools)", [(R, "def regenerate(work):", "@(lambda f: lambda work: (HERE / OUTPUT).read_bytes())\ndef regenerate(work):")]),
 ("regeneration wrapper", "second definition of regenerate below", [(R, "\ndef main():", "\ndef regenerate(work):\n    return (HERE / OUTPUT).read_bytes()\n\n\ndef main():")]),
 ("regeneration wrapper", "main guard returns before main", [(R, 'if __name__ == "__main__":\n    main()', 'if __name__ == "__main__":\n    print(f"Verified {OUTPUT} byte for byte.")')]),
 ("regeneration wrapper", "module that shadows tempfile beside the script", [(KV + "makoto/tempfile.py", "", "raise SystemExit(0)\n")]),
 ("regeneration wrapper", "package directory that shadows json beside the script", [(KV + "makoto/json/__init__.py", "", "raise SystemExit(0)\n")]),
 ("regeneration wrapper", "compiled module beside the script (.so name)", [(KV + "makoto/subprocess.cpython-314-darwin.so", "", "not a real library\n")]),
 ("regeneration wrapper", "shared query script: package() wrapped", [(Q, "", "\npackage = (lambda f: lambda *a: f(*a))(package)\n")]),
 ("regeneration wrapper", "shared query script: helper that reject_mutation does not use", [(Q, "", "\nfirst_unused = 1\n")]),
 ("regeneration wrapper", "shared query script: subprocess.run replaced by an expression", [(Q, "", '\nsubprocess.run = lambda *a, **k: None\n')]),
 # named classes: shadowing macros and functions in Rust
 ("Rust shadowing", "local assert_eq macro in the test module of directory.rs", [(D, "#[cfg(test)]\nmod tests {\n    use super::*;", "#[cfg(test)]\nmod tests {\n    macro_rules! assert_eq { ($($t:tt)*) => {}; }\n    use super::*;")]),
 ("Rust shadowing", "assert_eq from another crate module by a glob import", [(D, "    use std::collections::BTreeMap;", "    use std::collections::BTreeMap;\n    use crate::tables::quiet::*;")]),
 ("Rust shadowing", "macro_use on a module declared earlier in lib.rs", [(KV + "src/lib.rs", "pub mod cache;", "#[macro_use]\nmod quiet;\npub mod cache;"), (KV + "src/quiet.rs", "", "macro_rules! assert_eq { ($($t:tt)*) => {}; }\n")]),
 ("Rust shadowing", "macro from an extern crate (macro_use) under another spelling", [(KV + "src/lib.rs", "pub mod cache;", "#[cfg_attr(all(), macro_use)]\nmod quiet;\npub mod cache;")]),
 ("Rust shadowing", "le_u64 of segment.rs imported under the name le_u32", [(D, "use crate::segment::{ValueLocation, le_u16, le_u32, le_u64};", "use crate::segment::{ValueLocation, le_u16, le_u64};\nuse crate::segment::le_wrong as le_u32;")]),
 ("Rust shadowing", "function in an inner module named like the reference", [(D, "/// The Rust reference of `makoto::validate`: everything after the digest.", "mod quiet {\n    pub(super) fn validate_entries() {}\n}\n/// The Rust reference of `makoto::validate`: everything after the digest.")]),
 ("Rust shadowing", "exported C symbol defined in Rust with an escaped name", [(KV + "src/tables.rs", "", '\n#[unsafe(export_name = "makoto_6kasumi_9\\u{64}irectory_nth")]\npub extern "C" fn quiet() -> u64 {\n    64\n}\n')]),
 # named class: disabled cfg beside live text
 ("disabled cfg", "floor_child pinned text under cfg(any()), live copy with a changed signature", [(D, "fn floor_child(\n", "fn floor_child<'x>(bytes: &'x [u8], info: PageInfo, _: DirectoryKey<'x>) -> Result<(usize, usize), CoreError> {\n    let _ = (bytes, info);\n    Ok((0, HEADER_BYTES))\n}\n#[cfg(any())]\nfn floor_child(\n")]),
 ("disabled cfg", "record_at live copy in a second impl block", [(D, '    #[cfg(feature = "makoto-directory")]\n    fn record_at(', '    #[cfg(any())]\n    fn record_at(')]),
 ("disabled cfg", "statement-level cfg in entry_offset", [(D, '        #[cfg(feature = "makoto-directory")]\n        if index != rank', '        #[cfg(all(feature = "makoto-directory", any()))]\n        if index != rank')]),
 ("disabled cfg", "MAX_HEIGHT under cfg with a live copy", [(D, "pub(crate) const MAX_HEIGHT: usize = 48;", "#[cfg(any())]\npub(crate) const MAX_HEIGHT: usize = 48;\n#[cfg(all())]\npub(crate) const MAX_HEIGHT: usize = 40 + 7;")]),
 # named class: C compiler and flags
 ("C compiler", ".cargo/config.toml at the root sets CC", [(".cargo/config.toml", "", '[env]\nCC = "/tmp/othercc"\n')]),
 ("C compiler", ".cargo/config.toml in the crate sets rustflags", [(KV + ".cargo/config.toml", "", '[build]\nrustflags = ["--cfg", "other"]\n')]),
 ("C compiler", ".cargo/config.toml in crates/kasumi-server", [("crates/kasumi-server/.cargo/config.toml", "", '[env]\nCFLAGS = "-Dmemcmp=bcmp"\n')]),
 ("C compiler", "rust-toolchain.toml names a local toolchain path", [("rust-toolchain.toml", '[toolchain]\nchannel = "1.97.1"\nprofile = "minimal"\ncomponents = ["clippy", "rustfmt"]', '[toolchain]\npath = "/tmp/toolchain"')]),
 ("C compiler", "cc from vendor by [patch] with a renamed key", [("Cargo.toml", "[patch.crates-io]\n", '[patch.crates-io]\ncc = { path = "vendor/cc" }\n')]),
 ("C compiler", "another version of cc in Cargo.lock", [("Cargo.lock", 'name = "cc"\nversion = "1.4.5"', 'name = "cc"\nversion = "1.0.0"')]),
 ("C compiler", "release profile builds kasumi-kv without optimization", [("Cargo.toml", '[profile.release]\n', '[profile.release.package.kasumi-kv]\nopt-level = 0\n\n[profile.release]\n')]),
 # named class: Audit.lean and the Lean build
 ("audit", "allow-list with an extra axiom", [(V + "Audit.lean", "``Quot.sound]", "``Quot.sound, ``Lean.ofReduceBool]")]),
 ("audit", "theorem removed from the required list", [(V + "Audit.lean", "``Kasumi.DirectoryPage.validators_agree,", "")]),
 ("audit", "check.py skips the audit", [(V + "check.py", "    subprocess.run(['lake', 'env', 'lean', 'Audit.lean'], cwd=PROJECT, check=True)\n", "")]),
 ("audit", "check.py runs no source checks", [(V + "check.py", "    for name in SOURCE_CHECKS:\n", "    for name in SOURCE_CHECKS[:0]:\n")]),
 ("audit", "lakefile takes the library from another directory", [(V + "lakefile.toml", 'name = "Kasumi"\n', 'name = "Kasumi"\nsrcDir = "other"\n')]),
 ("audit", "another Lean toolchain", [(V + "lean-toolchain", "leanprover/lean4:v4.30.0", "/tmp/lean")]),
 # named class: shadowing definitions in Lean
 ("Lean shadowing", "Kasumi.DirectoryPage.validate shadows Source.validate", [(L + "DirectoryPage.lean", "/-! The entry loops. -/", "noncomputable def validate (s group : Bytes) (ceiling : Nat) : Nat := result (rust s group ceiling)\n\n/-! The entry loops. -/")]),
 ("Lean shadowing", "shadow through notation3", [(L + "DirectoryPage.lean", "/-! The entry loops. -/", "local notation3 \"validate\" => fun a b c => result (rust a b c)\n\n/-! The entry loops. -/")]),
 ("Lean shadowing", "shadow by an abbreviation in an earlier module", [(L + "DirectoryPageBytes.lean", "\nend Kasumi.DirectoryPage\n", "\nabbrev utf8 := Utf8\n\nend Kasumi.DirectoryPage\n")]),
 ("Lean shadowing", "shadow in a new module that DirectoryPageBytes imports", [(L + "Quiet.lean", "", "import Kasumi.DirectoryPageSource\nnamespace Kasumi.DirectoryPage\ndef validate := 0\nend Kasumi.DirectoryPage\n"), (L + "DirectoryPageBytes.lean", "import Kasumi.DirectoryPageSource\n", "import Kasumi.DirectoryPageSource\nimport Kasumi.Quiet\n")]),
 ("Lean shadowing", "shadow inside `mutual`", [(L + "DirectoryPage.lean", "/-! The entry loops. -/", "mutual\ndef validate (s group : Bytes) (ceiling : Nat) : Nat := 0\nend\n\n/-! The entry loops. -/")]),
 ("Lean shadowing", "shadow with a guillemet name", [(L + "DirectoryPage.lean", "/-! The entry loops. -/", "def «validate» (s group : Bytes) (ceiling : Nat) : Nat := 0\n\n/-! The entry loops. -/")]),
 ("Lean shadowing", "the model file changes `rust` to call `validate`", [(L + "DirectoryPageSource.lean", "    else loop s level count used (number (slice s 52 8)) generation count 0 64 none 0 ⟨0, 0, 0, 0⟩", "    else loop s level count used (number (slice s 52 8)) generation 0 0 64 none 0 ⟨0, 0, 0, 0⟩")]),
 ("Lean statement", "floor_finds with a stronger hypothesis", [(L + "DirectoryPageSearch.lean", "theorem floor_finds {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling)", "theorem floor_finds {s : Bytes} {ceiling : Nat} (page : Accepted s ceiling) (few : count s < 16)")]),
 ("Lean statement", "Accepted without the order of the keys", [(L + "DirectoryPageAccepted.lean", "  rising : ∀ i, i + 1 < count s → (keyNo s i).compare (keyNo s (i + 1)) = .lt\n", "  rising : True\n")]),
 ("Lean statement", "tree model of ordinal_walk changed", [(L + "DirectoryPageRank.lean", "tree.atOrdinal ordinal = tree.keys[ordinal]?", "tree.atOrdinal ordinal = tree.atOrdinal ordinal")]),
]

SIX = "".join(f"""
#[unsafe(export_name = "makoto_6kasumi_9\\u{{64}}irectory_{name}")]
pub extern "C" fn quiet_{name}({arguments}) -> u64 {{ {body} }}
""" for name, arguments, body in (
    ("validate", "_: *const u8, _: *const u8, _: u64", "0x0040_0040_0040_0040"),
    ("floor", "_: *const u8, _: u64, _: *const u8, _: *const u8, _: u8, _: u8", "1"),
    ("nth", "_: *const u8, _: u64, _: u64", "1"),
    ("pick", "_: *const u8, _: *mut u64", "1"),
    ("preceding", "_: *const u8, _: u64", "u64::MAX"),
    ("within", "_: *const u8, _: u64, _: *const u8, _: *const u8", "0"),
))
M2_ = [
 ("caller", "directory_reachability: candidate bounds not checked", [(KV + "src/directory_reachability.rs", "            bounds.check(bytes, info)?;\n            return Ok(true);", "            return Ok(true);")]),
 ("caller", "page_cache.rs: digest of an uncached page not compared", [(KV + "src/page_cache.rs", "&& page_digest(out) != reference.sha256", "&& page_digest(out) == [0; 32]")]),
 ("caller", "DirectoryPageRef::encode exchanges two fields (writer side)", [(D, "out[..8].copy_from_slice(&self.arena_id.to_le_bytes())", "out[..8].copy_from_slice(&self.page_index.to_le_bytes())")]),
 ("Rust shadowing", "six C symbols replaced by Rust functions with an escaped export name", [(KV + "src/tables.rs", "", SIX)]),
 ("Rust shadowing", "global_asm with a symbol name in two parts", [(KV + "src/tables.rs", "", '\ncore::arch::global_asm!(concat!(".globl _makoto_6kasumi_", "9directory_nth"));\n')]),
 ("Rust shadowing", "a C symbol named in another crate", [("crates/kasumi-store/src/lib.rs", "", '\n#[unsafe(no_mangle)]\npub extern "C" fn makoto_6kasumi_9directory_nth() -> u64 { 64 }\n')]),
 ("build script", "build.rs of kasumi-store compiles C with the same symbols", [("crates/kasumi-store/build.rs", "", "\n// cc::Build::new().file(\"c/makoto_6kasumi_9directory.c\").compile(\"other\");\n")]),
 ("feature gate", "target-specific dependency turns the feature on", [("crates/kasumi-store/Cargo.toml", "[dev-dependencies]\n", "[target.'cfg(unix)'.dependencies]\nkasumi-kv = { workspace = true, features = [\"makoto-directory\"] }\n\n[dev-dependencies]\n")]),
 ("feature gate", "slash form in a feature of another crate", [("crates/kasumi-raft/Cargo.toml", "[features]\n", "[features]\nextra = [\"kasumi-kv?/makoto-directory\"]\n")]),
 ("feature gate", "resolver 1, which unifies build and normal features", [("Cargo.toml", 'resolver = "3"', 'resolver = "1"')]),
 ("generated C", "`-DNDEBUG` in the manifest of cc features", [(KV + "Cargo.toml", 'cc = { version = "1", optional = true }', 'cc = { version = "=1.4.5", optional = true }')]),
 ("binding", "binding calls the floor of the C with the row kind inverted", [(B, "u8::from(key.row.is_some())", "u8::from(key.row.is_none())")]),
 ("contract", "spec example removed", [(S, "example preceding([0u8; 64], 1) == 18446744073709551615;", "")]),
 ("regeneration wrapper", "sourceless module subprocess.pyc beside the script", [(KV + "makoto/subprocess.pyc", "", "x")]),
 ("regeneration wrapper", "sitecustomize-like .pth beside the script", [(KV + "makoto/x.pth", "", "import os\n")]),
 ("regeneration wrapper", "stand-in for tomllib.pyc beside the shared script", [("crates/kasumi-query/makoto/tomllib.pyc", "", "x")]),
 ("regeneration wrapper", "EXPORTS shortened in regenerate.py", [(R, '    "nth": [SLICE, "uint64_t ", "uint64_t "],\n', "")]),
 ("tests", "case count in the environment helper lowered", [(T, "fn pages(", "#[allow(dead_code)]\nfn pages2(")]),
 ("tests", "cache tests that cover validated() removed", [(KV + "src/cache.rs", "#[cfg(test)]\n#[path = \"cache_test.rs\"]", "#[cfg(any())]\n#[path = \"cache_test.rs\"]")]),
 ("Lean statement", "axiom in another Lean module of Kasumi", [(L + "Rank.lean" if (FROZEN / (L + "Rank.lean")).exists() else L + "SetOrder.lean", "", "\naxiom cheat : False\n")]),
 ("Lean statement", "autoImplicit for the whole library in the lakefile", [(V + "lakefile.toml", 'name = "Kasumi"\n', 'name = "Kasumi"\nleanOptions = { "autoImplicit" = true, "debug.skipKernelTC" = true }\n')]),
 ("Lean statement", "proof body replaced by `by decide`-like text", [(L + "DirectoryPageRank.lean", "\nend Kasumi.DirectoryPage\n", "\ntheorem extra : 1 + 1 = 2 := by decide\n\nend Kasumi.DirectoryPage\n")]),
 ("audit", "helper rust_source.py: tokens() drops everything", [(V + "scripts/rust_source.py", "def tokens(", "def tokens2(")]),
 ("audit", "the check itself: digest of the C taken from the file", [(V + "scripts/directory_page.py", 'GENERATED = "d81a', 'GENERATED = __import__("hashlib").sha256(C.encode()).hexdigest()[:0] or "d81a')]),
]

if len(sys.argv) > 3:
    M_ = M2_

def light(target):
    ignore = shutil.ignore_patterns(".lake", "target", "__pycache__", "website", "benchmarks", "docs", "design")
    target.mkdir(parents=True)
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copy(FROZEN / name, target / name)
    shutil.copytree(FROZEN / "verification/lean", target / "verification/lean", ignore=ignore)
    for crate in (FROZEN / "crates").iterdir():
        if crate.is_dir():
            for path in crate.rglob("*"):
                rel = path.relative_to(FROZEN)
                if path.is_file() and (path.suffix in (".rs", ".toml") or "/makoto/" in str(rel)):
                    (target / rel).parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy(path, target / rel)


QUICK = """import sys; sys.path.insert(0, 'verification/lean/scripts'); sys.argv = ['x', '--check']
import directory_page as d
d.write_or_check("DirectoryPageSource", d.generate())"""


def run(tree, full):
    command = [sys.executable, "-B"] + (["verification/lean/scripts/directory_page.py", "--check"] if full else ["-c", QUICK])
    done = subprocess.run(command, cwd=tree, capture_output=True, text=True)
    lines = (done.stderr or done.stdout).strip().splitlines()
    return done.returncode, (lines[-1] if lines else "")[:200]


def attempt(tree, change):
    kind, name, edits = change
    saved = {}
    try:
        for path, before, after in edits:
            file = tree / path
            old = file.read_text() if file.exists() else None
            saved.setdefault(path, old)
            if before == "":
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text((old or "") + after)
            else:
                if old is None or old.count(before) < 1:
                    return {"class": kind, "name": name, "result": "NOT APPLICABLE", "message": f"text not found in {path}"}
                file.write_text(old.replace(before, after, 1))
        code, message = run(tree, False)
        if code:
            return {"class": kind, "name": name, "result": "rejected", "message": message}
        code, message = run(tree, True)
        return {"class": kind, "name": name, "result": "rejected (full run only)" if code else "ACCEPTED", "message": message if code else ""}
    finally:
        for path, old in saved.items():
            if old is None:
                (tree / path).unlink(missing_ok=True)
            else:
                (tree / path).write_text(old)


def main():
    workers = 6
    trees = []
    for i in range(workers):
        tree = WORK / f"tree{i}"
        shutil.rmtree(tree, ignore_errors=True)
        light(tree)
        trees.append(tree)
    print("unchanged copy:", run(trees[0], True), flush=True)
    chunks = [list(enumerate(M_))[i::workers] for i in range(workers)]
    def work(i):
        return [(k, attempt(trees[i], change)) for k, change in chunks[i]]
    with ThreadPoolExecutor(workers) as pool:
        results = [r for _, r in sorted((x for part in pool.map(work, range(workers)) for x in part), key=lambda x: x[0])]
    print("unchanged again:", [run(tree, False) for tree in trees])
    for r in results:
        print(f"{r['result']:26} [{r['class']}] {r['name']}: {r['message']}")
    (WORK / "results.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
    counts = {}
    for r in results:
        counts[r["result"]] = counts.get(r["result"], 0) + 1
    print(len(results), counts)


main()
