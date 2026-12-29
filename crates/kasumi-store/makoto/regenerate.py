#!/usr/bin/env python3
"""Check the ordered page package and compare its generated C with the vendored file."""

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
OUTPUT = "pages/page.c"

BYTES = "makoto_6kasumi_slice_uint8_t"
TREE = "makoto_6kasumi_a16_uint8_t"
OFFSETS = "makoto_6kasumi_slice_uint32_t"
LAYOUTS = [
    f"typedef struct {{ uint8_t *data; uint64_t len; }} {BYTES};",
    f"typedef struct {{ uint8_t data[16]; }} {TREE};",
    f"typedef struct {{ uint32_t *data; uint64_t len; }} {OFFSETS};",
]
EXPORTS = {
    "header": [f"const {BYTES} *", f"const {TREE} *", "uint8_t "],
    "entries": [f"const {BYTES} *", "uint8_t ", "uint64_t ", "uint64_t ", f"{OFFSETS} *"],
}

# Each change to the source must leave an obligation of the named kind open.
MUTATIONS = [
    ("header", "level >= 16", "level > 16", "postcondition"),
    ("header", "count > 128", "count > 129", "postcondition"),
    ("named", "page[4 + i] !=", "page[3 + i] !=", "postcondition"),
    ("key", "n > 1024", "n > 1025", "postcondition"),
    ("key", "prior != 0 && !order", "prior != 0 && order", "postcondition"),
    ("order", "tie: bool = an < bn", "tie: bool = an <= bn", "postcondition"),
    ("order", "return x < y;", "return x < y || tie;", "postcondition"),
    ("order", "let y = page[q + i];", "let y = page[p + i];", "precondition"),
    ("order", "while i < m\n", "while i + 1 < m\n", "postcondition"),
    ("order", "p + m > size ||", "p + m >= size ||", "postcondition"),
    ("leaf", "if length > 2048 {", "if length > 2049 {", "precondition"),
    ("leaf", "length > 33554432", "length > 33554433", "precondition"),
    ("leaf", "tag != 1", "tag > 2", "precondition"),
    ("child", "held == 0", "held == 1", "postcondition"),
    ("child", "held > u64::MAX - below", "held >= u64::MAX - below", "postcondition"),
    ("branch", "logical += word(&page, rest + 56)", "logical += word(&page, rest + 48)", "invariant_preserved"),
    ("mark", "offsets[index] = pos;", "offsets[index] = next;", "precondition"),
    ("entries", "level == 0", "level == 1", "postcondition"),
]


def query_script():
    spec = importlib.util.spec_from_file_location("query_regenerate", QUERY)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def reject_example(kamotsu, fitted, package):
    """Lower a bound in the source and its specification. An example must notice."""
    broken = Path(tempfile.mkdtemp(dir=fitted.parent)) / "broken-example"
    package(fitted, broken)
    for name, before, after in (
        ("page.mkt", "count > 128", "count > 127"),
        ("page.spec.mkt", "half_at(s, 21) > 128", "half_at(s, 21) > 127"),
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
    if check.returncode != 1 or not errors or "page::@example" not in errors[0]:
        raise SystemExit(f"Expected an example to reject the changed bound.\n{diagnostic}")
    print("Negative control passed. An example rejects a lower entry bound in the specification.")


def regenerate(work):
    query = query_script()
    for tool in ("kamotsu", "makotoc"):
        path = shutil.which(tool)
        if not path:
            raise SystemExit(f"Missing {tool} on PATH. See makoto/README.md.")
        shutil.copy(path, work / tool)
    kamotsu, fitted = work / "kamotsu", work / "fitted"
    query.package(HERE / "pages", fitted)
    base = [kamotsu, "--package", fitted]
    subprocess.run([*base, "fmt", "--check"], check=True)
    subprocess.run([*base, "check"], check=True)
    with ThreadPoolExecutor(4) as pool:
        controls = [
            pool.submit(query.reject_mutation, kamotsu, fitted, f"page::{item}", *change)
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
        prototype = f"uint32_t makoto_6kasumi_4page_{name}({arguments});"
        if prototype not in header:
            raise SystemExit(f"Unexpected Makoto signature. Expected {prototype}")
    if header.count("uint32_t makoto_6kasumi_4page_") != len(EXPORTS):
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
