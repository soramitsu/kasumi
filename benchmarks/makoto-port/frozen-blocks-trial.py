#!/usr/bin/env python3
"""Edit a private copy of the tree so that the Rust code of the frozen-run blocks
does less work, for the comparison in frozen-blocks.md. Never run it on a tree that
you want to keep.

python3 benchmarks/makoto-port/frozen-blocks-trial.py COPY safe|search|moves

All forms, in safe Rust:
- `build_heads` compares the first and last key eight bytes at a time, as the
  encoder does.
- The coders append a row header with one call instead of two or three.

`search` also halves the rows in a loop that branches on each comparison and stops at
the key, in place of the standard library's `binary_search_by`.

`moves` also writes through pointers, without the capacity check of each append, and
copies runs of up to 64 bytes in blocks of 16 where both buffers have room.
"""

from pathlib import Path
import sys


def once(text, before, after):
    if text.count(before) != 1:
        raise SystemExit(f"Expected one place for {before[:60]!r}")
    return text.replace(before, after)


tree, form = sys.argv[1:]
if form not in ("safe", "search", "moves"):
    raise SystemExit(__doc__)
source = Path(tree) / "crates/kasumi-frozen-run/src"

path = source / "read.rs"
path.write_text(once(
    path.read_text(), "first.iter().zip(last).take_while(|(a, b)| a == b).count();",
    "prefix::shared_prefix(first, last);"))
if form == "search":
    path.write_text(once(path.read_text(), """        let index = offsets
            .binary_search_by(|&offset| self.key(offset)[skip..].cmp(suffix))
            .ok()?;
        Some(offsets[index])
""", """        let (mut low, mut high) = (0, offsets.len());
        while low < high {
            let middle = low + (high - low) / 2;
            match self.key(offsets[middle])[skip..].cmp(suffix) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Equal => return Some(offsets[middle]),
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        None
"""))

path = source / "prefix.rs"
text = once(path.read_text(), "\nfn shared_prefix(", "\npub(super) fn shared_prefix(")
encoder = """        encoded.extend_from_slice(&(shared as u16).to_le_bytes());
        encoded.extend_from_slice(&((key_len - shared) as u16).to_le_bytes());
        encoded.extend_from_slice(&(value_len as u32).to_le_bytes());
"""
decoder = """        rows.extend_from_slice(&(key_len as u16).to_le_bytes());
        rows.extend_from_slice(&(value_len as u32).to_le_bytes());
"""
word = "let word = shared as u64 | ((key_len - shared) as u64) << 16 | (value_len as u64) << 32;"
if form != "moves":
    text = once(text, encoder, f"""        {word}
        encoded.extend_from_slice(&word.to_le_bytes());
""")
    text = once(text, decoder, """        let word = (key_len as u64 | (value_len as u64) << 16).to_le_bytes();
        rows.extend_from_slice(&word[..ROW_HEADER]);
""")
else:
    text = once(text, encoder + "        encoded.extend_from_slice(&row[shared..]);\n", f"""        {word}
        let (at, n) = (encoded.len(), row.len() - shared);
        let end = at + ROW_HEADER + 2 + n;
        // `max_encoded_len` covers every row. The check keeps the writes in bounds.
        assert!(end <= encoded.capacity());
        // SAFETY: Both ranges are inside their buffers, and `copy` stays in the rooms.
        unsafe {{
            let to = encoded.as_mut_ptr().add(at);
            to.cast::<[u8; 8]>().write_unaligned(word.to_le_bytes());
            let room = encoded.capacity() - at - 8;
            copy(row.as_ptr().add(shared), n + rows.len(), to.add(8), room, n);
            encoded.set_len(end);
        }}
""")
    text = once(text, decoder + """        let key_start = rows.len();
        rows.extend_from_within(previous_key.start..previous_key.start + shared);
        rows.extend_from_slice(tail);
""", """        let word = (key_len as u64 | (value_len as u64) << 16).to_le_bytes();
        let key_start = rows.len() + ROW_HEADER;
        let end = key_start + key_len + value_len;
        // SAFETY: The length check above keeps `end` within the reserved `raw_len`.
        unsafe {
            let base = rows.as_mut_ptr();
            let room = rows.capacity() - key_start;
            copy(word.as_ptr(), ROW_HEADER, base.add(rows.len()), ROW_HEADER, ROW_HEADER);
            copy(base.add(previous_key.start), rows.capacity() - previous_key.start, base.add(key_start), room, shared);
            copy(tail.as_ptr(), tail.len() + input.len(), base.add(key_start + shared), room - shared, tail.len());
            rows.set_len(end);
        }
""")
    text = once(text, "pub(super) fn encode_into(", """/// Copy `n` bytes that do not overlap. Short runs move whole blocks if both sides have
/// room for 64 bytes, which may also copy bytes that nobody reads.
#[inline(always)]
unsafe fn copy(from: *const u8, readable: usize, to: *mut u8, writable: usize, n: usize) {
    type Block = [std::mem::MaybeUninit<u8>; 16];
    unsafe {
        if n <= 64 && readable >= 64 && writable >= 64 {
            let (from, to) = (from.cast::<Block>(), to.cast::<Block>());
            to.write_unaligned(from.read_unaligned());
            if n > 16 {
                to.add(1).write_unaligned(from.add(1).read_unaligned());
                if n > 32 {
                    to.add(2).write_unaligned(from.add(2).read_unaligned());
                    to.add(3).write_unaligned(from.add(3).read_unaligned());
                }
            }
        } else {
            std::ptr::copy_nonoverlapping(from, to, n);
        }
    }
}

pub(super) fn encode_into(""")
path.write_text(text)
