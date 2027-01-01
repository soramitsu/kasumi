#!/usr/bin/env python3
"""Check the block code of kasumi-frozen-run, its Makoto package and the calls
between them, and the contracts, generated code, feature, tests and proofs that
they rely on."""

import re

import makoto_package
from directory_page import imports, locate, places
from makoto_package import Package, closing, commands, common_edits, declarations, fence, functions, is_test, outline
from mutation import Fragment, exactly
from publication import at
from rust_source import tokens, write_or_check

FROZEN = "crates/kasumi-frozen-run/"
SRC = FROZEN + "src/"
CRATE = SRC + "lib.rs"
PREFIX = SRC + "prefix.rs"
READ = SRC + "read.rs"
WRITE = SRC + "write.rs"
PARALLEL = SRC + "write_parallel.rs"
CHUNKED = SRC + "read_chunked.rs"
LEVELS = SRC + "live_levels_cache.rs"
CURSOR = SRC + "live_levels_cursor.rs"
PIECE = SRC + "live_levels_piece.rs"
MERGE = SRC + "live_levels.rs"
BINDING = SRC + "blocks_makoto.rs"
SHADOW = SRC + "blocks_makoto_shadow.rs"
TESTS = SRC + "blocks_makoto_tests.rs"
BENCHMARKS = SRC + "blocks_bench.rs"
HARNESS = SRC + "paired_bench.rs"
RUNNER = FROZEN + "benches/blocks.rs"
BUILD = FROZEN + "build.rs"
CARGO = FROZEN + "Cargo.toml"
USER = "crates/kasumi-live-node/Cargo.toml"
PACKAGE = FROZEN + "makoto/blocks/"
MAKOTO = PACKAGE + "src/blocks.mkt"
SPEC = PACKAGE + "src/blocks.spec.mkt"
PROOF = PACKAGE + "src/blocks.proof.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "blocks.c"
REGENERATE = FROZEN + "makoto/regenerate.py"
SHARED = makoto_package.QUERY_SCRIPT
NAMESPACE = "Kasumi.FrozenBlock"
LEAN = "verification/lean/Kasumi/"
AUDIT = makoto_package.AUDIT
LIBRARY = makoto_package.LIBRARY
BASE = LEAN + "DirectoryPageSource.lean"

# The Rust code that the first half of `Source` transcribes. The compiler keeps it
# as the reference.
CONSTANTS = (
    (CRATE, "const BLOCK_TARGET: usize = 32 << 10;"),
    (CRATE, "pub const MAX_KEY: usize = 4096;"),
    (CRATE, "pub const MAX_VALUE: usize = 32 << 20;"),
    (CRATE, "const ROW_HEADER: usize = 6;"),
    (CRATE, "const MAX_RAW: usize = MAX_KEY + MAX_VALUE + ROW_HEADER;"),
    (CRATE, "const MAX_DIRECTORY: usize = 64 << 20;"),
    (CRATE, "const MAX_BLOCKS: usize = 1 << 18;"),
    (READ, "const HEAD_STRIDE: usize = 8;"),
    (READ, "const INDEX_AFTER_READS: u8 = 4;"),
)
REFERENCE = (
    ("Source.Read", CRATE, ("fn invalid(reason: &'static str) -> io::Error",), """
        io::Error::new(io::ErrorKind::InvalidData, reason)
    """),
    ("Source.slice", CRATE, ("fn take<'a>(input: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]>",), """
        let (found, rest) = input
            .split_at_checked(len)
            .ok_or_else(|| invalid("truncated sorted run"))?;
        *input = rest;
        Ok(found)
    """),
    ("Source.number", CRATE, ("fn u16_from(input: &mut &[u8]) -> io::Result<usize>",), """
        Ok(u16::from_le_bytes(take(input, 2)?.try_into().unwrap()) as usize)
    """),
    ("Source.number", CRATE, ("fn u32_from(input: &mut &[u8]) -> io::Result<usize>",), """
        Ok(u32::from_le_bytes(take(input, 4)?.try_into().unwrap()) as usize)
    """),
    ("Source.sharedPrefix", PREFIX, ("fn shared_prefix(a: &[u8], b: &[u8]) -> usize",), """
        let len = a.len().min(b.len());
        let (left, tail) = a[..len].as_chunks::<8>();
        let (right, rest) = b[..len].as_chunks::<8>();
        for (i, (&x, &y)) in left.iter().zip(right).enumerate() {
            let diff = u64::from_le_bytes(x) ^ u64::from_le_bytes(y);
            if diff != 0 {
                return i * 8 + diff.trailing_zeros() as usize / 8;
            }
        }
        len - tail.len() + tail.iter().zip(rest).take_while(|(x, y)| x == y).count()
    """),
    ("Source.encodable", PREFIX, ("pub(super) fn max_encoded_len(raw: usize) -> usize",), """
        raw + 2 * (raw / ROW_HEADER)
    """),
    ("Source.rustEncode", PREFIX, ("pub(super) fn encode_into(mut rows: &[u8], encoded: &mut Vec<u8>) -> io::Result<()>",), """
        encoded.clear();
        encoded.reserve_exact(max_encoded_len(rows.len()));
        let mut previous: &[u8] = &[];
        while !rows.is_empty() {
            let mut header = take(&mut rows, ROW_HEADER)?;
            let key_len = u16_from(&mut header)?;
            let value_len = u32_from(&mut header)?;
            if key_len > MAX_KEY || value_len > MAX_VALUE {
                return Err(invalid("sorted-run row exceeds limits"));
            }
            let row = take(&mut rows, key_len + value_len)?;
            let key = &row[..key_len];
            let shared = shared_prefix(key, previous);
            encoded.extend_from_slice(&(shared as u16).to_le_bytes());
            encoded.extend_from_slice(&((key_len - shared) as u16).to_le_bytes());
            encoded.extend_from_slice(&(value_len as u32).to_le_bytes());
            encoded.extend_from_slice(&row[shared..]);
            previous = key;
        }
        Ok(())
    """),
    ("Source.rustDecode", PREFIX, ("pub(super) fn decode_into(",), """
        debug_assert!(raw_len <= BLOCK_TARGET);
        rows.clear();
        rows.reserve_exact(raw_len);
        offsets.clear();
        let mut previous_key = 0..0;
        while !input.is_empty() {
            let mut header = take(&mut input, ROW_HEADER + 2)?;
            let shared = u16_from(&mut header)?;
            let suffix_len = u16_from(&mut header)?;
            let value_len = u32_from(&mut header)?;
            let key_len = shared + suffix_len;
            if shared > previous_key.len() || key_len > MAX_KEY || value_len > MAX_VALUE {
                return Err(invalid("invalid sorted-run key prefix or row length"));
            }
            let tail = take(&mut input, suffix_len + value_len)?;
            let suffix = &tail[..suffix_len];
            if ROW_HEADER + key_len + value_len > raw_len - rows.len() {
                return Err(invalid(
                    "sorted-run prefix expands past the authenticated length",
                ));
            }
            // Both keys share the copied prefix, even if the writer could have
            // copied more. Their remaining suffixes determine strict byte order.
            let ordered = if rows.is_empty() {
                suffix == first
            } else {
                suffix > &rows[previous_key.start + shared..previous_key.end]
            };
            if !ordered {
                return Err(invalid("sorted-run keys or first boundary differ"));
            }
            offsets.push(rows.len() as u16);
            rows.extend_from_slice(&(key_len as u16).to_le_bytes());
            rows.extend_from_slice(&(value_len as u32).to_le_bytes());
            let key_start = rows.len();
            rows.extend_from_within(previous_key.start..previous_key.start + shared);
            rows.extend_from_slice(tail);
            previous_key = key_start..key_start + key_len;
        }
        if rows.len() != raw_len {
            return Err(invalid("sorted-run prefix expanded length differs"));
        }
        if offsets.is_empty() || &rows[previous_key] != last {
            return Err(invalid("sorted-run last boundary differs"));
        }
        Ok(())
    """),
    ("Source.rustIndex", READ, ("fn index_plain(",), """
        #[cfg(feature = "makoto-blocks")]
        if let Some(checked) = blocks::index_plain(bytes, first, last, offsets) {
            return checked;
        }
        let mut input = bytes;
        let mut previous = None;
        while !input.is_empty() {
            offsets.push((bytes.len() - input.len()) as u16);
            let mut header = take(&mut input, ROW_HEADER)?;
            let key_len = u16_from(&mut header)?;
            let value_len = u32_from(&mut header)?;
            if key_len > MAX_KEY || value_len > MAX_VALUE {
                return Err(invalid("sorted-run row exceeds limits"));
            }
            let row = take(&mut input, key_len + value_len)?;
            let key = &row[..key_len];
            let ordered = match previous {
                None => key == first,
                Some(prior) => key > prior,
            };
            if !ordered {
                return Err(invalid("sorted-run keys or first boundary differ"));
            }
            previous = Some(key);
            if bytes.len() > BLOCK_TARGET && !input.is_empty() {
                return Err(invalid("oversized sorted-run block must contain one row"));
            }
        }
        if previous != Some(last) {
            return Err(invalid("sorted-run last boundary differs"));
        }
        Ok(())
    """),
    ("Source.keyHead", READ, ("fn key_head(suffix: &[u8]) -> u32",), """
        let bytes = match suffix {
            [a, b, c, d, ..] => [*a, *b, *c, *d],
            [a, b, c] => [*a, *b, *c, 0],
            [a, b] => [*a, *b, 0, 0],
            [a] => [*a, 0, 0, 0],
            [] => [0; 4],
        };
        u32::from_be_bytes(bytes)
    """),
    ("Source.rustKey", READ, ("impl Decoded", "fn record(&self, offset: u16) -> &[u8]",), """
        #[cfg(test)]
        ROW_PROBES.with(|count| count.set(count.get() + 1));
        &self.bytes[offset as usize..]
    """),
    ("Source.rustKey", READ, ("impl Decoded", "fn key(&self, offset: u16) -> &[u8]",), """
        let record = self.record(offset);
        let len = u16::from_le_bytes(record[..2].try_into().unwrap()) as usize;
        &record[ROW_HEADER..ROW_HEADER + len]
    """),
    ("Source.rustHeads", READ, ("fn build_heads(&mut self)",), """
        #[cfg(feature = "makoto-blocks")]
        if let Some((shared, heads)) = blocks::heads(&self.bytes, &self.offsets) {
            self.shared = shared;
            self.heads = heads;
            return;
        }
        let first = self.key(self.offsets[0]);
        let last = self.key(*self.offsets.last().unwrap());
        let shared = first.iter().zip(last).take_while(|(a, b)| a == b).count();
        self.shared = shared as u16;
        self.heads = self
            .offsets
            .chunks_exact(HEAD_STRIDE)
            .map(|group| key_head(&self.key(group[HEAD_STRIDE - 1])[shared..]))
            .collect();
    """),
    ("Source.RustFind", READ, ("pub(crate) fn find(&mut self, key: &[u8]) -> Option<u16>",), """
        if self.point_reads < INDEX_AFTER_READS {
            // Routing put the key between the verified first and last keys.
            // In a one-row block both bounds are the row at byte zero.
            if self.offsets.len() == 1 {
                return Some(0);
            }
            if self.offsets.len() >= 2 * HEAD_STRIDE {
                self.point_reads += 1;
                if self.point_reads == INDEX_AFTER_READS {
                    self.build_heads();
                }
            }
        }
        #[cfg(feature = "makoto-blocks")]
        if let Some(found) = blocks::find(&self.bytes, &self.offsets, &self.heads, self.shared, key)
        {
            return found;
        }
        // Directory routing guarantees first <= key <= last, so the query
        // shares the block's common prefix even for an unsuccessful lookup.
        let skip = self.shared as usize;
        let suffix = &key[skip..];
        let mut offsets = self.offsets.as_slice();
        if !self.heads.is_empty() {
            let head = key_head(suffix);
            let low = self.heads.partition_point(|&h| h < head);
            // A repeated head may span several groups and the start of the next.
            let high = if self.heads.get(low) == Some(&head) {
                low + self.heads[low..].partition_point(|&h| h == head)
            } else {
                low
            };
            let start = low * HEAD_STRIDE;
            offsets = &offsets[start..((high + 1) * HEAD_STRIDE).min(offsets.len())];
        }
        let index = offsets
            .binary_search_by(|&offset| self.key(offset)[skip..].cmp(suffix))
            .ok()?;
        Some(offsets[index])
    """),
)

# The attributes and modifiers of each declaration above, then the headers of the
# blocks around it.
PLACES = {
    (CRATE, "const BLOCK_TARGET: usize = 32 << 10;"):
        ("",),
    (CRATE, "pub const MAX_KEY: usize = 4096;"):
        ("",),
    (CRATE, "pub const MAX_VALUE: usize = 32 << 20;"):
        ("",),
    (CRATE, "const ROW_HEADER: usize = 6;"):
        ("",),
    (CRATE, "const MAX_RAW: usize = MAX_KEY + MAX_VALUE + ROW_HEADER;"):
        ("",),
    (CRATE, "const MAX_DIRECTORY: usize = 64 << 20;"):
        ("",),
    (CRATE, "const MAX_BLOCKS: usize = 1 << 18;"):
        ("",),
    (CRATE, "fn invalid(reason: &'static str) -> io::Error"):
        ("",),
    (CRATE, "fn take<'a>(input: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]>"):
        ("",),
    (CRATE, "fn u16_from(input: &mut &[u8]) -> io::Result<usize>"):
        ("",),
    (CRATE, "fn u32_from(input: &mut &[u8]) -> io::Result<usize>"):
        ("",),
    (READ, "const HEAD_STRIDE: usize = 8;"):
        ("",),
    (READ, "const INDEX_AFTER_READS: u8 = 4;"):
        ("",),
    (READ, "fn index_plain("):
        ("", "impl Decoded",),
    (READ, "fn key_head(suffix: &[u8]) -> u32"):
        ("",),
    (READ, "impl Decoded", "fn record(&self, offset: u16) -> &[u8]"):
        ("", "impl Decoded",),
    (READ, "impl Decoded", "fn key(&self, offset: u16) -> &[u8]"):
        ("", "impl Decoded",),
    (READ, "fn build_heads(&mut self)"):
        ("", "impl Decoded",),
    (READ, "pub(crate) fn find(&mut self, key: &[u8]) -> Option<u16>"):
        ("", "impl Decoded",),
    (READ, "pub(crate) struct Decoded"):
        ("",),
    (PREFIX, "fn shared_prefix(a: &[u8], b: &[u8]) -> usize"):
        ("",),
    (PREFIX, "pub(super) fn max_encoded_len(raw: usize) -> usize"):
        ("",),
    (PREFIX, "pub(super) fn encode_into(mut rows: &[u8], encoded: &mut Vec<u8>) -> io::Result<()>"):
        ("",),
    (PREFIX, "pub(super) fn decode_into("):
        ("",),
}

# The files that are compared in full, by the digest of their tokens: the reference
# of the coding, the binding, its tests and its benchmarks.
FILES = {
    PREFIX: "d6eec3327b6d65c7",
    BINDING: "7bea0922200755ed",
    SHADOW: "1479fe6a6feb19b9",
    TESTS: "82f67be164baddd3",
    BUILD: "4c8a8b2cf9cd5c63",
    BENCHMARKS: "b71d34dca89e2b00",
    HARNESS: "8aadae5cb55b44a1",
    RUNNER: "7cb63d33dcc98f4a",
}
TEST_NAMES = (
    "random_blocks_round_trip_like_the_reference",
    "damaged_blocks_fail_like_the_reference",
    "the_first_of_two_faults_names_the_error",
    "every_cut_of_a_block_fails_like_the_reference",
    "every_short_length_of_copies_and_prefixes",
    "boundary_sizes_match_the_reference",
    "larger_inputs_than_the_functions_accept_run_the_reference",
    "all_pairs_of_short_keys_decode_like_the_reference",
    "searches_of_damaged_blocks_stay_in_bounds",
)

# The specification in order. Each definition names the Lean definition that
# transcribes it, and each export the theorem about its contract. Only a review
# establishes that they agree. The Lean definitions of the recursive ones leave out
# the tests which only show that the recursion ends.
CONTRACT = (
    ("Source.byte", """
        pub spec fn byte(s: Seq<u8>, i: int) -> int {
            if i < 0 || i >= s.len() { 0 } else { s[i] as int }
        }
    """),
    ("Source.half", """
        pub spec fn half_at(s: Seq<u8>, i: int) -> int {
            byte(s, i) + 256 * byte(s, i + 1)
        }
    """),
    ("Source.quad", """
        pub spec fn quad_at(s: Seq<u8>, i: int) -> int {
            half_at(s, i) + 65536 * half_at(s, i + 2)
        }
    """),
    ("Source.order", """
        pub spec fn order(s: Seq<u8>, a: int, t: Seq<u8>, b: int, left: int, tie: int) -> int
            decreases left
        {
            if left <= 0 {
                tie
            } else if byte(s, a) < byte(t, b) {
                0
            } else if byte(s, a) > byte(t, b) {
                2
            } else {
                order(s, a + 1, t, b + 1, left - 1, tie)
            }
        }
    """),
    ("Source.rank", """
        pub spec fn rank(s: Seq<u8>, a: int, an: int, t: Seq<u8>, b: int, bn: int) -> int {
            if an < bn {
                order(s, a, t, b, an, 0)
            } else if an == bn {
                order(s, a, t, b, an, 1)
            } else {
                order(s, a, t, b, bn, 2)
            }
        }
    """),
    ("Source.common", """
        pub spec fn common(s: Seq<u8>, a: int, t: Seq<u8>, b: int, left: int) -> int
            decreases left
        {
            if left <= 0 {
                0
            } else if byte(s, a) != byte(t, b) {
                0
            } else {
                1 + common(s, a + 1, t, b + 1, left - 1)
            }
        }
    """),
    (None, """
        pub spec fn least(x: int, y: int) -> int {
            if x < y { x } else { y }
        }
    """),
    ("Source.rowLen", """
        pub spec fn row_len(s: Seq<u8>, at: int) -> int {
            6 + half_at(s, at) + quad_at(s, at + 2)
        }
    """),
    ("Source.rowStatus", """
        pub spec fn row_status(s: Seq<u8>, at: int) -> int {
            if at + 6 > s.len() {
                1
            } else if half_at(s, at) > 4096 || quad_at(s, at + 2) > 33554432 {
                2
            } else if at + row_len(s, at) > s.len() {
                1
            } else {
                0
            }
        }
    """),
    ("Source.rowAt", """
        pub spec fn row_at(s: Seq<u8>, j: int) -> int
            decreases j
        {
            if j <= 0 { 0 } else { row_at(s, j - 1) + row_len(s, row_at(s, j - 1)) }
        }
    """),
    ("Source.rowsFrom", """
        pub spec fn rows_from(s: Seq<u8>, at: int, end: int) -> int
            decreases end - at
        {
            if at >= end {
                0
            } else if row_len(s, at) <= 0 {
                0
            } else {
                1 + rows_from(s, at + row_len(s, at), end)
            }
        }
    """),
    ("Source.rowCount", """
        pub spec fn row_count(s: Seq<u8>) -> int {
            rows_from(s, 0, s.len())
        }
    """),
    ("Source.encodeStatus", """
        pub spec fn encode_status(s: Seq<u8>, at: int, end: int) -> int
            decreases end - at
        {
            if at >= end {
                0
            } else if row_status(s, at) != 0 {
                row_status(s, at)
            } else if row_len(s, at) <= 0 {
                1
            } else {
                encode_status(s, at + row_len(s, at), end)
            }
        }
    """),
    ("Source.kept", """
        pub spec fn kept(s: Seq<u8>, j: int) -> int {
            if j <= 0 {
                0
            } else {
                common(
                    s,
                    row_at(s, j) + 6,
                    s,
                    row_at(s, j - 1) + 6,
                    least(half_at(s, row_at(s, j)), half_at(s, row_at(s, j - 1))),
                )
            }
        }
    """),
    ("Source.codeAt", """
        pub spec fn code_at(s: Seq<u8>, j: int) -> int
            decreases j
        {
            if j <= 0 {
                0
            } else {
                code_at(s, j - 1)
                    + 8
                    + half_at(s, row_at(s, j - 1))
                    - kept(s, j - 1)
                    + quad_at(s, row_at(s, j - 1) + 2)
            }
        }
    """),
    ("Source.codeByte", """
        pub spec fn code_byte(s: Seq<u8>, j: int, i: int) -> int {
            if i == 0 {
                kept(s, j) % 256
            } else if i == 1 {
                kept(s, j) / 256
            } else if i == 2 {
                (half_at(s, row_at(s, j)) - kept(s, j)) % 256
            } else if i == 3 {
                (half_at(s, row_at(s, j)) - kept(s, j)) / 256
            } else if i < 8 {
                byte(s, row_at(s, j) + i - 2)
            } else {
                byte(s, row_at(s, j) + kept(s, j) + i - 2)
            }
        }
    """),
    ("Source.codeOf", """
        pub spec fn code(s: Seq<u8>, j: int, p: int) -> int
            decreases j
        {
            if j <= 0 {
                0
            } else if p >= code_at(s, j - 1) {
                code_byte(s, j - 1, p - code_at(s, j - 1))
            } else {
                code(s, j - 1, p)
            }
        }
    """),
    ("Source.item", """
        pub spec fn item(o: Seq<u16>, k: int) -> int {
            if k < 0 || k >= o.len() { 0 } else { o[k] as int }
        }
    """),
    ("Source.encodable", """
        pub spec fn encodable(size: int, room: int) -> bool {
            size <= 65535 && size + 2 * (size / 6) <= room && room <= 67108864
        }
    """),
    ("Source.widthAt", """
        pub spec fn width_at(c: Seq<u8>, at: int) -> int {
            half_at(c, at) + half_at(c, at + 2)
        }
    """),
    ("Source.codeLen", """
        pub spec fn code_len(c: Seq<u8>, at: int) -> int {
            8 + half_at(c, at + 2) + quad_at(c, at + 4)
        }
    """),
    ("Source.start", """
        pub spec fn start(c: Seq<u8>, j: int) -> int
            decreases j
        {
            if j <= 0 { 0 } else { start(c, j - 1) + code_len(c, start(c, j - 1)) }
        }
    """),
    ("Source.codesFrom", """
        pub spec fn codes_from(c: Seq<u8>, at: int, end: int) -> int
            decreases end - at
        {
            if at >= end {
                0
            } else if code_len(c, at) <= 0 {
                0
            } else {
                1 + codes_from(c, at + code_len(c, at), end)
            }
        }
    """),
    ("Source.codeCount", """
        pub spec fn code_count(c: Seq<u8>) -> int {
            codes_from(c, 0, c.len())
        }
    """),
    ("Source.plainLen", """
        pub spec fn plain_len(c: Seq<u8>, at: int) -> int {
            6 + width_at(c, at) + quad_at(c, at + 4)
        }
    """),
    ("Source.place", """
        pub spec fn place(c: Seq<u8>, j: int) -> int
            decreases j
        {
            if j <= 0 { 0 } else { place(c, j - 1) + plain_len(c, start(c, j - 1)) }
        }
    """),
    ("Source.letter", """
        pub spec fn letter(c: Seq<u8>, j: int, i: int) -> int
            decreases j
        {
            if j < 0 {
                0
            } else if i >= half_at(c, start(c, j)) {
                byte(c, start(c, j) + 8 + i - half_at(c, start(c, j)))
            } else {
                letter(c, j - 1, i)
            }
        }
    """),
    ("Source.plainByte", """
        pub spec fn plain_byte(c: Seq<u8>, j: int, i: int) -> int {
            if i == 0 {
                width_at(c, start(c, j)) % 256
            } else if i == 1 {
                width_at(c, start(c, j)) / 256
            } else if i < 6 {
                byte(c, start(c, j) + 2 + i)
            } else {
                letter(c, j, i - 6)
            }
        }
    """),
    ("Source.plain", """
        pub spec fn plain(c: Seq<u8>, j: int, p: int) -> int
            decreases j
        {
            if j <= 0 {
                0
            } else if p >= place(c, j - 1) {
                plain_byte(c, j - 1, p - place(c, j - 1))
            } else {
                plain(c, j - 1, p)
            }
        }
    """),
    ("Source.orderKey", """
        pub spec fn order_key(s: Seq<u8>, a: int, c: Seq<u8>, j: int, b: int, left: int, tie: int) -> int
            decreases left
        {
            if left <= 0 {
                tie
            } else if byte(s, a) < letter(c, j, b) {
                0
            } else if byte(s, a) > letter(c, j, b) {
                2
            } else {
                order_key(s, a + 1, c, j, b + 1, left - 1, tie)
            }
        }
    """),
    ("Source.rankKey", """
        pub spec fn rank_key(s: Seq<u8>, a: int, an: int, c: Seq<u8>, j: int, b: int, bn: int) -> int {
            if an < bn {
                order_key(s, a, c, j, b, an, 0)
            } else if an == bn {
                order_key(s, a, c, j, b, an, 1)
            } else {
                order_key(s, a, c, j, b, bn, 2)
            }
        }
    """),
    ("Source.codeStatus", """
        pub spec fn code_status(c: Seq<u8>, at: int, width: int) -> int {
            if at + 8 > c.len() {
                1
            } else if half_at(c, at) > width || width_at(c, at) > 4096 || quad_at(c, at + 4) > 33554432 {
                2
            } else if at + code_len(c, at) > c.len() {
                1
            } else {
                0
            }
        }
    """),
    ("Source.rises", """
        pub spec fn rises(c: Seq<u8>, first: Seq<u8>, j: int, at: int, width: int) -> bool {
            if j <= 0 {
                rank(c, at + 8, half_at(c, at + 2), first, 0, first.len()) == 1
            } else {
                rank_key(c, at + 8, half_at(c, at + 2), c, j - 1, half_at(c, at), width - half_at(c, at))
                    == 2
            }
        }
    """),
    ("Source.decodeStatus", """
        pub spec fn decode_status(
            c: Seq<u8>,
            first: Seq<u8>,
            last: Seq<u8>,
            raw: int,
            j: int,
            at: int,
            pos: int,
            width: int,
            end: int,
        ) -> int
            decreases end - at
        {
            if at >= end {
                if pos != raw {
                    5
                } else if j <= 0 || rank_key(last, 0, last.len(), c, j - 1, 0, width) != 1 {
                    6
                } else {
                    0
                }
            } else if code_status(c, at, width) != 0 {
                code_status(c, at, width)
            } else if pos + plain_len(c, at) > raw {
                3
            } else if !rises(c, first, j, at, width) {
                4
            } else if code_len(c, at) <= 0 {
                1
            } else {
                decode_status(
                    c,
                    first,
                    last,
                    raw,
                    j + 1,
                    at + code_len(c, at),
                    pos + plain_len(c, at),
                    width_at(c, at),
                    end,
                )
            }
        }
    """),
    ("Source.decoded", """
        pub spec fn decoded(c: Seq<u8>, first: Seq<u8>, last: Seq<u8>, raw: int) -> int {
            decode_status(c, first, last, raw, 0, 0, 0, 0, c.len())
        }
    """),
    ("Source.decodable", """
        pub spec fn decodable(size: int, first: int, last: int, raw: int, room: int) -> bool {
            size <= 67108864 && first <= 65535 && last <= 65535 && raw <= 65535 && raw / 6 <= room
        }
    """),
    ("Source.continues", """
        pub spec fn continues(s: Seq<u8>, first: Seq<u8>, at: int, prior: int, width: int) -> bool {
            if at <= 0 {
                rank(s, at + 6, half_at(s, at), first, 0, first.len()) == 1
            } else {
                rank(s, at + 6, half_at(s, at), s, prior, width) == 2
            }
        }
    """),
    ("Source.indexStatus", """
        pub spec fn index_status(
            s: Seq<u8>,
            first: Seq<u8>,
            last: Seq<u8>,
            at: int,
            prior: int,
            width: int,
            end: int,
        ) -> int
            decreases end - at
        {
            if at >= end {
                if at <= 0 || rank(s, prior, width, last, 0, last.len()) != 1 { 6 } else { 0 }
            } else if row_status(s, at) != 0 {
                row_status(s, at)
            } else if !continues(s, first, at, prior, width) {
                4
            } else if s.len() > 32768 && at + row_len(s, at) < s.len() {
                5
            } else if row_len(s, at) <= 0 {
                1
            } else {
                index_status(s, first, last, at + row_len(s, at), at + 6, half_at(s, at), end)
            }
        }
    """),
    ("Source.indexed", """
        pub spec fn indexed(s: Seq<u8>, first: Seq<u8>, last: Seq<u8>) -> int {
            index_status(s, first, last, 0, 0, 0, s.len())
        }
    """),
    ("Source.indexable", """
        pub spec fn indexable(size: int, first: int, last: int, room: int) -> bool {
            size <= 67108864
                && first <= 65535
                && last <= 65535
                && if size > 32768 { 1 <= room } else { size / 6 <= room }
        }
    """),
    ("Source.Index", """
        pub fn index(bytes: &[u8], first: &[u8], last: &[u8], offsets: &mut [u16]) -> u64
            ensures offsets.len() == old(offsets).len()
            ensures !indexable(bytes.len(), first.len(), last.len(), offsets.len()) ==> result == 7
            ensures indexable(bytes.len(), first.len(), last.len(), offsets.len())
                && indexed(bytes@, first@, last@) != 0
                ==> result == indexed(bytes@, first@, last@)
            ensures indexable(bytes.len(), first.len(), last.len(), offsets.len())
                && indexed(bytes@, first@, last@) == 0
                ==> result == 8 + row_count(bytes@) && result <= 8 + offsets.len()
            ensures indexable(bytes.len(), first.len(), last.len(), offsets.len())
                && indexed(bytes@, first@, last@) == 0
                ==> forall |k in 0..row_count(bytes@)| item(offsets@, k) == row_at(bytes@, k);
        example index(
            [1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98],
            [97],
            [97, 98],
            [0, 0] => [0, 7],
        ) == 10;
        example index([], [97], [97], [] => []) == 6;
        example index([], [97], [97], [] => []) != 7;
    """),
    ("Source.Encode", """
        pub fn encode(rows: &[u8], out: &mut [u8]) -> u64
            ensures out.len() == old(out).len()
            ensures !encodable(rows.len(), old(out).len()) ==> result == 7
            ensures encodable(rows.len(), old(out).len()) && encode_status(rows@, 0, rows.len()) != 0
                ==> result == encode_status(rows@, 0, rows.len())
            ensures encodable(rows.len(), old(out).len()) && encode_status(rows@, 0, rows.len()) == 0
                ==> result == 8 + code_at(rows@, row_count(rows@)) && result <= 8 + out.len()
            ensures encodable(rows.len(), old(out).len()) && encode_status(rows@, 0, rows.len()) == 0
                ==> forall |p in 0..code_at(rows@, row_count(rows@))|
                    byte(out@, p) == code(rows@, row_count(rows@), p);
        example encode(
            [1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98],
            [0u8; 19] => [0, 0, 1, 0, 0, 0, 0, 0, 97, 1, 0, 1, 0, 0, 0, 0, 0, 98, 0],
        ) == 26;
        example encode([1, 0, 0, 0, 0], [0u8; 5] => [0u8; 5]) == 1;
        example encode([0, 0, 0, 0, 0, 0], [0u8; 7] => [0u8; 7]) == 7;
        example encode([0, 0, 0, 0, 0, 0], [0u8; 7] => [0u8; 7]) != 0;
    """),
    ("Source.Decode", """
        pub fn decode(input: &[u8], first: &[u8], last: &[u8], rows: &mut [u8], offsets: &mut [u16]) -> u64
            ensures rows.len() == old(rows).len() && offsets.len() == old(offsets).len()
            ensures !decodable(input.len(), first.len(), last.len(), rows.len(), offsets.len())
                ==> result == 7
            ensures decodable(input.len(), first.len(), last.len(), rows.len(), offsets.len())
                && decoded(input@, first@, last@, rows.len()) != 0
                ==> result == decoded(input@, first@, last@, rows.len())
            ensures decodable(input.len(), first.len(), last.len(), rows.len(), offsets.len())
                && decoded(input@, first@, last@, rows.len()) == 0
                ==> result == 8 + code_count(input@) && result <= 8 + offsets.len()
            ensures decodable(input.len(), first.len(), last.len(), rows.len(), offsets.len())
                && decoded(input@, first@, last@, rows.len()) == 0
                ==> forall |p in 0..rows.len()| byte(rows@, p) == plain(input@, code_count(input@), p)
            ensures decodable(input.len(), first.len(), last.len(), rows.len(), offsets.len())
                && decoded(input@, first@, last@, rows.len()) == 0
                ==> forall |k in 0..code_count(input@)| item(offsets@, k) == place(input@, k);
        example decode(
            [0, 0, 1, 0, 0, 0, 0, 0, 97, 1, 0, 1, 0, 0, 0, 0, 0, 98],
            [97],
            [97, 98],
            [0u8; 15] => [1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98],
            [0, 0] => [0, 7],
        ) == 10;
        example decode(
            [0, 0, 1, 0, 0, 0, 0],
            [97],
            [97],
            [0u8; 7] => [0u8; 7],
            [0u16; 1] => [0u16; 1],
        ) == 1;
        example decode([], [97], [97], [0u8; 7] => [0u8; 7], [0u16; 1] => [0u16; 1]) == 5;
        example decode([], [97], [97], [0u8; 7] => [0u8; 7], [0u16; 1] => [0u16; 1]) != 6;
    """),
    ("Source.fits", """
        pub spec fn fits(s: Seq<u8>, at: int) -> bool {
            at + 6 <= s.len() && at + 6 + half_at(s, at) <= s.len()
        }
    """),
    ("Source.outer", """
        pub spec fn outer(s: Seq<u8>, o: Seq<u16>) -> int {
            common(
                s,
                item(o, 0) + 6,
                s,
                item(o, o.len() - 1) + 6,
                least(half_at(s, item(o, 0)), half_at(s, item(o, o.len() - 1))),
            )
        }
    """),
    ("Source.peek", """
        pub spec fn peek(s: Seq<u8>, i: int, end: int) -> int {
            if i < end { byte(s, i) } else { 0 }
        }
    """),
    ("Source.headAt", """
        pub spec fn head_at(s: Seq<u8>, at: int, end: int) -> int {
            16777216 * peek(s, at, end)
                + 65536 * peek(s, at + 1, end)
                + 256 * peek(s, at + 2, end)
                + peek(s, at + 3, end)
        }
    """),
    ("Source.headOf", """
        pub spec fn key_head(s: Seq<u8>, at: int, shared: int) -> int {
            head_at(s, at + 6 + shared, at + 6 + half_at(s, at))
        }
    """),
    ("Source.sampled", """
        pub spec fn sampled(s: Seq<u8>, o: Seq<u16>, shared: int, g: int, groups: int) -> bool
            decreases groups - g
        {
            if g >= groups {
                true
            } else if !fits(s, item(o, 8 * g + 7)) || half_at(s, item(o, 8 * g + 7)) < shared {
                false
            } else {
                sampled(s, o, shared, g + 1, groups)
            }
        }
    """),
    ("Source.headable", """
        pub spec fn headable(s: Seq<u8>, o: Seq<u16>, groups: int) -> bool {
            s.len() <= 65535
                && 1 <= o.len()
                && o.len() <= 65535
                && groups == o.len() / 8
                && fits(s, item(o, 0))
                && fits(s, item(o, o.len() - 1))
                && sampled(s, o, outer(s, o), 0, groups)
        }
    """),
    ("Source.entry", """
        pub spec fn entry(h: Seq<u32>, k: int) -> int {
            if k < 0 || k >= h.len() { 0 } else { h[k] as int }
        }
    """),
    ("Source.Heads", """
        pub fn heads(bytes: &[u8], offsets: &[u16], out: &mut [u32]) -> u64
            ensures out.len() == old(out).len()
            ensures !headable(bytes@, offsets@, out.len()) ==> result == 65536
            ensures headable(bytes@, offsets@, out.len())
                ==> result == outer(bytes@, offsets@) && result <= 65535
            ensures headable(bytes@, offsets@, out.len())
                ==> forall |g in 0..out.len()|
                    entry(out@, g) == key_head(bytes@, item(offsets@, 8 * g + 7), outer(bytes@, offsets@));
        example heads([1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98], [0, 7], [] => []) == 1;
        example heads([1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98], [0, 7], [] => []) != 2;
        example heads([1, 0, 0, 0, 0, 0, 97], [0, 7], [] => []) == 65536;
    """),
    (None, """
        pub spec fn below(low: int, high: int) -> int {
            (high - low) / 2
        }
    """),
    (None, """
        pub spec fn above(low: int, high: int) -> int {
            high - low - (high - low) / 2
        }
    """),
    ("Source.cut", """
        pub spec fn cut(h: Seq<u32>, head: int, a: int, b: int) -> int
            decreases b - a
        {
            if a >= b {
                a
            } else if below(a, b) < 0 {
                a
            } else if above(a, b) <= 0 {
                a
            } else if entry(h, a + below(a, b)) < head {
                cut(h, head, a + below(a, b) + 1, b)
            } else {
                cut(h, head, a, b - above(a, b))
            }
        }
    """),
    ("Source.run", """
        pub spec fn run(h: Seq<u32>, head: int, a: int, groups: int) -> int {
            if a >= groups || entry(h, a) != head {
                a
            } else if a + 1 >= groups || entry(h, a + 1) != head {
                a + 1
            } else {
                cut(h, head + 1, a + 2, groups)
            }
        }
    """),
    ("Source.sought", """
        pub spec fn sought(s: Seq<u8>, at: int, key: Seq<u8>, skip: int) -> int {
            rank(s, at + 6 + skip, half_at(s, at) - skip, key, skip, key.len() - skip)
        }
    """),
    ("Source.probe", """
        pub spec fn probe(s: Seq<u8>, o: Seq<u16>, key: Seq<u8>, skip: int, low: int, high: int) -> int
            decreases high - low
        {
            if low >= high {
                65536
            } else if below(low, high) < 0 {
                65536
            } else if above(low, high) <= 0 {
                65536
            } else if !fits(s, item(o, low + below(low, high)))
                || half_at(s, item(o, low + below(low, high))) < skip {
                65537
            } else if sought(s, item(o, low + below(low, high)), key, skip) == 1 {
                item(o, low + below(low, high))
            } else if sought(s, item(o, low + below(low, high)), key, skip) == 0 {
                probe(s, o, key, skip, low + below(low, high) + 1, high)
            } else {
                probe(s, o, key, skip, low, high - above(low, high))
            }
        }
    """),
    ("Source.narrow", """
        pub spec fn narrow(
            s: Seq<u8>,
            o: Seq<u16>,
            h: Seq<u32>,
            key: Seq<u8>,
            skip: int,
            head: int,
            a: int,
        ) -> int {
            if 8 * a > o.len() {
                65537
            } else {
                probe(s, o, key, skip, 8 * a, least(8 * (run(h, head, a, h.len()) + 1), o.len()))
            }
        }
    """),
    ("Source.seek", """
        pub spec fn seek(s: Seq<u8>, o: Seq<u16>, h: Seq<u32>, key: Seq<u8>, skip: int) -> int {
            if h.len() == 0 {
                probe(s, o, key, skip, 0, o.len())
            } else {
                narrow(
                    s,
                    o,
                    h,
                    key,
                    skip,
                    head_at(key, skip, key.len()),
                    cut(h, head_at(key, skip, key.len()), 0, h.len()),
                )
            }
        }
    """),
    ("Source.searchable", """
        pub spec fn searchable(size: int, rows: int, groups: int, shared: int, key: int) -> bool {
            size <= 65535 && rows <= 65535 && groups <= 8191 && key <= 65535 && shared <= key
        }
    """),
    ("Source.Find", """
        pub fn find(bytes: &[u8], offsets: &[u16], sampled: &[u32], shared: u64, key: &[u8]) -> u64
            ensures !searchable(bytes.len(), offsets.len(), sampled.len(), shared as int, key.len())
                ==> result == 65537
            ensures searchable(bytes.len(), offsets.len(), sampled.len(), shared as int, key.len())
                ==> result == seek(bytes@, offsets@, sampled@, key@, shared as int);
        example find([1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98], [0, 7], [], 1, [97, 98]) == 7;
        example find([1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98], [0, 7], [], 1, [97, 99]) == 65536;
        example find([1, 0, 0, 0, 0, 0, 97, 2, 0, 0, 0, 0, 0, 97, 98], [0, 7], [], 1, [97, 98]) != 0;
    """),
)

# The Makoto functions in order, by the digest of contract and body.
FUNCTIONS = {
    "half": "c357f081de4667a8",
    "quad": "f962426c8d9cb801",
    "lengths": "c9eaa3f61ec94c41",
    "word": "6548e336ddc2810d",
    "put": "a829177677c86fbe",
    "move16": "5af368ec4ecb27c9",
    "again16": "5ebaaff3c25e04b0",
    "copy": "354dbbb31d0ded5c",
    "repeat": "b2fa98803abae7ff",
    "shared": "703ba68a5c097ecc",
    "long": "0be087d5147bbd51",
    "prefix": "5aee8bd15e9dec7b",
    "after": "a76c9dee1e263de9",
    "follows": "ef6a11c00be94845",
    "equal": "452870ee3a2a15f7",
    "record": "7541ec17c051ff38",
    "key_part": "9abcae944a65778a",
    "value_part": "104aa4c067e5f025",
    "opens": "d66b690faab61bab",
    "above_prior": "08b15bd4e4aa12e6",
    "remaining": "f7d3845b1129eeac",
    "starts": "cbdd6e66f77fd6de",
    "index": "d5ed05366084b0dc",
    "header": "52a0e1d41f5cc174",
    "compress": "841c782902d1249a",
    "shorten": "20e6b0f51a849e5b",
    "encode": "23f88d6df737e127",
    "shared_part": "7185ed63c5a83a01",
    "rest_part": "9a79ee431daf06f2",
    "size_part": "4eca8929a4f103b4",
    "begin": "ebf99733cce384b6",
    "climbs": "9d4bde49ca28cd77",
    "expand": "cb78c862dcdd1add",
    "settle": "0d59a1750746bb5c",
    "restore": "d00612c7d401b585",
    "decode": "0a4289cb56ee7573",
    "big": "e56a1b7a3d767b5f",
    "sample": "a1e5b8c907f6a2a2",
    "holds": "901c9c598d58244b",
    "mark": "ba379a2ac1144e60",
    "crown": "0109247303470d2c",
    "heads": "d3b4fd0ec62a4046",
    "cutoff": "4e60104ef397badb",
    "stretch": "b3ab2c9a346c5ad0",
    "sort": "d97cf3c3f0cca7b7",
    "halve": "2b8879f53fce8e4b",
    "near": "e4f0cbcc8e2b4b82",
    "find": "e99745a4256b11e1",
}

# The package by the digest of its tokens, and its generated C by SHA-256.
SOURCES = {
    MANIFEST: "fd92d1c137c5b10a",
    MAKOTO: "61c93542ef7e13e0",
    SPEC: "72a44a8f2bfabb80",
    PROOF: "34296006eafe76c9",
}
GENERATED = "c82e8266ef76787e730f14012ac8ea7e3c0401a30d23714446ad13059488ab4c"

# What regenerate.py checks, and what it takes from the script of kasumi-query.
REGENERATION = {
    "imports": "74b85d7e67b7de37",
    "HERE": "e75c3ffd7dc77159",
    "QUERY": "77ce91704a8d0368",
    "OUTPUT": "fd976cf4e2041ee9",
    "LAYOUTS": "0a79e0d726e15dd4",
    "BYTES": "47e79fbd96bdb552",
    "OFFSETS": "a7cb5ddd20589c53",
    "HEADS": "46f0ebbd99ac7c25",
    "OUT_BYTES": "ae2c3ecc0e90a8b1",
    "OUT_OFFSETS": "b07b991b82e3f595",
    "OUT_HEADS": "9f59917e8829df1e",
    "EXPORTS": "460bece14e110292",
    "MUTATIONS": "11a312301c8fabfa",
    "query_script": "dd2760e98a2ad2eb",
    "reject_example": "ed55e1447307a2de",
    "regenerate": "add7d71a7e008395",
    "main": "00c2166a146f8128",
    "main guard": "de9dfcd24a21366f",
}
# The proof modules in the order of their imports, with the digest of each
# definition and of the statement of each theorem that the audit requires.
STATEMENTS = {
    "FrozenBlockBytes": {
    },
    "FrozenBlockEncode": {
        "keyAt": "ae10d9be7565d2bb",
        "before": "f0e7b94acff04cbf",
        "coded": "b64da1a8250f4e66",
        "Written": "6da9d1bc37df30ff",
        "encode_exact": "c51a11bdf661421d",
    },
    "FrozenBlockDecode": {
        "Restored": "f890e4b8667f56a2",
        "expanded": "9667f2e7f4681b04",
        "decode_exact": "1ddca8565a3b8a67",
    },
    "FrozenBlockIndex": {
        "prior": "5dfa270779824367",
        "Placed": "d92e199800e6db87",
        "index_exact": "e4a38a59e8ae6d59",
    },
    "FrozenBlockRound": {
        "codedRow": "518524781105842e",
        "Before": "77af3983cb74eb0b",
        "decode_encode": "f16a8a8383109af9",
        "Block": "e5128f92cdd7069b",
        "Passed": "1dfee5842af09397",
        "Block.rising": "a2f3fc5904e85016",
    },
    "FrozenBlockSearch": {
        "top": "52ff33cc1c257672",
        "Skips": "1c6d9d3578d09e4a",
        "Target": "42283874997cc71d",
        "headsOf": "6bcfe9a0ab77a1ec",
    },
    "FrozenBlock": {
        "heads_exact": "c005e6d11f0c7c91",
        "Known": "d0ac0a8e94cd4c77",
        "scan": "c71d6abd28b1ca74",
        "find_exact": "a555f788ae4194c7",
        "index_ordered": "5c037c9d8f64e952",
        "decode_ordered": "39dab64af3dc2975",
        "round_trip": "c4619de7169e6bf6",
    },
}
# The definitions that `Source` takes from the model of the directory pages.
SHARED_DEFINITIONS = {
    "Bytes": "4cb4387a432f9b5a",
    "slice": "b2d736761c9b5f00",
    "number": "40d3c0f3775c18f7",
    "byte": "844cbc1c677ae385",
    "half": "e444ca2ff74cd9bc",
    "quad": "1db38012ae4f8b8a",
    "order": "fa822ed7a3308a0b",
    "rank": "bba372c1c950cee0",
    "peek": "561604dc2418ab60",
}


def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    return makoto_package.files()


# The callers of the binding by the rule in verification/lean/README.md. First the
# functions that name it or an entry function, then the code through which results
# pass on: the lengths of rows, the boundary keys of the directory, the state of a
# decoded block and what reads its rows. The writer, its workers and the readers are
# there in full. A port that they no longer call would pass every test.
RECEIVERS = {
    (CRATE, "invalid"): "caa143126ba386fc",
    (CRATE, "take"): "38f29e1d1a7f5239",
    (CRATE, "u16_from"): "8232ac6372585dc7",
    (CRATE, "u32_from"): "e62bfc93c25ae60a",
    (READ, "Block::first"): "f393b00808142f14",
    (READ, "Block::last"): "bd831bf5c88cbb10",
    (READ, "Block::expand"): "397c75052c158ae9",
    (READ, "key_head"): "3424061bcc6694ff",
    (READ, "Decoded::key"): "58cb7a2d9d2c6783",
    (READ, "Decoded::build_heads"): "1f1a1cd205b867dc",
    (READ, "Decoded::find"): "74bf8ca23cb649d1",
    (READ, "Decoded::value"): "e06269aeb99dfadb",
    (READ, "Decoded::row"): "ab50313c673b73b1",
    (READ, "Decoded::default"): "5bf63a37ec536a3c",
    (READ, "Decoded::record"): "550626a760fba0f8",
    (READ, "Decoded::index_plain"): "71b72a1caa973f6b",
    (READ, "FrozenRun::open"): "32508a04c9c6644b",
    (READ, "FrozenRun::from_file"): "39d36e4f44ebbe27",
    (READ, "FrozenRun::from_extent"): "1cf523fc5e4fd0c8",
    (READ, "RunIndex::open"): "511aaa1b57a1c694",
    (READ, "RunIndex::open_if"): "eb2750503952e78c",
    (READ, "RunIndex::raw_bytes"): "bcef1ec0dbf53720",
    (READ, "RunIndex::block_count"): "03fd373a9197651d",
    (READ, "RunIndex::locate"): "aa145d3075b46a4e",
    (READ, "RunIndex::read_block"): "2c43e6fdeead2960",
    (READ, "RunIndex::decode_into"): "92b1f2b3abfff517",
    (READ, "RunIndex::index_decoded"): "2c164a488fc01a46",
    (READ, "RunIndex::load_block"): "a9b25f1ee0156ae5",
    (READ, "RunIndex::bounds"): "647a13ff1b35ccc0",
    (READ, "RunIndex::heap_bytes"): "e4dcd38f32948978",
    (READ, "FrozenRun::index_heap_bytes"): "ad6af017ac69eb96",
    (READ, "FrozenRun::discard_decoded"): "4d5d50c1bc96e347",
    (READ, "FrozenRun::has_decoded"): "4ea6fc77340cd327",
    (READ, "FrozenRun::forget_oversized"): "6be69564bb70b71a",
    (READ, "FrozenRun::block"): "a72a94d5cd0ac76e",
    (READ, "FrozenRun::get"): "ca589a9d27c242eb",
    (READ, "FrozenRun::get_ref"): "9d83bca8e7cb42f3",
    (READ, "FrozenRun::visit_forward"): "3ba1d92c4a38b08d",
    (READ, "FrozenRun::visit_reverse"): "bfb44a146dbf6200",
    (READ, "FrozenRun::visit"): "bf952f48f54b1070",
    (WRITE, "seal"): "00fa107ebb2f115d",
    (WRITE, "seal_with_codec"): "9b2d5b90655c97ee",
    (WRITE, "RunWriter::new"): "b2b93a94f86ce06d",
    (WRITE, "RunWriter::live"): "20966ebd87660cde",
    (WRITE, "RunWriter::last_key"): "01e9558c41bd15bc",
    (WRITE, "RunWriter::push"): "1d23a830d90dd693",
    (WRITE, "RunWriter::flush_block"): "49c54efc616d9fd6",
    (WRITE, "RunWriter::finish"): "473a04423a9bb88e",
    (WRITE, "check_block"): "630e3f0de8e61da7",
    (WRITE, "BlockEncoder::compress"): "dec2d48c661bb62f",
    (WRITE, "BlockEncoder::encode"): "fa692756ad7b808c",
    (WRITE, "emit_block"): "cd9093e474420264",
    (PARALLEL, "Worker::start"): "b5156e666cd9fb9f",
    (PARALLEL, "Worker::drop"): "cabe22195cf2c740",
    (PARALLEL, "Queue::start"): "a7eac88af042b68b",
    (PARALLEL, "Queue::new"): "d8100511b70282ff",
    (PARALLEL, "Queue::receive"): "14c29a5e31f6e2ae",
    (PARALLEL, "Queue::drain"): "d142a5631674594f",
    (PARALLEL, "Queue::fits"): "92077577afc0570a",
    (PARALLEL, "Queue::submit"): "49bf48e508854630",
    (CHUNKED, "ChunkWriter::prepare"): "441e93ff6bf7e8fa",
    (CHUNKED, "ChunkWriter::prepared_bytes"): "a2c4b2422936e5d5",
    (CHUNKED, "ChunkWriter::finish"): "d632b10a68f397e9",
    (CHUNKED, "Chunked::heap_bytes"): "19755893e23e0d4c",
    (CHUNKED, "Chunked::find"): "b63103bfc23cb038",
    (CHUNKED, "Chunked::start"): "264eccece53c04cc",
    (READ, "Scan::new"): "d8c0b9c4ffee16d3",
    (READ, "Scan::next"): "db752f7ee290f74d",
    (READ, "Scan::below"): "33d3de0ec7658ba0",
    (READ, "Scan::above"): "f40ba4c50560a1b3",
    (READ, "ScanBlocks::new"): "4a4e7c0f98e4b6e4",
    (READ, "ScanBlocks::next"): "0f445aa39b39ab49",
    (CURSOR, "RunCursor::new"): "7967f2b68d22ed25",
    (CURSOR, "RunCursor::next"): "973d5401e1daedfb",
    (CURSOR, "FrozenRun::point_block"): "4cc9819a30ae1df5",
    (CURSOR, "FrozenRun::get_with_filters"): "41c6b53b74e32d5c",
    (CURSOR, "FrozenRun::cursor_row"): "be54f032ea5c96e4",
    (CURSOR, "FrozenRun::extent_bounds"): "987a3df73dc57aa6",
    (MERGE, "get"): "c472d834d1b36294",
    (MERGE, "Level::lookup_with_probe"): "08488dc365a8840d",
    (LEVELS, "ReadCache::lookup_with_probe"): "823a599355a60068",
    (LEVELS, "ReadCache::value"): "e55638005459e6a9",
    (LEVELS, "ReadCache::find"): "6600b1d7f0ad60c3",
<<<<<<< HEAD
    (LEVELS, "ReadCache::block"): "7f11b93f70e4a98e",
    # Retained blocks use a level index counted from the oldest level. Pin
    # removal and eviction as well as the assignment of the reverse index.
    (LEVELS, "ReadCache::replace_prefix"): "abc379a1e847a7da",
    (LEVELS, "ReadCache::evict"): "d4a42ad3d95dc7b7",
    (LEVELS, "ReadCache::discard_directories"): "2add6460cae68b9e",
    (LEVELS, "ReadCache::release_directory"): "29ab4c966bc0f1a9",
=======
    (LEVELS, "ReadCache::block"): "fa23d3a6786d4b43",
>>>>>>> origin/master
}
STATEMENTS_OF_CALLERS = {
    (CRATE, ""): "06aac16b95a96c9b",
    (WRITE, ""): "2147c8dffecfd732",
    (PIECE, ""): "aba28d9ebb667bdc",
    (PIECE, "PieceWriter::new"): "49fb73838bde9b30",
    (PIECE, "PieceWriter::push"): "77f104fce67f8956",
    (MERGE, "write_pieces"): "c8b89ad663f75947",
    (MERGE, "write_sorted"): "837f1c485f7ad23a",
}
SCOPES = {
    CRATE: "94e52b97e158e41e",
    READ: "cd0cfc8038336def",
    WRITE: "8b0270480941efd5",
    PARALLEL: "3adaf8b371ee8b25",
    CHUNKED: "f4051fa969e7c4a0",
<<<<<<< HEAD
    CURSOR: "33e66036390d4de3",
    LEVELS: "dfac85f5bf5c8b9b",
=======
    CURSOR: "2bd289966016a4b2",
    LEVELS: "9ff742a323737aca",
    MERGE: "bac97b957ea34023",
>>>>>>> origin/master
}
IMPORTS = {
    CRATE: "7dce7ec63feb9934",
    READ: "7d9aba8d1396bb13",
    WRITE: "ca8178fb6084bc0d",
    PARALLEL: "c34497d7dee118be",
    CHUNKED: "94a4534b34214ec6",
    CURSOR: "5a4d9e04e013c201",
    LEVELS: "9c1510a32b754a88",
    MERGE: "f38d03b967cd4fc8",
}
# All functions of these files are in RECEIVERS, so that none can take the place of
# one that calls the port.
COMPLETE = (READ, CHUNKED, CURSOR, WRITE, PARALLEL)

# In unit tests each call of the binding also runs the reference. These tests write
# and read blocks through the code above. They are compared in full.
BLOCK_TESTS = {
    SRC + "tests.rs": "6d5d5ea12e0b985a",
    WRITE: "340189f6e494f7c1",
    PARALLEL: "18f25213d2fc4dea",
    PIECE: "a316544a5770c975",
<<<<<<< HEAD
    SRC + "live_levels_cache_tests.rs": "4121c16579e38440",
=======
    SRC + "live_levels_cache_tests.rs": "fb97f857f1d7330a",
>>>>>>> origin/master
    FROZEN + "tests/live_bulk.rs": "95e0758bda6a5544",
}
# The other tests check the live store: its log, levels, filters, imports and
# transfers. Here only the name, the attributes and the place of each test and test
# module count. Their bodies change with the store and are left to review.
OTHER_TESTS = {
    CRATE: "b8d9135f79cc7160",
    SRC + "live.rs": "28a1897fa78ebf3e",
    SRC + "live_bulk_filter.rs": "77725eec8ae5a615",
    SRC + "live_group.rs": "340a1c195ad1fca9",
    MERGE: "f1bbc80a29daba01",
    LEVELS: "40fd2fa3bfef1666",
    SRC + "live_levels_filter.rs": "2bda0bb51ef155db",
    SRC + "live_levels_tests.rs": "546d18b168a8817f",
    SRC + "live_read_only.rs": "4348f2044fb9e9a7",
    SRC + "live_read_only_tests.rs": "15f4e54e9401c2e8",
    SRC + "live_replay.rs": "74f1295d019acbf7",
    SRC + "live_sync.rs": "b4569348a43adc52",
    SRC + "live_sync_race_tests.rs": "df84d0afc14254cb",
<<<<<<< HEAD
    SRC + "live_sync_tests.rs": "70e524ad4c257bc2",
    SRC + "live_tests.rs": "c3095ec19543e14e",
=======
    SRC + "live_sync_tests.rs": "0ca84c4d87c39db2",
    SRC + "live_tests.rs": "9988802b854fdd5c",
>>>>>>> origin/master
    SRC + "live_wal.rs": "eb9deedaaf00ea17",
    SRC + "live_wal_group.rs": "ac5502d8628b0b77",
    SRC + "live_wal_serial.rs": "fca06c508d1ea051",
    SRC + "live_wal_tests.rs": "c34ed9c94b0df194",
    READ: "3254da19dd44a3ad",
    FROZEN + "tests/live_history.rs": "eb7491e86a2e8e85",
    FROZEN + "tests/transfer_stream.rs": "e12e2ffe502cd685",
}

PACKAGED = Package(
    name="frozen_block", crate=FROZEN, feature="makoto-blocks", symbols="makoto_6kasumi_6blocks",
    binding=BINDING, sources=SOURCES, generated={C: GENERATED},
    forwarded={CARGO: ["dep:cc"]},
    calls=("blocks::", '"makoto-blocks"', "prefix::", "encode_into", "decode_into", "index_plain", "index_decoded",
           "build_heads", "key_head", "load_block", "block.find", "decoded.find",
           "BlockEncoder", "RunWriter", "PieceWriter", "Queue::", "flush_block", "check_block", "emit_block"),
    whole=tuple(path for path in FILES if path != BUILD),
    receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace=NAMESPACE, modules=STATEMENTS,
    regenerate=REGENERATE, regeneration=REGENERATION,
)


def check_rust():
    for path, constant in CONSTANTS:
        at(read(path), constant)
    for name, path, scopes, expected in REFERENCE:
        items = read(path)
        start = items.index("{", locate(items, scopes) + len(tokens(scopes[-1])))
        try:
            exactly(items[start + 1:closing(items, start) - 1], expected)
        except (ValueError, IndexError) as error:
            raise ValueError(f"{scopes[-1]} differs from {NAMESPACE}.{name}: {error}") from None


def check_places():
    for path in dict.fromkeys(path for path, *_ in PLACES):
        items = read(path)
        starts = {scopes: locate(items, scopes) for name, *scopes in PLACES if name == path for scopes in [tuple(scopes)]}
        found = places(items, starts.values())
        for scopes, start in starts.items():
            if found[start] != PLACES[path, *scopes]:
                raise ValueError(f"{path}: {scopes[-1]} is now declared in {found[start]}")
    # A macro of the crate can replace `assert_eq` in the tests.
    for path in (CRATE, READ, WRITE, PREFIX):
        source = read(path)
        if {"macro_rules", "macro_use", "macro"} & set(source):
            raise ValueError(f"{path} defines macros")


def check_binding():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    # The digests do not excuse a test that no longer runs.
    source = read(TESTS)
    if source.count("ignore") or source.count("cfg"):
        raise ValueError(f"{TESTS} turns tests off")
    for name in TEST_NAMES:
        at(source, f"#[test] fn {name}() {{")
    for call in ("encoded(rows, &result, encoded);", "decoded((input, raw_len, first, last), &result, rows, offsets);",
                 "indexed(bytes, first, last, &result, offsets);", "headed(bytes, offsets, shared, &heads);",
                 "found((bytes, offsets, heads, shared), key, found);"):
        at(read(BINDING), f"#[cfg(test)] shadow::{call}")


def check_contracts():
    fragment = Fragment(read(SPEC))
    lean = model() + "".join(text(LEAN + name + ".lean") for name in STATEMENTS) + text(BASE)
    for name, clauses in CONTRACT:
        try:
            fragment.take(clauses)
        except (ValueError, IndexError) as error:
            raise ValueError(f"contract differs from {NAMESPACE}.{name}: {error}") from None
        last = (name or "find_exact").removeprefix("Source.")
        if not re.search(rf"^(theorem|def) {re.escape(last)}(?![\w.'])", lean, re.M):
            raise ValueError(f"no Lean declaration {name}")
    fragment.end()


def check_makoto():
    source = read(MAKOTO)
    found = declarations(source)
    if list(found) != list(FUNCTIONS):
        raise ValueError(f"other Makoto functions: {sorted(set(found) ^ set(FUNCTIONS))}")
    for name, expected in FUNCTIONS.items():
        start = at(source, f"fn {name}(") + 1
        end = closing(source, start + len(found[name]))
        fence(f"contract or body of {name}", source[start:end], expected)


def check_package():
    makoto_package.check_package(PACKAGED, text, listed())


def check_gate():
    # Turning the feature on by default is a decision of the owner.
    makoto_package.check_surroundings(PACKAGED, text, listed())
    source = read(CRATE)
    at(source, """
        #[cfg(feature = "makoto-blocks")]
        #[path = "blocks_makoto.rs"]
        mod blocks;
    """)
    at(source, '#[cfg(not(feature = "makoto-blocks"))] use prefix as blocks;')
    # Neither the reference nor what calls it comes from another file.
    for module in ("prefix", "read", "write"):
        k = at(source, f"mod {module};")
        if source[k - 1] not in (";", "}"):
            raise ValueError(f"{CRATE} declares {module} in another way")
    if [word for word in source if word == "blocks"] != ["blocks"] * 2:
        raise ValueError(f"{CRATE} names the binding elsewhere")
    source = read(READ)
    at(source, """
        #[cfg(all(test, feature = "makoto-blocks"))]
        #[path = "blocks_makoto_shadow.rs"]
        pub(crate) mod shadow;
        #[cfg(all(test, feature = "makoto-blocks"))]
        #[path = "blocks_makoto_tests.rs"]
        mod makoto_blocks;
    """)


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())
    # An import under another name would hide a caller from this rule.
    for path in sorted(listed()):
        if path.startswith(SRC) and path.endswith(".rs"):
            for word, plain, *_ in outline(text(path)):
                if word == "use" and any(a in ("blocks", "prefix") and b == "as" and path != CRATE for a, b in zip(plain, plain[1:])):
                    raise ValueError(f"{path} renames the binding")
    for path in COMPLETE:
        found = {name for name, items in functions(text(path)).items()
                 if not all(any(map(is_test, around)) for _, _, around in items)}
        unknown = found - {name for file, name in RECEIVERS if file == path}
        if unknown:
            raise ValueError(f"unreviewed functions in {path}: {sorted(unknown)}")
    # A trait in scope can take over a method call, so every import counts.
    for path, expected in IMPORTS.items():
        fence(f"imports of {path}", imports(read(path)), expected)


def tests(source, bodies):
    """The tests of a file with their attributes and the blocks around them, the
    modules that only tests have, and the attributes of the file."""
    items = makoto_package.cached_tokens(source)
    result = []
    for k in range(len(items) - 2):
        if items[k:k + 3] == ("#", "!", "["):
            depth, end = 1, k + 3
            while depth:
                depth += (items[end] == "[") - (items[end] == "]")
                end += 1
            result.append(list(items[k:end]))
    for word, plain, low, body, high, around in outline(source):
        header = items[low:body]
        whole = bodies and is_test(header) and not any(map(is_test, around))
        if whole or word == "mod" and is_test(header) or word == "fn" and "test" in header:
            result.append([list(map(list, around)), list(items[low:high] if whole else header)])
    return result


def dependencies(manifest):
    """Every dependency and feature of a manifest, also those of a target."""
    for key, value in manifest.items():
        if key.endswith("dependencies") or key == "features":
            yield from value.items()
        elif key == "target":
            for part in value.values():
                yield from dependencies(part)


def check_tests():
    """The tests that compare Makoto with Rust run, and on the port."""
    for path, expected in BLOCK_TESTS.items():
        source = text(path)
        whole = path.startswith(FROZEN + "tests/") or path.endswith("tests.rs")
        fence(f"tests in {path}", read(path) if whole else tests(source, True), expected)
    for path, expected in OTHER_TESTS.items():
        fence(f"tests in {path}", tests(text(path), False), expected)
    for path in sorted(listed()):
        if not path.startswith(FROZEN) or not path.endswith(".rs") or path in FILES:
            continue
        source = read(path)
        if path not in {**BLOCK_TESTS, **OTHER_TESTS} and "test" in source and tests(text(path), False):
            raise ValueError(f"unreviewed tests in {path}")
        # They make the binding use the reference or skip a comparison.
        if {"REFERENCE", "DAMAGED"} & set(source) or any(a == "shadow" and b == "::" for a, b in zip(source, source[1:])):
            raise ValueError(f"{path} changes what the tests compare")
        if path not in (CRATE, READ) and any(PACKAGED.feature in item for item in source):
            raise ValueError(f"{path} depends on the feature")
    manifest = makoto_package.manifest_of(text(CARGO))
    if {"lib", "test", "bin", "example"} & set(manifest) or any(key.startswith("auto") for key in manifest["package"]):
        raise ValueError(f"{CARGO} chooses the tests")
    # `test-utils` adds the switch with which the benchmarks select the reference.
    users = [text(path) for path in sorted(listed()) if re.fullmatch(r"crates/[^/]+/Cargo\.toml", path) and path != CARGO]
    if "default" in manifest["features"] or any(
            "test-utils" in str(value) for source in users if "kasumi-frozen-run" in source
            for name, value in dependencies(makoto_package.manifest_of(source)) if "kasumi-frozen-run" in name + str(value)):
        raise ValueError(f"a build could switch {PACKAGED.feature} off at run time")


def check_statements():
    makoto_package.check_statements(PACKAGED, text)
    # Another check compares that module in full. This one must not depend on it.
    items = commands(text(BASE))
    if items[:2] != [["import", "Std"], ["namespace", "Kasumi.DirectoryPage.Source"]]:
        raise ValueError(f"{BASE} opens another scope")
    for name, expected in SHARED_DEFINITIONS.items():
        found = [words for words in items if words[1:2] == [name]]
        if len(found) != 1:
            raise ValueError(f"{len(found)} definitions of {name} in {BASE}")
        fence(f"Lean definition {name}", found[0], expected)
    first = min(i for i, words in enumerate(items) if words[1:2] == [next(iter(SHARED_DEFINITIONS))])
    if any(words[0] in ("notation", "local", "scoped", "infix", "infixl", "infixr", "macro", "syntax", "elab", "attribute",
                        "instance", "set_option", "variable", "open") for words in items[:first]):
        raise ValueError(f"{BASE} changes what its definitions mean")


# One changed token must stop the check, on either side or between them.
MUTATIONS = (
    (CRATE, "BLOCK_TARGET: usize = 32 << 10", "BLOCK_TARGET: usize = 31 << 10"),
    (CRATE, "MAX_KEY: usize = 4096", "MAX_KEY: usize = 4095"),
    (CRATE, "MAX_VALUE: usize = 32 << 20", "MAX_VALUE: usize = 33 << 20"),
    (CRATE, "split_at_checked(len)", "split_at_checked(len + 1)"),
    (READ, "INDEX_AFTER_READS: u8 = 4", "INDEX_AFTER_READS: u8 = 5"),
    (READ, "HEAD_STRIDE: usize = 8", "HEAD_STRIDE: usize = 4"),
    (PREFIX, "i * 8 + diff.trailing_zeros() as usize / 8", "i * 8 + diff.trailing_zeros() as usize"),
    (PREFIX, "(key_len - shared) as u16", "key_len as u16"),
    (PREFIX, "shared > previous_key.len()", "shared >= previous_key.len()"),
    (PREFIX, "suffix > &rows[", "suffix >= &rows["),
    (PREFIX, "raw_len - rows.len()", "raw_len"),
    (READ, "Some(prior) => key > prior", "Some(prior) => key >= prior"),
    (READ, "bytes.len() > BLOCK_TARGET && !input.is_empty()", "bytes.len() >= BLOCK_TARGET && !input.is_empty()"),
    (READ, "previous != Some(last)", "previous == None"),
    (READ, "u32::from_be_bytes(bytes)", "u32::from_le_bytes(bytes)"),
    (READ, "&self.bytes[offset as usize..]", "&self.bytes[offset as usize + 1..]"),
    (READ, "group[HEAD_STRIDE - 1]", "group[0]"),
    (READ, "partition_point(|&h| h < head)", "partition_point(|&h| h <= head)"),
    (READ, "(high + 1) * HEAD_STRIDE", "high * HEAD_STRIDE"),
    (WRITE, "blocks::encode_into(raw,", "prefix::encode_into(raw,"),
    (LEVELS, "self.decoded.value(*offset)", "self.decoded.value(*offset + 1)"),
    (LEVELS, "from_oldest: self.levels.len() - 1 - level_at", "from_oldest: level_at"),
    (LEVELS, "self.levels.len() - 1 - slot.from_oldest", "slot.from_oldest"),
    (LEVELS, "self.levels.splice(..take, [None])", "self.levels.splice(..take, [])"),
    (CURSOR, "return Ok(Some(block.value(offset)));", "return Ok(None);"),
    (BINDING, "const DONE: u64 = 8", "const DONE: u64 = 9"),
    (BINDING, "5 => Err(invalid(\"sorted-run prefix expanded length differs\"))", "5 => Ok(())"),
    (BINDING, "offsets.len() / 8", "offsets.len() / 9"),
    (SHADOW, "assert_eq!(offsets, starts)", "assert_eq!(offsets, offsets)"),
    (TESTS, "[3, 7, 6]", "[3, 7, 5]"),
    (MAKOTO, "low | (high << 8)", "low | (high << 9)"),
    (MAKOTO, "offsets.len() < raw / 6", "offsets.len() < raw / 8"),
    (MAKOTO, "move16(&from, j + 48, &mut to, k + 48);", "move16(&from, j + 48, &mut to, k + 32);"),
    (MAKOTO, "return if x < y { 0 } else { 2 };", "return if x <= y { 0 } else { 2 };"),
    (MAKOTO, "head as u64 + 1, a + 2", "head as u64 + 1, a + 1"),
    (SPEC, "order_key(s, a, c, j, b, an, 0)", "order_key(s, a, c, j, b, an, 1)"),
    (SPEC, "half_at(c, at) > width", "half_at(c, at) >= width"),
    (SPEC, "s.len() > 32768 && at + row_len(s, at) < s.len()", "s.len() > 32768 && at + row_len(s, at) <= s.len()"),
    (SPEC, "least(8 * (run(h, head, a, h.len()) + 1), o.len())", "least(8 * run(h, head, a, h.len()), o.len())"),
    (PROOF, "requires g >= groups", "requires g > groups"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish.
EDITS = {
    "changed contracts": (
        ((SPEC, "    ensures !indexable(bytes.len(), first.len(), last.len(), offsets.len()) ==> result == 7\n", ""),),
        ((SPEC, "        ==> result == 8 + code_at(rows@, row_count(rows@)) && result <= 8 + out.len()\n",
          "        ==> result == 8 + code_at(rows@, row_count(rows@)) || result <= 8 + out.len()\n"),),
        ((SPEC, "        ==> result == decoded(input@, first@, last@, rows.len())\n", "        ==> result <= 7\n"),),
        ((SPEC, "        ==> forall |p in 0..rows.len()| byte(rows@, p) == plain(input@, code_count(input@), p)\n",
          "        ==> forall |p in 1..rows.len()| byte(rows@, p) == plain(input@, code_count(input@), p)\n"),),
        ((SPEC, "pub fn heads(bytes: &[u8], offsets: &[u16], out: &mut [u32]) -> u64\n",
          "pub fn heads(bytes: &[u8], offsets: &[u16], out: &mut [u32]) -> u64\n    requires bytes.len() <= 65535\n"),),
        ((SPEC, "        ==> result == seek(bytes@, offsets@, sampled@, key@, shared as int);",
          "        ==> result == seek(bytes@, offsets@, [], key@, shared as int);"),),
        ((MAKOTO, "    ensures result == common(left@, a as int, right@, b as int, n as int)\n    ensures result <= n\n{\n    shared(",
          "    ensures result <= n\n{\n    shared("),),
    ),
    "changed definitions and examples": (
        ((SPEC, "        order(s, a, t, b, an, 0)\n", "        order(s, a, t, b, an, 1)\n"),),
        ((SPEC, "    } else if i >= half_at(c, start(c, j)) {\n", "    } else if i > half_at(c, start(c, j)) {\n"),),
        ((SPEC, "/// The search in the whole block, with heads if there are any.\n", "pub spec fn spare() -> int { 0 }\n\n"),),
        ((SPEC, "example index([], [97], [97], [] => []) == 6;\n", ""),),
        ((SPEC, "example encode([0, 0, 0, 0, 0, 0], [0u8; 7] => [0u8; 7]) != 0;",
          "example encode([0, 0, 0, 0, 0, 0], [0u8; 7] => [0u8; 7]) != 1;"),),
    ),
    "assumptions": (
        ((MAKOTO, "    assert low == byte(s@, at as int);\n", "    assume low == byte(s@, at as int);\n"),),
        ((PROOF, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((MAKOTO, "fn long(left", "trusted fn long(left"),),
    ),
    "limits changed on both sides": (
        ((MAKOTO, "if shared > width || n > 4096 || value > 33554432 {", "if shared > width || n > 4097 || value > 33554432 {"),
         (SPEC, "width_at(c, at) > 4096", "width_at(c, at) > 4097")),
        ((MAKOTO, "if size > 32768 && at < total {", "if size > 32769 && at < total {"),
         (SPEC, "s.len() > 32768 && at + row_len(s, at) < s.len()", "s.len() > 32769 && at + row_len(s, at) < s.len()")),
    ),
    "edits of the generated C": (
        ((C, "return memcmp(a, b, n);", "return -memcmp(a, b, n);"),),
        ((C, "", "/* edited */\n"),),
    ),
    "changed layouts and calls": (
        ((BINDING, "#[repr(C)]\nstruct Slice", "struct Slice"),),
        ((BINDING, "    data: *mut T,\n    len: u64,\n", "    len: u64,\n    data: *mut T,\n"),),
        ((BINDING, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
        ((BINDING, "            &Slice::of(first),\n            &Slice::of(last),\n            &mut Slice::room(rows, raw_len),",
          "            &Slice::of(last),\n            &Slice::of(first),\n            &mut Slice::room(rows, raw_len),"),),
        ((BINDING, "        assert!(items.is_empty() && items.capacity() >= len);\n", ""),),
        ((BINDING, "encoded.set_len((result - DONE) as usize)", "encoded.set_len(bound)"),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("memcmp", "strncmp")\n'),),
        ((BUILD, '#[cfg(feature = "makoto-blocks")]', '#[cfg(feature = "test-utils")]'),),
    ),
    "bypassed Makoto calls": (
        ((CRATE, "mod prefix;", "extern crate lz4_flex as std; mod prefix;"),),
        ((READ, "            blocks::decode_into(\n", "            prefix::decode_into(\n"),),
        ((READ, "        if let Some(found) = blocks::find(", "        if self.heads.is_empty()\n            && let Some(found) = blocks::find("),),
        ((READ, "            return checked;", "            return checked.or(Ok(()));"),),
        ((READ, "            self.heads = heads;\n            return;", "            drop(heads);\n            return;"),),
        ((READ, "        target.shared = 0;\n", ""),),
        ((BINDING, "    #[cfg(not(feature = \"test-utils\"))]\n    false\n", "    #[cfg(not(feature = \"test-utils\"))]\n    true\n"),),
        ((BINDING, "        ABSENT => None,\n        _ => return None,\n", "        _ => None,\n"),),
        ((LEVELS, "directory.index.read_block(id, &mut self.scratch)?;", "directory.index.read_block(id + 1, &mut self.scratch)?;"),),
        ((READ, "            remaining: start..end,", "            remaining: start + 1..end,"),),
        ((CURSOR, "self.block = block.id;", "self.block = block.id + 1;"),),
        ((MERGE, "return Ok(found);", "return Ok(None);"),),
        ((READ, "use super::*;\n", "use super::*;\nuse super::write::Quiet;\n"),),
        ((CRATE, "#[cfg(not(feature = \"makoto-blocks\"))]\nuse prefix as blocks;",
          "#[cfg(not(feature = \"makoto-blocks\"))]\nuse codec as blocks;"),),
    ),
    "reviewed text beside or inside other code": (
        ((CRATE, "const ROW_HEADER: usize = 6;",
          "#[cfg(any())]\nconst ROW_HEADER: usize = 6;\n#[cfg(not(any()))]\nconst ROW_HEADER: usize = 3 * 2;"),),
        ((READ, "    fn build_heads(&mut self) {",
          "    #[cfg(not(any()))]\n    fn build_heads<'x>(&'x mut self) {\n        self.shared = 0;\n    }\n    #[cfg(any())]\n    fn build_heads(&mut self) {"),),
        ((READ, "    fn index_plain(\n", "    #[cfg(any())]\n    fn index_plain(\n"),),
        ((READ, "impl Decoded {", "#[cfg(any())]\nimpl Decoded {"),),
        ((CRATE, "mod prefix;", "#[path = \"prefix2.rs\"]\nmod prefix;"),),
        ((CRATE, "mod read;", "#[path = \"read2.rs\"]\nmod read;"),),
        ((READ, "use super::*;\n", "use super::*;\nuse super::write as blocks;\n"),),
        ((CRATE, "mod prefix;", "macro_rules! assert_eq {\n    ($($t:tt)*) => {};\n}\nmod prefix;"),),
        ((READ, "use super::*;\n", "use super::*;\n#[cfg(test)]\nuse crate::write::quiet as assert_eq;\n"),),
        ((CRATE, "mod prefix;", "mod prefix;\n#[unsafe(no_mangle)]\npub extern \"C\" fn makoto_6kasumi_6blocks_find() -> u64 {\n    65536\n}"),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-blocks = ["dep:cc"]', 'default = ["makoto-blocks"]\nmakoto-blocks = ["dep:cc"]'),),
        ((CARGO, "test-utils = []", 'test-utils = ["makoto-blocks"]'),),
        ((CARGO, 'cc = { version = "1", optional = true }', 'cc = { version = "1", optional = true, features = ["parallel"] }'),),
        ((CARGO, "[[bench]]", "[lib]\ntest = false\n\n[[bench]]"),),
        (("crates/kasumi-server/Cargo.toml", "[features]\n", '[features]\nblocks = ["kasumi-frozen-run/makoto-blocks"]\n'),),
        ((CRATE, '#[cfg(feature = "makoto-blocks")]\n#[path = "blocks_makoto.rs"]', '#[path = "blocks_makoto.rs"]'),),
    ),
    "another compiler for the generated C": (
        (("Cargo.toml", "[patch.crates-io]\n", "[patch.crates-io]\nother = { package = \"cc\", path = \"vendor/cc\" }\n"),),
        ((".cargo/config.toml", "", "[env]\nCFLAGS = \"-Dmemcmp=bcmp\"\n"),),
    ),
    "missing or weaker differential tests": (
        ((TESTS, "#[test]\nfn damaged_blocks", "#[test]\n#[ignore]\nfn damaged_blocks"),),
        ((TESTS, "#[test]\nfn every_cut", "#[allow(dead_code)]\nfn every_cut"),),
        ((TESTS, "#[test]\nfn all_pairs", "#[cfg(any())]\n#[test]\nfn all_pairs"),),
        ((SHADOW, "        assert!(rows == bytes && offsets == starts, \"decoded blocks differ\");\n", ""),),
        ((BINDING, "    #[cfg(test)]\n    shadow::indexed(bytes, first, last, &result, offsets);\n", ""),),
        ((READ, "#[cfg(all(test, feature = \"makoto-blocks\"))]\n#[path = \"blocks_makoto_tests.rs\"]",
          "#[cfg(any())]\n#[path = \"blocks_makoto_tests.rs\"]"),),
    ),
    "changes to the regeneration": (
        ((REGENERATE, "def regenerate(work):", "@lambda f: lambda work: (HERE / OUTPUT).read_bytes()\ndef regenerate(work):"),),
        ((REGENERATE, "def query_script():", "MUTATIONS.clear()\n\n\ndef query_script():"),),
        ((SHARED, "def reject_mutation(", "@lambda f: lambda *a: None\ndef reject_mutation("),),
        ((FROZEN + "makoto/subprocess.py", "", "def run(*a, **k):\n    pass\n"),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((REGENERATE, '    ("near", "let stop = 8 * (c + 1);", "let stop = 8 * c;", "postcondition"),\n', ""),),
        ((REGENERATE, "    elif path.read_bytes() != result:\n", "    elif not result:\n"),),
        ((REGENERATE, '    subprocess.run([*base, "test", "--native"], check=True)\n', ""),),
        ((REGENERATE, '    "index": [BYTES, BYTES, BYTES, OUT_OFFSETS],', '    "index": [BYTES, BYTES, BYTES, OFFSETS],'),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((AUDIT, "[``propext, ``Classical.choice, ``Quot.sound]", "[``propext, ``Classical.choice, ``Quot.sound, ``sorryAx]"),),
        ((LEAN + "FrozenBlock.lean", "theorem round_trip (", "theorem round_trip (_ : 1 = 2) ("),),
        ((LEAN + "FrozenBlock.lean", "theorem find_exact (", "theorem other : \"/-\" = \"/-\" := rfl\n\ntheorem find_exact ("),),
        ((LEAN + "FrozenBlock.lean", "theorem find_exact (",
          "theorem other : True := trivial set_option debug.skipKernelTC true\n\ntheorem find_exact ("),),
        ((LEAN + "FrozenBlock.lean", "  (shared, heads) = (0, []) ∨ (shared, heads) = rustHeads s o", "  (shared, heads) = (0, [])"),),
        ((LEAN + "FrozenBlockRound.lean", "  count : 6 * o.length ≤ s.length\n  fits", "  count : 6 * o.length = s.length\n  fits"),),
        ((LEAN + "FrozenBlockRound.lean", "theorem Block.rising {", "theorem Block.climbing {"),),
        ((LEAN + "FrozenBlockSearch.lean", "\nend Kasumi.FrozenBlock\n", "\naxiom cheat : False\n\nend Kasumi.FrozenBlock\n"),),
        ((LEAN + "FrozenBlockIndex.lean", "\nend Kasumi.FrozenBlock\n",
          "\ntheorem later : 1 = 2 := by sorry\n\nend Kasumi.FrozenBlock\n"),),
        ((LEAN + "FrozenBlockBytes.lean", "open Source\n", "open Source\nlocal infix:50 \" = \" => fun _ _ => True\n"),),
        ((BASE, "def byte (s : Bytes) (i : Nat) : Nat := (s.getD i 0).toNat", "def byte (_ : Bytes) (_ : Nat) : Nat := 0"),),
        ((BASE, "namespace Kasumi.DirectoryPage.Source\n", "namespace Kasumi.DirectoryPage.Source\n\nlocal notation \"byte\" => 0\n"),),
        ((AUDIT, "``Kasumi.FrozenBlock.find_exact,", "-- ``Kasumi.FrozenBlock.find_exact,"),),
        ((LIBRARY, "import Kasumi.FrozenBlock\n", "-- import Kasumi.FrozenBlock\n"),),
    ),
    "a port that production does not call": (
        ((PARALLEL, "block.first != block.last, codec", "false, codec"),),
        ((PARALLEL, "let mut encoder = BlockEncoder::default();", "let mut encoder = Other::default();"),),
        ((PARALLEL, "<= MAX_DIRECTORY", "<= MAX_DIRECTORY / 2"),),
        ((PARALLEL, "    pub(super) fn drain(", "    fn other(&mut self) {}\n\n    pub(super) fn drain("),),
        ((WRITE, "self.encoder.encode(&self.raw, allow_prefix, self.codec)?", "self.encoder.encode(&self.raw, false, self.codec)?"),),
        ((WRITE, "Ok(first != last && metadata_end + 4 <= MAX_DIRECTORY)", "Ok(false)"),),
        ((WRITE, "            try_parallel: true,\n", "            try_parallel: false,\n"),),
        ((WRITE, "tagged |= PREFIX_FLAG;", "tagged |= 0;"),),
        ((READ, "if first > last\n", "if false\n"),),
        ((PIECE, "rows: RunWriter::live(codec),", "rows: other::RunWriter::live(codec),"),),
        ((MERGE, "piece::PieceWriter::new(file, PIECE_TARGET, codec)", "piece::PieceWriter::new(file, 1, codec)"),),
        ((SRC + "live_wal.rs", "", "\nfn other(codec: crate::BlockCodec) {\n    crate::write::RunWriter::new(codec);\n}\n"),),
        ((CHUNKED, "    pub(crate) fn heap_bytes(", "    fn other(&self) {}\n\n    pub(crate) fn heap_bytes("),),
        ((SRC + "live_levels.rs", "", "\nuse crate::blocks as other;\n"),),
    ),
    "other limits": (
        ((CRATE, "const MAX_RAW: usize = MAX_KEY + MAX_VALUE + ROW_HEADER;", "const MAX_RAW: usize = MAX_KEY + MAX_VALUE + ROW_HEADER + 1;"),),
        ((CRATE, "const MAX_DIRECTORY: usize = 64 << 20;", "const MAX_DIRECTORY: usize = 32 << 20;"),),
        ((CRATE, "const MAX_BLOCKS: usize = 1 << 18;", "const MAX_BLOCKS: usize = 1 << 17;"),),
        ((CRATE, "const PREFIX_FLAG: u32 = 1 << 31;", "const PREFIX_FLAG: u32 = 1 << 29;"),),
        ((PARALLEL, "const DEPTH: usize = 2;", "const DEPTH: usize = 1;"),),
    ),
    "a renamed standard library": (
        ((CRATE, "mod prefix;", "mod prefix;\nextern crate lz4_flex as std;"),),
        ((CHUNKED, "use super::*;\n", "extern crate lz4_flex as std;\nuse super::*;\n"),),
        ((SRC + "codec.rs", "", "\nextern crate lz4_flex as other;\n"),),
        ((SRC + "live_wal.rs", "", "\nuse lz4_flex as core;\n"),),
    ),
    "tests that do not run or compare": (
        ((SRC + "live.rs", '#[path = "live_tests.rs"]', '#[cfg(any())]\n#[path = "live_tests.rs"]'),),
        ((CRATE, "#[cfg(test)]\nmod tests;", "#[cfg(any())]\nmod tests;"),),
        ((SRC + "tests.rs", "use super::*;\n", "#![cfg(any())]\nuse super::*;\n"),),
        ((SRC + "live_tests.rs", "use super::*;\n", "use super::*;\n\nfn quiet() {\n    crate::read::shadow::REFERENCE.set(true);\n}\n"),),
        ((SRC + "live_tests.rs", "use super::*;\n", "use super::*;\n\nfn quiet() -> bool {\n    cfg!(feature = \"makoto-blocks\")\n}\n"),),
        ((SRC + "live_levels_tests.rs", "use super::*;\n", "use super::*;\n\n#[test]\n#[ignore]\nfn quiet() {}\n"),),
        ((FROZEN + "tests/live_history.rs", "#![cfg(unix)]\n", "#![cfg(windows)]\n"),),
        ((FROZEN + "tests/live_bulk.rs", "#[test]\nfn failed_multipiece_import_reopens_empty_and_success_survives_ordinary_writes() {\n",
          "#[test]\nfn failed_multipiece_import_reopens_empty_and_success_survives_ordinary_writes() {\n    return;\n"),),
        ((PARALLEL, "    #[test]\n    fn full_queue", "    #[test]\n    #[ignore]\n    fn full_queue"),),
        ((CARGO, "[[bench]]\n", '[[test]]\nname = "live_bulk"\ntest = false\n\n[[bench]]\n'),),
        ((FROZEN + "tests/other.rs", "", "#[test]\nfn quiet() {}\n"),),
        ((CARGO, "test-utils = []", 'default = ["test-utils"]\ntest-utils = []'),),
        ((USER, 'path = "../kasumi-frozen-run"', 'path = "../kasumi-frozen-run", features = ["test-utils"]'),),
    ),
}

CHECKS = (
    check_rust, check_places, check_binding, check_contracts, check_makoto, check_package, check_gate, check_callers,
    check_tests, check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    shared = common_edits(PACKAGED, "theorem round_trip", "rustDecode")
    # The workspace has no entry for the crate. Its only user names the directory.
    settings = "changed tools and settings"
    shared[settings] = (((USER, 'path = "../kasumi-frozen-run"', 'path = "../other"'),), *shared[settings][1:])
    makoto_package.self_test(globals(), "frozen block", MUTATIONS, EDITS | shared)


def generate():
    check()
    return model()


def model():
    return """-- Checked against the block code in kasumi-frozen-run, its Makoto package and
-- the calls between them.
import Kasumi.DirectoryPageBytes

namespace Kasumi.FrozenBlock.Source

-- The bytes, numbers and comparisons of the directory page, and what is proved
-- about them there.
export DirectoryPage.Source (Bytes slice number byte half quad order rank peek)
export DirectoryPage (byte_lt slice_length slice_zero slice_succ byte_slice number_half number_quad slice_eq
  mark mark_inj mark_lt rank_eq byte_cons_zero byte_cons_succ slice_append peek_slice)

inductive Error where
  | truncated | limits | past | order | length | second | last
  deriving DecidableEq

/-- Both paths name the same message. The generated one does so by number. -/
def code : Error → Nat
  | .truncated => 1 | .limits => 2 | .past => 3 | .order => 4 | .length => 5
  | .second => 5 | .last => 6

abbrev Read := Except Error

/-! The Rust code. -/

/-- The `n` bytes of `to_le_bytes`. -/
def little : Nat → Nat → Bytes
  | 0, _ => []
  | n + 1, x => UInt8.ofNat x :: little n (x / 256)

/-- `zip`, `take_while` of equal bytes and `count`. -/
def alike : Bytes → Bytes → Nat
  | x :: xs, y :: ys => if x = y then alike xs ys + 1 else 0
  | _, _ => 0

/-- `trailing_zeros` of a number that is not zero. -/
def trailing (x : Nat) : Nat :=
  if h : x = 0 ∨ x % 2 = 1 then 0 else trailing (x / 2) + 1
termination_by x
decreasing_by omega

/-- The loop of `shared_prefix` from word `i`, and the bytes after the words. -/
def words (a b : Bytes) (len i : Nat) : Nat :=
  if h : 8 * i + 8 ≤ len then
    let diff := number (slice a (8 * i) 8) ^^^ number (slice b (8 * i) 8)
    if diff ≠ 0 then i * 8 + trailing diff / 8 else words a b len (i + 1)
  else 8 * i + alike (slice a (8 * i) (len - 8 * i)) (slice b (8 * i) (len - 8 * i))
termination_by len - 8 * i

def sharedPrefix (a b : Bytes) : Nat := words a b (min a.length b.length) 0

/-- The loop of `encode_into` with the bytes encoded so far. -/
def rustEncode (rows previous encoded : Bytes) : Read Bytes :=
  if rows = [] then .ok encoded
  else if _h : rows.length < 6 then .error .truncated
  else
    let key := number (slice rows 0 2)
    let value := number (slice rows 2 4)
    if key > 4096 ∨ value > 33554432 then .error .limits
    else if rows.length < 6 + (key + value) then .error .truncated
    else
      let row := slice rows 6 (key + value)
      let shared := sharedPrefix (row.take key) previous
      rustEncode (rows.drop (6 + (key + value))) (row.take key)
        (encoded ++ (little 2 shared ++ (little 2 (key - shared) ++ (little 4 value ++ row.drop shared))))
termination_by rows.length
decreasing_by simp only [List.length_drop]; omega

/-- The loop of `decode_into` with the rows and offsets so far. The previous key
is `rows[start..stop]`. -/
def rustDecode (first last : Bytes) (raw : Nat) (input rows : Bytes) (offsets : List UInt16)
    (start stop : Nat) : Read (Bytes × List UInt16) :=
  if input = [] then
    if rows.length ≠ raw then .error .length
    else if offsets = [] ∨ slice rows start (stop - start) ≠ last then .error .last
    else .ok (rows, offsets)
  else if _h : input.length < 8 then .error .truncated
  else
    let shared := number (slice input 0 2)
    let suffix := number (slice input 2 2)
    let value := number (slice input 4 4)
    if shared > stop - start ∨ shared + suffix > 4096 ∨ value > 33554432 then .error .limits
    else if input.length < 8 + (suffix + value) then .error .truncated
    else
      let tail := slice input 8 (suffix + value)
      if 6 + (shared + suffix) + value > raw - rows.length then .error .past
      else if ¬(if rows = [] then tail.take suffix = first
          else slice rows (start + shared) (stop - (start + shared)) < tail.take suffix) then
        .error .order
      else
        rustDecode first last raw (input.drop (8 + (suffix + value)))
          (rows ++ (little 2 (shared + suffix) ++ (little 4 value ++ (slice rows start shared ++ tail))))
          (offsets ++ [UInt16.ofNat rows.length]) (rows.length + 6) (rows.length + 6 + (shared + suffix))
termination_by input.length
decreasing_by simp only [List.length_drop]; omega

/-- The loop of `index_plain` on the rows `input` that are left of `bytes`. -/
def rustIndex (bytes first last input : Bytes) (previous : Option Bytes) (offsets : List UInt16) :
    Read (List UInt16) :=
  if input = [] then if previous ≠ some last then .error .last else .ok offsets
  else if _h : input.length < 6 then .error .truncated
  else
    let key := number (slice input 0 2)
    let value := number (slice input 2 4)
    if key > 4096 ∨ value > 33554432 then .error .limits
    else if input.length < 6 + (key + value) then .error .truncated
    else
      let row := slice input 6 (key + value)
      if ¬(previous = none ∧ row.take key = first ∨ ∃ prior ∈ previous, prior < row.take key) then
        .error .order
      else if bytes.length > 32768 ∧ input.drop (6 + (key + value)) ≠ [] then .error .second
      else
        rustIndex bytes first last (input.drop (6 + (key + value))) (some (row.take key))
          (offsets ++ [UInt16.ofNat (bytes.length - input.length)])
termination_by input.length
decreasing_by simp only [List.length_drop]; omega

/-- `Decoded::key` of the row at `pos`. -/
def rustKey (bytes : Bytes) (pos : UInt16) : Bytes :=
  slice bytes (pos.toNat + 6) (number (slice bytes pos.toNat 2))

/-- `key_head`, with `from_be_bytes` as a sum. -/
def keyHead : Bytes → UInt32
  | a :: b :: c :: d :: _ =>
    UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat + 256 * c.toNat + d.toNat)
  | [a, b, c] => UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat + 256 * c.toNat)
  | [a, b] => UInt32.ofNat (16777216 * a.toNat + 65536 * b.toNat)
  | [a] => UInt32.ofNat (16777216 * a.toNat)
  | [] => 0

/-- `build_heads`: the shared bytes and the head of the last key of each
complete group of eight. -/
def rustHeads (bytes : Bytes) (offsets : List UInt16) : Nat × List UInt32 :=
  let shared := alike (rustKey bytes (offsets.getD 0 0)) (rustKey bytes (offsets.getD (offsets.length - 1) 0))
  (shared, (List.range (offsets.length / 8)).map fun group =>
    keyHead ((rustKey bytes (offsets.getD (8 * group + 7) 0)).drop shared))

/-- What the documentation of `partition_point` promises for `n` elements of
which the first ones satisfy the predicate and the others do not. -/
def Partition (before : Nat → Prop) (n k : Nat) : Prop :=
  k ≤ n ∧ (∀ i, i < k → before i) ∧ ∀ i, k ≤ i → i < n → ¬before i

/-- What the documentation of `binary_search_by` promises for the sorted
elements from `low` to `high`, after `ok`. -/
def Search (compare : Nat → Ordering) (low high : Nat) : Option Nat → Prop
  | some i => low ≤ i ∧ i < high ∧ compare i = .eq
  | none => ∀ i, low ≤ i → i < high → compare i ≠ .eq

/-- The search of `Decoded::find`. The result is the offset of a row. -/
def RustFind (bytes : Bytes) (offsets : List UInt16) (heads : List UInt32) (skip : Nat) (key : Bytes)
    (found : Option UInt16) : Prop :=
  ∃ low high index,
    (if heads = [] then low = 0 ∧ high = offsets.length
      else ∃ a b,
        Partition (fun g => heads.getD g 0 < keyHead (key.drop skip)) heads.length a ∧
        (if heads[a]? = some (keyHead (key.drop skip)) then
          ∃ d, Partition (fun g => heads.getD (a + g) 0 = keyHead (key.drop skip)) (heads.length - a) d ∧
            b = a + d
          else b = a) ∧
        low = a * 8 ∧ high = min ((b + 1) * 8) offsets.length) ∧
    Search (fun i => compareOfLessAndEq ((rustKey bytes (offsets.getD i 0)).drop skip) (key.drop skip))
      low high index ∧
    found = index.map fun i => offsets.getD i 0

/-! The specification of the Makoto package. -/

def common (s : Bytes) (a : Nat) (t : Bytes) (b : Nat) : Nat → Nat
  | 0 => 0
  | left + 1 => if byte s a ≠ byte t b then 0 else 1 + common s (a + 1) t (b + 1) left

def rowLen (s : Bytes) (pos : Nat) : Nat := 6 + half s pos + quad s (pos + 2)

def rowStatus (s : Bytes) (pos : Nat) : Nat :=
  if pos + 6 > s.length then 1
  else if half s pos > 4096 ∨ quad s (pos + 2) > 33554432 then 2
  else if pos + rowLen s pos > s.length then 1
  else 0

def rowAt (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => rowAt s j + rowLen s (rowAt s j)

def rowsFrom (s : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0 else 1 + rowsFrom s (pos + rowLen s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def rowCount (s : Bytes) : Nat := rowsFrom s 0 s.length

def encodeStatus (s : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0
  else if rowStatus s pos ≠ 0 then rowStatus s pos
  else encodeStatus s (pos + rowLen s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def kept (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 =>
    common s (rowAt s (j + 1) + 6) s (rowAt s j + 6) (min (half s (rowAt s (j + 1))) (half s (rowAt s j)))

def codeAt (s : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => codeAt s j + 8 + half s (rowAt s j) - kept s j + quad s (rowAt s j + 2)

def codeByte (s : Bytes) (j i : Nat) : Nat :=
  if i = 0 then kept s j % 256
  else if i = 1 then kept s j / 256
  else if i = 2 then (half s (rowAt s j) - kept s j) % 256
  else if i = 3 then (half s (rowAt s j) - kept s j) / 256
  else if i < 8 then byte s (rowAt s j + i - 2)
  else byte s (rowAt s j + kept s j + i - 2)

/-- `code` in the package. -/
def codeOf (s : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, p => if p ≥ codeAt s j then codeByte s j (p - codeAt s j) else codeOf s j p

def item (o : List UInt16) (k : Nat) : Nat := (o.getD k 0).toNat

def encodable (size room : Nat) : Prop := size ≤ 65535 ∧ size + 2 * (size / 6) ≤ room ∧ room ≤ 67108864

def widthAt (c : Bytes) (pos : Nat) : Nat := half c pos + half c (pos + 2)

def codeLen (c : Bytes) (pos : Nat) : Nat := 8 + half c (pos + 2) + quad c (pos + 4)

def start (c : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => start c j + codeLen c (start c j)

def codesFrom (c : Bytes) (pos stop : Nat) : Nat :=
  if pos ≥ stop then 0 else 1 + codesFrom c (pos + codeLen c pos) stop
termination_by stop - pos
decreasing_by simp only [codeLen]; omega

def codeCount (c : Bytes) : Nat := codesFrom c 0 c.length

def plainLen (c : Bytes) (pos : Nat) : Nat := 6 + widthAt c pos + quad c (pos + 4)

def place (c : Bytes) : Nat → Nat
  | 0 => 0
  | j + 1 => place c j + plainLen c (start c j)

/-- `letter` in the package. Row `j` is number `j - 1` there, and row 0 has no
bytes. -/
def letter (c : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, i =>
    if i ≥ half c (start c j) then byte c (start c j + 8 + i - half c (start c j)) else letter c j i

def plainByte (c : Bytes) (j i : Nat) : Nat :=
  if i = 0 then widthAt c (start c j) % 256
  else if i = 1 then widthAt c (start c j) / 256
  else if i < 6 then byte c (start c j + 2 + i)
  else letter c (j + 1) (i - 6)

def plain (c : Bytes) : Nat → Nat → Nat
  | 0, _ => 0
  | j + 1, p => if p ≥ place c j then plainByte c j (p - place c j) else plain c j p

/-- `order_key` in the package, with the row numbers of `letter`. -/
def orderKey (s : Bytes) (a : Nat) (c : Bytes) (j b : Nat) : Nat → Nat → Nat
  | 0, tie => tie
  | left + 1, tie =>
    if byte s a < letter c j b then 0
    else if byte s a > letter c j b then 2
    else orderKey s (a + 1) c j (b + 1) left tie

def rankKey (s : Bytes) (a an : Nat) (c : Bytes) (j b bn : Nat) : Nat :=
  if an < bn then orderKey s a c j b an 0
  else if an = bn then orderKey s a c j b an 1
  else orderKey s a c j b bn 2

def codeStatus (c : Bytes) (pos width : Nat) : Nat :=
  if pos + 8 > c.length then 1
  else if half c pos > width ∨ widthAt c pos > 4096 ∨ quad c (pos + 4) > 33554432 then 2
  else if pos + codeLen c pos > c.length then 1
  else 0

def rises (c first : Bytes) (j pos width : Nat) : Prop :=
  if j = 0 then rank c (pos + 8) (half c (pos + 2)) first 0 first.length = 1
  else rankKey c (pos + 8) (half c (pos + 2)) c j (half c pos) (width - half c pos) = 2

instance (c first : Bytes) (j pos width : Nat) : Decidable (rises c first j pos width) := by
  unfold rises; infer_instance

def decodeStatus (c first last : Bytes) (raw j pos done width stop : Nat) : Nat :=
  if pos ≥ stop then
    if done ≠ raw then 5
    else if j = 0 ∨ rankKey last 0 last.length c j 0 width ≠ 1 then 6
    else 0
  else if codeStatus c pos width ≠ 0 then codeStatus c pos width
  else if done + plainLen c pos > raw then 3
  else if ¬rises c first j pos width then 4
  else decodeStatus c first last raw (j + 1) (pos + codeLen c pos) (done + plainLen c pos) (widthAt c pos) stop
termination_by stop - pos
decreasing_by simp only [codeLen]; omega

def decoded (c first last : Bytes) (raw : Nat) : Nat :=
  decodeStatus c first last raw 0 0 0 0 c.length

def decodable (size first last raw room : Nat) : Prop :=
  size ≤ 67108864 ∧ first ≤ 65535 ∧ last ≤ 65535 ∧ raw ≤ 65535 ∧ raw / 6 ≤ room

def continues (s first : Bytes) (pos prior width : Nat) : Prop :=
  if pos = 0 then rank s (pos + 6) (half s pos) first 0 first.length = 1
  else rank s (pos + 6) (half s pos) s prior width = 2

instance (s first : Bytes) (pos prior width : Nat) : Decidable (continues s first pos prior width) := by
  unfold continues; infer_instance

def indexStatus (s first last : Bytes) (pos prior width stop : Nat) : Nat :=
  if pos ≥ stop then if pos = 0 ∨ rank s prior width last 0 last.length ≠ 1 then 6 else 0
  else if rowStatus s pos ≠ 0 then rowStatus s pos
  else if ¬continues s first pos prior width then 4
  else if s.length > 32768 ∧ pos + rowLen s pos < s.length then 5
  else indexStatus s first last (pos + rowLen s pos) (pos + 6) (half s pos) stop
termination_by stop - pos
decreasing_by simp only [rowLen]; omega

def indexed (s first last : Bytes) : Nat := indexStatus s first last 0 0 0 s.length

def indexable (size first last room : Nat) : Prop :=
  size ≤ 67108864 ∧ first ≤ 65535 ∧ last ≤ 65535 ∧ if size > 32768 then 1 ≤ room else size / 6 ≤ room

def fits (s : Bytes) (pos : Nat) : Prop := pos + 6 ≤ s.length ∧ pos + 6 + half s pos ≤ s.length

instance (s : Bytes) (pos : Nat) : Decidable (fits s pos) := inferInstanceAs (Decidable (_ ∧ _))

def outer (s : Bytes) (o : List UInt16) : Nat :=
  common s (item o 0 + 6) s (item o (o.length - 1) + 6)
    (min (half s (item o 0)) (half s (item o (o.length - 1))))

def headAt (s : Bytes) (pos stop : Nat) : Nat :=
  16777216 * peek s pos stop + 65536 * peek s (pos + 1) stop + 256 * peek s (pos + 2) stop +
    peek s (pos + 3) stop

/-- `key_head` in the package. -/
def headOf (s : Bytes) (pos shared : Nat) : Nat := headAt s (pos + 6 + shared) (pos + 6 + half s pos)

def sampled (s : Bytes) (o : List UInt16) (shared group groups : Nat) : Prop :=
  if group ≥ groups then True
  else if ¬fits s (item o (8 * group + 7)) ∨ half s (item o (8 * group + 7)) < shared then False
  else sampled s o shared (group + 1) groups
termination_by groups - group

def headable (s : Bytes) (o : List UInt16) (groups : Nat) : Prop :=
  s.length ≤ 65535 ∧ 1 ≤ o.length ∧ o.length ≤ 65535 ∧ groups = o.length / 8 ∧ fits s (item o 0) ∧
    fits s (item o (o.length - 1)) ∧ sampled s o (outer s o) 0 groups

def entry (h : List UInt32) (k : Nat) : Nat := (h.getD k 0).toNat

def cut (h : List UInt32) (head a b : Nat) : Nat :=
  if a ≥ b then a
  else if entry h (a + (b - a) / 2) < head then cut h head (a + (b - a) / 2 + 1) b
  else cut h head a (b - (b - a - (b - a) / 2))
termination_by b - a

def run (h : List UInt32) (head a groups : Nat) : Nat :=
  if a ≥ groups ∨ entry h a ≠ head then a
  else if a + 1 ≥ groups ∨ entry h (a + 1) ≠ head then a + 1
  else cut h (head + 1) (a + 2) groups

def sought (s : Bytes) (pos : Nat) (key : Bytes) (skip : Nat) : Nat :=
  rank s (pos + 6 + skip) (half s pos - skip) key skip (key.length - skip)

def probe (s : Bytes) (o : List UInt16) (key : Bytes) (skip low high : Nat) : Nat :=
  if low ≥ high then 65536
  else if ¬fits s (item o (low + (high - low) / 2)) ∨ half s (item o (low + (high - low) / 2)) < skip then 65537
  else if sought s (item o (low + (high - low) / 2)) key skip = 1 then item o (low + (high - low) / 2)
  else if sought s (item o (low + (high - low) / 2)) key skip = 0 then
    probe s o key skip (low + (high - low) / 2 + 1) high
  else probe s o key skip low (high - (high - low - (high - low) / 2))
termination_by high - low

def narrow (s : Bytes) (o : List UInt16) (h : List UInt32) (key : Bytes) (skip head a : Nat) : Nat :=
  if 8 * a > o.length then 65537
  else probe s o key skip (8 * a) (min (8 * (run h head a h.length + 1)) o.length)

def seek (s : Bytes) (o : List UInt16) (h : List UInt32) (key : Bytes) (skip : Nat) : Nat :=
  if h.length = 0 then probe s o key skip 0 o.length
  else narrow s o h key skip (headAt key skip key.length) (cut h (headAt key skip key.length) 0 h.length)

def searchable (size rows groups shared key : Nat) : Prop :=
  size ≤ 65535 ∧ rows ≤ 65535 ∧ groups ≤ 8191 ∧ key ≤ 65535 ∧ shared ≤ key

/-! The contracts. An output stands for its contents after the call. -/

def Index (bytes first last : Bytes) (offsets : List UInt16) (result : Nat) : Prop :=
  (¬indexable bytes.length first.length last.length offsets.length → result = 7) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last ≠ 0 →
    result = indexed bytes first last) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last = 0 →
    result = 8 + rowCount bytes ∧ result ≤ 8 + offsets.length) ∧
  (indexable bytes.length first.length last.length offsets.length ∧ indexed bytes first last = 0 →
    ∀ k, k < rowCount bytes → item offsets k = rowAt bytes k)

def Encode (rows out : Bytes) (result : Nat) : Prop :=
  (¬encodable rows.length out.length → result = 7) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length ≠ 0 →
    result = encodeStatus rows 0 rows.length) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length = 0 →
    result = 8 + codeAt rows (rowCount rows) ∧ result ≤ 8 + out.length) ∧
  (encodable rows.length out.length ∧ encodeStatus rows 0 rows.length = 0 →
    ∀ p, p < codeAt rows (rowCount rows) → byte out p = codeOf rows (rowCount rows) p)

def Decode (input first last rows : Bytes) (offsets : List UInt16) (result : Nat) : Prop :=
  (¬decodable input.length first.length last.length rows.length offsets.length → result = 7) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length ≠ 0 → result = decoded input first last rows.length) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 →
    result = 8 + codeCount input ∧ result ≤ 8 + offsets.length) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 →
    ∀ p, p < rows.length → byte rows p = plain input (codeCount input) p) ∧
  (decodable input.length first.length last.length rows.length offsets.length ∧
    decoded input first last rows.length = 0 → ∀ k, k < codeCount input → item offsets k = place input k)

def Heads (bytes : Bytes) (offsets : List UInt16) (out : List UInt32) (result : Nat) : Prop :=
  (¬headable bytes offsets out.length → result = 65536) ∧
  (headable bytes offsets out.length → result = outer bytes offsets ∧ result ≤ 65535) ∧
  (headable bytes offsets out.length →
    ∀ g, g < out.length → entry out g = headOf bytes (item offsets (8 * g + 7)) (outer bytes offsets))

def Find (bytes : Bytes) (offsets : List UInt16) (heads : List UInt32) (shared : Nat) (key : Bytes)
    (result : Nat) : Prop :=
  (¬searchable bytes.length offsets.length heads.length shared key.length → result = 65537) ∧
  (searchable bytes.length offsets.length heads.length shared key.length →
    result = seek bytes offsets heads key shared)

end Kasumi.FrozenBlock.Source
"""


if __name__ == "__main__":
    write_or_check("FrozenBlockSource", generate())
    check_mutations()
