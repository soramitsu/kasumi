#!/usr/bin/env python3
"""Plant one defect at a time in a private copy and run the crate's own tests with
makoto-blocks. Independent of the implementer.  plant.py TREE TARGET WORKER WORKERS OUT"""
import os, re, subprocess, sys, time
from pathlib import Path
tree, target, worker, workers, out = Path(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), Path(sys.argv[5])
R = tree / "crates/kasumi-frozen-run"
C, B, READ, WRITE = R / "makoto/blocks/blocks.c", R / "src/blocks_makoto.rs", R / "src/read.rs", R / "src/write.rs"
U = lambda n: f"UINT64_C({n})"
D = [
 # name, file, C function number or None, before, after, which occurrence in that scope
 ("copy: 65 bytes take the 64-byte move", C, 18, f"(uint64_t)(v7) <= (uint64_t)({U(64)})", f"(uint64_t)(v7) <= (uint64_t)({U(65)})"),
 ("copy: 17 bytes take one move", C, 18, f"(v7) <= (uint64_t)({U(16)})", f"(v7) <= (uint64_t)({U(17)})"),
 ("copy: 33 bytes take two moves", C, 18, f"(v7) <= (uint64_t)({U(32)})", f"(v7) <= (uint64_t)({U(33)})"),
 ("copy: writes up to 16 bytes past the room", C, 18, f"v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)({U(64)}), 64);", f"v14 = mk_i_narrow((uint64_t)(v6) + (uint64_t)({U(48)}), 64);"),
 ("copy: reads up to 16 bytes past the input", C, 18, f"v10 = mk_i_narrow((uint64_t)(v5) + (uint64_t)({U(64)}), 64);", f"v10 = mk_i_narrow((uint64_t)(v5) + (uint64_t)({U(48)}), 64);"),
 ("repeat: 17 bytes take one move", C, 19, f"<= (uint64_t)({U(16)})", f"<= (uint64_t)({U(17)})"),
 ("repeat: 49 bytes take three moves", C, 19, f"<= (uint64_t)({U(48)})", f"<= (uint64_t)({U(49)})"),
 ("prefix: stops after eight equal bytes", C, 22, f"(v28) < (uint64_t)({U(8)})", f"(v28) <= (uint64_t)({U(8)})"),
 ("prefix: not clipped to the shorter key", C, 22, "v31 = ((uint64_t)(v30) < (uint64_t)(v4));", "v31 = 1;"),
 ("shared bytes: tail word misplaces its middle byte", C, "mk_stream_tail", "(uint64_t)p[n / 2] << (8 * (n / 2))", "(uint64_t)p[n / 2] << (8 * (n - 1))"),
 ("same bytes: 17 to 31 bytes skip one word", C, "mk_same_bytes", "        different |= mk_stream_word(a + (n - 16)) ^ mk_stream_word(b + (n - 16));\n", ""),
 ("shared bytes: long run ends one word early", C, "mk_shared_bytes", "if (i == n - 8) return n;", "if (i == n - 8) return n - (n > 64);"),
 ("decode: an equal key rises", C, 23, "v27 = ((uint64_t)(v2) > (uint64_t)(v5));", "v27 = ((uint64_t)(v2) >= (uint64_t)(v5));"),
 ("index: an equal key rises", C, 24, "> (uint64_t)(v5));", ">= (uint64_t)(v5));"),
 ("index: keys of 4097 bytes in later rows", C, 31, U(4096), U(4097)),
 ("index: values of the limit plus one in later rows", C, 31, U(33554432), U(33554433)),
 ("index: values of the limit plus one in the first row", C, 32, U(33554432), U(33554433)),
 ("index: a second row allowed at 32769 bytes", C, 32, U(32768), U(32769)),
 ("decode: a copied prefix one byte too long", C, 43, "v28 = ((uint64_t)(v22) > (uint64_t)(v13));", "v28 = ((uint64_t)(v22) > (uint64_t)(v13) + 1);"),
 ("decode: keys of 4097 bytes", C, 43, U(4096), U(4097)),
 ("decode: status 3 reported as 5", C, 43, "return UINT64_C(3);", "return UINT64_C(5);"),
 ("decode: a short expansion accepted", C, 43, "v50 = !(((v49) == (v6)));", "v50 = !(((v49) <= (v6)));"),
 ("decode: width forgets the copied part", C, 43, "v13 = v27;", "v13 = v24;"),
 ("decode: order checked after the length", C, 43, "v51 = ((v9) == (UINT64_C(0)));", "v51 = 0;"),
 ("encode: high byte of the shared length", C, 33, f"v27 = mk_i_shr(v2, {U(8)}, 32, 0);", f"v27 = mk_i_shr(v2, {U(8)}, 11, 0);"),
 ("encode: prefix counted past the new key", C, 34, "v10 = ((uint64_t)(v7) < (uint64_t)(v6));", "v10 = 0;"),
 ("encode: values of the limit plus one", C, 35, U(33554432), U(33554433)),
 ("heads: the third byte of a short suffix lost", C, 45, "{three}", ""),
 ("heads: shared bytes not skipped", C, 47, "v29 = mk_i_narrow((uint64_t)(v28) + (uint64_t)(v3), 32);", "v29 = v28;"),
 ("find: cutoff passes equal heads", C, 49, "v13 = ((uint64_t)(v12) < (uint64_t)(v1));", "v13 = ((uint64_t)(v12) <= (uint64_t)(v1));"),
 ("find: a long run of equal heads cut at two", C, 50, f"v17 = mk_i_narrow((uint64_t)(v16) + (uint64_t)({U(1)}), 64);", "v17 = v16;"),
 ("find: the group after the run skipped", C, 53, f"v12 = mk_i_narrow((uint64_t)(v9) + (uint64_t)({U(1)}), 64);", "v12 = v9 + (v9 == 0);"),
 ("find: the first row of a group skipped", C, 53, "v17 = mk_fn52(&((*v0)), &((*v1)), v3, &((*v4)), v10, v16);", "v17 = mk_fn52(&((*v0)), &((*v1)), v3, &((*v4)), v10 + 1, v16);"),
 ("find: keys of 4096 bytes compare no bytes", C, "mk_order_bytes", "memcmp(a, b, n)", "memcmp(a, b, n & 4095)"),
 ("find: bytes compared as signed", C, "mk_order_bytes", "return memcmp(a, b, n);", "for (uint64_t i = 0; i < n; i++) if (a[i] != b[i]) return (int8_t)a[i] < (int8_t)b[i] ? -1 : 1; return 0;"),
 ("find: a damaged row answers absent", C, 52, "return UINT64_C(65537);", "return UINT64_C(65536);"),
 ("binding: encode messages swapped", B, None, '1 => Err(invalid("truncated sorted run")),\n        2 => Err(invalid("sorted-run row exceeds limits")),\n        ..DONE => return prefix::encode', '2 => Err(invalid("truncated sorted run")),\n        1 => Err(invalid("sorted-run row exceeds limits")),\n        ..DONE => return prefix::encode'),
 ("binding: decode message 5 says 6", B, None, '5 => Err(invalid("sorted-run prefix expanded length differs"))', '5 => Err(invalid("sorted-run last boundary differs"))'),
 ("binding: encode always falls back (room too small)", B, None, "let bound = prefix::max_encoded_len(rows.len());", "let bound = rows.len();"),
 ("binding: heads always fall back", B, None, "let count = offsets.len() / 8;", "let count = offsets.len().div_ceil(8) + 1;"),
 ("binding: every miss falls back to Rust", B, None, "ABSENT => None,", "ABSENT => return None,"),
 ("binding: every hit with heads falls back to Rust", B, None, "    if reference() {\n        return None;\n    }\n    // SAFETY: the descriptors cover borrowed items, which the function only\n    // reads. It accepts", "    if reference() || !heads.is_empty() {\n        return None;\n    }\n    // SAFETY: the descriptors cover borrowed items, which the function only\n    // reads. It accepts"),
 ("binding: failed order check falls back in index", B, None, '        4 => Err(invalid("sorted-run keys or first boundary differ")),\n        5 => Err(invalid("oversized', '        4 => return None,\n        5 => Err(invalid("oversized'),
 ("binding: keys of 4096 bytes lose the last one", B, None, "&Slice::of(key),", "&Slice::of(&key[..key.len().min(MAX_KEY - 1)]),"),
 ("binding: damaged heads are not refused", B, None, "u16::try_from(shared).ok()?", "shared as u16"),
 ("binding: outside of tests always the reference", B, None, "    #[cfg(not(feature = \"test-utils\"))]\n    false", "    #[cfg(not(feature = \"test-utils\"))]\n    cfg!(not(test))"),
 ("reader: decoder not connected", READ, None, "            blocks::decode_into(", "            prefix::decode_into("),
 ("reader: heads not connected", READ, None, "if let Some((shared, heads)) = blocks::heads(&self.bytes, &self.offsets) {", "if let Some((shared, heads)) = blocks::heads(&self.bytes, &self.offsets).filter(|_| false) {"),
 ("reader: find not connected", READ, None, "blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key)", "blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key).filter(|_| false)"),
 ("writer: encoder not connected", WRITE, None, "blocks::encode_into(raw, &mut self.prefixed)?;", "prefix::encode_into(raw, &mut self.prefixed)?;"),
 # 24 turned out to change nothing (mk_i_shr masks the count only); these two replace it.
 ("encode: shared lengths from 2,048 lose a bit", C, 33, f"v27 = mk_i_shr(v2, {U(8)}, 32, 0);", f"v27 = mk_i_shr(v2, {U(8)}, 32, 0) & 7;"),
 ("encode: high byte of the shared length dropped", C, 33, f"v27 = mk_i_shr(v2, {U(8)}, 32, 0);", "v27 = 0;"),
 # 11 also changes nothing (the byte loop repairs a short skip); this replaces it.
 ("shared bytes: skips past a difference after 64 bytes", C, "mk_shared_bytes", "if (different) return i + (uint64_t)__builtin_ctzll(different) / 8;", "if (different) return i + (uint64_t)__builtin_ctzll(different) / 8 + (i >= 64);"),
 # Edits that the source check accepted; do the tests catch them?
 ("writer: flush_block never asks for a coded block", WRITE, None, "self.encoder.encode(&self.raw, allow_prefix, self.codec)?", "self.encoder.encode(&self.raw, allow_prefix && false, self.codec)?"),
 ("writer: check_block never allows a coded block", WRITE, None, "Ok(first != last && metadata_end + 4 <= MAX_DIRECTORY)", "Ok(false && first != last && metadata_end + 4 <= MAX_DIRECTORY)"),
 ("parallel writer never asks for a coded block", R / "src/write_parallel.rs", None, ".encode(&block.raw, block.first != block.last, codec)", ".encode(&block.raw, false, codec)"),
 ("reader: boundary keys out of order admitted", READ, None, "            if first > last\n", "            if false\n"),
 ("writer: another length in the directory", WRITE, None, "        directory.extend(len.to_le_bytes());", "        directory.extend((len + 1).to_le_bytes());"),
]
ONLY = {int(x) for x in sys.argv[6:]}  # optional: only these numbers
def scope(text, fn):
    if fn is None: return 0, len(text)
    name = f"mk_fn{fn}" if isinstance(fn, int) else fn
    m = [x for x in re.finditer(rf"^static[^\n]*\b{name}\([^\n]*\) \{{$", text, re.M)]
    assert len(m) == 1, (name, len(m))
    return m[0].start(), text.index("\n}\n", m[0].start())
env = dict(os.environ, CARGO_TARGET_DIR=target)
def test(*args, limit=900):
    try: p = subprocess.run(["cargo", "test", "--locked", "--offline", "-p", "kasumi-frozen-run", "--features", "makoto-blocks", *args], cwd=tree, env=env, capture_output=True, text=True, timeout=limit)
    except subprocess.TimeoutExpired: return "timeout", ""
    o = p.stdout + p.stderr
    if "could not compile" in o or "error occurred" in o.lower() and "cc" in o: return "BUILD", o[-1500:]
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", o, re.M)))
    return ("pass" if p.returncode == 0 else "fail"), ", ".join(failed)[:400] or ("" if p.returncode == 0 else o[-300:].replace("\n", " | "))
for k, (name, path, fn, before, after) in enumerate(D):
    if k not in ONLY if ONLY else k % workers != worker: continue
    old = path.read_text(); a, z = scope(old, fn); body = old[a:z]
    if before == "{three}":  # big(a, b, c, 0) after n == 3 becomes big(a, b, 0, 0)
        calls = [m for m in re.finditer(r"mk_fn44\((\w+), (\w+), (\w+), (\S+)\);", body)]
        m = [x for x in calls if x.group(4) == "UINT64_C(0)" and not x.group(3).startswith("UINT")]
        assert len(m) == 1, [x.group(0) for x in calls]
        before, after = m[0].group(0), m[0].group(0).replace(m[0].group(3) + ", UINT64_C(0)", "UINT64_C(0), UINT64_C(0)")
    n = body.count(before)
    if n == 0: line = f"{k:02} NOT PLANTED ({n} sites) {name}"
    else:
        # every loop version of the same statement changes together
        path.write_text(old[:a] + body.replace(before, after) + old[z:])
        t = time.time(); r, w = test("--lib", "makoto_blocks"); stage = "port tests"
        # On a busy disk the live tests take twenty minutes. QUICK leaves them out.
        if r == "pass" and os.environ.get("QUICK"): r, w = test("--lib", "--", "--skip", "live"); stage = "unit tests without live"
        elif r == "pass": r, w = test("--lib"); stage = "all unit tests"
        if r == "pass" and not os.environ.get("QUICK"): r, w = test(); stage = "whole crate"
        path.write_text(old)
        line = f"{k:02} {'CAUGHT' if r in ('fail', 'timeout') else 'SURVIVED' if r == 'pass' else r} sites={n} [{stage} {r}] {name} :: {w} ({time.time()-t:.0f}s)"
    with out.open("a") as f: f.write(line + "\n")
