#!/usr/bin/env python3
"""Check both ordered page decoders, the calls between the store and Makoto, and
the contracts, generated code, features and tests that they rely on."""

import re

import makoto_package
from makoto_package import Package, common_edits, declarations, edited, fence
from mutation import Fragment, exactly
from publication import at
from rust_source import body, tokens, write_or_check

STORE = "crates/kasumi-store/"
PAGES = STORE + "src/ordered_pages.rs"
BINDING = STORE + "src/ordered_pages/makoto.rs"
TESTS = STORE + "src/ordered_pages/makoto_tests.rs"
CRATE = STORE + "src/lib.rs"
SELECTOR = STORE + "src/paired_bench.rs"
BUILD = STORE + "build.rs"
PACKAGE = STORE + "makoto/pages/"
MAKOTO = PACKAGE + "src/page.mkt"
SPEC = PACKAGE + "src/page.spec.mkt"
PROOF = PACKAGE + "src/page.proof.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "page.c"
REGENERATE = STORE + "makoto/regenerate.py"
CARGO = STORE + "Cargo.toml"
BENCH = STORE + "src/ordered_pages/tests/makoto_bench.rs"
CURSOR = STORE + "src/ordered_pages/cursor.rs"
EDITOR = STORE + "src/ordered_pages/editor.rs"
LEAN = "verification/lean/Kasumi/PageDecode.lean"
AUDIT = "verification/lean/Audit.lean"
LIBRARY = "verification/lean/Kasumi.lean"


def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    return makoto_package.files()


def executable(items):
    """Drop loop contracts and proof blocks, which have no effect at run time."""
    result = []
    i = 0
    while i < len(items):
        if items[i] in ("invariant", "decreases"):
            i = items.index("{", i)
        elif items[i:i + 2] == ["proof", "{"]:
            depth = 1
            i += 2
            while depth:
                depth += (items[i] == "{") - (items[i] == "}")
                i += 1
        else:
            result.append(items[i])
            i += 1
    return result


def check_rust():
    src = read(PAGES)
    for constant in (
        "const MAX_PAGE_BYTES: usize = 32 << 10;",
        "const MAX_PAGE_ENTRIES: usize = 128;",
        "const MAX_KEY_BYTES: usize = 1024;",
        "const MAX_INLINE_VALUE: usize = 2048;",
        "const MAX_VALUE_BYTES: usize = MAX_RECORD;",
        "const MAX_HEIGHT: usize = 16;",
        "const HEADER_BYTES: usize = 4 + 16 + 1 + 2;",
        'const MAGIC: &[u8; 4] = b"KOP1";',
    ):
        at(src, constant)
    at(read(STORE + "src/lib.rs"), "const MAX_RECORD: usize = 32 * 1024 * 1024;")
    exactly(body(src, "impl<'a> Reader<'a>"), """
        fn take(&mut self, len: usize) -> Result<&'a [u8]> {
            let end = self.offset.checked_add(len)
                .filter(|end| *end <= self.bytes.len()).context("truncated ordered page")?;
            let slice = &self.bytes[self.offset..end];
            self.offset = end;
            Ok(slice)
        }
        #[cfg(any(test, not(feature = "makoto-pages")))]
        fn u8(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }
        fn u16(&mut self) -> Result<u16> { Ok(u16::from_be_bytes(self.take(2)?.try_into()?)) }
        #[cfg(any(test, not(feature = "makoto-pages")))]
        fn u32(&mut self) -> Result<u32> { Ok(u32::from_be_bytes(self.take(4)?.try_into()?)) }
        #[cfg(any(test, not(feature = "makoto-pages")))]
        fn u64(&mut self) -> Result<u64> { Ok(u64::from_be_bytes(self.take(8)?.try_into()?)) }
        fn array<const N: usize>(&mut self) -> Result<[u8; N]> { Ok(self.take(N)?.try_into()?) }
    """)
    exactly(body(src, "fn decode(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Self>"), """
        ensure!(bytes.len() <= MAX_PAGE_BYTES, "ordered page exceeds its bound");
        ensure!(<[u8; 32]>::from(Sha256::digest(bytes)) == expected.sha256,
            "ordered page hash differs from its reference");
        #[cfg(not(feature = "makoto-pages"))]
        let offsets = Self::offsets(bytes, tree, expected)?;
        #[cfg(feature = "makoto-pages")]
        let offsets = makoto::offsets(bytes, tree, expected)?;
        let mut owned = Vec::new();
        owned.try_reserve_exact(bytes.len())?;
        owned.extend_from_slice(bytes);
        Ok(Self {
            bytes: owned.into_boxed_slice(), offsets: offsets.into_boxed_slice(),
            level: expected.level, count: expected.count, logical: expected.bytes,
        })
    """)
    exactly(body(src, "fn offsets(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>>"), """
        let mut reader = Reader { bytes, offset: 0 };
        ensure!(reader.take(4)? == MAGIC, "unsupported ordered page format");
        ensure!(&reader.array::<16>()? == tree, "ordered page tree differs");
        let level = reader.u8()?;
        ensure!(level == expected.level && usize::from(level) < MAX_HEIGHT,
            "ordered page level differs");
        let count = usize::from(reader.u16()?);
        ensure!((1..=MAX_PAGE_ENTRIES).contains(&count), "ordered page entry count is out of bounds");
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(count)?;
        let mut entries = 0u64;
        let mut logical = 0u64;
        let mut previous: Option<&[u8]> = None;
        for _ in 0..count {
            offsets.push(u32::try_from(reader.offset)?);
            let key_len = usize::from(reader.u16()?);
            ensure!(key_len <= MAX_KEY_BYTES, "ordered page key exceeds bound");
            let key = reader.take(key_len)?;
            ensure!(previous.is_none_or(|previous| previous < key),
                "ordered page keys are not strictly increasing");
            previous = Some(key);
            if level == 0 {
                let value_len = match reader.u8()? {
                    0 => {
                        let len = reader.u32()? as usize;
                        ensure!(len <= MAX_INLINE_VALUE, "inline value exceeds bound");
                        reader.take(len)?;
                        len as u64
                    }
                    1 => {
                        let _id = reader.array::<16>()?;
                        let len = reader.u64()?;
                        let _sha256 = reader.array::<32>()?;
                        ensure!(len > MAX_INLINE_VALUE as u64 && len <= MAX_VALUE_BYTES as u64,
                            "overflow value length is out of bounds");
                        len
                    }
                    _ => anyhow::bail!("invalid ordered value tag"),
                };
                entries = entries.checked_add(1).context("page count overflow")?;
                logical = logical.checked_add(key_len as u64 + value_len).context("page bytes overflow")?;
            } else {
                let _id = reader.array::<16>()?;
                let _sha256 = reader.array::<32>()?;
                let child_count = reader.u64()?;
                let child_bytes = reader.u64()?;
                ensure!(child_count > 0, "ordered child subtree is empty");
                entries = entries.checked_add(child_count).context("page count overflow")?;
                logical = logical.checked_add(child_bytes).context("page bytes overflow")?;
            }
        }
        ensure!(reader.offset == bytes.len(), "ordered page has trailing bytes");
        ensure!(entries == expected.count && logical == expected.bytes,
            "ordered page aggregates differ from its reference");
        Ok(offsets)
    """)


def check_binding():
    # The whole file, so that no attribute or item escapes the comparison.
    exactly(read(BINDING), """
        use super::*;

        #[repr(C)]
        struct Bytes { data: *mut u8, len: u64, }

        #[repr(C)]
        struct Offsets { data: *mut u32, len: u64, }

        unsafe extern "C" {
            fn makoto_6kasumi_4page_header(page: *const Bytes, tree: *const [u8; 16], level: u8) -> u32;
            fn makoto_6kasumi_4page_entries(
                page: *const Bytes, level: u8, count: u64, bytes: u64, offsets: *mut Offsets,
            ) -> u32;
        }

        #[cold]
        fn reject(status: u32) -> anyhow::Error {
            anyhow::Error::msg(match status {
                200 => "ordered page exceeds its bound",
                201 => "truncated ordered page",
                202 => "unsupported ordered page format",
                203 => "ordered page tree differs",
                204 => "ordered page level differs",
                205 => "ordered page entry count is out of bounds",
                206 => "ordered page key exceeds bound",
                207 => "ordered page keys are not strictly increasing",
                208 => "inline value exceeds bound",
                209 => "overflow value length is out of bounds",
                210 => "invalid ordered value tag",
                211 => "ordered child subtree is empty",
                212 => "page count overflow",
                213 => "page bytes overflow",
                214 => "ordered page has trailing bytes",
                215 => "ordered page aggregates differ from its reference",
                _ => "ordered page has an unknown status",
            })
        }

        pub(super) fn offsets(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>> {
            #[cfg(test)]
            if crate::paired_bench::rust() { return Page::offsets(bytes, tree, expected); }
            parse(bytes, tree, expected)
        }

        pub(super) fn parse(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>> {
            let page = Bytes { data: bytes.as_ptr().cast_mut(), len: bytes.len() as u64, };
            let count = unsafe { makoto_6kasumi_4page_header(&page, tree, expected.level) };
            let len = count as usize;
            if !(1..=MAX_PAGE_ENTRIES).contains(&len) { return Err(reject(count)); }
            let mut offsets = Vec::new();
            offsets.try_reserve_exact(len)?;
            let mut out = Offsets { data: offsets.as_mut_ptr(), len: len as u64, };
            let status = unsafe {
                makoto_6kasumi_4page_entries(
                    &page, expected.level, expected.count, expected.bytes, &mut out,
                )
            };
            if status != 0 { return Err(reject(status)); }
            unsafe { offsets.set_len(len) };
            Ok(offsets)
        }
    """)
    exactly(read(BUILD), """
        fn main() {
            println!("cargo:rerun-if-changed=build.rs");
            #[cfg(feature = "makoto-pages")]
            {
                let path = "makoto/pages/page.c";
                println!("cargo:rerun-if-changed={path}");
                cc::Build::new().file(path).std("c11").compile("kasumi_page");
            }
        }
    """)


def check_makoto():
    src = read(MAKOTO)

    def code(declaration, expected):
        exactly(executable(body(src, declaration)), expected)

    code("fn half(page: &[u8], at: usize) -> u64",
         "((page[at] as u64) << 8) | (page[at + 1] as u64)")
    code("fn four(page: &[u8], at: usize) -> u64", """
        ((page[at] as u64) << 24) | (((page[at + 1] as u64) << 16)
            | (((page[at + 2] as u64) << 8) | (page[at + 3] as u64)))
    """)
    code("fn word(page: &[u8], at: usize) -> u64", "(four(&page, at) << 32) | four(&page, at + 4)")
    code("fn order(page: &[u8], a: u32, an: u32, b: u32, bn: u32) -> bool", """
        let size = page.len();
        let tie: bool = an < bn;
        let n: u32 = if an < bn { an } else { bn };
        let p = a as usize;
        let q = b as usize;
        let m = n as usize;
        if p + m > size || q + m > size { return false; }
        let mut i: usize = 0;
        while i < m {
            let x = page[p + i];
            let y = page[q + i];
            if x != y { return x < y; }
            i += 1;
        }
        tie
    """)
    code("fn key(page: &[u8], pos: u32, prior: u32, width: u32) -> u32", """
        let size = page.len();
        let at = pos as usize;
        if at + 2 > size { return 201; }
        let n = half(&page, at);
        if n > 1024 { return 206; }
        if at + 2 + (n as usize) > size { return 201; }
        if prior != 0 && !order(&page, prior, width, pos + 2, n as u32) { return 207; }
        0
    """)
    code("fn mark(", "offsets[index] = pos;")
    keep = """
        mark(&page, true, &mut offsets, index, pos, next, prior, width);
        prior = pos + 2;
        width = n as u32;
        logical = logical + n + length;
        pos = next;
        index += 1;
    """
    code("fn leaf(page: &[u8], count: u64, bytes: u64, offsets: &mut [u32]) -> u32", f"""
        let size = page.len();
        let entries = offsets.len();
        let mut pos: u32 = 23;
        let mut index: usize = 0;
        let mut logical: u64 = 0;
        let mut prior: u32 = 0;
        let mut width: u32 = 0;
        while index < entries {{
            let named = key(&page, pos, prior, width);
            if named != 0 {{ return named; }}
            let at = pos as usize;
            let n = half(&page, at);
            let rest = at + 2 + (n as usize);
            if rest + 1 > size {{ return 201; }}
            let tag = page[rest];
            if tag == 0 {{
                if rest + 5 > size {{ return 201; }}
                let length = four(&page, rest + 1);
                if length > 2048 {{ return 208; }}
                if rest + 5 + (length as usize) > size {{ return 201; }}
                let next = (rest + 5 + (length as usize)) as u32;
                {keep}
            }} else {{
                if tag != 1 {{ return 210; }}
                if rest + 57 > size {{ return 201; }}
                let length = word(&page, rest + 17);
                if length <= 2048 || length > 33554432 {{ return 209; }}
                let next = (rest + 57) as u32;
                {keep}
            }}
        }}
        if pos as usize != size {{ return 214; }}
        if entries as u64 != count || logical != bytes {{ return 215; }}
        0
    """)
    code("fn branch(page: &[u8], count: u64, bytes: u64, offsets: &mut [u32]) -> u32", """
        let size = page.len();
        let entries = offsets.len();
        let mut pos: u32 = 23;
        let mut index: usize = 0;
        let mut below: u64 = 0;
        let mut logical: u64 = 0;
        let mut prior: u32 = 0;
        let mut width: u32 = 0;
        while index < entries {
            let named = key(&page, pos, prior, width);
            if named != 0 { return named; }
            let at = pos as usize;
            let n = half(&page, at);
            let rest = at + 2 + (n as usize);
            let held = child(&page, rest, below, logical);
            if held != 0 { return held; }
            let next = (rest + 64) as u32;
            mark(&page, false, &mut offsets, index, pos, next, prior, width);
            prior = pos + 2;
            width = n as u32;
            below += word(&page, rest + 48);
            logical += word(&page, rest + 56);
            pos = next;
            index += 1;
        }
        if pos as usize != size { return 214; }
        if below != count || logical != bytes { return 215; }
        0
    """)
    code("fn child(page: &[u8], rest: usize, below: u64, logical: u64) -> u32", """
        if rest + 64 > page.len() { return 201; }
        let held = word(&page, rest + 48);
        if held == 0 { return 211; }
        if held > u64::MAX - below { return 212; }
        if word(&page, rest + 56) > u64::MAX - logical { return 213; }
        0
    """)
    code("fn named(page: &[u8], tree: &[u8; 16]) -> bool", """
        let mut i: usize = 0;
        while i < 16 {
            if page[4 + i] != tree[i] { return false; }
            i += 1;
        }
        true
    """)
    code("pub fn header(page: &[u8], tree: &[u8; 16], level: u8) -> u32", """
        let size = page.len();
        if size > 32768 { return 200; }
        if size < 4 { return 201; }
        if page[0] != 75 || page[1] != 79 || page[2] != 80 || page[3] != 49 { return 202; }
        if size < 20 { return 201; }
        if !named(&page, &tree) { return 203; }
        if size < 21 { return 201; }
        if page[20] != level || level >= 16 { return 204; }
        if size < 23 { return 201; }
        let count = half(&page, 21);
        if count == 0 || count > 128 { return 205; }
        count as u32
    """)
    code("pub fn entries(page: &[u8], level: u8, count: u64, bytes: u64, offsets: &mut [u32]) -> u32", """
        if level == 0 { leaf(&page, count, bytes, &mut offsets) }
        else { branch(&page, count, bytes, &mut offsets) }
    """)


# The specification in order. Each definition and contract names the Lean
# declaration that models it. Only a review establishes that they agree.
CONTRACT = (
    ("Source.half", """
        pub spec fn half_at(s: Seq<u8>, i: int) -> int
            requires 0 <= i && i + 2 <= s.len()
        {
            256 * s[i] + s[i + 1]
        }
    """),
    ("Source.four", """
        pub spec fn quad(p: u8, q: u8, r: u8, t: u8) -> int {
            16777216 * p + 65536 * q + 256 * r + t
        }
    """),
    ("Source.four", """
        pub spec fn quad_at(s: Seq<u8>, i: int) -> int
            requires 0 <= i && i + 4 <= s.len()
        {
            quad(s[i], s[i + 1], s[i + 2], s[i + 3])
        }
    """),
    ("Source.word", """
        pub spec fn word_at(s: Seq<u8>, i: int) -> int
            requires 0 <= i && i + 8 <= s.len()
        {
            4294967296 * quad_at(s, i) + quad_at(s, i + 4)
        }
    """),
    ("Source.orderFrom", """
        pub spec fn less(s: Seq<u8>, a: int, b: int, left: int, tie: bool) -> bool
            requires 0 <= a && 0 <= b && a + left <= s.len() && b + left <= s.len()
            decreases left
        {
            if left <= 0 {
                tie
            } else if s[a] != s[b] {
                s[a] < s[b]
            } else {
                less(s, a + 1, b + 1, left - 1, tie)
            }
        }
    """),
    ("Source.order", """
        pub spec fn before(s: Seq<u8>, a: int, an: int, b: int, bn: int) -> bool
            requires 0 <= a && 0 <= b && 0 <= an && 0 <= bn && a + an <= s.len() && b + bn <= s.len()
        {
            if an < bn { less(s, a, b, an, true) } else { less(s, a, b, bn, false) }
        }
    """),
    ("Source.key", """
        pub spec fn key_status(s: Seq<u8>, at: int, prior: int, width: int) -> int
            requires 0 <= at && 0 <= prior && 0 <= width && prior + width <= s.len()
        {
            if at + 2 > s.len() {
                201
            } else if half_at(s, at) > 1024 {
                206
            } else if at + 2 + half_at(s, at) > s.len() {
                201
            } else if prior == 0 || before(s, prior, width, at + 2, half_at(s, at)) {
                0
            } else {
                207
            }
        }
    """),
    ("Source.leaf", """
        pub spec fn value_status(s: Seq<u8>, r: int) -> int
            requires 0 <= r
        {
            if r + 1 > s.len() {
                201
            } else if s[r] == 0 {
                if r + 5 > s.len() {
                    201
                } else if quad_at(s, r + 1) > 2048 {
                    208
                } else if r + 5 + quad_at(s, r + 1) > s.len() {
                    201
                } else {
                    0
                }
            } else if s[r] == 1 {
                if r + 57 > s.len() {
                    201
                } else if word_at(s, r + 17) <= 2048 || word_at(s, r + 17) > 33554432 {
                    209
                } else {
                    0
                }
            } else {
                210
            }
        }
    """),
    ("valueLen", """
        pub spec fn value_len(s: Seq<u8>, r: int) -> int
            requires 0 <= r && value_status(s, r) == 0
        {
            if s[r] == 0 { quad_at(s, r + 1) } else { word_at(s, r + 17) }
        }
    """),
    ("Entry", """
        pub spec fn value_end(s: Seq<u8>, r: int) -> int
            requires 0 <= r && value_status(s, r) == 0
        {
            if s[r] == 0 { r + 5 + quad_at(s, r + 1) } else { r + 57 }
        }
    """),
    ("Source.leaf", """
        pub spec fn leaf_walk(
            s: Seq<u8>,
            at: int,
            left: int,
            prior: int,
            width: int,
            total: int,
            bytes: int,
        ) -> int
            requires 0 <= at && 0 <= prior && 0 <= width && prior + width <= s.len()
            decreases left
        {
            if left <= 0 {
                if at != s.len() { 214 } else if total != bytes { 215 } else { 0 }
            } else if key_status(s, at, prior, width) != 0 {
                key_status(s, at, prior, width)
            } else if value_status(s, at + 2 + half_at(s, at)) != 0 {
                value_status(s, at + 2 + half_at(s, at))
            } else {
                leaf_walk(
                    s,
                    value_end(s, at + 2 + half_at(s, at)),
                    left - 1,
                    at + 2,
                    half_at(s, at),
                    total + half_at(s, at) + value_len(s, at + 2 + half_at(s, at)),
                    bytes,
                )
            }
        }
    """),
    ("Source.leaf", """
        pub spec fn leaf_status(s: Seq<u8>, entries: int, count: int, bytes: int) -> int
            requires s.len() >= 23
        {
            if leaf_walk(s, 23, entries, 0, 0, 0, bytes) == 0 && entries != count {
                215
            } else {
                leaf_walk(s, 23, entries, 0, 0, 0, bytes)
            }
        }
    """),
    ("Source.child", """
        pub spec fn child_status(s: Seq<u8>, r: int, entries: int, total: int) -> int
            requires 0 <= r
        {
            if r + 64 > s.len() {
                201
            } else if word_at(s, r + 48) == 0 {
                211
            } else if entries + word_at(s, r + 48) > 18446744073709551615 {
                212
            } else if total + word_at(s, r + 56) > 18446744073709551615 {
                213
            } else {
                0
            }
        }
    """),
    ("Source.branch", """
        pub spec fn branch_walk(
            s: Seq<u8>,
            at: int,
            left: int,
            prior: int,
            width: int,
            entries: int,
            total: int,
            count: int,
            bytes: int,
        ) -> int
            requires 0 <= at && 0 <= prior && 0 <= width && prior + width <= s.len()
            decreases left
        {
            if left <= 0 {
                if at != s.len() { 214 } else if entries != count || total != bytes { 215 } else { 0 }
            } else if key_status(s, at, prior, width) != 0 {
                key_status(s, at, prior, width)
            } else if child_status(s, at + 2 + half_at(s, at), entries, total) != 0 {
                child_status(s, at + 2 + half_at(s, at), entries, total)
            } else {
                branch_walk(
                    s,
                    at + 66 + half_at(s, at),
                    left - 1,
                    at + 2,
                    half_at(s, at),
                    entries + word_at(s, at + 50 + half_at(s, at)),
                    total + word_at(s, at + 58 + half_at(s, at)),
                    count,
                    bytes,
                )
            }
        }
    """),
    ("Entry", """
        pub spec fn leaf_end(s: Seq<u8>, at: int) -> int {
            if at < 0 || at + 2 > s.len() {
                at
            } else if half_at(s, at) > 1024 || value_status(s, at + 2 + half_at(s, at)) != 0 {
                at
            } else {
                value_end(s, at + 2 + half_at(s, at))
            }
        }
    """),
    ("Entry", """
        pub spec fn branch_end(s: Seq<u8>, at: int) -> int {
            if at < 0 || at + 2 > s.len() {
                at
            } else if half_at(s, at) > 1024 || child_status(s, at + 2 + half_at(s, at), 0, 0) != 0 {
                at
            } else {
                at + 66 + half_at(s, at)
            }
        }
    """),
    ("Entry", """
        pub spec fn entry_end(s: Seq<u8>, leaf: bool, at: int) -> int {
            if leaf { leaf_end(s, at) } else { branch_end(s, at) }
        }
    """),
    ("Chain", """
        pub spec fn rises(s: Seq<u8>, x: int, y: int) -> bool {
            if x < 0 || y < 0 || x + 2 > s.len() || y + 2 > s.len() {
                false
            } else if x + 2 + half_at(s, x) > s.len() || y + 2 + half_at(s, y) > s.len() {
                false
            } else {
                before(s, x + 2, half_at(s, x), y + 2, half_at(s, y))
            }
        }
    """),
    ("Chain", """
        pub spec fn key_after(s: Seq<u8>, x: int, width: int) -> bool {
            if x < 0 || x + 2 > s.len() {
                false
            } else {
                half_at(s, x) == width && x + 2 + width <= s.len()
            }
        }
    """),
    ("Chain", """
        pub spec fn link(s: Seq<u8>, leaf: bool, x: int, y: int) -> bool {
            x < y && y == entry_end(s, leaf, x) && rises(s, x, y)
        }
    """),
    ("adds", """
        pub spec fn leaf_bytes(s: Seq<u8>, at: int) -> int {
            if at < 0 || at + 2 > s.len() {
                0
            } else if value_status(s, at + 2 + half_at(s, at)) != 0 {
                0
            } else {
                half_at(s, at) + value_len(s, at + 2 + half_at(s, at))
            }
        }
    """),
    ("accepted", """
        pub spec fn leaf_total(s: Seq<u8>, at: int, left: int) -> int
            decreases left
        {
            if left <= 0 { 0 } else { leaf_bytes(s, at) + leaf_total(s, leaf_end(s, at), left - 1) }
        }
    """),
    ("fields", """
        pub spec fn field(s: Seq<u8>, at: int, skip: int) -> int {
            if at < 0 || at + 2 > s.len() || skip < 0 {
                0
            } else if at + 10 + skip + half_at(s, at) > s.len() {
                0
            } else {
                word_at(s, at + 2 + skip + half_at(s, at))
            }
        }
    """),
    ("accepted", """
        pub spec fn branch_total(s: Seq<u8>, at: int, left: int, skip: int) -> int
            decreases left
        {
            if left <= 0 {
                0
            } else {
                field(s, at, skip) + branch_total(s, branch_end(s, at), left - 1, skip)
            }
        }
    """),
    ("Source.named", """
        pub spec fn names(s: Seq<u8>, tree: Seq<u8>) -> bool
            requires 20 <= s.len() && tree.len() == 16
        {
            forall |j in 0..16| s[4 + j] == tree[j]
        }
    """),
    ("Source.header", """
        pub spec fn header_status(s: Seq<u8>, tree: Seq<u8>, level: int) -> int
            requires tree.len() == 16
        {
            if s.len() > 32768 {
                200
            } else if s.len() < 4 {
                201
            } else if s[0] != 75 || s[1] != 79 || s[2] != 80 || s[3] != 49 {
                202
            } else if s.len() < 20 {
                201
            } else if !names(s, tree) {
                203
            } else if s.len() < 21 {
                201
            } else if s[20] != level || level >= 16 {
                204
            } else if s.len() < 23 {
                201
            } else if half_at(s, 21) == 0 || half_at(s, 21) > 128 {
                205
            } else {
                half_at(s, 21)
            }
        }
    """),
    ("Source.header", """
        pub fn header(page: &[u8], tree: &[u8; 16], level: u8) -> u32
            ensures result == header_status(page@, tree@, level as int);
    """),
    (None, """
        example header(
            [75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 0, 0, 128],
            [7; 16],
            0,
        ) == 128;
        example header([75, 79, 80], [7; 16], 0) == 201;
        example header([75, 79, 80, 50], [7; 16], 0) == 202;
        example header([75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7], [8; 16], 0) == 203;
        example header(
            [75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 16],
            [7; 16],
            16,
        ) == 204;
        example header(
            [75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 1, 0],
            [7; 16],
            1,
        ) == 201;
        example header(
            [75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 1, 0, 129],
            [7; 16],
            1,
        ) == 205;
        example header(
            [75, 79, 80, 49, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 0, 0, 128],
            [7; 16],
            0,
        ) != 0;
    """),
    ("Source.entries", """
        pub fn entries(page: &[u8], level: u8, count: u64, bytes: u64, offsets: &mut [u32]) -> u32
            requires 23 <= page.len() && page.len() <= 32768 && 1 <= offsets.len() && offsets.len() <= 128
            ensures level == 0
                ==> result == leaf_status(page@, offsets.len() as int, count as int, bytes as int)
            ensures level != 0
                ==> result
                    == branch_walk(page@, 23, offsets.len() as int, 0, 0, 0, 0, count as int, bytes as int)
            ensures result == 0 ==> offsets[0] == 23
            ensures result == 0
                ==> forall |k in 1..offsets.len()|
                    link(page@, level == 0, offsets[k - 1] as int, offsets[k] as int)
            ensures result == 0 ==> offsets[offsets.len() - 1] as int < page.len()
            ensures result == 0
                ==> entry_end(page@, level == 0, offsets[offsets.len() - 1] as int) == page.len()
            ensures result == 0 && level == 0
                ==> offsets.len() == count && leaf_total(page@, 23, offsets.len() as int) == bytes
            ensures result == 0 && level != 0 ==> branch_total(page@, 23, offsets.len() as int, 48) == count
            ensures result == 0 && level != 0
                ==> branch_total(page@, 23, offsets.len() as int, 56) == bytes;
    """),
    (None, """
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            1,
            0,
            [0] => [23],
        ) == 0;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            1,
            0,
            [0] => [23],
        ) != 215;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            1,
            1,
            [0] => [23],
        ) == 215;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            2,
            0,
            [0] => [23],
        ) == 215;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            1,
            0,
            [0] => [23],
        ) == 214;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            0,
            1,
            0,
            [0] => [0],
        ) == 201;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 1],
            0,
            1,
            0,
            [0] => [0],
        ) == 206;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 1],
            0,
            1,
            0,
            [0] => [0],
        ) == 208;
        example entries(
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2],
            0,
            1,
            0,
            [0] => [0],
        ) == 210;
        example entries(
            [
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            0,
            2,
            0,
            [0, 0] => [23, 0],
        ) == 207;
        example entries(
            [
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                1,
                97,
                0,
                0,
                0,
                0,
                0,
            ],
            0,
            2,
            1,
            [0, 0] => [23, 30],
        ) == 0;
        example entries(
            [
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                1,
                0,
                0,
                0,
                0,
                0,
                0,
                8,
                1,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
                2,
            ],
            0,
            1,
            2049,
            [0] => [23],
        ) == 0;
        example entries(
            [
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                3,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                5,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                7,
            ],
            1,
            5,
            7,
            [0] => [23],
        ) == 0;
    """),
)

# The declarations of the private functions with their contracts, by digest.
HELPERS = {
    "half": "6275b0db6ba21f06",
    "four": "cf46245d5466acf6",
    "word": "543c30f630df4513",
    "order": "2b0cad7322f1c25d",
    "key": "03f1f9e695dbf0a6",
    "mark": "256677ea08e1f91b",
    "leaf": "843dcfbb82fe407d",
    "branch": "1b993c19af7ab226",
    "child": "3ea3a0de5a4eb37b",
    "named": "7b0ed7e08358736d",
    "header": "17a9b5b653ebfb02",
    "entries": "c15c41f2ef0b2eac",
}

# Statements of the proof, without their proofs. The axiom audit requires the
# theorems by name only.
STATEMENTS = {
    "less": "ea289f021f65996d",
    "order_eq": "6cd2174869e89023",
    "finish": "d58cf1e4dc54e2bc",
    "prev": "39692cd723dc9fda",
    "status": "86e393c472b4d269",
    "decoders_agree": "fbf0daa2a76a00bd",
    "keyAt": "bfa638cde6499cd2",
    "fields": "8cb5bbfabaa13f26",
    "valueLen": "f58d4335c4a3cd87",
    "adds": "9dfdb4cef7b0423c",
    "Entry": "3c320babf12d003f",
    "Chain": "1020f608f8f868eb",
    "accepted": "9b3fc0ccea4d09ad",
    "accepted_offsets": "0075a0bab9242896",
}

# One regeneration run proved these sources and emitted this file. After an
# intended change run crates/kasumi-store/makoto/regenerate.py, then review and
# pin again. Sources are digested as tokens, so their comments may change.
SOURCES = {
    MANIFEST: "06fc7cd17ba623e6",
    MAKOTO: "d38dd39183accfc5",
    SPEC: "50f6c737afa06eca",
    PROOF: "05ae7ce7309cff15",
}
GENERATED = "954d0b35dc6b5cd2de9041b43f39c8ba3ee72b4a6170c6c8aab9ce5a7a2bbf43"

# The controls, interface and comparison of regenerate.py.
REGENERATION = {
    "imports": "74b85d7e67b7de37",
    "HERE": "e75c3ffd7dc77159",
    "QUERY": "77ce91704a8d0368",
    "OUTPUT": "62ff234b2ce2a978",
    "BYTES": "5ef69d4a778fa657",
    "TREE": "a1b2f2c17450fb68",
    "OFFSETS": "8572cd94dfcc6a02",
    "LAYOUTS": "a0bd56d77e0a6d4e",
    "EXPORTS": "aaf44fbe6182e68f",
    "MUTATIONS": "a105d106c73b9d66",
    "query_script": "dd2760e98a2ad2eb",
    "reject_example": "3921537a598bdcba",
    "regenerate": "be6626d353d392d2",
    "main": "00c2166a146f8128",
    "main guard": "de9dfcd24a21366f",
}
# The comparisons of both decoders. An empty name stands for everything before
# the first item.
COMPARISONS = {
    "": "0ed1eb1661dfa529",
    "fn reference(": "8e748a21ae07d6ef",
    "fn page(": "f6c5600c239ca9ef",
    "fn inline(": "edbc33cdbfe320e9",
    "fn overflow(": "60ee78a98a08e4eb",
    "fn child(": "0643cbeb52bc212e",
    "fn text<T>(": "c5df3d3d37390fc2",
    "fn offsets(": "6ffd30275f742864",
    "fn decode(": "8e0ccaa4c83f8e8f",
    "fn error(": "7c269cc1dab58072",
    "fn valid_pages()": "a1f6e9cd4a09d014",
    "fn valid_pages_decode_to_the_same_offsets()": "77bfcd02355906a4",
    "fn wrong_references_and_headers_are_refused_alike()": "2c2a5ab7686a6cc2",
    "fn every_truncation_is_refused_alike()": "c7a6ab187eb33d96",
    "fn single_byte_changes_are_judged_alike()": "53df3b3ca735e29a",
    "fn random_damage_is_judged_alike()": "823e0aca89672698",
    "fn lengths_and_tags_are_bounded_alike()": "254bd39431aa95f8",
    "fn branch_totals_are_bounded_alike()": "6ae2b427fb8b4bfe",
    "fn keys_are_ordered_as_byte_strings()": "d2a6ed8f67dbcd37",
}
TEST_FUNCTIONS = 18


# The callers of the binding by the rule in verification/lean/README.md. The
# feature selects `Page::offsets` or the binding in `Page::decode` only. Each
# read of a page goes through a `load` or `preload`, and the accessors below are
# the only code that reads the offsets that a decoder returned.
RECEIVERS = {
    (PAGES, "Page::decode"): "6122288c4e967ae1",
    (PAGES, "Page::offsets"): "3aa5bc8def5a34cf",
    (PAGES, "Reader::take"): "d198241d1e68e2a7",
    (PAGES, "Reader::u8"): "b994dd1bed22670a",
    (PAGES, "Reader::u16"): "2044afbc11c9dc3f",
    (PAGES, "Reader::u32"): "627fae210d6b1e49",
    (PAGES, "Reader::u64"): "5b7666fa2b469fee",
    (PAGES, "Reader::array"): "8cd02faf406cca29",
    (PAGES, "Page::check_reference"): "bf6b0ecbb356d26e",
    (PAGES, "Page::len"): "983bed222aad0775",
    (PAGES, "Page::entry_range"): "bd1e30604dafd181",
    (PAGES, "Page::entry_bytes"): "5c930e685b3e3f08",
    (PAGES, "TreeRoot::decode"): "0c6b1a62c0af6730",
    (PAGES, "Page::key"): "8e1662c24ac610f1",
    (PAGES, "Page::payload"): "fd6ba93dabbc60b3",
    (PAGES, "Page::value"): "1ef70a18cfa8edf5",
    (PAGES, "Page::child"): "d6cc38d97aa74b0c",
    (PAGES, "Page::check_bounds"): "234b5a5e728cb3c3",
    (CURSOR, "TreeReader::load"): "a4949b831baaead0",
    (EDITOR, "Editor::load"): "ef2bb68cb9bb9e6f",
}
STATEMENTS_OF_CALLERS = {
    (PAGES, ""): "3e13fdd27f3131ca",
    (CURSOR, "TreeReader::preload"): "83a70b5822b0c5fb",
}
# The names that this code finds in the module and, through its glob import, in
# the root of the crate.
SCOPES = {
    PAGES: "b41af31649ed47ed",
    CRATE: "12b04fe22e7a08ca",
}
FILES = {
    TESTS: "8c460ca897a8d517",
    BENCH: "2918afe41492f0e2",
    SELECTOR: "df3fc42cb1ab8678",
}

PACKAGED = Package(
    name="page_decode", crate=STORE, feature="makoto-pages", symbols="makoto_6kasumi_4page",
    binding=BINDING, sources=SOURCES, generated={C: GENERATED},
    forwarded={
        CARGO: ["dep:cc"],
        "crates/kasumi-engine/Cargo.toml": ["kasumi-store/makoto-pages"],
        "crates/kasumi-server/Cargo.toml": ["kasumi-engine/makoto-pages"],
    },
    calls=("makoto", '"makoto-pages"', "Page::decode", "Page::offsets", "Self::offsets"),
    whole=(BINDING, *FILES), receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace="Kasumi.PageDecode", modules={"PageDecode": STATEMENTS},
    regenerate=REGENERATE, regeneration=REGENERATION,
)


def check_contracts():
    lean = text(LEAN) + model()
    fragment = Fragment(read(SPEC))
    for name, clauses in CONTRACT:
        try:
            fragment.take(clauses)
        except (ValueError, IndexError) as error:
            raise ValueError(f"contract differs from Kasumi.PageDecode.{name}: {error}") from None
        # The prefix is the namespace of the generated Lean module.
        last = (name or "decoders_agree").removeprefix("Source.")
        if not re.search(rf"^(theorem|def|structure) {re.escape(last)}(?![\w.'])", lean, re.M):
            raise ValueError(f"no Lean declaration {name}")
    fragment.end()
    found = declarations(read(MAKOTO))
    if list(found) != list(HELPERS):
        raise ValueError(f"other Makoto functions: {sorted(set(found) ^ set(HELPERS))}")
    for name, expected in HELPERS.items():
        fence(f"declaration or contract of {name}", found[name], expected)


def check_package():
    makoto_package.check_package(PACKAGED, text, listed())


def check_gate():
    # The bodies below do not show the attributes before them.
    src = read(PAGES)
    at(src, """
        mod editor;
        #[cfg(feature = "makoto-pages")]
        mod makoto;
        #[cfg(all(test, feature = "makoto-pages"))]
        mod makoto_tests;
        #[cfg(test)]
        mod tests;
    """)
    at(src, """
        }
        #[cfg(any(test, not(feature = "makoto-pages")))]
        fn offsets(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Result<Vec<u32>> {
            let mut reader
    """)
    at(read(CRATE), """
        pub mod ordered_pages;
        #[cfg(all(test, feature = "makoto-pages"))]
        mod paired_bench;
        mod plaintext_scan;
    """)
    makoto_package.check_surroundings(PACKAGED, text, listed())


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())


def check_comparisons():
    src = read(SELECTOR)
    at(src, "thread_local! { static RUST: Cell<bool> = const { Cell::new(false) }; }")
    at(src, "pub(crate) fn rust() -> bool { RUST.get() }")
    at(src, """
        pub(crate) fn with_rust<T>(rust: bool, run: impl FnOnce() -> T) -> T {
            struct Restore(bool);
            impl Drop for Restore { fn drop(&mut self) { RUST.set(self.0); } }
            let _guard = Restore(RUST.replace(rust));
            run()
        }
    """)
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    src = read(TESTS)
    for decl, expected in COMPARISONS.items():
        if not decl:
            end = src.index("{", at(src, next(name for name in COMPARISONS if name)))
            fence(f"start of {TESTS}", src[:end], expected)
            continue
        # No other attribute may stand before or after the test marker.
        if decl.endswith("()") and decl != "fn valid_pages()":
            at(src, f"}} #[test] {decl} {{")
        fence(f"{TESTS}: {decl}", body(src, decl), expected)
    if src.count("fn") != TEST_FUNCTIONS:
        raise ValueError(f"{TESTS} has other functions")


def check_statements():
    makoto_package.check_statements(PACKAGED, text)


# One changed token must stop the check, on either side or between them.
MUTATIONS = (
    (PAGES, "level == expected.level && usize::from(level) < MAX_HEIGHT",
     "level == expected.level && usize::from(level) <= MAX_HEIGHT"),
    (PAGES, "key_len <= MAX_KEY_BYTES", "key_len < MAX_KEY_BYTES"),
    (PAGES, "|previous| previous < key", "|previous| previous <= key"),
    (PAGES, "len > MAX_INLINE_VALUE as u64", "len >= MAX_INLINE_VALUE as u64"),
    (PAGES, "ensure!(child_count > 0", "ensure!(child_bytes > 0"),
    (PAGES, "checked_add(key_len as u64 + value_len)", "checked_add(value_len)"),
    (PAGES, "*end <= self.bytes.len()", "*end < self.bytes.len()"),
    (PAGES, "MAX_PAGE_ENTRIES: usize = 128", "MAX_PAGE_ENTRIES: usize = 129"),
    (STORE + "src/lib.rs", "MAX_RECORD: usize = 32 *", "MAX_RECORD: usize = 64 *"),
    (BINDING, "207 => \"ordered page keys are not strictly increasing\"",
     "207 => \"ordered page key exceeds bound\""),
    (BINDING, "expected.count, expected.bytes, &mut out", "expected.bytes, expected.count, &mut out"),
    (BINDING, "if status != 0 {", "if status > 200 {"),
    (MAKOTO, "if n > 1024 {", "if n >= 1024 {"),
    (MAKOTO, "let tie: bool = an < bn", "let tie: bool = an <= bn"),
    (MAKOTO, "let y = page[q + i]", "let y = page[p + i]"),
    (MAKOTO, "while i < m", "while i <= m"),
    (MAKOTO, "p + m > size || q + m > size", "p + m > size"),
    (MAKOTO, "length <= 2048 || length > 33554432", "length < 2048 || length > 33554432"),
    (MAKOTO, "word(&page, rest + 56) > u64::MAX - logical", "word(&page, rest + 48) > u64::MAX - logical"),
    (MAKOTO, "entries as u64 != count || logical != bytes", "logical != bytes"),
    (MAKOTO, "page[20] != level || level >= 16", "page[20] != level"),
    (MAKOTO, "offsets[index] = pos;", "offsets[index] = next;"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish. None deletes the item that starts there.
EDITS = {
    "changed limits of a tree root": (
        ((PAGES, "usize::from(root.level) < MAX_HEIGHT && root.count", "usize::from(root.level) <= MAX_HEIGHT && root.count"),),
        ((PAGES, "MAX_HEIGHT && root.count > 0", "MAX_HEIGHT"),),
    ),
    "changed contracts": (
        ((SPEC, "\n    ensures result == header_status(page@, tree@, level as int);", ";"),),
        ((SPEC, "ensures result == header_status(page@, tree@, level as int);",
          "ensures result == header_status(page@, tree@, level as int) || result == 201;"),),
        ((SPEC, "    ensures result == 0\n        ==> forall |k in 1..offsets.len()|\n"
          "            link(page@, level == 0, offsets[k - 1] as int, offsets[k] as int)\n", ""),),
        ((SPEC, "    ensures result == 0 ==> offsets[0] == 23\n", ""),),
        ((SPEC, "    ensures result == 0\n"
          "        ==> entry_end(page@, level == 0, offsets[offsets.len() - 1] as int) == page.len()\n", ""),),
        ((SPEC, "\n    ensures result == 0 && level != 0\n"
          "        ==> branch_total(page@, 23, offsets.len() as int, 56) == bytes;", ";"),),
        ((SPEC, "==> result == leaf_status(page@, offsets.len() as int, count as int, bytes as int)",
          "==> result == leaf_status(page@, offsets.len() as int, count as int, bytes as int) || true"),),
        ((SPEC, "1 <= offsets.len() && offsets.len() <= 128\n", "1 <= offsets.len() && offsets.len() <= 127\n"),),
        ((SPEC, "requires 23 <= page.len() && page.len() <= 32768",
          "requires 23 <= page.len() && page.len() < 32768"),),
        ((MAKOTO, "    ensures result == before(page@, a as int, an as int, b as int, bn as int)\n", ""),),
        ((MAKOTO, "ensures result == key_status(page@, pos as int, prior as int, width as int)",
          "ensures result == key_status(page@, pos as int, prior as int, width as int) || true"),),
        ((MAKOTO, "    ensures offsets[index as int] == pos\n", ""),),
        ((MAKOTO, "requires page.len() <= 32768 && rest as int <= page.len()",
          "requires page.len() <= 32768 && rest as int < page.len()"),),
    ),
    "changed definitions and examples": (
        ((SPEC, "    if left <= 0 {\n        tie\n    } else if s[a] != s[b]",
          "    if left <= 0 {\n        true\n    } else if s[a] != s[b]"),),
        ((SPEC, "forall |j in 0..16| s[4 + j] == tree[j]", "forall |j in 0..15| s[4 + j] == tree[j]"),),
        ((SPEC, "x < y && y == entry_end(s, leaf, x) && rises(s, x, y)", "x < y && y == entry_end(s, leaf, x)"),),
        ((SPEC, "requires 20 <= s.len() && tree.len() == 16", "requires 21 <= s.len() && tree.len() == 16"),),
        ((SPEC, "example header([75, 79, 80], [7; 16], 0) == 201;\n", ""),),
        ((SPEC, "example header([75, 79, 80, 50], [7; 16], 0) == 202;",
          "example header([75, 79, 80, 50], [7; 16], 0) != 203;"),),
    ),
    "assumptions and changed proofs": (
        ((MAKOTO, "        assert offsets[index as int] == pos;\n", "        assume offsets[index as int] == pos;\n"),),
        ((MAKOTO, "        invariant logical as int <= index as int * 33555456\n", ""),),
        ((PROOF, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((PROOF, "    ensures rises(s, x, y)\n", "    ensures true\n"),),
    ),
    "exchanged parameters": (
        ((MAKOTO, "    index: usize,\n    pos: u32,\n    next: u32,\n", "    index: usize,\n    next: u32,\n    pos: u32,\n"),),
        ((MAKOTO, "    next: u32,\n    prior: u32,\n    width: u32,\n)",
          "    next: u32,\n    width: u32,\n    prior: u32,\n)"),),
        ((MAKOTO, "fn key(page: &[u8], pos: u32, prior: u32, width: u32) -> u32",
          "fn key(page: &[u8], pos: u32, width: u32, prior: u32) -> u32"),),
        ((SPEC, "level: u8, count: u64, bytes: u64, offsets", "level: u8, bytes: u64, count: u64, offsets"),),
        ((SPEC, "level: u8, count: u64, bytes: u64, offsets", "level: u8, bytes: u64, count: u64, offsets"),
         (MAKOTO, "level: u8, count: u64, bytes: u64, offsets", "level: u8, bytes: u64, count: u64, offsets")),
        ((BINDING, "        count: u64,\n        bytes: u64,\n", "        bytes: u64,\n        count: u64,\n"),),
        ((BINDING, "            expected.count,\n            expected.bytes,\n",
          "            expected.bytes,\n            expected.count,\n"),),
    ),
    "constants changed on both sides": (
        ((MAKOTO, "count == 0 || count > 128", "count == 0 || count > 127"),
         (SPEC, "half_at(s, 21) == 0 || half_at(s, 21) > 128", "half_at(s, 21) == 0 || half_at(s, 21) > 127")),
        ((MAKOTO, "if size > 32768 {", "if size > 32767 {"), (SPEC, "if s.len() > 32768", "if s.len() > 32767")),
        ((MAKOTO, "if n > 1024 {", "if n > 1023 {"),
         (SPEC, "} else if half_at(s, at) > 1024 {", "} else if half_at(s, at) > 1023 {"),
         (SPEC, "half_at(s, at) > 1024 || value_status", "half_at(s, at) > 1023 || value_status"),
         (SPEC, "half_at(s, at) > 1024 || child_status", "half_at(s, at) > 1023 || child_status")),
        ((SPEC, "} else if half_at(s, at) > 1024 {", "} else if half_at(s, at) > 1023 {"),),
        ((SPEC, "requires 23 <= page.len() && page.len() <= 32768",
          "requires 23 <= page.len() && page.len() <= 32767"),),
    ),
    "edits of the generated C": (
        ((C, "return mk_fn7((mk_slice_uint8_t *)v0, v1, v2, v3, v4);",
          "return mk_fn7((mk_slice_uint8_t *)v0, v1, v3, v2, v4);"),),
        ((C, "typedef struct { uint8_t *data; uint64_t len; } mk_slice_uint8_t;",
          "typedef struct { uint64_t len; uint8_t *data; } mk_slice_uint8_t;"),),
        ((C, "", "/* edited */\n"),),
    ),
    "changed layouts": (
        ((BINDING, "#[repr(C)]\nstruct Bytes", "struct Bytes"),),
        ((BINDING, "#[repr(C)]\nstruct Offsets", "struct Offsets"),),
        ((BINDING, "#[repr(C)]\nstruct Bytes", "#[repr(C, packed)]\nstruct Bytes"),),
        ((BINDING, "    data: *mut u8,\n    len: u64,\n", "    len: u64,\n    data: *mut u8,\n"),),
        ((BINDING, "    data: *mut u32,\n    len: u64,\n", "    len: u64,\n    data: *mut u32,\n"),),
        ((BINDING, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-pages = ["dep:cc"]', 'default = ["makoto-pages"]\nmakoto-pages = ["dep:cc"]'),),
        ((CARGO, 'test-utils = ["kasumi-kv/test-utils"]', 'test-utils = ["kasumi-kv/test-utils", "makoto-pages"]'),),
        (("crates/kasumi-engine/Cargo.toml", 'makoto-pages = ["kasumi-store/makoto-pages"]', "makoto-pages = []"),),
        (("crates/kasumi-server/Cargo.toml", 'makoto-pages = ["kasumi-engine/makoto-pages"]',
          'default = ["makoto-pages"]\nmakoto-pages = ["kasumi-engine/makoto-pages"]'),),
        ((PAGES, '#[cfg(feature = "makoto-pages")]\nmod makoto;', '#[cfg(feature = "test-utils")]\nmod makoto;'),),
        ((PAGES, '#[cfg(feature = "makoto-pages")]\nmod makoto;', "mod makoto;"),),
        ((PAGES, '        #[cfg(not(feature = "makoto-pages"))]\n        let offsets',
          '        #[cfg(not(feature = "test-utils"))]\n        let offsets'),),
        ((PAGES, '    #[cfg(any(test, not(feature = "makoto-pages")))]\n    fn offsets',
          "    #[allow(dead_code)]\n    fn offsets"),),
        ((BUILD, '#[cfg(feature = "makoto-pages")]', '#[cfg(feature = "test-utils")]'),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("mk_fn14", "mk_fn15")\n'),),
    ),
    "bypassed Makoto calls": (
        ((BINDING, "    parse(bytes, tree, expected)\n}", "    Page::offsets(bytes, tree, expected)\n}"),),
        ((BINDING, "    if status != 0 {\n        return Err(reject(status));\n    }\n", "    let _ = status;\n"),),
        ((BINDING, "    let page = Bytes {\n",
          "    if bytes.len() > 4096 {\n        return Page::offsets(bytes, tree, expected);\n    }\n"
          "    let page = Bytes {\n"),),
        ((PAGES, "let offsets = makoto::offsets(bytes, tree, expected)?;",
          "let offsets = Self::offsets(bytes, tree, expected)?;"),),
        ((SELECTOR, "RUST.replace(rust)", "RUST.replace(true)"),),
        ((SELECTOR, "    RUST.get()\n", "    RUST.get() && false\n"),),
    ),
    "missing or weaker differential tests": (
        ((TESTS, "#[test]\nfn keys_are_ordered_as_byte_strings", None),),
        ((TESTS, "#[test]\nfn every_truncation_is_refused_alike", None),),
        ((TESTS, "#[test]\nfn single_byte_changes", "#[test]\n#[ignore]\nfn single_byte_changes"),),
        ((TESTS, "#[test]\nfn random_damage", "#[allow(dead_code)]\nfn random_damage"),),
        ((TESTS, "use super::*;\nuse crate::paired_bench", "#![cfg(any())]\nuse super::*;\nuse crate::paired_bench"),),
        ((TESTS, "let makoto = text(makoto::parse(bytes, tree, expected));",
          "let makoto = text(Page::offsets(bytes, tree, expected));"),),
        ((TESTS, "for _ in 0..200_000 {", "for _ in 0..2 {"),),
        ((PAGES, '#[cfg(all(test, feature = "makoto-pages"))]\nmod makoto_tests;\n', ""),),
        ((PAGES, '#[cfg(all(test, feature = "makoto-pages"))]\nmod makoto_tests;',
          '#[cfg(all(test, feature = "sync-trace"))]\nmod makoto_tests;'),),
    ),
    "changes to the regeneration": (
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((REGENERATE, '    ("header", "level >= 16", "level > 16", "postcondition"),\n', ""),),
        ((REGENERATE, "    elif path.read_bytes() != result:\n", "    elif not result:\n"),),
        ((REGENERATE, '"uint8_t ", "uint64_t ", "uint64_t ", f"{OFFSETS} *"]',
          '"uint8_t ", "uint64_t ", "uint32_t ", f"{OFFSETS} *"]'),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((LEAN, "theorem decoders_agree (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16) :",
          "theorem decoders_agree (s tree : Bytes) (level count bytes : Nat) (size : tree.length = 16)"
          " (_ : level < 2) :"),),
        ((LEAN, "      (offsets.map (keyAt s)).Pairwise (· < ·) ∧\n", ""),),
        ((LEAN, "valueLen s start ≤ 2048 ∧\n", "\n"),),
        ((LEAN, "  | start, [] => start = stop\n", "  | _, [] => True\n"),),
        ((LEAN, "def status : Read (List Nat) → Status\n  | .ok offsets => .ok offsets\n  | .error e => .error (code e)",
          "def status : Read (List Nat) → Status\n  | .ok offsets => .ok offsets\n  | .error _ => .error 201"),),
        ((AUDIT, "``Kasumi.PageDecode.decoders_agree, ", ""),),
        ((LIBRARY, "import Kasumi.PageDecode\n", ""),),
    ),
}


CHECKS = (
    check_rust, check_binding, check_makoto, check_contracts, check_package,
    check_gate, check_callers, check_comparisons, check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    shared = common_edits(PACKAGED, "theorem decoders_agree (s tree", "makoto")
    makoto_package.self_test(globals(), "page decoder", MUTATIONS, EDITS | shared)


def generate():
    check()
    return model()


def model():
    return """-- Checked against the ordered page decoder in kasumi-store, its Makoto
-- package and the calls between them.
import Std

namespace Kasumi.PageDecode.Source

abbrev Bytes := List UInt8

inductive Error where
  | size | truncated | magic | tree | level | count | keyLength | keyOrder
  | inlineLength | overflowLength | tag | emptyChild | countOverflow
  | bytesOverflow | trailing | aggregates

-- Both decoders name the same message. The generated one does so by number.
def code : Error → Nat
  | .size => 200 | .truncated => 201 | .magic => 202 | .tree => 203
  | .level => 204 | .count => 205 | .keyLength => 206 | .keyOrder => 207
  | .inlineLength => 208 | .overflowLength => 209 | .tag => 210
  | .emptyChild => 211 | .countOverflow => 212 | .bytesOverflow => 213
  | .trailing => 214 | .aggregates => 215

abbrev Read := Except Error

/-! The Rust decoder. A cursor is the reader's offset. -/

def slice (s : Bytes) (start n : Nat) : Bytes := (s.drop start).take n

def take (s : Bytes) (cursor n : Nat) : Read (Bytes × Nat) :=
  if cursor + n ≤ s.length then .ok (slice s cursor n, cursor + n) else .error .truncated

/-- `from_be_bytes` at every width. -/
def number (bs : Bytes) : Nat := bs.foldl (fun n x => 256 * n + x.toNat) 0

def add (a b : Nat) (error : Error) : Read Nat :=
  if a + b < 2 ^ 64 then .ok (a + b) else .error error

/-- The value's logical length and the cursor after it. -/
def value (s : Bytes) (cursor : Nat) : Read (Nat × Nat) := do
  let (tag, cursor) ← take s cursor 1
  if number tag = 0 then
    let (len, cursor) ← take s cursor 4
    if number len ≤ 2048 then
      let (_, cursor) ← take s cursor (number len)
      .ok (number len, cursor)
    else .error .inlineLength
  else if number tag = 1 then
    let (_, cursor) ← take s cursor 16
    let (len, cursor) ← take s cursor 8
    let (_, cursor) ← take s cursor 32
    if number len > 2048 ∧ number len ≤ 33554432 then .ok (number len, cursor)
    else .error .overflowLength
  else .error .tag

/-- What follows a key of `size` bytes: the new cursor and totals. -/
def payload (s : Bytes) (leaf : Bool) (cursor size entries logical : Nat) :
    Read (Nat × Nat × Nat) :=
  if leaf then do
    let (len, cursor) ← value s cursor
    let entries ← add entries 1 .countOverflow
    let logical ← add logical (size + len) .bytesOverflow
    .ok (cursor, entries, logical)
  else do
    let (_, cursor) ← take s cursor 16
    let (_, cursor) ← take s cursor 32
    let (count, cursor) ← take s cursor 8
    let (bytes, cursor) ← take s cursor 8
    if number count > 0 then
      let entries ← add entries (number count) .countOverflow
      let logical ← add logical (number bytes) .bytesOverflow
      .ok (cursor, entries, logical)
    else .error .emptyChild

/-- The offsets, then the final cursor and totals. -/
def walk (s : Bytes) (leaf : Bool) :
    Nat → Nat → Option Bytes → Nat → Nat → Read (List Nat × Nat × Nat × Nat)
  | 0, cursor, _, entries, logical => .ok ([], cursor, entries, logical)
  | left + 1, start, previous, entries, logical => do
    let (len, cursor) ← take s start 2
    if number len ≤ 1024 then
      let (key, cursor) ← take s cursor (number len)
      if previous.all (· < key) then
        let (cursor, entries, logical) ← payload s leaf cursor (number len) entries logical
        let (offsets, last) ← walk s leaf left cursor (some key) entries logical
        .ok (start :: offsets, last)
      else .error .keyOrder
    else .error .keyLength

/-- The checks of `Page::decode` other than its hash, which both share. -/
def rust (s tree : Bytes) (level count bytes : Nat) : Read (List Nat) := do
  if s.length ≤ 32768 then
    let (magic, cursor) ← take s 0 4
    if magic = [75, 79, 80, 49] then
      let (id, cursor) ← take s cursor 16
      if id = tree then
        let (found, cursor) ← take s cursor 1
        if number found = level ∧ number found < 16 then
          let (n, cursor) ← take s cursor 2
          if 1 ≤ number n ∧ number n ≤ 128 then
            let (offsets, cursor, entries, logical) ←
              walk s (number found == 0) (number n) cursor none 0 0
            if cursor = s.length then
              if entries = count ∧ logical = bytes then .ok offsets
              else .error .aggregates
            else .error .trailing
          else .error .count
        else .error .level
      else .error .tree
    else .error .magic
  else .error .size

/-! The Makoto decoder. The checked source proves that every read below is in
bounds and that no sum wraps, so a read outside the page is never observed. -/

def byte (s : Bytes) (i : Nat) : Nat := (s.getD i 0).toNat
def half (s : Bytes) (i : Nat) : Nat := 256 * byte s i + byte s (i + 1)
def four (s : Bytes) (i : Nat) : Nat :=
  16777216 * byte s i + 65536 * byte s (i + 1) + 256 * byte s (i + 2) + byte s (i + 3)
def word (s : Bytes) (i : Nat) : Nat := 4294967296 * four s i + four s (i + 4)

-- The loop of `order`, from byte `i` of both keys.
def orderFrom (s : Bytes) (a b n : Nat) (tie : Bool) (i : Nat) : Bool :=
  if i < n then
    if byte s (a + i) ≠ byte s (b + i) then byte s (a + i) < byte s (b + i)
    else orderFrom s a b n tie (i + 1)
  else tie
termination_by n - i

def order (s : Bytes) (a an b bn : Nat) : Bool :=
  let tie := decide (an < bn)
  let n := if an < bn then an else bn
  if a + n > s.length ∨ b + n > s.length then false else orderFrom s a b n tie 0

def key (s : Bytes) (pos prior width : Nat) : Nat :=
  if pos + 2 > s.length then 201
  else if half s pos > 1024 then 206
  else if pos + 2 + half s pos > s.length then 201
  else if prior ≠ 0 ∧ !order s prior width (pos + 2) (half s pos) then 207
  else 0

def child (s : Bytes) (rest below logical : Nat) : Nat :=
  if rest + 64 > s.length then 201
  else if word s (rest + 48) = 0 then 211
  else if word s (rest + 48) > 2 ^ 64 - 1 - below then 212
  else if word s (rest + 56) > 2 ^ 64 - 1 - logical then 213
  else 0

abbrev Status := Except Nat (List Nat)

-- Each accepted entry stores its position before the next one is read.
def Status.mark (pos : Nat) : Status → Status
  | .ok offsets => .ok (pos :: offsets)
  | .error status => .error status

def leaf (s : Bytes) (entries count bytes : Nat) :
    Nat → Nat → Nat → Nat → Nat → Status
  | 0, pos, _, _, logical =>
    if pos ≠ s.length then .error 214
    else if entries ≠ count ∨ logical ≠ bytes then .error 215
    else .ok []
  | left + 1, pos, prior, width, logical =>
    let named := key s pos prior width
    if named ≠ 0 then .error named
    else
      let n := half s pos
      let rest := pos + 2 + n
      if rest + 1 > s.length then .error 201
      else if byte s rest = 0 then
        if rest + 5 > s.length then .error 201
        else
          let length := four s (rest + 1)
          if length > 2048 then .error 208
          else if rest + 5 + length > s.length then .error 201
          else .mark pos (leaf s entries count bytes left (rest + 5 + length) (pos + 2) n
            (logical + n + length))
      else if byte s rest ≠ 1 then .error 210
      else if rest + 57 > s.length then .error 201
      else
        let length := word s (rest + 17)
        if length ≤ 2048 ∨ length > 33554432 then .error 209
        else .mark pos (leaf s entries count bytes left (rest + 57) (pos + 2) n
          (logical + n + length))

def branch (s : Bytes) (count bytes : Nat) :
    Nat → Nat → Nat → Nat → Nat → Nat → Status
  | 0, pos, _, _, below, logical =>
    if pos ≠ s.length then .error 214
    else if below ≠ count ∨ logical ≠ bytes then .error 215
    else .ok []
  | left + 1, pos, prior, width, below, logical =>
    let named := key s pos prior width
    if named ≠ 0 then .error named
    else
      let n := half s pos
      let rest := pos + 2 + n
      let held := child s rest below logical
      if held ≠ 0 then .error held
      else .mark pos (branch s count bytes left (rest + 64) (pos + 2) n
        (below + word s (rest + 48)) (logical + word s (rest + 56)))

def named (s tree : Bytes) : Bool :=
  (List.range 16).all fun i => byte s (4 + i) == byte tree i

def header (s tree : Bytes) (level : Nat) : Nat :=
  if s.length > 32768 then 200
  else if s.length < 4 then 201
  else if byte s 0 ≠ 75 ∨ byte s 1 ≠ 79 ∨ byte s 2 ≠ 80 ∨ byte s 3 ≠ 49 then 202
  else if s.length < 20 then 201
  else if !named s tree then 203
  else if s.length < 21 then 201
  else if byte s 20 ≠ level ∨ level ≥ 16 then 204
  else if s.length < 23 then 201
  else if half s 21 = 0 ∨ half s 21 > 128 then 205
  else half s 21

def entries (s : Bytes) (level count bytes n : Nat) : Status :=
  if level = 0 then leaf s n count bytes n 23 0 0 0
  else branch s count bytes n 23 0 0 0 0

/-- The two calls of the store's binding. -/
def makoto (s tree : Bytes) (level count bytes : Nat) : Status :=
  let n := header s tree level
  if 1 ≤ n ∧ n ≤ 128 then entries s level count bytes n else .error n

end Kasumi.PageDecode.Source
"""


if __name__ == "__main__":
    write_or_check("PageDecodeSource", generate())
    check_mutations()
