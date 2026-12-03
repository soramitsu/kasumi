#!/usr/bin/env python3
"""Translate the optimized binary32 comparison used by Kasumi's ranked row sort."""
import re
import subprocess
import tempfile
from pathlib import Path

from mir_api import compiler
from ordered_query_api import checked
from publication import at
from rust_source import ROOT, write_or_check


def compile_comparison():
    caller = checked("kasumi-query/src/lib", "fn order<")
    at(caller, """if request.sort.is_empty() {
        let rank = right.score.unwrap_or_default().total_cmp(&left.score.unwrap_or_default());
        if !rank.is_eq() { return rank; }
    } left.id.cmp(right.id)""")
    compiler()
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "score.rs"
        ir = src.with_suffix(".ll")
        src.write_text("""#![crate_type="lib"]
#[unsafe(no_mangle)]
pub fn kasumi_score_before(left: u32, right: u32) -> bool {
    f32::from_bits(right).total_cmp(&f32::from_bits(left)).is_lt()
}
""")
        subprocess.run(["rustc", "--edition=2024", "--emit=llvm-ir", "-Copt-level=2",
                        str(src), "-o", str(ir)], cwd=ROOT, check=True)
        return ir.read_text()


def translate(ir):
    signature = re.search(r"^define [^\n{]*\bi1 @kasumi_score_before\(i32 [^,]*%left, "
                          r"i32 [^)]*%right\)[^{]*\{\n(.*?)\n\}", ir, re.M | re.S)
    if not signature:
        raise ValueError("compiled score comparison has an unrecognized signature")
    names = {"%left": "left", "%right": "right"}
    ops = []
    statements = [s.strip() for s in signature[1].splitlines()]
    if statements.pop(0) != "start:":
        raise ValueError("compiled score comparison gained control flow")
    for i, s in enumerate(statements[:-1]):
        m = re.fullmatch(r"(%\w+) = (ashr|lshr|xor|icmp slt) i32 (%\w+), (%\w+|\d+)", s)
        if not m:
            raise ValueError(f"unexpected instruction in score comparison: {s}")
        dest, op, left, right = m.groups()
        a = names[left]
        b = names[right] if right.startswith("%") else right
        if op in ("ashr", "lshr") and (not b.isdigit() or int(b) >= 32):
            raise ValueError("expected in-range constant shift on i32")
        expr = {"ashr": f"{a}.sshiftRight {b}", "lshr": f"{a} >>> {b}",
                "xor": f"{a} ^^^ {b}", "icmp slt": f"{a}.slt {b}"}[op]
        names[dest] = f"v{i}"
        ops.append(f"  let v{i} := {expr}")
    ret = re.fullmatch(r"ret i1 (%\w+)", statements[-1])
    if not ret:
        raise ValueError("expected a returned score comparison")
    return "\n".join(ops + ["  " + names[ret[1]]])


if __name__ == "__main__":
    write_or_check("TextRankSource", """-- Generated from the pinned Rust standard library's f32::total_cmp.
import Std
namespace Kasumi.TextRank.Source

def before (left right : BitVec 32) : Bool :=
""" + translate(compile_comparison()) + "\n\nend Kasumi.TextRank.Source\n")
