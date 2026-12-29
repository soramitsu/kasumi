#!/usr/bin/env python3
"""Time hand edits of the generated page decoder that stand for compiler changes.

python3 -B benchmarks/makoto-port/pages-variants.py RUSTC DIRECTORY [NAME=FILE.c ...]

Every NAME adds the C that makotoc generated for another version of the package.
`split` leaves the key order to a second pass in Rust. Each edit replaces function bodies in crates/kasumi-store/makoto/pages/page.c.
Nothing here is proven or shipped. The harness compares every accepted page
with a Rust copy of the decoder before it times anything.
"""
import os
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = HERE.parents[1] / "crates/kasumi-store/makoto/pages/page.c"
HALF, FOUR, WORD, ORDER = 8, 9, 10, 11


def body(source, number, text):
    """Replace the body of the internal function mk_fnNUMBER."""
    pattern = r"(static inline [^\n]* mk_fn%d\([^;{\n]*\)) \{\n.*?\n\}\n" % number
    result, count = re.subn(
        pattern, lambda m: m[1] + " {\n" + text + "\n}\n", source, flags=re.S
    )
    assert count == 1, number
    return result


def loads(source):
    for number, bits in ((HALF, 16), (FOUR, 32), (WORD, 64)):
        source = body(
            source,
            number,
            f"    uint{bits}_t x; memcpy(&x, v0->data + v1, {bits // 8});"
            f" return __builtin_bswap{bits}(x);",
        )
    return source


def assume(source):
    """State the proven precondition of the key order, which the C ignores."""
    start = source.index("    v0 = &view0;\n", re.search(r"mk_fn%d\([^;{\n]*\) \{" % ORDER, source).end())
    condition = "(uint64_t)v1 + v2 <= v0->len && (uint64_t)v3 + v4 <= v0->len"
    return (
        source[:start]
        + f"    v0 = &view0;\n    if (!({condition})) __builtin_unreachable();\n"
        + source[start + len("    v0 = &view0;\n") :]
    )


LENGTHS = "    uint32_t n = v2 < v4 ? v2 : v4; uint8_t tie = v2 < v4;\n"
GUARD = "    if ((uint64_t)v1 + n > v0->len || (uint64_t)v3 + n > v0->len) return 0;\n"
COMPARE = (
    "    int c = memcmp(v0->data + v1, v0->data + v3, n);\n"
    "    return c == 0 ? tie : c < 0;"
)


def main():
    rustc, directory = sys.argv[1], pathlib.Path(sys.argv[2])
    directory.mkdir(parents=True, exist_ok=True)
    source = "#include <string.h>\n" + SOURCE.read_text()
    variants = {
        "current": source,
        "loads": loads(source),
        "memcmp": body(source, ORDER, LENGTHS + GUARD + COMPARE),
        "unguarded": body(source, ORDER, LENGTHS + COMPARE),
        "loads_unguarded": body(loads(source), ORDER, LENGTHS + COMPARE),
        "assumed": assume(source),
        "split": body(source, ORDER, "    return 1;"),
    }
    for argument in sys.argv[3:]:
        name, _, path = argument.partition("=")
        variants[name] = pathlib.Path(path).read_text()
    symbols = "{0}, {0}_6kasumi_4page_header, {0}_6kasumi_4page_entries"
    calls = [
        f"variant!({symbols.format(name)}, {str(name == 'split').lower()});\n"
        for name in variants
    ]
    table = "".join(f'("{name}", {name}), ' for name in ["rust", *variants])
    (directory / "variants.rs").write_text(
        "".join(calls)
        + f"const DECODERS: [(&str, Decoder); {len(variants) + 1}] = [{table}];\n"
    )
    objects = []
    for name, text in variants.items():
        path = directory / f"{name}.c"
        path.write_text(text.replace("makoto_6kasumi", f"{name}_6kasumi"))
        subprocess.run(
            ["cc", "-O3", "-std=c11", "-c", path, "-o", path.with_suffix(".o")],
            check=True,
        )
        objects += ["-C", f"link-arg={path.with_suffix('.o')}"]
    binary = directory / "bench"
    subprocess.run(
        [rustc, "--edition", "2024", "-C", "opt-level=3", "-C", "codegen-units=1"]
        + [HERE / "pages-variants.rs", "-o", binary]
        + objects,
        check=True,
        env={**os.environ, "PAGES_VARIANTS": str(directory.resolve())},
    )
    for run in range(7):
        print(f"# run {run + 1} load {os.getloadavg()}", flush=True)
        subprocess.run([binary], check=True)


main()
