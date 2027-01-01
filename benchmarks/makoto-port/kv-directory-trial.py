#!/usr/bin/env python3
"""Edit a private copy of the tree so that the Rust code of the KV directory pages
does less work, for the comparison in kv-directory.md. Never run it on a tree
that you want to keep.

python3 benchmarks/makoto-port/kv-directory-trial.py COPY

- The searches take table names of a validated page without checking UTF-8 again.
- Validation tests the zero tail in blocks of 64 bytes.
- `next` and `leaf_after` search from the quartile window, as the other searches do.
"""

from pathlib import Path
import re
import sys


def once(text, before, after):
    if text.count(before) != 1:
        raise SystemExit(f"Expected one place for {before[:60]!r}")
    return text.replace(before, after)


def function(text, start):
    begin = text.index(start)
    return text[begin:text.index("\n}\n", begin) + 3]


source = Path(sys.argv[1]) / "crates/kasumi-kv/src"
path = source / "directory.rs"
text = path.read_text()

decode = function(text, "fn decode_key(bytes: &[u8])")
trusted, changes = re.subn(
    r"std::str::from_utf8\(&bytes\[KEY_HEADER_BYTES\.\.table_end\]\)\.map_err\(.*?\}\)\?;",
    "unsafe { std::str::from_utf8_unchecked(&bytes[KEY_HEADER_BYTES..table_end]) };",
    decode.replace("fn decode_key(", "fn trusted_key("), flags=re.S)
if changes != 1:
    raise SystemExit("Expected one UTF-8 check in decode_key")
text = once(text, decode, decode + "\n" + trusted)

entry = function(text, "fn page_entry(bytes")
validate = function(text, "fn validate_entries(")
blocks = once(validate, "bytes[info.used..].iter().any(|&byte| byte != 0)",
              "bytes[info.used..].chunks(64).any(|c| c.iter().fold(0, |a, &b| a | b) != 0)")
text = once(text, validate, blocks.replace("page_entry(", "checked_entry("))
text = once(text, entry, entry.replace("decode_key(", "trusted_key(") + "\n"
            + entry.replace("fn page_entry(", "fn checked_entry("))
text = once(text, "makoto::successor(&page, &info, lower, exclusive).unwrap_or((0, HEADER_BYTES));",
            """match makoto::successor(&page, &info, lower, exclusive) {
                        Some(place) => place,
                        None => {
                            let (window, at) = info.floor_window(&page, lower, false)?;
                            (window.start, at)
                        }
                    };""")
child = function(text, "fn floor_child(")
text = once(text, child, once(child, """    let mut at = HEADER_BYTES;
    for index in 0..info.count {
""", """    let (window, mut at) = info.floor_window(bytes, key, false)?;
    for index in window {
"""))
path.write_text(text)

path = source / "directory_leaf.rs"
path.write_text(once(path.read_text(), """makoto::floor(&buffer.bytes, &info, first.key(), false)
                .flatten()
                .map_or((0, HEADER_BYTES), |found| (found.index, found.at));""",
                     """match makoto::floor(&buffer.bytes, &info, first.key(), false) {
                Some(found) => found.map_or((0, HEADER_BYTES), |found| (found.index, found.at)),
                None => {
                    let (window, at) = info.floor_window(&buffer.bytes, first.key(), false)?;
                    (window.start, at)
                }
            };"""))
