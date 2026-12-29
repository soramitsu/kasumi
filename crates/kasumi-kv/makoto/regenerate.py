#!/usr/bin/env python3
"""Check the directory page package and compare its generated C with the vendored file."""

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
OUTPUT = "directory/directory.c"

BYTES = "makoto_6kasumi_slice_uint8_t"
GROUP = "makoto_6kasumi_a16_uint8_t"
LAYOUTS = [
    f"typedef struct {{ uint8_t *data; uint64_t len; }} {BYTES};",
    f"typedef struct {{ uint8_t data[16]; }} {GROUP};",
]
SLICE = f"const {BYTES} *"
EXPORTS = {
    "validate": [SLICE, f"const {GROUP} *", "uint64_t "],
    "floor": [SLICE, "uint64_t ", SLICE, SLICE, "uint8_t ", "uint8_t "],
    "nth": [SLICE, "uint64_t ", "uint64_t "],
    "pick": [SLICE, "uint64_t *"],
    "preceding": [SLICE, "uint64_t "],
    "within": [SLICE, "uint64_t ", SLICE, SLICE],
}

# Each change to the source must leave an obligation of the named kind open.
MUTATIONS = [
    ("half", "(high << 8)", "(high << 7)", "postcondition"),
    ("character", "first == 224 && second < 160", "first == 224 && second < 159", "postcondition"),
    ("character", "first > 244", "first > 245", "postcondition"),
    ("character", "i + 3 > end", "i + 2 > end", "bounds"),
    ("sort", "tie: u32 = if an < bn { 0 }", "tie: u32 = if an <= bn { 0 }", "postcondition"),
    ("sort", "return if x < y { 0 } else { 2 };", "return if x < y { 2 } else { 0 };", "postcondition"),
    ("compare", "if held > kind {", "if held >= kind {", "postcondition"),
    ("starts", "quad(&page, 16) != 2", "quad(&page, 16) != 1", "postcondition"),
    ("starts", "&page, 20, &group", "&page, 21, &group", "postcondition"),
    ("empty", "while i < page.len()\n", "while i + 1 < page.len()\n", "postcondition"),
    ("value", "offset < 116", "offset < 100", "postcondition"),
    ("value", "length > 41943040", "length > 41943041", "postcondition"),
    ("child", "held == 0", "held == 1", "postcondition"),
    ("child", "held > u64::MAX - total", "held >= u64::MAX - total", "postcondition"),
    ("key", "n > 1024", "n > 1025", "postcondition"),
    ("key", "if kind == 0 && m != 0 {", "if kind == 1 && m != 0 {", "postcondition"),
    ("follows", "m, kind, shared) == 0", "m, kind, shared) != 2", "postcondition"),
    ("entries", "risen = prior == 0 ||", "risen = prior == 64 ||", "precondition"),
    ("entries", "index == second", "index == first + 1", "invariant_preserved"),
    ("entries", "total != held", "total > held", "postcondition"),
    ("limits", "level >= 48", "level > 48", "postcondition"),
    ("find", "if met >= limit {", "if met > limit {", "precondition"),
    ("find", "index += 1;\n    }\n    best", "index += 2;\n    }\n    best", "invariant_preserved"),
    ("resume", "if known && from < stop {", "if known {", "precondition"),
    ("part", "if after { split } else { low }", "if after { low } else { split }", "postcondition"),
    ("search", "count < 16", "count < 17", "postcondition"),
    ("after", "    if end > used {\n        return 0;", "    if end >= used {\n        return 0;", "postcondition"),
    ("position", "index == count - 1", "index == count - 2", "postcondition"),
    ("opens", "64 + lower.len() > page.len()", "65 + lower.len() > page.len()", "postcondition"),
    ("range", "return 16;", "return 17;", "postcondition"),
    ("pick", "if rest < held {", "if rest <= held {", "precondition"),
    ("preceding", "held >= u64::MAX - total", "held > u64::MAX - total", "precondition"),
]


def query_script():
    spec = importlib.util.spec_from_file_location("query_regenerate", QUERY)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def reject_example(kamotsu, fitted, package):
    """Change the version in the source and its specification. An example must notice."""
    broken = Path(tempfile.mkdtemp(dir=fitted.parent)) / "broken-example"
    package(fitted, broken)
    for name, before, after in (
        ("directory.mkt", "quad(&page, 16) != 2", "quad(&page, 16) != 3"),
        ("directory.spec.mkt", "quad_at(s, 16) == 2", "quad_at(s, 16) == 3"),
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
    if check.returncode != 1 or not errors or "directory::@example" not in errors[0]:
        raise SystemExit(f"Expected an example to reject the changed version.\n{diagnostic}")
    print("Negative control passed. An example rejects another version in the specification.")


def regenerate(work):
    query = query_script()
    for tool in ("kamotsu", "makotoc"):
        path = shutil.which(tool)
        if not path:
            raise SystemExit(f"Missing {tool} on PATH. See makoto/README.md.")
        shutil.copy(path, work / tool)
    kamotsu, fitted = work / "kamotsu", work / "fitted"
    query.package(HERE / "directory", fitted)
    base = [kamotsu, "--package", fitted]
    subprocess.run([*base, "fmt", "--check"], check=True)
    subprocess.run([*base, "check"], check=True)
    with ThreadPoolExecutor(4) as pool:
        controls = [
            pool.submit(query.reject_mutation, kamotsu, fitted, f"directory::{item}", *change)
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
        prototype = f"uint64_t makoto_6kasumi_9directory_{name}({arguments});"
        if prototype not in header:
            raise SystemExit(f"Unexpected Makoto signature. Expected {prototype}")
    if header.count("makoto_6kasumi_9directory_") != len(EXPORTS):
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
