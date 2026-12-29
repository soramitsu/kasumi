#!/usr/bin/env python3
"""Improves the feature-off Rust code of a private copy: `improve.py COPY LEVEL`.
Level 1 is small local edits that keep every algorithm:
  - entries of a validated page are not checked for UTF-8 again
  - the zero tail is tested in blocks of 64 bytes
  - next, leaf_after and floor_child begin at the quartile window
Level 2 also does what a careful Rust author would do in the hot loops:
  - entries of a validated page are not checked for lengths and kinds again
  - rank selection reads only lengths and counts
  - ordinal_after searches from the window, then adds the counts
  - validation compares only the row, and skips UTF-8, where the table repeats
  - the range check compares the lower key as bytes"""
import re, sys
from pathlib import Path
src, level = Path(sys.argv[1]) / "src", int(sys.argv[2])
def once(text, a, b):
    assert text.count(a) == 1, (text.count(a), a[:70])
    return text.replace(a, b)
def function(text, start):
    i = text.index(start); return text[i:text.index("\n}\n", i) + 3]
p = src / "directory.rs"; t = p.read_text()
decode = function(t, "fn decode_key(bytes")
if level == 1:
    trusted, n = re.subn(r"std::str::from_utf8\(&bytes\[KEY_HEADER_BYTES\.\.table_end\]\)\.map_err\(.*?\}\)\?;",
        "unsafe { std::str::from_utf8_unchecked(&bytes[KEY_HEADER_BYTES..table_end]) };",
        decode.replace("fn decode_key(", "fn trusted_key("), flags=re.S); assert n == 1
else:
    trusted = """#[inline]
fn trusted_key(bytes: &[u8]) -> Result<(DirectoryKey<'_>, usize), CoreError> {
    let table_end = KEY_HEADER_BYTES + le_u16(&bytes[..2]) as usize;
    let end = table_end + le_u16(&bytes[2..4]) as usize;
    let table = unsafe { std::str::from_utf8_unchecked(&bytes[KEY_HEADER_BYTES..table_end]) };
    Ok((DirectoryKey { table, row: (bytes[4] == 1).then_some(&bytes[table_end..end]) }, end))
}
/// Where the value of the entry at `at` starts.
#[inline]
fn value_at(bytes: &[u8], at: usize) -> usize {
    at + KEY_HEADER_BYTES + le_u16(&bytes[at..at + 2]) as usize + le_u16(&bytes[at + 2..at + 4]) as usize
}
"""
t = once(t, decode, decode + "\n" + trusted)
entry = function(t, "fn page_entry(bytes")
validate = function(t, "fn validate_entries(")
new = once(validate, "bytes[info.used..].iter().any(|&byte| byte != 0)",
           "bytes[info.used..].chunks(64).any(|c| c.iter().fold(0, |a, &b| a | b) != 0)").replace("page_entry(", "checked_entry(")
if level == 2:
    new = once(new, "checked_entry(bytes, at, info.used)?;", """match previous {
            None => checked_entry(bytes, at, info.used)?,
            Some(previous) => repeated_entry(bytes, at, info.used, previous)?,
        };""")
    new = once(new, "previous.is_some_and(|previous| previous >= entry.key)", """previous.is_some_and(|previous: DirectoryKey<'_>| {
            if std::ptr::eq(previous.table, entry.key.table) {
                previous.row >= entry.key.row
            } else {
                previous >= entry.key
            }
        })""")
t = once(t, validate, new)
extra = entry.replace("fn page_entry(", "fn checked_entry(")
if level == 2:
    extra += """
/// As `checked_entry`. A table name equal to the one before is known to be UTF-8.
/// The entry then borrows that name.
fn repeated_entry<'a>(bytes: &'a [u8], at: usize, used: usize, previous: DirectoryKey<'a>) -> Result<(Entry<'a>, usize), CoreError> {
    let n = previous.table.len();
    if at + KEY_HEADER_BYTES + n <= used
        && le_u16(&bytes[at..at + 2]) as usize == n
        && bytes[at + KEY_HEADER_BYTES..at + KEY_HEADER_BYTES + n] == *previous.table.as_bytes()
    {
        let table_end = at + KEY_HEADER_BYTES + n;
        let key_len = le_u16(&bytes[at + 2..at + 4]) as usize;
        let (kind, end) = (bytes[at + 4], table_end + key_len);
        let last = end + value_bytes(bytes[44]);
        if key_len <= MAX_KEY_BYTES && kind <= 1 && (kind == 1 || key_len == 0) && last <= used {
            return Ok((
                Entry {
                    key: DirectoryKey { table: previous.table, row: (kind == 1).then_some(&bytes[table_end..end]) },
                    key_bytes: &bytes[at..end],
                    value: &bytes[end..last],
                },
                last,
            ));
        }
    }
    checked_entry(bytes, at, used)
}
"""
t = once(t, entry, entry.replace("decode_key(", "trusted_key(") + "\n" + extra)
child = function(t, "fn floor_child(")
t = once(t, child, once(child, "    let mut at = HEADER_BYTES;\n    for index in 0..info.count {\n",
    "    let (window, mut at) = info.floor_window(bytes, key, false)?;\n    for index in window {\n"))
t = once(t, """                #[cfg(not(feature = "makoto-directory"))]
                let (start, mut at) = (0, HEADER_BYTES);""", """                let (window, mut at) = info.floor_window(&page, lower, false)?;
                let start = window.start;""")
if level == 2:
    t = once(t, "            at = page_entry(bytes, at, self.used)?.1;\n", "            at = value_at(bytes, at) + value_bytes(self.level);\n")
    t = once(t, """            && nth_entry(bytes, info, 0)?.key != decode_key(&self.lower[..self.lower_len])?.0
""", """            && (HEADER_BYTES + self.lower_len > bytes.len()
                || bytes[HEADER_BYTES..HEADER_BYTES + self.lower_len] != self.lower[..self.lower_len])
""")
    t = once(t, ">= decode_key(&self.upper[..self.upper_len])?.0", ">= trusted_key(&self.upper[..self.upper_len])?.0")
p.write_text(t)
p = src / "directory_leaf.rs"; t = p.read_text()
t = once(t, """            #[cfg(not(feature = "makoto-directory"))]
            let (start, mut at) = (0, HEADER_BYTES);""", """            let (window, mut at) = info.floor_window(&buffer.bytes, first.key(), false)?;
            let start = window.start;""")
p.write_text(t)
if level == 2:
    p = src / "directory_ordinal.rs"; t = p.read_text()
    t = once(t, """                let (entry, end) = page_entry(&buffer.bytes, at, info.used)?;
                let count = le_u64(&entry.value[PAGE_REF_BYTES..]);
""", """                let end = value_at(&buffer.bytes, at) + BRANCH_VALUE_BYTES;
                let count = le_u64(&buffer.bytes[end - 8..end]);
""")
    a = t.index("            let mut selected = None;\n            let mut at = HEADER_BYTES;\n            for index in 0..info.count {\n                let (entry, end)")
    b = t.index("            reference = bounds.child_at(", a)
    t = t[:a] + """            let (window, mut at) = info.floor_window(&buffer.bytes, key, false)?;
            let mut selected = None;
            for index in window {
                let (entry, end) = page_entry(&buffer.bytes, at, info.used)?;
                if entry.key > key {
                    break;
                }
                selected = Some((index, at));
                at = end;
            }
            let Some((index, at)) = selected else {
                return Ok(ordinal);
            };
            let mut before = HEADER_BYTES;
            while before < at {
                let end = value_at(&buffer.bytes, before) + BRANCH_VALUE_BYTES;
                ordinal = ordinal
                    .checked_add(le_u64(&buffer.bytes[end - 8..end]))
                    .ok_or(CoreError::new(crate::CoreErrorCause::Corrupt("directory ordinal overflows")))?;
                before = end;
            }
""" + t[b:]
    p.write_text(t)
