#!/usr/bin/env python3
"""Translate both compiled binary32 comparisons used by Kasumi's ranked row sort."""
import re
import subprocess
import tempfile
from pathlib import Path

from mir_api import compiler
from mutation import exactly
from ordered_query_api import checked
from publication import at
from rust_source import ROOT, body, read, write_or_check


def check_wiring():
    caller = checked("kasumi-query/src/lib", "fn order<")
    at(caller, """if request.sort.is_empty() {
        return rank::query_compare(left.score, left.id, right.score, right.id);
    } left.id.cmp(right.id)""")
    rank = read("crates/kasumi-query/src/rank.rs")
    at(rank, '#[cfg(not(feature = "makoto-rank"))] pub(crate) use rust_compare as compare;')
    at(rank, '#[cfg(not(all(test, feature = "makoto-rank")))] pub(crate) use compare as query_compare;')
    exactly(body(rank, "fn rust_score("),
            "right.unwrap_or_default().total_cmp(&left.unwrap_or_default())")
    exactly(body(rank, "fn rust_compare("),
            "rust_score(left, right).then_with(|| left_id.cmp(right_id))")
    exactly(body(rank, "fn score("), """
        let rank = inline::makoto_6kasumi_4rank_score(
            left.unwrap_or_default().to_bits(), right.unwrap_or_default().to_bits(),
        );
        match rank {
            0 => Ordering::Less, 1 => Ordering::Equal, 2 => Ordering::Greater,
            _ => unreachable!("unexpected score comparison status {rank}"),
        }
    """)
    exactly(body(rank, "fn compare("), """
        score(left, right).then_with(|| {
            inline::ordering_makoto_6kasumi_4rank_id(left_id.as_bytes(), right_id.as_bytes())
        })
    """)
    exactly(body(read("crates/kasumi-query/makoto/rank/inline.rs"),
                 "fn ordering_makoto_6kasumi_4rank_id("), "v0.cmp(v1)")


def compile_comparison(makoto):
    # Instantiate the actual production module with equal IDs. This removes
    # only the tie break, whose ascending byte order is checked above.
    compiler()
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "score.rs"
        ir = src.with_suffix(".ll")
        rank = ROOT / "crates/kasumi-query/src/rank.rs"
        src.write_text(f'''#![crate_type="lib"]
#[path = r"{rank}"]
mod rank;
''' + """
#[unsafe(no_mangle)]
pub fn kasumi_score_before(left: u32, right: u32) -> bool {
    rank::query_compare(Some(f32::from_bits(left)), "", Some(f32::from_bits(right)), "").is_lt()
}
""")
        features = ["--cfg", 'feature="makoto-rank"'] if makoto else []
        subprocess.run(["rustc", "--edition=2024", "--emit=llvm-ir", "-Copt-level=2",
                        *features, str(src), "-o", str(ir)], cwd=ROOT, check=True)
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
        m = re.fullmatch(r"(%[\w.]+) = (ashr|lshr|xor|icmp slt) i32 (%[\w.]+), (%[\w.]+|\d+)", s)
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
    ret = re.fullmatch(r"ret i1 (%[\w.]+)", statements[-1])
    if not ret:
        raise ValueError("expected a returned score comparison")
    return "\n".join(ops + ["  " + names[ret[1]]])


if __name__ == "__main__":
    check_wiring()
    write_or_check("TextRankSource", """-- Generated from rank::query_compare with and without makoto-rank.
import Std
namespace Kasumi.TextRank.Source

def before (left right : BitVec 32) : Bool :=
""" + translate(compile_comparison(False)) + """

def makotoBefore (left right : BitVec 32) : Bool :=
""" + translate(compile_comparison(True)) + "\n\nend Kasumi.TextRank.Source\n")
