#!/usr/bin/env python3
"""Runs the unit tests of kasumi-kv on edits that the source check accepts.
usage: mutant_tests.py CLONE_OF_FROZEN TARGET_DIR"""
import os, subprocess, sys, time
from pathlib import Path
T, target = Path(sys.argv[1]), sys.argv[2]
src = T / "crates/kasumi-kv/src"
EDITS = [
 ("none", []),
 ("Bounds::child passes entry 0", [("directory.rs", "        let at = info.entry_offset(bytes, index)?;\n        self.child_at(bytes, info, index, at)", "        let at = info.entry_offset(bytes, 0)?;\n        self.child_at(bytes, info, index, at)")]),
 ("encoded_len one too long", [("directory.rs", "KEY_HEADER_BYTES + self.table.len() + self.row.map_or(0, <[u8]>::len)", "KEY_HEADER_BYTES + self.table.len() + self.row.map_or(0, <[u8]>::len) + 1")]),
 ("cache.rs: stored last offset replaced by 64", [("cache.rs", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire))", "NonZeroU64::new(match self.payload().validated.load(Ordering::Acquire) { 0 => 0, v => v & !0xffff | 64 })")]),
 ("cache.rs: every page counts as validated", [("cache.rs", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire))", "NonZeroU64::new(self.payload().validated.load(Ordering::Acquire).max(0x40_0040_0040_0040))")]),
 ("directory_batch: upper bound from the wrong child", [("directory_batch.rs", "nth_entry(input, info, selected + 1)?.key;", "nth_entry(input, info, selected)?.key;")]),
 ("directory_update: minimum of the wrong child", [("directory_update.rs", "let replaced = nth_entry(input, info, frame.child)?;", "let replaced = nth_entry(input, info, 0)?;")]),
 ("directory_reachability: candidate bounds not checked", [("directory_reachability.rs", "            bounds.check(bytes, info)?;\n            return Ok(true);", "            return Ok(true);")]),
 ("directory_walk: digest check skipped", [("directory_walk.rs", "PageCheck::Unchecked", "PageCheck::Digest")]),
 ("page_cache.rs: digest of an uncached page not compared", [("page_cache.rs", "&& page_digest(out) != reference.sha256", "&& page_digest(out) == [0; 32]")]),
 ("fresh_child skips an entry", [("directory.rs", "            return Ok(Some((index, end)));\n        }\n        index += 1;", "            return Ok(Some((index + 1, end)));\n        }\n        index += 1;")]),
 ("PageInfo equal to anything", [("directory.rs", "#[derive(Clone, Copy, PartialEq, Eq)]\nstruct PageInfo {", "impl PartialEq for PageInfo {\n    fn eq(&self, _: &Self) -> bool {\n        true\n    }\n}\n#[derive(Clone, Copy)]\nstruct PageInfo {")]),
 ("rows up to twice the limit", [("directory.rs", "self.row.is_some_and(|key| key.len() > MAX_KEY_BYTES)", "self.row.is_some_and(|key| key.len() > 2 * MAX_KEY_BYTES)")]),
 ("assert_eq shadowed by a glob import in the test module", [("directory.rs", "#[cfg(test)]\nmod tests {\n    use super::*;", "#[cfg(test)]\nmod tests {\n    use crate::tables::quiet::*;\n    use super::*;"),
     ("tables.rs", "", "\n#[cfg(test)]\npub(crate) mod quiet {\n    macro_rules! ignored { ($($t:tt)*) => {}; }\n    pub(crate) use ignored as assert_eq;\n}\n")]),
]
SIX = "".join(f'\n#[unsafe(export_name = "makoto_6kasumi_9\\u{{64}}irectory_{n}")]\npub extern "C" fn quiet_{n}({a}) -> u64 {{ {b} }}\n' for n, a, b in (
    ("validate", "_: *const u8, _: *const u8, _: u64", "0x0040_0040_0040_0040"), ("floor", "_: *const u8, _: u64, _: *const u8, _: *const u8, _: u8, _: u8", "1"),
    ("nth", "_: *const u8, _: u64, _: u64", "1"), ("pick", "_: *const u8, _: *mut u64", "1"),
    ("preceding", "_: *const u8, _: u64", "u64::MAX"), ("within", "_: *const u8, _: u64, _: *const u8, _: *const u8", "0")))
EDITS.append(("six C symbols defined in Rust (escaped export names)", [("tables.rs", "", SIX)]))
env = dict(os.environ, CARGO_TARGET_DIR=target)
for name, edits in EDITS:
    saved = {}
    try:
        for path, a, b in edits:
            f = src / path; old = f.read_text(); saved.setdefault(f, old)
            if a and a not in old: raise SystemExit(f"text not found: {name}")
            f.write_text(old.replace(a, b, 1) if a else old + b)
        start = time.time()
        try:
            d = subprocess.run(["cargo", "test", "--locked", "--offline", "--release", "-p", "kasumi-kv", "--lib", "--features", "makoto-directory"], cwd=T, env=env, capture_output=True, text=True, timeout=1500)
            out = d.stdout + d.stderr
            code = d.returncode
        except subprocess.TimeoutExpired as e:
            out, code = "timeout", -1
        failed = [l for l in out.splitlines() if l.startswith("test ") and "FAILED" in l]
        result = [l for l in out.splitlines() if l.startswith("test result")]
        errors = [l for l in out.splitlines() if l.startswith("error")]
        print(f"exit {code} | {name} | {result[0][:60] if result else errors[:2]} | failing: {', '.join(l.split()[1] for l in failed[:4])}{' ...' if len(failed) > 4 else ''} | {time.time() - start:.0f} s", flush=True)
    finally:
        for f, old in saved.items(): f.write_text(old)
