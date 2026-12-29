#!/usr/bin/env python3
"""Check the block package and compare its generated C with the vendored file."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
QUERY = HERE.parent.parent / "kasumi-query/makoto/regenerate.py"
OUTPUT = "blocks/blocks.c"

LAYOUTS = [
    "typedef struct { uint8_t *data; uint64_t len; } makoto_6kasumi_slice_uint8_t;",
    "typedef struct { uint16_t *data; uint64_t len; } makoto_6kasumi_slice_uint16_t;",
    "typedef struct { uint32_t *data; uint64_t len; } makoto_6kasumi_slice_uint32_t;",
]
BYTES = "const makoto_6kasumi_slice_uint8_t *"
OFFSETS = "const makoto_6kasumi_slice_uint16_t *"
HEADS = "const makoto_6kasumi_slice_uint32_t *"
OUT_BYTES = "makoto_6kasumi_slice_uint8_t *"
OUT_OFFSETS = "makoto_6kasumi_slice_uint16_t *"
OUT_HEADS = "makoto_6kasumi_slice_uint32_t *"
EXPORTS = {
    "encode": [BYTES, OUT_BYTES],
    "decode": [BYTES, BYTES, BYTES, OUT_BYTES, OUT_OFFSETS],
    "index": [BYTES, BYTES, BYTES, OUT_OFFSETS],
    "heads": [BYTES, OFFSETS, OUT_HEADS],
    "find": [BYTES, OFFSETS, HEADS, "uint64_t ", BYTES],
}

# Each change to the source must leave an obligation of the named kind open.
MUTATIONS = [
    ("half", "low | (high << 8)", "low | (high << 7)", "postcondition"),
    ("lengths", "(quad(&s, at + 2) << 16)", "(quad(&s, at + 1) << 16)", "postcondition"),
    ("word", "(quad(&s, at + 4) << 32)", "(quad(&s, at + 4) << 31)", "postcondition"),
    ("put", "out[p + 2] = c;", "out[p + 2] = d;", "postcondition"),
    ("move16", "let x9 = from[q + 9];", "let x9 = from[q + 10];", "precondition"),
    ("copy", "if m <= 32 {\n            return;", "if m <= 33 {\n            return;", "postcondition"),
    ("copy", "k + 64 <= to.len()", "k + 48 <= to.len()", "precondition"),
    ("repeat", "rows[k + i] = rows[j + i];", "rows[k + i] = rows[k + i];", "invariant_preserved"),
    ("shared", "return i as u32;", "return i as u32 + 1;", "postcondition"),
    ("prefix", "(b + i) as usize + 8 > right.len()", "(b + i) as usize + 7 > right.len()", "precondition"),
    ("prefix", "if i + c < n { i + c } else { n }", "i + c", "postcondition"),
    ("after", "return x > y;\n    }\n    an > bn", "return x > y;\n    }\n    an >= bn", "postcondition"),
    ("follows", "let tie: bool = an > bn;", "let tie: bool = an >= bn;", "postcondition"),
    ("equal", "if n as usize != right.len() {", "if n as usize > right.len() {", "postcondition"),
    ("key_part", "(head & 65535) as u32\n}\n\n// The value length", "(head & 65534) as u32\n}\n\n// The value length", "postcondition"),
    ("opens", "equal(&bytes, 6, n, &first)", "equal(&bytes, 0, n, &first)", "postcondition"),
    ("starts", "if size > 32768 && at < total {", "if size > 32767 && at < total {", "precondition"),
    ("remaining", "    if !equal(&bytes, prior, width, &last) {\n        return 6;", "    if !equal(&bytes, prior, width, &last) {\n        return 5;", "postcondition"),
    ("index", "if size > 32768 { 1 } else { size / 6 }", "if size > 32767 { 1 } else { size / 6 }", "precondition"),
    ("header", "let h1 = (high >> 8) as u8;", "let h1 = (high >> 7) as u8;", "assert"),
    ("compress", "let rest = n - shared;", "let rest = n;", "precondition"),
    ("shorten", "let end = compress(&rows, &mut out, index, at, pos, prior, width, n, value);", "let end = compress(&rows, &mut out, index, at, pos, prior, 0, n, value);", "precondition"),
    ("encode", "room < size + 2 * (size / 6)", "room < size + 2 * (size / 7)", "precondition"),
    ("rest_part", "((head >> 16) & 65535) as u32", "((head >> 15) & 65535) as u32", "postcondition"),
    ("begin", "out[p + 1] = l1;", "out[p + 1] = l0;", "postcondition"),
    ("climbs", "after(&input, at + 8, rest, &rows, prior + shared, width - shared)", "after(&input, at + 8, rest, &rows, prior, width)", "postcondition"),
    ("expand", "repeat(&mut rows, prior, key, shared);", "repeat(&mut rows, prior, key, 0);", "precondition"),
    ("restore", "if shared > width || n > 4096 || value > 33554432 {", "if n > 4096 || value > 33554432 {", "assert"),
    ("restore", "if end as usize > raw {", "if end as usize > raw + 1 {", "precondition"),
    ("restore", "if pos as usize != raw {", "if pos as usize > raw {", "postcondition"),
    ("decode", "offsets.len() < raw / 6", "offsets.len() < raw / 7", "precondition"),
    ("sample", "if n >= 4 && i + 4 <= s.len() {", "if i + 4 <= s.len() {", "precondition"),
    ("holds", "&& n >= shared", "&& n > shared", "postcondition"),
    ("mark", "place += 8;", "place += 7;", "invariant_preserved"),
    ("heads", "let least: u32 = if n < m { n } else { m };", "let least: u32 = n;", "precondition"),
    ("cutoff", "if (held as u64) < head {", "if (held as u64) <= head {", "precondition"),
    ("stretch", "cutoff(&sampled, head as u64 + 1, a + 2)", "cutoff(&sampled, head as u64, a + 2)", "postcondition"),
    ("sort", "return if x < y { 0 } else { 2 };", "return if x < y { 2 } else { 0 };", "postcondition"),
    ("halve", "high = middle;", "high = middle + 1;", "invariant_preserved"),
    ("near", "let stop = 8 * (c + 1);", "let stop = 8 * c;", "postcondition"),
    ("find", "|| shared > key.len() as u64", "|| shared > key.len() as u64 + 1", "precondition"),
]


def query_script():
    spec = importlib.util.spec_from_file_location("query_regenerate", QUERY)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def reject_example(kamotsu, fitted, package):
    """Change a status in the source and its specification. An example must notice."""
    broken = Path(tempfile.mkdtemp(dir=fitted.parent)) / "broken-example"
    package(fitted, broken)
    for name, before, after in (
        ("blocks.mkt", "if pos as usize != raw {\n        return 5;", "if pos as usize != raw {\n        return 7;"),
        ("blocks.spec.mkt", "if pos != raw {\n            5", "if pos != raw {\n            7"),
        ("blocks.proof.mkt", "raw, j, at, pos, width, end) == 5", "raw, j, at, pos, width, end) == 7"),
    ):
        path = broken / "src" / name
        original = path.read_text()
        if original.count(before) != 1:
            raise SystemExit(f"Expected one mutation site in {name}.")
        path.write_text(original.replace(before, after))
    check = subprocess.run(
        [kamotsu, "--package", broken, "check"], capture_output=True, text=True
    )
    diagnostic = check.stdout + check.stderr
    errors = [line for line in diagnostic.splitlines() if line.startswith("error")]
    if check.returncode != 1 or not errors or "blocks::@example" not in errors[0]:
        raise SystemExit(f"Expected an example to reject the changed specification.\n{diagnostic}")
    print("Negative control passed. An example rejects another specification.")


def regenerate(work):
    query = query_script()
    for tool in ("kamotsu", "makotoc"):
        path = shutil.which(tool)
        if not path:
            raise SystemExit(f"Missing {tool} on PATH. See makoto/README.md.")
        shutil.copy(path, work / tool)
    kamotsu, fitted = work / "kamotsu", work / "fitted"
    query.package(HERE / "blocks", fitted)
    base = [kamotsu, "--package", fitted]
    subprocess.run([*base, "fmt", "--check"], check=True)
    subprocess.run([*base, "check"], check=True)
    with ThreadPoolExecutor(4) as pool:
        controls = [
            pool.submit(query.reject_mutation, kamotsu, fitted, f"blocks::{item}", *change)
            for item, *change in MUTATIONS
        ]
        controls.append(pool.submit(reject_example, kamotsu, fitted, query.package))
        for control in controls:
            control.result()
    subprocess.run([*base, "test", "--native"], check=True)
    build = [*base, "build", "--release", "--unreviewed", "--native-proofs"]
    subprocess.run(build, check=True)
    release = fitted / "target/release"
    subprocess.run(
        [*base, "verify", "--unreviewed", release / "kasumi.ofuda", release / "kasumi"],
        check=True,
    )
    generation = release.resolve()
    subprocess.run([*build, "--locked"], check=True)
    if generation != release.resolve():
        raise SystemExit("Locked rebuild produced a different release generation.")
    emitted = json.loads(subprocess.check_output(
        [work / "makotoc", "emit-c", "--library-json", "--release", fitted]
    ))
    header = emitted["header"]
    for layout in LAYOUTS:
        if layout not in header:
            raise SystemExit(f"Unexpected Makoto layout. Expected {layout}")
    for name, parameters in EXPORTS.items():
        arguments = ", ".join(f"{kind}v{i}" for i, kind in enumerate(parameters))
        prototype = f"uint64_t makoto_6kasumi_6blocks_{name}({arguments});"
        if prototype not in header:
            raise SystemExit(f"Unexpected Makoto signature. Expected {prototype}")
    if header.count("makoto_6kasumi_6blocks_") != len(EXPORTS):
        raise SystemExit("Unexpected Makoto export.")
    return emitted["source"].encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace generated code after verification")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        result = regenerate(Path(tmp))
    path = HERE / OUTPUT
    if args.write:
        path.write_bytes(result)
        print(f"Updated {OUTPUT}.")
    elif path.read_bytes() != result:
        raise SystemExit(f"{OUTPUT} differs. Review tool versions before using --write.")
    else:
        print(f"Verified {OUTPUT} byte for byte.")


if __name__ == "__main__":
    main()
