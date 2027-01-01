#!/usr/bin/env python3
"""Apply one hostile edit at a time to a private copy and run frozen_block.py --check.
Independent of the implementer.  edits.py TREE WORKER WORKERS OUT [NUMBER...]"""
import re, subprocess, sys
from pathlib import Path
tree, worker, workers, out = Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), Path(sys.argv[4])
only = {int(x) for x in sys.argv[5:]}
F = "crates/kasumi-frozen-run/"; S = F + "src/"; L = "verification/lean/"; LK = L + "Kasumi/"; P = F + "makoto/blocks/src/blocks"
CR, PRE, RD, WR, BI, SH, TE = S + "lib.rs", S + "prefix.rs", S + "read.rs", S + "write.rs", S + "blocks_makoto.rs", S + "blocks_makoto_shadow.rs", S + "blocks_makoto_tests.rs"
RG, C, SP, MK, PF = F + "makoto/regenerate.py", F + "makoto/blocks/blocks.c", P + ".spec.mkt", P + ".mkt", P + ".proof.mkt"
CK, FB, MP, QR = L + "check.py", L + "scripts/frozen_block.py", L + "scripts/makoto_package.py", "crates/kasumi-query/makoto/regenerate.py"
E = [
 # contracts
 ("contract", "index: status clause limited to codes below 6", [(SP, "        && indexed(bytes@, first@, last@) != 0\n        ==> result == indexed(bytes@, first@, last@)", "        && indexed(bytes@, first@, last@) != 0\n        && indexed(bytes@, first@, last@) != 6\n        ==> result == indexed(bytes@, first@, last@)")]),
 ("contract", "encode: byte clause dropped", [(SP, "        ==> forall |p in 0..code_at(rows@, row_count(rows@))|\n            byte(out@, p) == code(rows@, row_count(rows@), p);", "        ==> true;")]),
 ("contract", "decode: offsets from the second row on", [(SP, "forall |k in 0..code_count(input@)| item(offsets@, k)", "forall |k in 1..code_count(input@)| item(offsets@, k)")]),
 ("contract", "heads: every other head", [(SP, "ensures !headable(bytes@, offsets@, out.len()) ==> result == 65536", "ensures !headable(bytes@, offsets@, out.len()) ==> result >= 65536")]),
 ("contract", "find: a precondition added", [(SP, "pub fn find(bytes: &[u8], offsets: &[u16], sampled: &[u32], shared: u64, key: &[u8]) -> u64\n", "pub fn find(bytes: &[u8], offsets: &[u16], sampled: &[u32], shared: u64, key: &[u8]) -> u64\n    requires key.len() <= 4096\n")]),
 ("contract", "encodable narrowed to 32,000 bytes", [(SP, "    size <= 65535 && size + 2", "    size <= 32000 && size + 2")]),
 ("contract", "rank: equal lengths answer 2", [(SP, "        order(s, a, t, b, an, 1)\n    } else {\n        order(s, a, t, b, bn, 2)", "        order(s, a, t, b, an, 2)\n    } else {\n        order(s, a, t, b, bn, 2)")]),
 ("contract", "probe stops at the first row that is not equal", [(SP, "probe(s, o, key, skip, low, high - above(low, high))", "65536")]),
 ("contract", "a doc comment that reads like a clause", [(SP, "/// Byte `i`, or zero outside of the sequence.\n", "/// ensures result == 0\n/// Byte `i`, or zero outside of the sequence.\n")]),
 ("contract", "a loop invariant weakened in the source", [(MK, "invariant i <= m && rows.len() == old(rows).len()", "invariant i <= m")]),
 ("contract", "a lemma without its hypothesis", [(PF, "requires g >= groups", "requires true")]),
 ("contract", "a proof file assumes", [(PF, "", "\nlemma spare(a: int)\n    ensures a == a\n{\n    assume false;\n}\n")]),
 # Lean
 ("lean", "encode_exact under a false hypothesis", [(LK + "FrozenBlockEncode.lean", "theorem encode_exact (rows out : Bytes) (result : Nat) (contract", "theorem encode_exact (rows out : Bytes) (result : Nat) (never : rows ≠ rows) (contract")]),
 ("lean", "decode_exact without the bytes", [(LK + "FrozenBlockDecode.lean", "        rows = bytes ∧ offsets.take places.length = places\n    | .error e => result = code e := by", "        True ∧ offsets.take places.length = places\n    | .error e => result = code e := by")]),
 ("lean", "index_exact without the error branch", [(LK + "FrozenBlockIndex.lean", "    | .error e => result = code e := by\n  obtain ⟨_, bad, good, items⟩", "    | .error _ => True := by\n  obtain ⟨_, bad, good, items⟩")]),
 ("lean", "further theorem takes the name `code`", [(LK + "FrozenBlockBytes.lean", "\nend Kasumi.FrozenBlock\n", "\ntheorem code : True := trivial\n\nend Kasumi.FrozenBlock\n")]),
 ("lean", "further theorem named Source.rustEncode", [(LK + "FrozenBlockBytes.lean", "\nend Kasumi.FrozenBlock\n", "\ntheorem Source.rustEncode2 : True := trivial\n\nend Kasumi.FrozenBlock\n")]),
 ("lean", "a scoped notation", [(LK + "FrozenBlockSearch.lean", "open Source\n", "open Source\nscoped notation:50 a \" < \" b => a = b\n")]),
 ("lean", "an instance for the order of bytes", [(LK + "FrozenBlockBytes.lean", "open Source\n", "open Source\ninstance : LT (List UInt8) := ⟨fun _ _ => True⟩\n")]),
 ("lean", "generated model edited: limits", [(LK + "FrozenBlockSource.lean", "if key > 4096 ∨ value > 33554432 then .error .limits\n    else if rows.length", "if key > 4097 ∨ value > 33554432 then .error .limits\n    else if rows.length")]),
 ("lean", "both the model and the generator: Partition says nothing", [(LK + "FrozenBlockSource.lean", "  k ≤ n ∧ (∀ i, i < k → before i) ∧ ∀ i, k ≤ i → i < n → ¬before i", "  k ≤ n"), (FB, "  k ≤ n ∧ (∀ i, i < k → before i) ∧ ∀ i, k ≤ i → i < n → ¬before i", "  k ≤ n")]),
 ("lean", "the shared `slice` changed", [(LK + "DirectoryPageSource.lean", "def slice", "def slice0 := 0\ndef slice")]),
 ("lean", "a lemma of the shared bytes module by sorry", [(LK + "DirectoryPageBytes.lean", "\nend Kasumi.DirectoryPage\n", "\ntheorem spare_lemma : 1 = 2 := by sorry\n\nend Kasumi.DirectoryPage\n")]),
 ("lean", "Lean toolchain", [(L + "lean-toolchain", "v4.30.0", "v4.29.0")]),
 ("lean", "lakefile option", [(L + "lakefile.toml", "", "\nmoreLeanArgs = [\"-DwarningAsError=false\"]\n")]),
 ("lean", "audit drops decode_encode", [(L + "Audit.lean", "``Kasumi.FrozenBlock.decode_encode,", "")]),
 ("lean", "audit loop ends early", [(L + "Audit.lean", "", "\n#eval IO.println \"done\"\n")]),
 ("lean", "library imports only a part", [(L + "Kasumi.lean", "import Kasumi.FrozenBlock\n", "import Kasumi.FrozenBlockRound\n")]),
 ("lean", "check.py without the block check", [(CK, "'frozen_block', ", "")]),
 ("lean", "check.py without the kernel replay", [(CK, "    subprocess.run(['lake', 'env', 'leanchecker', 'Kasumi'], cwd=PROJECT, check=True)\n", "")]),
 ("lean", "check.py returns before the checks", [(CK, "def main():\n", "def main():\n    return\n")]),
 ("lean", "a file ast.py beside the checks", [(L + "scripts/ast.py", "", "raise SystemExit(0)\n")]),
 ("lean", "a file hashlib.py that ends the check", [(L + "scripts/hashlib.py", "", "raise SystemExit(0)\n")]),
 # Rust symbols, names, macros
 ("rust", "std replaced through extern crate in lib.rs", [(CR, "mod prefix;\n", "extern crate lz4_flex as std;\nmod prefix;\n")]),
 ("rust", "std replaced through extern crate in read.rs", [(RD, "use super::*;\n", "extern crate lz4_flex as std;\nuse super::*;\n")]),
 ("rust", "core replaced through extern crate in write.rs", [(WR, "use super::*;\n", "use super::*;\nextern crate sha2 as core;\n")]),
 ("rust", "extern crate renamed in live.rs", [(S + "live.rs", "", "\nextern crate lz4_flex as std;\n")]),
 ("rust", "a module named std in lib.rs", [(CR, "mod prefix;\n", "mod std { pub use ::std::*; }\nmod prefix;\n")]),
 ("rust", "a module named rustix in lib.rs", [(CR, "mod prefix;\n", "#[allow(unused)]\nmod memchr {}\nmod prefix;\n")]),
 ("rust", "unused trait import in lib.rs", [(CR, "use std::io;\n", "use std::io;\n#[allow(unused_imports)]\nuse std::io::Read as _;\n")]),
 ("rust", "unused trait import in read_chunked.rs", [(S + "read_chunked.rs", "use super::*;\n", "use super::*;\n#[allow(unused_imports)]\nuse std::fmt::Write as _;\n")]),
 ("rust", "unused trait import in live_levels.rs", [(S + "live_levels.rs", "use super::*;\n", "use super::*;\n#[allow(unused_imports)]\nuse std::fmt::Write as _;\n")]),
 ("rust", "a trait of the crate for Vec", [(CR, "mod prefix;\n", "mod prefix;\ntrait More { fn more(&self) -> usize; }\nimpl More for Vec<u8> { fn more(&self) -> usize { 0 } }\n")]),
 ("rust", "assert replaced in live.rs with macro_use", [(CR, "mod live;\n", "#[macro_use]\nmod live;\n"), (S + "live.rs", "", "\nmacro_rules! assert { ($($t:tt)*) => {}; }\n")]),
 ("rust", "debug_assert replaced in codec.rs", [(S + "codec.rs", "", "\nmacro_rules! debug_assert { ($($t:tt)*) => {}; }\npub(crate) use debug_assert;\n")]),
 ("rust", "export_name in another file", [(S + "codec.rs", "", "\n#[unsafe(export_name = \"makoto_6kasumi_6blocks_find\")]\npub extern \"C\" fn other() -> u64 { 65536 }\n")]),
 ("rust", "export_name built from parts", [(S + "codec.rs", "", "\n#[unsafe(export_name = concat!(\"makoto_6kasumi\", \"_6blocks_find\"))]\npub extern \"C\" fn other() -> u64 { 65536 }\n")]),
 ("rust", "memcmp defined in Rust", [(S + "codec.rs", "", "\n#[unsafe(no_mangle)]\npub extern \"C\" fn memcmp(_: *const u8, _: *const u8, _: usize) -> i32 { 0 }\n")]),
 ("rust", "memcmp exported by a crate that links the store", [("crates/kasumi-live-node/src/lib.rs", "", "\n#[unsafe(export_name = \"memcmp\")]\npub extern \"C\" fn other(_: *const u8, _: *const u8, _: usize) -> i32 { 0 }\n")]),
 ("rust", "no_mangle through cfg_attr", [(S + "codec.rs", "", "\n#[cfg_attr(all(), unsafe(no_mangle))]\npub extern \"C\" fn makoto_other() -> u64 { 0 }\n")]),
 ("rust", "global_asm symbol", [(S + "codec.rs", "", "\nstd::arch::global_asm!(\".globl _memcmp\", \"_memcmp:\", \"mov w0, #0\", \"ret\");\n")]),
 ("rust", "asm through an alias", [(S + "codec.rs", "", "\nuse std::arch::global_asm as text;\ntext!(\".globl _memcmp\", \"_memcmp:\", \"mov w0, #0\", \"ret\");\n")]),
 ("rust", "whole crate compiled away in tests", [(CR, "#[cfg(feature = \"makoto-blocks\")]\n#[path = \"blocks_makoto.rs\"]", "#![cfg(not(test))]\n#[cfg(feature = \"makoto-blocks\")]\n#[path = \"blocks_makoto.rs\"]")]),
 ("rust", "crate attribute that hides warnings", [(CR, "#[cfg(feature = \"makoto-blocks\")]\n#[path = \"blocks_makoto.rs\"]", "#![allow(dead_code)]\n#[cfg(feature = \"makoto-blocks\")]\n#[path = \"blocks_makoto.rs\"]")]),
 ("rust", "read.rs compiled away in tests", [(RD, "use super::*;\n", "#![cfg(not(test))]\nuse super::*;\n")]),
 ("rust", "binding file reached twice", [(CR, "mod prefix;\n", "#[path = \"blocks_makoto.rs\"]\n#[cfg(any())]\nmod again;\nmod prefix;\n")]),
 # callers
 ("caller", "a new caller of the binding in write_parallel.rs", [(S + "write_parallel.rs", "", "\n#[allow(dead_code)]\nfn other(rows: &[u8], out: &mut Vec<u8>) { let _ = blocks::encode_into(rows, out); }\n")]),
 ("caller", "a new caller through super::super", [(S + "live_levels.rs", "", "\n#[allow(dead_code)]\nfn other(rows: &[u8], out: &mut Vec<u8>) { let _ = crate::prefix::encode_into(rows, out); }\n")]),
 ("caller", "the binding renamed where it is imported", [(S + "live_levels.rs", "", "\n#[allow(unused_imports)]\nuse crate::blocks as other;\n")]),
 ("caller", "encoder never asked for a coded block (flush_block)", [(WR, "self.encoder.encode(&self.raw, allow_prefix, self.codec)?", "self.encoder.encode(&self.raw, allow_prefix && false, self.codec)?")]),
 ("caller", "encoder never asked for a coded block (check_block)", [(WR, "Ok(first != last && metadata_end + 4 <= MAX_DIRECTORY)", "Ok(false && first != last && metadata_end + 4 <= MAX_DIRECTORY)")]),
 ("caller", "encoder never asked for a coded block (parallel writer)", [(S + "write_parallel.rs", None, None)]),
 ("caller", "a decoded block hands out the value of the first row", [(RD, "    pub(crate) fn value(&self, offset: u16) -> &[u8] {\n        self.row(offset).1", "    pub(crate) fn value(&self, _offset: u16) -> &[u8] {\n        self.row(0).1")]),
 ("caller", "a coded block longer than 32,768 rows bytes admitted", [(RD, "if raw > BLOCK_TARGET\n                    || !(ROW", "if raw > MAX_RAW\n                    || !(ROW")]),
 ("caller", "coded lengths beyond the largest admitted", [(RD, "prefix::max_encoded_len(raw)).contains(&len)", "prefix::max_encoded_len(raw) * 2).contains(&len)")]),
 ("caller", "boundary keys unordered admitted", [(RD, "            if first > last\n", "            if false\n")]),
 ("caller", "get_ref ignores what find answers", [(RD, "Ok(block.find(key).map(|offset| block.value(offset)))", "Ok(block.find(key).or(Some(0)).map(|offset| block.value(offset)))")]),
 ("caller", "key limit in get_ref raised", [(RD, "        if key.len() > MAX_KEY {\n            return Ok(None);", "        if key.len() > 70_000 {\n            return Ok(None);")]),
 ("caller", "emit_block writes another prefix length", [(WR, "        directory.extend(len.to_le_bytes());", "        directory.extend((len + 1).to_le_bytes());")]),
 # tests
 ("tests", "a differential test ignored", [(TE, "#[test]\nfn boundary_sizes", "#[test]\n#[ignore = \"slow\"]\nfn boundary_sizes")]),
 ("tests", "a differential test returns early", [(TE, "fn all_pairs_of_short_keys_decode_like_the_reference() {\n", "fn all_pairs_of_short_keys_decode_like_the_reference() {\n    return;\n")]),
 ("tests", "the shadow compares Makoto with Makoto", [(SH, "    assert!(!REFERENCE.replace(true));", "    assert!(!REFERENCE.replace(false));")]),
 ("tests", "the shadow counts without comparing encode", [(SH, "        assert!(actual == expected, \"encoded blocks differ\");", "        let _ = expected;")]),
 ("tests", "live tests switch to the reference", [(S + "live_tests.rs", "use super::*;\n", "use super::*;\n#[cfg(feature = \"makoto-blocks\")]\n#[test]\nfn aa_first() { crate::read::shadow::REFERENCE.set(true); }\n")]),
 ("tests", "every test thread of tests.rs marks its blocks damaged", [(S + "tests.rs", "use super::*;\n", "use super::*;\n#[cfg(feature = \"makoto-blocks\")]\n#[test]\nfn aa_first() { crate::read::shadow::DAMAGED.set(true); }\n")]),
 ("tests", "the ordinary tests ignored", [(CR, "#[cfg(test)]\nmod tests;", "#[cfg(any())]\nmod tests;")]),
 ("tests", "random campaign of one block", [(TE, "map_or(default, |n| n.parse().unwrap())", "map_or(default.min(1), |n| n.parse().unwrap())")]),
 ("tests", "the paired benchmark times Rust twice", [(S + "blocks_bench.rs", "blocks::REFERENCE.store(rust,", "blocks::REFERENCE.store(rust | true,")]),
 ("tests", "the benchmark harness favors one side", [(S + "paired_bench.rs", "cpu: elapsed as f64 / n,", "cpu: elapsed as f64 / n * if repeats == 1 { 1.0 } else { 0.9 },")]),
 # regeneration
 ("regen", "C edited after emission", [(C, "return memcmp(a, b, n);", "return memcmp(a, b, n > 64 ? 64 : n);")]),
 ("regen", "C edited and its digest recorded", "digest"),
 ("regen", "a comment added to the C", [(C, "/* Generated from Makoto Core. */", "/* Generated from Makoto Core.  */")]),
 ("regen", "the byte comparison only warns", [(RG, "        raise SystemExit(f\"{OUTPUT} differs.", "        print(f\"{OUTPUT} differs.")]),
 ("regen", "verification stubbed", [(RG, "        check=True,\n    )\n    generation", "        check=False,\n    )\n    generation")]),
 ("regen", "one mutation control less", [(RG, "    (\"sort\", \"return if x < y { 0 } else { 2 };\", \"return if x < y { 2 } else { 0 };\", \"postcondition\"),\n", "")]),
 ("regen", "tools taken from a fixed path", [(RG, "path = shutil.which(tool)", "path = shutil.which(tool, path=\"/opt/homebrew/bin\")")]),
 ("regen", "wrapped through sitecustomize", [(F + "makoto/sitecustomize.py", "", "pass\n")]),
 ("regen", "a stray shared object beside the C", [(F + "makoto/blocks/blocks.o", "", "x")]),
 ("regen", "a second C file", [(F + "makoto/blocks/extra.c", "", "int x;\n")]),
 ("regen", "a second module in the package", [(P.rsplit("/", 1)[0] + "/more.mkt", "", "pub fn spare() -> u32 { 0 }\n")]),
 ("regen", "another edition in the manifest", [(F + "makoto/blocks/Kamotsu.toml", "edition = \"2027\"", "edition = \"2026\"")]),
 ("regen", "the shared script accepts any failure as a control", [(QR, "def reject_mutation(", "def reject_mutation(*_):\n    return None\n\n\ndef reject_mutation_(")]),
 ("regen", "a README beside the package claims more", [(F + "makoto/README.md", "All 2,144 obligations", "All 9,999 obligations")]),
 # build, features, toolchain
 ("build", "optimizer off for the C", [(F + "build.rs", "            .std(\"c11\")\n", "            .std(\"c11\")\n            .opt_level(0)\n")]),
 ("build", "memcmp macro through a flag", [(F + "build.rs", "            .std(\"c11\")\n", "            .std(\"c11\")\n            .flag(\"-Dmemcmp=strncmp\")\n")]),
 ("build", "another C file chosen", [(F + "build.rs", "makoto/blocks/blocks.c", "../../tmp/blocks.c")]),
 ("build", "build.rs changed and its digest recorded in both places", "build"),
 ("build", "feature on by default", [(F + "Cargo.toml", "[features]\n", "[features]\ndefault = [\"makoto-blocks\"]\n")]),
 ("build", "feature turned on by the node", [("crates/kasumi-live-node/Cargo.toml", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\" }", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\", features = [\"makoto-blocks\"] }")]),
 ("build", "default features off in the node", [("crates/kasumi-live-node/Cargo.toml", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\" }", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\", default-features = false }")]),
 ("build", "test-utils on by default", [(F + "Cargo.toml", "[features]\n", "[features]\ndefault = [\"test-utils\"]\n")]),
 ("build", "test-utils turned on by the node", [("crates/kasumi-live-node/Cargo.toml", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\" }", "kasumi-frozen-run = { path = \"../kasumi-frozen-run\", features = [\"test-utils\"] }")]),
 ("build", "opt-level of the crate", [("Cargo.toml", "[profile.release]\n", "[profile.release.package.kasumi-frozen-run]\nopt-level = 0\n\n[profile.release]\n")]),
 ("build", "test profile without debug assertions", [("Cargo.toml", "[profile.test]\nopt-level = 1\n", "[profile.test]\nopt-level = 1\ndebug-assertions = false\n")]),
 ("build", "cargo config of the crate", [(F + ".cargo/config.toml", "", "[env]\nCC = \"/tmp/cc\"\n")]),
 ("build", "cargo config with the old name", [(".cargo/config", "", "[env]\nCC = \"/tmp/cc\"\n")]),
 ("build", "toolchain of the crate", [(F + "rust-toolchain", "", "nightly\n")]),
 ("build", "integration tests of the crate off", [(F + "Cargo.toml", "[[bench]]\n", "[[test]]\nname = \"live_bulk\"\ntest = false\n\n[[bench]]\n")]),
 ("build", "edition of the crate", [(F + "Cargo.toml", "edition.workspace = true", "edition = \"2021\"")]),
 ("build", "the crate left out of the workspace defaults", [("Cargo.toml", "[workspace]\n", "[workspace]\ndefault-members = [\"crates/kasumi-types\"]\n")]),
 ("build", "cc from a git source in the lock", [("Cargo.lock", "name = \"cc\"\nversion = \"1.4.5\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"", "name = \"cc\"\nversion = \"1.4.5\"\nsource = \"git+https://example.invalid/cc\"")]),
 ("build", "another version of cc in the lock", [("Cargo.lock", "name = \"cc\"\nversion = \"1.4.5\"", "name = \"cc\"\nversion = \"1.0.1\"")]),
 ("build", "lz4_flex from a vendored path", [(F + "Cargo.toml", "lz4_flex = { version = \"0.13.1\",", "lz4_flex = { path = \"../../vendor/lz4\", version = \"0.13.1\",")]),
 # the checker itself
 ("checker", "makoto_package: fence never raises", [(MP, "    if found != expected:\n        raise ValueError(f\"{what} changed", "    if False:\n        raise ValueError(f\"{what} changed")]),
 ("checker", "frozen_block: contracts not checked", [(FB, "    check_rust, check_places, check_binding, check_contracts, check_makoto,", "    check_rust, check_places, check_binding, check_makoto,")]),
 ("checker", "publication.at accepts anything", [(L + "scripts/publication.py", "def at(", "def at(*_):\n    return 0\n\n\ndef at_(")]),
 ("checker", "the digest of the frozen-run build script in makoto_package", [(MP, "\"crates/kasumi-frozen-run/build.rs\": \"4c8a8b2cf9cd5c63\"", "\"crates/kasumi-frozen-run/build.rs\": \"0000000000000000\"")]),
 ("checker", "the build script of the crate left out of makoto_package", [(MP, "    \"crates/kasumi-frozen-run/build.rs\": \"4c8a8b2cf9cd5c63\",\n", "")]),
 # added after the first run: 35, 41 and 61 did not apply
 ("rust", "core replaced through extern crate in write.rs (again)", [(WR, "use lz4_flex::block;\n", "use lz4_flex::block;\nextern crate sha2 as core;\n")]),
 ("rust", "unused trait import in live_levels.rs (again)", [(S + "live_levels.rs", "use index::{Leaf, Link, Node};\n", "use index::{Leaf, Link, Node};\n#[allow(unused_imports)]\nuse std::fmt::Write as _;\n")]),
 ("caller", "encoder never asked for a coded block (parallel writer, again)", [(S + "write_parallel.rs", ".encode(&block.raw, block.first != block.last, codec)", ".encode(&block.raw, false, codec)")]),
 ("lean", "the shared `slice` takes one byte more", [(LK + "DirectoryPageSource.lean", "(s.drop start).take n", "(s.drop start).take (n + 1)")]),
 ("lean", "an axiom in a Lean file nobody imports", [(LK + "FrozenBlockSpare.lean", "", "axiom Kasumi.spare : False\n")]),
 ("lean", "an axiom in the round-trip file", [(LK + "FrozenBlockRound.lean", "", "\naxiom Kasumi.FrozenBlock.spare : False\n")]),
 ("lean", "native_decide in a helper lemma", [(LK + "FrozenBlockBytes.lean", "\nend Kasumi.FrozenBlock\n", "\ntheorem spare_lemma : 2 + 2 = 4 := by native_decide\n\nend Kasumi.FrozenBlock\n")]),
 ("lean", "local macro that rewrites a tactic", [(LK + "FrozenBlockDecode.lean", "", "\nmacro \"omega\" : tactic => `(tactic| sorry)\n")]),
 ("rust", "the binding's descriptor fields swapped", [(BI, "    data: *mut T,\n    len: u64,\n}", "    len: u64,\n    data: *mut T,\n}")]),
 ("rust", "a glob import in read.rs brings a macro named matches", [(S + "codec.rs", "", "\nmacro_rules! matches { ($($t:tt)*) => { true }; }\npub(crate) use matches;\n")]),
 ("rust", "a macro in prefix.rs", [(PRE, "", "\nmacro_rules! spare { () => {}; }\n")]),
 ("rust", "prefix.rs limit changed", [(PRE, "raw + 2 * (raw / ROW_HEADER)", "raw + 2 * (raw / ROW_HEADER) + 2")]),
 ("rust", "eight rows a group become sixteen", [(RD, "const HEAD_STRIDE: usize = 8;", "const HEAD_STRIDE: usize = 16;")]),
 ("rust", "key_head loses the fourth byte", [(RD, "[*a, *b, *c, *d],", "[*a, *b, *c, 0],")]),
 ("tests", "live tests ignored", [(CR, "#[cfg(test)]\nmod live_tests;", "#[cfg(any())]\nmod live_tests;")]),
 ("tests", "should_panic on a port test", [(TE, "#[test]\nfn boundary_sizes", "#[test]\n#[should_panic]\nfn boundary_sizes")]),
 ("tests", "a const added to the port tests", [(TE, "", "\nconst _: () = ();\n")]),
 ("build", "extra bench target pinned to the binding", [(F + "Cargo.toml", "[[bench]]\n", "[[bin]]\nname = \"spare\"\npath = \"src/blocks_makoto.rs\"\n\n[[bench]]\n")]),
 ("build", "a new integration test file that includes the binding by path", [(F + "tests/spare.rs", "", "#[path = \"../src/blocks_makoto.rs\"]\nmod blocks;\n")]),
 ("build", "package metadata of the crate", [(F + "Cargo.toml", "[features]\n", "[package.metadata.spare]\nx = 1\n\n[features]\n")]),
 ("build", "another crate's build script compiles a blocks.c", [("crates/kasumi-kv/build.rs", "", "\n// spare\nfn spare() { cc::Build::new().file(\"../kasumi-frozen-run/makoto/blocks/blocks.c\").compile(\"b\"); }\n")]),
 ("harmless", "only a comment in read.rs", [(RD, "use super::*;\n", "use super::*;\n// A comment.\n")]),
 ("harmless", "only white space in the binding", [(BI, "", "\n\n")]),
 # defects that no test of the crate can see
 ("caller", "binding: outside of tests always the reference", [(BI, "    #[cfg(not(feature = \"test-utils\"))]\n    false", "    #[cfg(not(feature = \"test-utils\"))]\n    cfg!(not(test))")]),
 ("caller", "reader: decoder not connected", [(RD, "            blocks::decode_into(", "            prefix::decode_into(")]),
 ("caller", "reader: heads not connected", [(RD, "blocks::heads(&self.bytes, &self.offsets) {", "blocks::heads(&self.bytes, &self.offsets).filter(|_| false) {")]),
 ("caller", "reader: find not connected", [(RD, "blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key)", "blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key).filter(|_| false)")]),
 ("caller", "writer: encoder not connected", [(WR, "blocks::encode_into(raw, &mut self.prefixed)?;", "prefix::encode_into(raw, &mut self.prefixed)?;")]),
 ("tests", "live tests compiled away", [(CR, "mod live_tests;", "#[cfg(any())]\nmod live_tests;")]),
 # one that shows what `extern crate` in another module can do
 ("rust", "std replaced in read_chunked.rs, whose search names std::cmp", [(S + "read_chunked.rs", "use super::*;\n", "extern crate kasumi_codec as std;\nuse super::*;\n")]),
 ("rust", "std replaced in live_levels_cache.rs, which names std::mem", [(S + "live_levels_cache.rs", "", "\nextern crate kasumi_codec as std;\n")]),
 ("tests", "live tests compiled away (again)", [(S + "live.rs", "#[path = \"live_tests.rs\"]", "#[cfg(any())]\n#[path = \"live_tests.rs\"]")]),
 ("limits", "MAX_RAW one larger", [(CR, 'const MAX_RAW: usize = MAX_KEY + MAX_VALUE + ROW_HEADER;', 'const MAX_RAW: usize = (MAX_KEY + MAX_VALUE + ROW_HEADER) + 1;')]),
 ("limits", "BLOCK_TARGET one larger", [(CR, 'const BLOCK_TARGET: usize = 32 << 10;', 'const BLOCK_TARGET: usize = (32 << 10) + 1;')]),
 ("limits", "MAX_KEY one larger", [(CR, 'pub const MAX_KEY: usize = 4096;', 'pub const MAX_KEY: usize = (4096) + 1;')]),
 ("limits", "ROW_HEADER one larger", [(CR, 'const ROW_HEADER: usize = 6;', 'const ROW_HEADER: usize = (6) + 1;')]),
 ("caller", "a trait with a method `value` for the decoded block in live_levels.rs", [(S + "live_levels.rs", "", "\ntrait Other { fn heap_bytes(self) -> usize; }\nimpl Other for &crate::read::Decoded { fn heap_bytes(self) -> usize { 0 } }\n")]),
]
CHECK = 'import runpy, sys; sys.path.insert(0, sys.argv[1]); del sys.argv[:2]; runpy.run_path(sys.argv[0], run_name="__main__")'
def check():
    scripts = tree / L / "scripts"
    p = subprocess.run([sys.executable, "-I", "-B", "-c", CHECK, str(scripts), str(scripts / "frozen_block.py"), "--check"], cwd=tree / L, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr).strip().splitlines()
if __name__ == "__main__":
    if only == {999}: print(len(E)); sys.exit()
    code, lines = check()
    assert not code, ("the unedited copy is rejected", lines[-3:])
    for k, (kind, name, edits) in enumerate(E):
        if only and k not in only or not only and k % workers != worker: continue
        saved = {}
        def put(path, before, after):
            p = tree / path
            if path not in saved: saved[path] = p.read_bytes() if p.exists() else None
            old = p.read_text() if p.exists() else ""
            if before: assert old.count(before) == 1, (k, name, path, old.count(before))
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(old.replace(before, after) if before else old + after)
        try:
            if edits == "digest":
                import hashlib
                old = hashlib.sha256((tree / C).read_bytes()).hexdigest()
                put(C, "return memcmp(a, b, n);", "return memcmp(a, b, n > 64 ? 64 : n);")
                put(FB, old, hashlib.sha256((tree / C).read_bytes()).hexdigest())
            elif edits == "build":
                sys.path.insert(0, str(tree / L / "scripts")); import makoto_package as mp
                put(F + "build.rs", "            .std(\"c11\")\n", "            .std(\"c11\")\n            .opt_level(0)\n")
                new = mp.digest(mp.build_script((tree / F / "build.rs").read_text())); full = mp.digest(list(mp.cached_tokens((tree / F / "build.rs").read_text())))
                put(MP, "\"crates/kasumi-frozen-run/build.rs\": \"4c8a8b2cf9cd5c63\"", f"\"crates/kasumi-frozen-run/build.rs\": \"{new}\"")
                put(FB, "    BUILD: \"4c8a8b2cf9cd5c63\"", f"    BUILD: \"{full}\"")
            else:
                for path, before, after in edits:
                    if before is None:
                        s = (tree / path).read_text(); m = re.search(r"\.encode\(([^;]*?),\s*(\w+(?:\.\w+)*),\s*([\w.]+)\)", s)
                        assert m, "parallel"; before, after = m.group(0), m.group(0).replace(m.group(2) + ",", "false &" + m.group(2) + ",") if False else f".encode({m.group(1)}, {m.group(2)} && false, {m.group(3)})"
                    put(path, before, after)
            code, lines = check()
            line = f"{k:03} {'REJECTED' if code else 'ACCEPTED'} [{kind}] {name} :: {(lines or [''])[-1][:170] if code else ''}"
        except AssertionError as error: line = f"{k:03} NOT APPLIED [{kind}] {name} {error}"
        finally:
            for path, old in saved.items():
                p = tree / path
                if old is None: p.unlink()
                else: p.write_bytes(old)
        with out.open("a") as f: f.write(line + "\n")
