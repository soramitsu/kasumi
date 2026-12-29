"""The planted defects that the crate's tests do not see, as plain edits of the binding, the C and the routing.
usage: python3 -I joint-independent-2-survivors.py TREE   (reads joint-independent-2-edits.py beside it)"""
import importlib.util
import re
import sys
from pathlib import Path

spec = importlib.util.spec_from_file_location("edits", Path(__file__).with_name("joint-independent-2-edits.py"))
edits = importlib.util.module_from_spec(spec)
spec.loader.exec_module(edits)
S = "crates/kasumi-query/src/"
B, PAIR, TABLE = S + "joint_counts/makoto.rs", S + "joint_counts/paired.rs", S + "joint_counts/table.rs"
C = "crates/kasumi-query/makoto/joint/joint.c"
CHECK = "                cancellation.check()?;\n                let row = inline"
FOLDED = "                    &mut s5, &mut s6, &mut s7, &mut s8,\n                );\n"
CHARGE = "            check_size(index.ids.len() - matched, cap)?;\n        }\n        check_size(matched, cap)?;\n"


def function(root, number, before, after):
    """The whole C file, with one change in the function mk_fnN."""
    text = (Path(root) / C).read_text()
    start = re.search(rf"^static \w+ mk_fn{number}\([^;]*?\) \{{$", text, re.M).start()
    at = text.index(before, start)
    return [(C, text, text[:at] + after + text[at + len(before):])]


def main():
    root = sys.argv[1]
    edits.EDITS = [
        ("P9", "reject", "bind_order does not compare the number of rows",
         [(B, "        self.row_keys.len() == fields[self.filter.as_ref()].entries.len()\n            && ", "        ")]),
        ("P10", "reject", "bind_order does not compare the number of classes",
         [(B, "\n            && ranked.clone().count() == group.entries.len()", "")]),
        ("P11", "reject", "bind_order does not compare the keys",
         [(B, "self.classes[usize::from(c)] == *key)", "self.classes[usize::from(c)] == *key || true)")]),
        ("P13", "harmless", "a 65th row is tried, and open refuses it",
         [(B, "self.row_keys.len() < MAX_ROWS =>", "self.row_keys.len() <= MAX_ROWS =>")]),
        ("P34", "reject", "the flag is read after each row instead of before",
         [(B, CHECK, "                let row = inline"), (B, FOLDED, FOLDED + "                cancellation.check()?;\n")]),
        ("P39", "reject", "the two charges of NOT change places",
         [(B, CHARGE, "            check_size(matched, cap)?;\n        }\n        check_size(if complement { index.ids.len() - matched } else { matched }, cap)?;\n")]),
        ("P51", "reject", "the test build makes the Rust table for both sides",
         [(PAIR, "    if Joint.use_rust() {\n        JointCounts::build(index)", "    if true || Joint.use_rust() {\n        JointCounts::build(index)")]),
        ("P52", "reject", "a changed table is not bound (library build)",
         [(TABLE, "        && !changed.bind_order(fields)\n", "        && false && !changed.bind_order(fields)\n")]),
        ("P116", "reject", "add accepts a class without a free rank",
         function(root, 12, "!(((v25) == (UINT64_C(8))))", "!(((v25) == (v25)))")),
        ("P130", "reject", "shift always refuses",
         function(root, 14, "UINT64_C(64)", "UINT64_C(0)")),
    ]
    edits.main()


main()
