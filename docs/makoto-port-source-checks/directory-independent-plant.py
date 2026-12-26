#!/usr/bin/env python3
"""Plants defects in the driver's copies of the generated C, the binding and the callers.
usage: plant.py WORK_DIR   (WORK_DIR holds driver/, target-driver/)"""
import os, re, subprocess, sys, time
from pathlib import Path
W = Path(sys.argv[1]); ON = W / "driver/kv-on"
C, B, D, O, L = (ON / p for p in ("makoto/directory/directory.c", "src/directory_makoto.rs", "src/directory.rs", "src/directory_ordinal.rs", "src/directory_leaf.rs"))
def fn(n, a, b): return (C, f"mk_fn{n}", a, b)
DEFECTS = [
 ("C: surrogates ED A0 accepted", fn(17, "(v21) >= (uint64_t)(UINT64_C(160))", "(v21) >= (uint64_t)(UINT64_C(161))")),
 ("C: UTF-8 lead byte C1 accepted", fn(17, "(v4) < (uint64_t)(UINT64_C(194))", "(v4) < (uint64_t)(UINT64_C(193))")),
 ("C: F4 90 accepted", fn(17, "(v21) >= (uint64_t)(UINT64_C(144))", "(v21) >= (uint64_t)(UINT64_C(145))")),
 ("C: zero test skips one word in eight", fn(23, " | words[6] | words[7])", " | words[6])")),
 ("C: value offset 115 accepted", fn(24, "UINT64_C(116)", "UINT64_C(115)")),
 ("C: value that ends the segment rejected", fn(24, "(v14) > (uint64_t)(v32)", "(v14) >= (uint64_t)(v32)")),
 ("C: child count that just fits rejected", fn(25, "(v17) > (uint64_t)(v19)", "(v17) >= (uint64_t)(v19)")),
 ("C: child offset 2^64-1 accepted", fn(25, "        v11 = v14;", "        v11 = 0;")),
 ("C: row key of 4097 bytes accepted", fn(26, "UINT64_C(4096)", "UINT64_C(4097)")),
 ("C: key kind 2 accepted", fn(26, "(v5) > (uint64_t)(UINT64_C(1))", "(v5) > (uint64_t)(UINT64_C(2))")),
 ("C: equal kinds count as less", fn(21, "(v21) < (uint64_t)(v10)", "(v21) <= (uint64_t)(v10)")),
 ("C: third quartile never recorded", fn(29, "((v17) == (v9))", "((v17) == (v8))")),
 ("C: total not compared", fn(29, "v78 = !(((v18) == (v5)));", "v78 = 0;")),
 ("C: linear search stops one entry late", fn(33, "(v29) >= (uint64_t)(v9)", "(v29) > (uint64_t)(v9)")),
 ("C: upper half starts at the wrong index", fn(38, "v24 = mk_i_narrow((uint64_t)(UINT64_C(3)) * (uint64_t)(v8), 32);", "v24 = mk_i_narrow((uint64_t)(UINT64_C(2)) * (uint64_t)(v8), 32);")),
 ("C: pick takes the child before", fn(9, "(v15) < (uint64_t)(v23)", "(v15) <= (uint64_t)(v23)")),
 ("C: preceding leaves out one child", fn(10, "(v15) > (uint64_t)(UINT64_C(0))", "(v15) > (uint64_t)(UINT64_C(1))")),
 ("C: nth from the third quartile is one off", fn(42, "v29 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v13), 64);", "v29 = mk_i_narrow((uint64_t)(v2) - (uint64_t)(v13) + (v12 == 3), 64);")),
 ("C: last byte of the parent's lower key ignored", fn(45, "UINT64_C(0), v7)", "UINT64_C(0), v7 - 1)")),
 ("C: range status 17 given as 16", fn(46, "UINT64_C(17)", "UINT64_C(16)")),
 ("C: reserved header word not checked", fn(22, "v11 = !(((v10) == (UINT64_C(0))));", "v11 = 0;")),
 ("C: mk_same_bytes ignores bytes 8..n-8 for n = 17..24", (C, "mk_same_bytes", "if (n > 16) {", "if (n > 24) {")),
 ("C: mk_order_bytes compares signed bytes", (C, "mk_order_bytes", "return memcmp(a, b, n);", "for (uint64_t i = 0; i < n; ++i) if (a[i] != b[i]) return (int8_t)a[i] < (int8_t)b[i] ? -1 : 1; return 0;")),
 ("binding: second quartile sent twice", (B, "", "u64::from(info.quartiles[2]) << 48", "u64::from(info.quartiles[1]) << 48")),
 ("binding: messages 9 and 10 exchanged", (B, "", '9 => "directory table value is noncanonical",\n        10 => "value location is out of bounds",', '10 => "directory table value is noncanonical",\n        9 => "value location is out of bounds",')),
 ("binding: exclusive never passed", (B, "", "u8::from(exclusive),", "u8::from(exclusive && false),")),
 ("binding: successor returns the entry itself", (B, "", "Some((found.index + 1, end))", "Some((found.index, end))")),
 ("binding: pick leaves the ordinal", (B, "", "    *ordinal = rest;", "    let _ = rest;")),
 ("binding: lower and upper key exchanged", (B, "", "            &Bytes::of(lower),\n            &Bytes::of(upper),", "            &Bytes::of(upper),\n            &Bytes::of(lower),")),
 ("binding: table key sent as a row key", (B, "", "u8::from(key.row.is_some())", "1")),
 ("binding: status 15 taken as success", (B, "", "if status < FIRST_PLACE {\n        Err", "if status < 15 {\n        Err")),
 ("binding: preceding asks for one child more", (B, "", "index as u64) };\n    let result = (sum", "index as u64 + 1) };\n    let result = (sum")),
 ("binding: every match counts as equal", (B, "", "equal: place & EQUAL != 0,", "equal: true,")),
 ("binding: nth(0) answers None (only a slower fallback)", (B, "", "(at >= FIRST_PLACE).then_some", "(at > FIRST_PLACE).then_some")),
 ("caller: ordinal_after one too few", (O, "", "found.index as u64 + 1", "found.index as u64")),
 ("caller: leaf_after searches exclusively", (L, "", "makoto::floor(&buffer.bytes, &info, first.key(), false)", "makoto::floor(&buffer.bytes, &info, first.key(), true)")),
 ("caller: previous/seek with the bound inverted", (D, "", "makoto::floor(&page, &info, upper, exclusive)", "makoto::floor(&page, &info, upper, !exclusive)")),
 ("caller: get reads the value one byte late", (D, "", "page[at..].split_at(makoto::key_len(page, at))", "page[at + 1..].split_at(makoto::key_len(page, at))")),
]
env = dict(os.environ, CARGO_TARGET_DIR=str(W / "target-driver"))
def build():
    d = subprocess.run(["cargo", "build", "--release", "--offline"], cwd=W / "driver", env=env, capture_output=True, text=True)
    return d.returncode, d.stderr
def run():
    try:
        d = subprocess.run([str(W / "target-driver/release/driver"), "1", "10"], capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired:
        return "timeout", []
    text = (d.stdout + d.stderr).splitlines()
    return d.returncode, [x for x in text if "BAD" in x or "panicked" in x or "mismatches" in x]
caught = 0
for name, (path, scope, a, b) in DEFECTS:
    old = path.read_text()
    start = 0
    if scope:
        m = list(re.finditer(r"^static .*\b" + scope + r"\(.*\{$", old, re.M)); start = m[0].start()
    at = old.find(a, start)
    if at < 0:
        print("NOT APPLICABLE", name, flush=True); continue
    path.write_text(old[:at] + b + old[at + len(a):])
    try:
        code, err = build()
        if code:
            print("BUILD FAILED", name, err[-400:], flush=True); continue
        code, lines = run()
        caught += code != 0
        print("CAUGHT" if code else "MISSED", name, "| exit", code, "|", lines[-1][:120] if lines else "", "| first:", lines[0][:140] if lines else "", flush=True)
    finally:
        path.write_text(old)
code, _ = build(); print("restored build", code, run())
print("caught", caught, "of", len(DEFECTS))
