#!/usr/bin/env python3
"""Check the directory page code of kasumi-kv, its Makoto package and the calls
between them, and the contracts, generated code, features, tests and proofs that
they rely on."""

import re

import makoto_package
from makoto_package import Package, closing, common_edits, declarations, fence
from mutation import Fragment, exactly
from publication import at
from rust_source import tokens, write_or_check

KV = "crates/kasumi-kv/"
DIRECTORY = KV + "src/directory.rs"
<<<<<<< HEAD
FORWARD = KV + "src/directory_forward.rs"
=======
POINT = KV + "src/directory_point.rs"
>>>>>>> origin/master
ORDINAL = KV + "src/directory_ordinal.rs"
LEAF = KV + "src/directory_leaf.rs"
SEGMENT = KV + "src/segment.rs"
CORE = KV + "src/core.rs"
BINDING = KV + "src/directory_makoto.rs"
SHADOW = KV + "src/directory_makoto_shadow.rs"
TESTS = KV + "src/directory_makoto_tests.rs"
BUILD = KV + "build.rs"
BENCHMARKS = KV + "src/directory_bench.rs"
HARNESS = KV + "src/paired_bench.rs"
RUNNER = KV + "benches/directory.rs"
CRATE = KV + "src/lib.rs"
CARGO = KV + "Cargo.toml"
LOCK = "Cargo.lock"
PACKAGE = KV + "makoto/directory/"
MAKOTO = PACKAGE + "src/directory.mkt"
SPEC = PACKAGE + "src/directory.spec.mkt"
PROOF = PACKAGE + "src/directory.proof.mkt"
MANIFEST = PACKAGE + "Kamotsu.toml"
C = PACKAGE + "directory.c"
REGENERATE = KV + "makoto/regenerate.py"
SHARED = "crates/kasumi-query/makoto/regenerate.py"
WALK = KV + "src/directory_walk.rs"
REACHABILITY = KV + "src/directory_reachability.rs"
UPDATE = KV + "src/directory_update.rs"
PATHS = KV + "src/directory_paths.rs"
PACK = KV + "src/directory_pack.rs"
CACHE = KV + "src/cache.rs"
RECENT = KV + "src/cache_recent.rs"
PAGE_CACHE = KV + "src/page_cache.rs"
ARENA = KV + "src/arena.rs"
WARM = KV + "src/disk_warm.rs"
NAMESPACE = "Kasumi.DirectoryPage"
LEAN = "verification/lean/Kasumi/"
AUDIT = "verification/lean/Audit.lean"
LIBRARY = "verification/lean/Kasumi.lean"

# The Rust code that `Source.rust`, `Source.rustFloor`, `Source.rustPick` and
# `Source.rustRange` transcribe. The compiler keeps it as the reference.
CONSTANTS = (
    (DIRECTORY, "const DIRECTORY_PAGE_BYTES: usize = 16 << 10;"),
    (DIRECTORY, 'const MAGIC: [u8; 16] = *b"KASUMI-KVDIR0002";'),
    (DIRECTORY, "const FORMAT_VERSION: u32 = 2;"),
    (DIRECTORY, "const HEADER_BYTES: usize = 64;"),
    (DIRECTORY, "const KEY_HEADER_BYTES: usize = 5;"),
    (DIRECTORY, "const LEAF_VALUE_BYTES: usize = 32;"),
    (DIRECTORY, "const PAGE_REF_BYTES: usize = 48;"),
    (DIRECTORY, "const BRANCH_VALUE_BYTES: usize = PAGE_REF_BYTES + 8;"),
    (DIRECTORY, "const MAX_HEIGHT: usize = 48;"),
    (DIRECTORY, "const MAX_ENCODED_KEY: usize = KEY_HEADER_BYTES + MAX_TABLE_BYTES + MAX_KEY_BYTES;"),
    (DIRECTORY, "type Bounds = BoundsStorage<MAX_ENCODED_KEY>;"),
    (POINT, "const PAIR_KEY_BYTES: usize = 1024;"),
    (POINT, "type PairBounds = BoundsStorage<PAIR_KEY_BYTES>;"),
    (POINT, """const _: () = assert!(
        2 * std::mem::size_of::<(PairBounds, DirectoryPageRef)>() <= std::mem::size_of::<Bounds>()
    );"""),
    (CORE, "const MAX_TABLE_BYTES: usize = 1024;"),
    (CORE, "const MAX_KEY_BYTES: usize = 4096;"),
    (CORE, "const MAX_VALUE_BYTES: usize = 40 << 20;"),
    (SEGMENT, "const SEGMENT_BYTES: u64 = 64 << 20;"),
    (SEGMENT, "const SEGMENT_HEADER_BYTES: u64 = 64;"),
    (SEGMENT, "const RECORD_HEADER_BYTES: usize = 36;"),
    (SEGMENT, "const PUT_PREFIX_BYTES: usize = 16;"),
)
REFERENCE = (
    ("Source.number", SEGMENT, ("fn le_u16(src: &[u8]) -> u16",), """
        u16::from_le_bytes(src.try_into().expect("two bytes"))
    """),
    ("Source.number", SEGMENT, ("fn le_u32(src: &[u8]) -> u32",), """
        u32::from_le_bytes(src.try_into().expect("four bytes"))
    """),
    ("Source.number", SEGMENT, ("fn le_u64(src: &[u8]) -> u64",), """
        u64::from_le_bytes(src.try_into().expect("eight bytes"))
    """),
    ("Source.valueBytes", DIRECTORY, ("fn value_bytes(level: u8) -> usize",), """
        if level == 0 {
            LEAF_VALUE_BYTES
        } else {
            BRANCH_VALUE_BYTES
        }
    """),
    ("Source.Key.compare", DIRECTORY, ("impl Ord for DirectoryKey<'_>",), """
        fn cmp(&self, other: &Self) -> Ordering {
            self.table
                .as_bytes()
                .cmp(other.table.as_bytes())
                .then_with(|| self.row.cmp(&other.row))
        }
    """),
    ("Source.Key.compare", DIRECTORY, ("impl PartialOrd for DirectoryKey<'_>",), """
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    """),
    ("Source.decodeKey", DIRECTORY, ("fn decode_key(bytes: &[u8]) -> Result<(DirectoryKey<'_>, usize), CoreError>",), """
        if bytes.len() < KEY_HEADER_BYTES {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory key header is truncated",
            )));
        }
        let table_len = le_u16(&bytes[..2]) as usize;
        let key_len = le_u16(&bytes[2..4]) as usize;
        let end = KEY_HEADER_BYTES + table_len + key_len;
        if table_len == 0
            || table_len > MAX_TABLE_BYTES
            || key_len > MAX_KEY_BYTES
            || bytes[4] > 1
            || (bytes[4] == 0 && key_len != 0)
            || end > bytes.len()
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory key is invalid",
            )));
        }
        let table_end = KEY_HEADER_BYTES + table_len;
        let table = std::str::from_utf8(&bytes[KEY_HEADER_BYTES..table_end]).map_err(|_| {
            CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory table name is not UTF-8",
            ))
        })?;
        Ok((
            DirectoryKey {
                table,
                row: (bytes[4] == 1).then_some(&bytes[table_end..end]),
            },
            end,
        ))
    """),
    ("Source.decodeValue", SEGMENT, ("impl ValueLocation", "fn validate(&self) -> Result<(), CoreError>",), """
        let end = self.offset.checked_add(u64::from(self.len));
        if self.segment_id == 0
            || self.len as usize > MAX_VALUE_BYTES
            || self.offset < SEGMENT_HEADER_BYTES + (RECORD_HEADER_BYTES + PUT_PREFIX_BYTES) as u64
            || end.is_none_or(|end| end > SEGMENT_BYTES)
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "value location is out of bounds",
            )));
        }
        Ok(())
    """),
    ("Source.decodeValue", DIRECTORY, ("impl DirectoryValue", "fn validate(self, key: DirectoryKey<'_>, generation: u64) -> Result<(), CoreError>",), """
        let seq = match (key.row, self) {
            (None, Self::Table { birth_seq }) => birth_seq,
            (Some(_), Self::Row { batch_seq, value }) => {
                value.validate()?;
                batch_seq
            }
            _ => {
                return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                    "directory key and value kinds differ",
                )));
            }
        };
        if seq == 0 || seq > generation {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory version exceeds its page",
            )));
        }
        Ok(())
    """),
    ("Source.decodeValue", DIRECTORY, ("impl DirectoryValue", "fn decode(key: DirectoryKey<'_>, bytes: &[u8], generation: u64) -> Result<Self, CoreError>",), """
        let value = if key.row.is_none() {
            if bytes[8..].iter().any(|&byte| byte != 0) {
                return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                    "directory table value is noncanonical",
                )));
            }
            Self::Table {
                birth_seq: le_u64(&bytes[..8]),
            }
        } else {
            Self::Row {
                batch_seq: le_u64(&bytes[..8]),
                value: ValueLocation {
                    segment_id: le_u64(&bytes[8..16]),
                    offset: le_u64(&bytes[16..24]),
                    len: le_u32(&bytes[24..28]),
                    crc: le_u32(&bytes[28..32]),
                },
            }
        };
        value.validate(key, generation)?;
        Ok(value)
    """),
    ("Source.decodeChild", DIRECTORY, ("impl DirectoryPageRef", "fn validate(self) -> Result<(), CoreError>",), """
        if self.arena_id == 0 || self.arena_id == u64::MAX || self.page_index == u64::MAX {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory page reference is invalid",
            )));
        }
        Ok(())
    """),
    ("Source.decodeChild", DIRECTORY, ("impl DirectoryPageRef", "fn decode(bytes: &[u8]) -> Result<Self, CoreError>",), """
        let reference = Self {
            arena_id: le_u64(&bytes[..8]),
            page_index: le_u64(&bytes[8..16]),
            sha256: bytes[16..PAGE_REF_BYTES]
                .try_into()
                .expect("32-byte digest"),
        };
        reference.validate()?;
        Ok(reference)
    """),
    ("Source.Samples", DIRECTORY, ("fn header(bytes: &[u8], offsets: u64) -> Self",), """
        Self {
            generation: le_u64(&bytes[36..44]),
            level: bytes[44],
            count: le_u16(&bytes[46..48]) as usize,
            used: le_u32(&bytes[48..52]) as usize,
            entries: le_u64(&bytes[52..60]),
            last: offsets as u16,
            quartiles: [
                (offsets >> 16) as u16,
                (offsets >> 32) as u16,
                (offsets >> 48) as u16,
            ],
        }
    """),
    ("Source.pageEntry", DIRECTORY, ("fn page_entry(bytes: &[u8], at: usize, used: usize) -> Result<(Entry<'_>, usize), CoreError>",), """
        #[cfg(test)]
        PARSED_ENTRIES.with(|count| {
            if let Some(current) = count.get() {
                count.set(Some(current + 1));
            }
        });
        if at > used {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory entry exceeds page",
            )));
        }
        let (key, key_len) = decode_key(&bytes[at..used])?;
        let end = at + key_len + value_bytes(bytes[44]);
        if end > used {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory value exceeds page",
            )));
        }
        Ok((
            Entry {
                key,
                key_bytes: &bytes[at..at + key_len],
                value: &bytes[at + key_len..end],
            },
            end,
        ))
    """),
    ("Source.rust", DIRECTORY, ("fn validate_entries(bytes: &[u8], root: DirectoryRoot) -> Result<PageInfo, CoreError>",), """
        if bytes[..16] != MAGIC
            || le_u32(&bytes[16..20]) != FORMAT_VERSION
            || bytes[20..36] != root.group_id
            || bytes[45] != 0
            || bytes[60..64].iter().any(|&byte| byte != 0)
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory page header is invalid",
            )));
        }
        let mut info = PageInfo::header(bytes, 0);
        if info.generation == 0
            || info.generation > root.generation
            || info.level as usize >= MAX_HEIGHT
            || info.count == 0
            || info.used < HEADER_BYTES
            || info.used > DIRECTORY_PAGE_BYTES
            || bytes[info.used..].iter().any(|&byte| byte != 0)
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory page bounds are invalid",
            )));
        }
        let mut at = HEADER_BYTES;
        let mut previous = None;
        let mut entries = 0u64;
        for index in 0..info.count {
            let (entry, end) = page_entry(bytes, at, info.used)?;
            if previous.is_some_and(|previous| previous >= entry.key) {
                return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                    "directory page keys are not strictly ordered",
                )));
            }
            previous = Some(entry.key);
            let count = if info.level == 0 {
                DirectoryValue::decode(entry.key, entry.value, info.generation)?;
                1
            } else {
                DirectoryPageRef::decode(&entry.value[..PAGE_REF_BYTES])?;
                let count = le_u64(&entry.value[PAGE_REF_BYTES..]);
                if count == 0 {
                    return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                        "directory child is empty",
                    )));
                }
                count
            };
            entries =
                entries
                    .checked_add(count)
                    .ok_or(CoreError::new(crate::CoreErrorCause::Corrupt(
                        "directory entry count overflows",
                    )))?;
            // `at` <= `used` <= DIRECTORY_PAGE_BYTES, which fits in u16.
            if index == info.count / 4 {
                info.quartiles[0] = at as u16;
            }
            if index == info.count / 2 {
                info.quartiles[1] = at as u16;
            }
            if index == 3 * info.count / 4 {
                info.quartiles[2] = at as u16;
            }
            info.last = at as u16;
            at = end;
        }
        if at != info.used || entries != info.entries {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory page totals differ",
            )));
        }
        Ok(info)
    """),
    ("Source.window", DIRECTORY, ("impl PageInfo", "fn floor_window(",), """
        if key.row.is_none() || self.count < 16 {
            return Ok((0..self.count, HEADER_BYTES));
        }
        let before_bound = |at| -> Result<bool, CoreError> {
            let probe = page_entry(bytes, at, self.used)?.0.key;
            Ok(if exclusive { probe < key } else { probe <= key })
        };
        let middle = self.count / 2;
        let [left_at, mid_at, right_at] = self.quartiles.map(usize::from);
        let (lo, split, hi, lo_at, split_at) = if before_bound(mid_at)? {
            (middle, 3 * self.count / 4, self.count, mid_at, right_at)
        } else {
            (0, self.count / 4, middle, HEADER_BYTES, left_at)
        };
        Ok(if before_bound(split_at)? {
            (split..hi, split_at)
        } else {
            (lo..split, lo_at)
        })
    """),
    ("nth_finds", DIRECTORY, ("impl PageInfo", "fn entry_offset(self, bytes: &[u8], index: usize) -> Result<usize, CoreError>",), """
        if index >= self.count {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child index exceeds page",
            )));
        }
        if index == 0 {
            return Ok(HEADER_BYTES);
        }
        if index == self.count - 1 {
            return Ok(usize::from(self.last));
        }
        let (rank, mut at) = if index >= 3 * self.count / 4 {
            (3 * self.count / 4, usize::from(self.quartiles[2]))
        } else if index >= self.count / 2 {
            (self.count / 2, usize::from(self.quartiles[1]))
        } else if index >= self.count / 4 {
            (self.count / 4, usize::from(self.quartiles[0]))
        } else {
            (0, HEADER_BYTES)
        };
        #[cfg(feature = "makoto-directory")]
        if index != rank
            && let Some(at) = makoto::nth(bytes, &self, index)
        {
            return Ok(at);
        }
        for _ in rank..index {
            at = page_entry(bytes, at, self.used)?.1;
        }
        Ok(at)
    """),
    ("Source.rustRange", DIRECTORY, ("fn check(&self, bytes: &[u8], info: PageInfo) -> Result<(), CoreError>",), """
        if info.level != self.level
            || info.entries != self.entries
            || info.generation > self.generation
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child shape differs from parent",
            )));
        }
        #[cfg(feature = "makoto-directory")]
        if self.lower_len | self.upper_len != 0
            && let Some(result) = makoto::within(
                bytes,
                &info,
                &self.lower[..self.lower_len],
                &self.upper[..self.upper_len],
            )
        {
            return result;
        }
        if self.lower_len != 0
            && nth_entry(bytes, info, 0)?.key != decode_key(&self.lower[..self.lower_len])?.0
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child minimum differs from parent",
            )));
        }
        if self.upper_len != 0
            && page_entry(bytes, usize::from(info.last), info.used)?.0.key
                >= decode_key(&self.upper[..self.upper_len])?.0
        {
            return Err(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory child exceeds parent range",
            )));
        }
        Ok(())
    """),
)

# The attributes and modifiers of each declaration above and below, then the
# headers of the blocks around it. A second version under another `cfg` or in an
# unused module would otherwise leave the reviewed text in place and compile
# something else.
PLACES = {
    (DIRECTORY, "const DIRECTORY_PAGE_BYTES: usize = 16 << 10;"):
        ("pub ( crate )",),
    (DIRECTORY, "const MAGIC: [u8; 16] = *b\"KASUMI-KVDIR0002\";"):
        ("",),
    (DIRECTORY, "const FORMAT_VERSION: u32 = 2;"):
        ("",),
    (DIRECTORY, "const HEADER_BYTES: usize = 64;"):
        ("",),
    (DIRECTORY, "const KEY_HEADER_BYTES: usize = 5;"):
        ("",),
    (DIRECTORY, "const LEAF_VALUE_BYTES: usize = 32;"):
        ("",),
    (DIRECTORY, "const PAGE_REF_BYTES: usize = 48;"):
        ("",),
    (DIRECTORY, "const BRANCH_VALUE_BYTES: usize = PAGE_REF_BYTES + 8;"):
        ("",),
    (DIRECTORY, "const MAX_HEIGHT: usize = 48;"):
        ("pub ( crate )",),
    (DIRECTORY, "const MAX_ENCODED_KEY: usize = KEY_HEADER_BYTES + MAX_TABLE_BYTES + MAX_KEY_BYTES;"):
        ("",),
    (DIRECTORY, "type Bounds = BoundsStorage<MAX_ENCODED_KEY>;"):
        ("",),
    (DIRECTORY, "struct BoundsStorage<const K: usize> {"):
        ("",),
    (DIRECTORY, "impl<const K: usize> BoundsStorage<K>"):
        ("",),
    (DIRECTORY, "fn value_bytes(level: u8) -> usize"):
        ("",),
    (DIRECTORY, "impl Ord for DirectoryKey<'_>"):
        ("",),
    (DIRECTORY, "impl PartialOrd for DirectoryKey<'_>"):
        ("",),
    (DIRECTORY, "fn decode_key(bytes: &[u8]) -> Result<(DirectoryKey<'_>, usize), CoreError>"):
        ("",),
    (DIRECTORY, "impl DirectoryValue", "fn validate(self, key: DirectoryKey<'_>, generation: u64) -> Result<(), CoreError>"):
        ("", "impl DirectoryValue",),
    (DIRECTORY, "impl DirectoryValue", "fn decode(key: DirectoryKey<'_>, bytes: &[u8], generation: u64) -> Result<Self, CoreError>"):
        ("", "impl DirectoryValue",),
    (DIRECTORY, "impl DirectoryPageRef", "fn validate(self) -> Result<(), CoreError>"):
        ("pub ( crate )", "impl DirectoryPageRef",),
    (DIRECTORY, "macro_rules! forward_directory_backend"):
        ("",),
    (DIRECTORY, "impl DirectoryPageRef", "fn decode(bytes: &[u8]) -> Result<Self, CoreError>"):
        ("", "impl DirectoryPageRef",),
    (DIRECTORY, "fn header(bytes: &[u8], offsets: u64) -> Self"):
        ("", "impl PageInfo",),
    (DIRECTORY, "fn page_entry(bytes: &[u8], at: usize, used: usize) -> Result<(Entry<'_>, usize), CoreError>"):
        ("",),
    (DIRECTORY, "fn validate_entries(bytes: &[u8], root: DirectoryRoot) -> Result<PageInfo, CoreError>"):
        ("# [ cfg ( any ( test , feature = \"test-utils\" , not ( feature = \"makoto-directory\" ) ) ) ]",),
    (DIRECTORY, "impl PageInfo", "fn floor_window("):
        ("", "impl PageInfo",),
    (DIRECTORY, "impl PageInfo", "fn entry_offset(self, bytes: &[u8], index: usize) -> Result<usize, CoreError>"):
        ("", "impl PageInfo",),
    (DIRECTORY, "fn check(&self, bytes: &[u8], info: PageInfo) -> Result<(), CoreError>"):
        ("", "impl < const K : usize > BoundsStorage < K >",),
    (DIRECTORY, "fn validate_page("):
        ("",),
    (DIRECTORY, "fn validate_checked_page("):
        ("",),
    (DIRECTORY, "fn validate_resident_page("):
        ("",),
    (DIRECTORY, "fn validate_into("):
        ("",),
    (DIRECTORY, "fn load("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn view<'b, const K: usize>("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn nth_entry("):
        ("",),
<<<<<<< HEAD
    (DIRECTORY, "fn leaf_successor<'a>("):
        ("",),
    (DIRECTORY, "fn floor_child("):
=======
    (DIRECTORY, "fn floor_child(bytes: &[u8],"):
>>>>>>> origin/master
        ("",),
    (DIRECTORY, "fn floor_child(self,"):
        ("", "impl PageInfo",),
    (DIRECTORY, "fn root(root: DirectoryRoot) -> Self"):
        ("", "impl < const K : usize > BoundsStorage < K >",),
    (DIRECTORY, "fn child("):
        ("", "impl < const K : usize > BoundsStorage < K >",),
    (DIRECTORY, "fn child_at("):
        ("", "impl < const K : usize > BoundsStorage < K >",),
    (DIRECTORY, "fn try_child_at("):
        ("", "impl < const K : usize > BoundsStorage < K >",),
    (DIRECTORY, "fn get_in("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn record(&self"):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn record_at("):
        ("# [ cfg ( feature = \"makoto-directory\" ) ]", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "pub(crate) fn previous("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn with_previous_leaf<T>("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "fn with_floor_leaf<T>("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "pub(crate) fn next("):
        ("", "impl < ' a > DirectoryReader < ' a >",),
    (DIRECTORY, "pub(crate) struct DirectoryKey<'a> {"):
        ("# [ derive ( Clone , Copy , Debug , PartialEq , Eq ) ]",),
    (DIRECTORY, "mod bench;"):
        ("# [ cfg ( all ( not ( test ) , feature = \"test-utils\" , feature = \"makoto-directory\" ) ) ] # [ path = \"directory_bench.rs\" ] pub",),
    (DIRECTORY, "mod leaf;"):
        ("# [ path = \"directory_leaf.rs\" ]",),
    (DIRECTORY, "mod forward;"):
        ("# [ path = \"directory_forward.rs\" ]",),
    (DIRECTORY, "mod makoto;"):
        ("# [ cfg ( feature = \"makoto-directory\" ) ] # [ path = \"directory_makoto.rs\" ]",),
    (DIRECTORY, "mod ordinal;"):
        ("# [ path = \"directory_ordinal.rs\" ]",),
    (DIRECTORY, "mod point;"):
        ("# [ path = \"directory_point.rs\" ]",),
    (DIRECTORY, "mod makoto_pages {"):
        ("# [ cfg ( feature = \"makoto-directory\" ) ]", "# [ cfg ( test ) ] mod tests",),
    (CORE, "const MAX_TABLE_BYTES: usize = 1024;"):
        ("pub",),
    (CORE, "const MAX_KEY_BYTES: usize = 4096;"):
        ("pub",),
    (CORE, "const MAX_VALUE_BYTES: usize = 40 << 20;"):
        ("pub",),
    (SEGMENT, "const SEGMENT_BYTES: u64 = 64 << 20;"):
        ("pub ( crate )",),
    (SEGMENT, "const SEGMENT_HEADER_BYTES: u64 = 64;"):
        ("pub ( crate )",),
    (SEGMENT, "const RECORD_HEADER_BYTES: usize = 36;"):
        ("pub ( crate )",),
    (SEGMENT, "const PUT_PREFIX_BYTES: usize = 16;"):
        ("",),
    (SEGMENT, "fn le_u16(src: &[u8]) -> u16"):
        ("pub ( crate )",),
    (SEGMENT, "fn le_u32(src: &[u8]) -> u32"):
        ("pub ( crate )",),
    (SEGMENT, "fn le_u64(src: &[u8]) -> u64"):
        ("pub ( crate )",),
    (SEGMENT, "impl ValueLocation", "fn validate(&self) -> Result<(), CoreError>"):
        ("pub ( crate )", "impl ValueLocation",),
    (POINT, "pub(crate) fn new("):
        ("", "impl PreparedDirectory",),
    (POINT, "pub(crate) fn get("):
        ("", "impl PreparedDirectory",),
    (POINT, "const PAIR_KEY_BYTES: usize = 1024;"):
        ("",),
    (POINT, "type PairBounds = BoundsStorage<PAIR_KEY_BYTES>;"):
        ("",),
    (POINT, "const _: () = assert!("):
        ("",),
    (POINT, "pub(crate) fn get_row("):
        ("", "impl DirectoryReader < ' _ >",),
    (POINT, "fn try_get_row_pair("):
        ("", "impl DirectoryReader < ' _ >",),
    (POINT, "pub(super) fn lookup_leaf("):
        ("",),
    (ORDINAL, "pub(crate) fn at_ordinal("):
        ("", "impl DirectoryReader < ' _ >",),
    (ORDINAL, "pub(crate) fn ordinal_after("):
        ("", "impl DirectoryReader < ' _ >",),
    (LEAF, "pub(crate) fn leaf_after("):
        ("", "impl DirectoryReader < ' _ >",),
    (CRATE, "mod core;"):
        ("pub",),
    (CRATE, "mod directory;"):
        ("pub ( crate )",),
    (CRATE, "mod paired_bench;"):
        ("# [ cfg ( all ( not ( test ) , feature = \"test-utils\" , feature = \"makoto-directory\" ) ) ]",),
    (CRATE, "mod segment;"):
        ("pub ( crate )",),
}

# What the names in these files refer to: their top-level imports, by digest.
IMPORTS = {
<<<<<<< HEAD
    DIRECTORY: "0314a0ca52f02d6a",
    FORWARD: "5a4d9e04e013c201",
=======
    DIRECTORY: "74da7d8c579432f3",
    POINT: "5a4d9e04e013c201",
>>>>>>> origin/master
    ORDINAL: "5a4d9e04e013c201",
    LEAF: "5a4d9e04e013c201",
    SEGMENT: "7ae75d9140654cd5",
}

# Rust functions that call the binding, by the digest of their bodies. The
# feature must leave their errors, their order and their accounting alone.
CALLERS = {
    (DIRECTORY, "fn validate_page("): "b430b2568130570a",
    (DIRECTORY, "fn validate_checked_page("): "dea129f203a02579",
    (DIRECTORY, "fn validate_resident_page("): "bcf5265e90c4f96e",
    (DIRECTORY, "fn validate_into("): "425bddbd33d57b89",
    (DIRECTORY, "fn load("): "0fafbafc275b8f06",
    (DIRECTORY, "fn view<'b, const K: usize>("): "3c9bfe2c5ac54285",
    (DIRECTORY, "fn nth_entry("): "6e3a782bf08a3a45",
<<<<<<< HEAD
    (DIRECTORY, "fn leaf_successor<'a>("): "83feed74eb443c9b",
    (DIRECTORY, "fn floor_child("): "795d114c5949317b",
    (DIRECTORY, "fn child_at("): "fe50913a10b91846",
    (DIRECTORY, "fn get_in("): "389c24e38e077e92",
    (DIRECTORY, "fn record(&self"): "43955a66f4a3586d",
    (DIRECTORY, "fn record_at("): "126cc17f3233725d",
    (DIRECTORY, "pub(crate) fn previous("): "967727806563acfd",
    (DIRECTORY, "fn with_previous_leaf<T>("): "93728eadb38abf7e",
    (DIRECTORY, "pub(crate) fn next("): "41899ecfbd78b852",
=======
    # Successor search defaults to child zero. Point and predecessor
    # traversal must preserve no-floor and the requested exclusivity.
    (DIRECTORY, "fn floor_child(bytes: &[u8],"): "795d114c5949317b",
    (DIRECTORY, "fn floor_child(self,"): "0bbea1d23bbd1c7c",
    (DIRECTORY, "fn root(root: DirectoryRoot) -> Self"): "2785b08d9b605b01",
    (DIRECTORY, "fn child("): "beef6f6338bd1a85",
    (DIRECTORY, "fn child_at("): "e4082fecef4236e0",
    (DIRECTORY, "fn try_child_at("): "3257258e764c6f1f",
    (DIRECTORY, "fn get_in("): "8a37c9c5f152a7c3",
    (DIRECTORY, "fn record(&self"): "43955a66f4a3586d",
    (DIRECTORY, "fn record_at("): "126cc17f3233725d",
    (DIRECTORY, "pub(crate) fn previous("): "967727806563acfd",
    (DIRECTORY, "fn with_previous_leaf<T>("): "3c8010a6f6af35a6",
    (DIRECTORY, "fn with_floor_leaf<T>("): "d3e9186468864e59",
    (DIRECTORY, "pub(crate) fn next("): "257b427858a5e1cc",
    (POINT, "pub(crate) fn new("): "993e6e756887bab6",
    (POINT, "pub(crate) fn get("): "57b73e57a4e8392e",
    (POINT, "pub(crate) fn get_row("): "fe3621bd332e38d4",
    (POINT, "fn try_get_row_pair("): "9e13db02dcd08fc2",
    (POINT, "pub(super) fn lookup_leaf("): "a29e17ced02f6f9d",
>>>>>>> origin/master
    (ORDINAL, "pub(crate) fn at_ordinal("): "ecb5a6e9e333d885",
    (ORDINAL, "pub(crate) fn ordinal_after("): "5eb83cb6c7cab626",
    (LEAF, "pub(crate) fn leaf_after("): "a6650407cc83c1b8",
}

# The files of the binding, its tests and its benchmarks, by the digest of their
# tokens.
FILES = {
    BINDING: "6f79e6dae03807fe",
    SHADOW: "4f9ddacfbe70ec10",
    TESTS: "8b3a38879c29a6ec",
    BUILD: "6032b1dd85ff2908",
    BENCHMARKS: "5b583954e0aad3f1",
    HARNESS: "4400a70c82f35159",
    RUNNER: "ac2d932e59358562",
}
TEST_NAMES = (
    "random_pages_validate_and_search_like_the_reference",
    "corrupted_pages_fail_like_the_reference",
    "searches_on_damaged_pages_stay_in_bounds",
    "slices_of_other_lengths_fail_like_the_reference",
    "child_counts_overflow_like_the_reference",
    "reader_operations_match_the_reference_on_intact_and_corrupted_trees",
)

# The pages in the examples of the specification.
PAGES = {
    "LEAF_PAGE": (
        "4b4153554d492d4b56444952303030320200000007070707070707070707070707070707030000000000000000000100"
        "660000000100000000000000000000000100000000610300000000000000000000000000000000000000000000000000"
        "000000000000"
    ),
    "BRANCH_PAGE": (
        "4b4153554d492d4b56444952303030320200000007070707070707070707070707070707030000000000000001000100"
        "7e0000000500000000000000000000000100000000610100000000000000000000000000000000000000000000000000"
        "000000000000000000000000000000000000000000000500000000000000"
    ),
}

# The specification in order. Each definition names the Lean definition that
# transcribes it, and each export the theorem about its contract. Only a review
# establishes that they agree.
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
    ("Source.word", """
        pub spec fn word_at(s: Seq<u8>, i: int) -> int {
            quad_at(s, i) + 4294967296 * quad_at(s, i + 4)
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
    ("Source.same", """
        pub spec fn same(s: Seq<u8>, a: int, t: Seq<u8>, b: int, n: int) -> bool {
            order(s, a, t, b, n, 1) == 1
        }
    """),
    ("Source.peek", """
        pub spec fn peek(s: Seq<u8>, i: int, end: int) -> int {
            if i < end { byte(s, i) } else { 0 }
        }
    """),
    ("Source.cont", """
        pub spec fn cont(b: int) -> bool {
            128 <= b && b <= 191
        }
    """),
    ("Source.shape", """
        pub spec fn shape(a: int, b: int, c: int, d: int) -> int {
            if a < 128 {
                1
            } else if a < 194 || a > 244 || !cont(b) {
                0
            } else if a < 224 {
                2
            } else if !cont(c) {
                0
            } else if a < 240 {
                if a == 224 && b < 160 || a == 237 && b >= 160 { 0 } else { 3 }
            } else if !cont(d) {
                0
            } else {
                if a == 240 && b < 144 || a == 244 && b >= 144 { 0 } else { 4 }
            }
        }
    """),
    ("Source.scalar", """
        pub spec fn scalar(s: Seq<u8>, i: int, end: int) -> int {
            shape(peek(s, i, end), peek(s, i + 1, end), peek(s, i + 2, end), peek(s, i + 3, end))
        }
    """),
    ("Source.utf8", """
        pub spec fn utf8(s: Seq<u8>, at: int, end: int) -> bool
            decreases end - at
        {
            if at >= end {
                true
            } else if scalar(s, at, end) <= 0 {
                false
            } else {
                utf8(s, at + scalar(s, at, end), end)
            }
        }
    """),
    ("Source.keyEnd", """
        pub spec fn key_end(s: Seq<u8>, at: int) -> int {
            at + 5 + half_at(s, at) + half_at(s, at + 2)
        }
    """),
    ("Source.keyRank", """
        pub spec fn key_rank(
            s: Seq<u8>,
            x: int,
            t: Seq<u8>,
            y: int,
            yn: int,
            r: Seq<u8>,
            z: int,
            zn: int,
            kind: int,
        ) -> int {
            if rank(s, x + 5, half_at(s, x), t, y, yn) != 1 {
                rank(s, x + 5, half_at(s, x), t, y, yn)
            } else if byte(s, x + 4) < kind {
                0
            } else if byte(s, x + 4) > kind {
                2
            } else {
                rank(s, x + 5 + half_at(s, x), half_at(s, x + 2), r, z, zn)
            }
        }
    """),
    ("Source.rises", """
        pub spec fn rises(s: Seq<u8>, x: int, y: int) -> bool {
            key_rank(
                s,
                x,
                s,
                y + 5,
                half_at(s, y),
                s,
                y + 5 + half_at(s, y),
                half_at(s, y + 2),
                byte(s, y + 4),
            )
                == 0
        }
    """),
    ("Source.keyStatus", """
        pub spec fn key_status(s: Seq<u8>, used: int, at: int) -> int {
            if at + 5 > used {
                4
            } else if key_end(s, at) > used {
                5
            } else if half_at(s, at) < 1 || half_at(s, at) > 1024 || half_at(s, at + 2) > 4096 {
                5
            } else if byte(s, at + 4) > 1 {
                5
            } else if byte(s, at + 4) == 0 && half_at(s, at + 2) != 0 {
                5
            } else if !utf8(s, at + 5, at + 5 + half_at(s, at)) {
                6
            } else {
                0
            }
        }
    """),
    ("Source.valueStatus", """
        pub spec fn value_status(s: Seq<u8>, v: int, kind: int, generation: int) -> int {
            if kind == 0 && (word_at(s, v + 8) != 0 || word_at(s, v + 16) != 0 || word_at(s, v + 24) != 0) {
                9
            } else if kind != 0
                && (word_at(s, v + 8) == 0
                    || quad_at(s, v + 24) > 41943040
                    || word_at(s, v + 16) < 116
                    || word_at(s, v + 16) + quad_at(s, v + 24) > 67108864) {
                10
            } else if word_at(s, v) == 0 || word_at(s, v) > generation {
                11
            } else {
                0
            }
        }
    """),
    ("Source.childStatus", """
        pub spec fn child_status(s: Seq<u8>, v: int, total: int) -> int {
            if word_at(s, v) == 0
                || word_at(s, v) == 18446744073709551615
                || word_at(s, v + 8) == 18446744073709551615 {
                12
            } else if word_at(s, v + 48) == 0 {
                13
            } else if total + word_at(s, v + 48) > 18446744073709551615 {
                14
            } else {
                0
            }
        }
    """),
    ("Source.width", """
        pub spec fn width(leaf: bool) -> int {
            if leaf { 32 } else { 56 }
        }
    """),
    ("Source.next", """
        pub spec fn next_at(s: Seq<u8>, leaf: bool, at: int) -> int {
            key_end(s, at) + width(leaf)
        }
    """),
    ("Source.bodyStatus", """
        pub spec fn body_status(
            s: Seq<u8>,
            used: int,
            leaf: bool,
            generation: int,
            at: int,
            prior: int,
            total: int,
        ) -> int {
            if next_at(s, leaf, at) > used {
                7
            } else if prior != 0 && !rises(s, prior, at) {
                8
            } else if leaf {
                value_status(s, key_end(s, at), byte(s, at + 4), generation)
            } else {
                child_status(s, key_end(s, at), total)
            }
        }
    """),
    ("Source.counted", """
        pub spec fn counted(s: Seq<u8>, leaf: bool, at: int) -> int {
            if leaf { 1 } else { word_at(s, key_end(s, at) + 48) }
        }
    """),
    ("Source.walk", """
        pub spec fn walk(
            s: Seq<u8>,
            used: int,
            leaf: bool,
            generation: int,
            entries: int,
            at: int,
            left: int,
            prior: int,
            total: int,
        ) -> int
            decreases left
        {
            if left <= 0 {
                if at != used || total != entries { 15 } else { 0 }
            } else if key_status(s, used, at) != 0 {
                key_status(s, used, at)
            } else if body_status(s, used, leaf, generation, at, prior, total) != 0 {
                body_status(s, used, leaf, generation, at, prior, total)
            } else {
                walk(
                    s,
                    used,
                    leaf,
                    generation,
                    entries,
                    next_at(s, leaf, at),
                    left - 1,
                    at,
                    total + counted(s, leaf, at),
                )
            }
        }
    """),
    ("Source.clear", """
        pub spec fn clear(s: Seq<u8>, from: int) -> bool
            requires 0 <= from
        {
            forall |j in from..s.len()| s[j] == 0
        }
    """),
    ("Source.headed", """
        pub spec fn headed(s: Seq<u8>, group: Seq<u8>) -> bool {
            word_at(s, 0) == 5417066523289403723
                && word_at(s, 8) == 3616443484875605078
                && quad_at(s, 16) == 2
                && same(s, 20, group, 0, 16)
                && byte(s, 45) == 0
                && quad_at(s, 60) == 0
        }
    """),
    ("Source.bounded", """
        pub spec fn bounded(s: Seq<u8>, ceiling: int) -> bool {
            0 < word_at(s, 36)
                && word_at(s, 36) <= ceiling
                && byte(s, 44) < 48
                && half_at(s, 46) != 0
                && 64 <= quad_at(s, 48)
                && quad_at(s, 48) <= s.len()
                && clear(s, quad_at(s, 48))
        }
    """),
    ("Source.entriesStatus", """
        pub spec fn entries_status(s: Seq<u8>) -> int {
            walk(
                s,
                quad_at(s, 48),
                byte(s, 44) == 0,
                word_at(s, 36),
                word_at(s, 52),
                64,
                half_at(s, 46),
                0,
                0,
            )
        }
    """),
    ("Source.pageStatus", """
        pub spec fn page_status(s: Seq<u8>, group: Seq<u8>, ceiling: int) -> int {
            if !headed(s, group) { 2 } else if !bounded(s, ceiling) { 3 } else { entries_status(s) }
        }
    """),
    ("Source.entryAt", """
        pub spec fn entry_at(s: Seq<u8>, leaf: bool, index: int) -> int
            decreases index
        {
            if index <= 0 { 64 } else { next_at(s, leaf, entry_at(s, leaf, index - 1)) }
        }
    """),
    ("Source.samples", """
        pub spec fn samples(s: Seq<u8>, leaf: bool, count: int) -> int {
            entry_at(s, leaf, count - 1)
                + 65536 * entry_at(s, leaf, count / 4)
                + 4294967296 * entry_at(s, leaf, count / 2)
                + 281474976710656 * entry_at(s, leaf, 3 * count / 4)
        }
    """),
    ("validators_agree", """
        pub fn validate(page: &[u8], group: &[u8; 16], ceiling: u64) -> u64
            ensures page.len() < 64 || page.len() > 16384 ==> result == 1
            ensures 64 <= page.len()
                && page.len() <= 16384
                && page_status(page@, group@, ceiling as int) != 0
                ==> result == page_status(page@, group@, ceiling as int)
            ensures 64 <= page.len()
                && page.len() <= 16384
                && page_status(page@, group@, ceiling as int) == 0
                ==> result == samples(page@, byte(page@, 44) == 0, half_at(page@, 46)) && result >= 64;
        example validate(
            LEAF_PAGE,
            [7; 16],
            3,
        ) == 18014673391583296;
        example validate([0u8; 64], [7; 16], 3) == 2;
        example validate([0u8; 64], [7; 16], 3) != 3;
        example validate([0u8; 63], [7; 16], 3) == 1;
    """),
    ("Source.fits", """
        pub spec fn fits(s: Seq<u8>, used: int, leaf: bool, at: int) -> bool {
            at + 5 <= used && next_at(s, leaf, at) <= used
        }
    """),
    ("Source.sought", """
        pub spec fn sought(s: Seq<u8>, at: int, t: Seq<u8>, r: Seq<u8>, kind: int) -> int {
            key_rank(s, at, t, 0, t.len(), r, 0, r.len(), kind)
        }
    """),
    ("Source.place", """
        pub spec fn place(at: int, index: int) -> int {
            at + 65536 * index
        }
    """),
    ("Source.scan", """
        pub spec fn scan(
            s: Seq<u8>,
            used: int,
            leaf: bool,
            at: int,
            index: int,
            stop: int,
            t: Seq<u8>,
            r: Seq<u8>,
            kind: int,
            limit: int,
            best: int,
        ) -> int
            decreases stop - index
        {
            if index >= stop {
                best
            } else if !fits(s, used, leaf, at) {
                1
            } else if sought(s, at, t, r, kind) >= limit {
                best
            } else if sought(s, at, t, r, kind) == 1 {
                place(at, index) + 4294967296
            } else {
                scan(
                    s,
                    used,
                    leaf,
                    next_at(s, leaf, at),
                    index + 1,
                    stop,
                    t,
                    r,
                    kind,
                    limit,
                    place(at, index),
                )
            }
        }
    """),
    ("Source.narrow", """
        pub spec fn narrow(
            s: Seq<u8>,
            used: int,
            leaf: bool,
            low: int,
            low_at: int,
            split: int,
            split_at: int,
            high: int,
            t: Seq<u8>,
            r: Seq<u8>,
            kind: int,
            limit: int,
        ) -> int {
            if !fits(s, used, leaf, split_at) {
                1
            } else if sought(s, split_at, t, r, kind) < limit {
                scan(s, used, leaf, split_at, split, high, t, r, kind, limit, 0)
            } else {
                scan(s, used, leaf, low_at, low, split, t, r, kind, limit, 0)
            }
        }
    """),
    ("Source.sample", """
        pub spec fn sample(sampled: int, k: int) -> int {
            if k == 0 {
                sampled % 65536
            } else if k == 1 {
                sampled / 65536 % 65536
            } else if k == 2 {
                sampled / 4294967296 % 65536
            } else {
                sampled / 281474976710656 % 65536
            }
        }
    """),
    ("Source.seek", """
        pub spec fn seek(
            s: Seq<u8>,
            sampled: int,
            t: Seq<u8>,
            r: Seq<u8>,
            kind: int,
            limit: int,
            used: int,
            leaf: bool,
            count: int,
        ) -> int {
            if kind == 0 || count < 16 {
                scan(s, used, leaf, 64, 0, count, t, r, kind, limit, 0)
            } else if !fits(s, used, leaf, sample(sampled, 2)) {
                1
            } else if sought(s, sample(sampled, 2), t, r, kind) < limit {
                narrow(
                    s,
                    used,
                    leaf,
                    count / 2,
                    sample(sampled, 2),
                    3 * count / 4,
                    sample(sampled, 3),
                    count,
                    t,
                    r,
                    kind,
                    limit,
                )
            } else {
                narrow(s, used, leaf, 0, 64, count / 4, sample(sampled, 1), count / 2, t, r, kind, limit)
            }
        }
    """),
    (None, """
        pub spec fn framed(s: Seq<u8>) -> bool {
            64 <= s.len() && s.len() <= 16384 && quad_at(s, 48) <= s.len()
        }
    """),
    (None, """
        pub spec fn readable(s: Seq<u8>, t: Seq<u8>, r: Seq<u8>) -> bool {
            framed(s) && t.len() <= 16384 && r.len() <= 16384
        }
    """),
    ("floors_agree", """
        pub fn floor(page: &[u8], sampled: u64, table: &[u8], row: &[u8], kind: u8, exclusive: bool) -> u64
            ensures !readable(page@, table@, row@) ==> result == 1
            ensures readable(page@, table@, row@)
                ==> result
                    == seek(
                        page@,
                        sampled as int,
                        table@,
                        row@,
                        kind as int,
                        if exclusive { 1 } else { 2 },
                        quad_at(page@, 48),
                        byte(page@, 44) == 0,
                        half_at(page@, 46),
                    );
        example floor(
            LEAF_PAGE,
            18014673391583296,
            [97],
            [],
            0,
            false,
        ) == 4294967360;
        example floor([0u8; 64], 64, [97], [], 0, false) == 0;
        example floor([0u8; 64], 64, [97], [], 0, false) != 64;
    """),
    ("Source.hop", """
        pub spec fn hop(s: Seq<u8>, used: int, leaf: bool, at: int, left: int) -> int
            decreases left
        {
            if left <= 0 {
                at
            } else if !fits(s, used, leaf, at) {
                1
            } else {
                hop(s, used, leaf, next_at(s, leaf, at), left - 1)
            }
        }
    """),
    ("Source.nthAt", """
        pub spec fn nth_at(s: Seq<u8>, sampled: int, index: int, used: int, leaf: bool, count: int) -> int {
            if index >= count {
                0
            } else if index == 0 {
                64
            } else if index == count - 1 {
                sample(sampled, 0)
            } else if index >= 3 * count / 4 {
                hop(s, used, leaf, sample(sampled, 3), index - 3 * count / 4)
            } else if index >= count / 2 {
                hop(s, used, leaf, sample(sampled, 2), index - count / 2)
            } else if index >= count / 4 {
                hop(s, used, leaf, sample(sampled, 1), index - count / 4)
            } else {
                hop(s, used, leaf, 64, index)
            }
        }
    """),
    ("nth_finds", """
        pub fn nth(page: &[u8], sampled: u64, index: u64) -> u64
            ensures !framed(page@) ==> result == 1
            ensures framed(page@)
                ==> result
                    == nth_at(
                        page@,
                        sampled as int,
                        index as int,
                        quad_at(page@, 48),
                        byte(page@, 44) == 0,
                        half_at(page@, 46),
                    );
        example nth([0u8; 64], 64, 0) == 0;
        example nth([0u8; 63], 64, 0) == 1;
        example nth([0u8; 64], 64, 0) != 64;
    """),
    ("Source.choose", """
        pub spec fn choose(s: Seq<u8>, used: int, at: int, index: int, stop: int, ordinal: int) -> int
            decreases stop - index
        {
            if index >= stop {
                0
            } else if !fits(s, used, false, at) {
                1
            } else if ordinal < counted(s, false, at) {
                place(at, index)
            } else {
                choose(s, used, next_at(s, false, at), index + 1, stop, ordinal - counted(s, false, at))
            }
        }
    """),
    ("Source.inner", """
        pub spec fn inner(s: Seq<u8>, used: int, at: int, index: int, stop: int, ordinal: int) -> int
            decreases stop - index
        {
            if index >= stop {
                ordinal
            } else if !fits(s, used, false, at) {
                ordinal
            } else if ordinal < counted(s, false, at) {
                ordinal
            } else {
                inner(s, used, next_at(s, false, at), index + 1, stop, ordinal - counted(s, false, at))
            }
        }
    """),
    ("picks_agree", """
        pub fn pick(page: &[u8], ordinal: &mut u64) -> u64
            ensures !framed(page@) ==> result == 1 && ordinal == old(ordinal)
            ensures framed(page@)
                ==> result
                    == choose(page@, quad_at(page@, 48), 64, 0, half_at(page@, 46), old(ordinal) as int)
            ensures framed(page@)
                ==> ordinal
                    == inner(page@, quad_at(page@, 48), 64, 0, half_at(page@, 46), old(ordinal) as int);
        example pick(
            BRANCH_PAGE,
            4 => 4,
        ) == 64;
        example pick([0u8; 64], 4 => 4) == 0;
        example pick([0u8; 64], 4 => 4) != 64;
    """),
    ("Source.tally", """
        pub spec fn tally(s: Seq<u8>, used: int, at: int, left: int, total: int) -> int
            decreases left
        {
            if left <= 0 {
                total
            } else if !fits(s, used, false, at) {
                18446744073709551615
            } else if total + counted(s, false, at) >= 18446744073709551615 {
                18446744073709551615
            } else {
                tally(s, used, next_at(s, false, at), left - 1, total + counted(s, false, at))
            }
        }
    """),
    ("preceding_sums", """
        pub fn preceding(page: &[u8], index: u64) -> u64
            ensures !framed(page@) || index > half_at(page@, 46) ==> result == 18446744073709551615
            ensures framed(page@) && index <= half_at(page@, 46)
                ==> result == tally(page@, quad_at(page@, 48), 64, index as int, 0);
        example preceding([0u8; 64], 0) == 0;
        example preceding([0u8; 64], 1) == 18446744073709551615;
        example preceding([0u8; 64], 0) != 1;
    """),
    ("Source.whole", """
        pub spec fn whole(k: Seq<u8>) -> bool {
            k.len() >= 5 && key_end(k, 0) == k.len()
        }
    """),
    ("Source.equals", """
        pub spec fn equals(s: Seq<u8>, at: int, k: Seq<u8>) -> bool {
            at + k.len() <= s.len() && same(s, at, k, 0, k.len())
        }
    """),
    ("Source.below", """
        pub spec fn below(s: Seq<u8>, at: int, k: Seq<u8>) -> bool {
            key_rank(s, at, k, 5, half_at(k, 0), k, 5 + half_at(k, 0), half_at(k, 2), byte(k, 4)) == 0
        }
    """),
    ("Source.rangeStatus", """
        pub spec fn range_status(
            s: Seq<u8>,
            last: int,
            lower: Seq<u8>,
            upper: Seq<u8>,
            used: int,
            leaf: bool,
        ) -> int {
            if lower.len() != 0 && !whole(lower) {
                1
            } else if lower.len() != 0 && !equals(s, 64, lower) {
                16
            } else if upper.len() != 0 && (!whole(upper) || !fits(s, used, leaf, last)) {
                1
            } else if upper.len() != 0 && !below(s, last, upper) {
                17
            } else {
                0
            }
        }
    """),
    ("ranges_agree", """
        pub fn within(page: &[u8], sampled: u64, lower: &[u8], upper: &[u8]) -> u64
            ensures !readable(page@, lower@, upper@) ==> result == 1
            ensures readable(page@, lower@, upper@)
                ==> result
                    == range_status(
                        page@,
                        sample(sampled as int, 0),
                        lower@,
                        upper@,
                        quad_at(page@, 48),
                        byte(page@, 44) == 0,
                    );
        example within([0u8; 64], 64, [], []) == 0;
        example within([0u8; 64], 64, [1, 0, 0, 0, 0, 97], []) == 16;
        example within([0u8; 64], 64, [], [1, 0, 0, 0, 0, 99]) == 1;
        example within([0u8; 64], 64, [1, 0, 0, 0, 0, 97], []) != 0;
    """),
)

# Every Makoto function from its name to the end of its body, by digest.
FUNCTIONS = {
    "half": "523afa53f6f57fe9",
    "quad": "cfef338395eba1df",
    "word": "1460652c3c15d6b2",
    "lengths": "532728addf18e49d",
    "continues": "13efcdfb830781c1",
    "character": "7e9250a707c16709",
    "text": "761197e3d779bd98",
    "equal": "752b9d087ce29fa9",
    "sort": "5455263e197ba3c0",
    "compare": "1c341e9e959e8f49",
    "starts": "f6320dd42285fd7a",
    "empty": "a12952a152b0e359",
    "value": "184390b4e802357a",
    "child": "541594e8bc8c80e1",
    "key": "550e82bccfe11108",
    "follows": "e953047f58ed499e",
    "body": "629f0755320056a6",
    "entries": "ed81c237e96c91ca",
    "inspect": "b2b1d81752724d0d",
    "limits": "9b7f72890fc0f5be",
    "meet": "2c99fac83cd67399",
    "find": "50f895ae0f3a23d7",
    "look": "2feca69e6ae39f3a",
    "offset": "1039f8b40cc6059d",
    "resume": "1ba48f9c38861ba5",
    "part": "d2b992ca44f525b4",
    "search": "bc460aa2e845976b",
    "after": "b0b2d55a842d3b44",
    "below_child": "6f5ff08c160a2e2e",
    "skip": "acc10d95bbaeafc0",
    "position": "596cca42d3c87d9a",
    "complete": "6a70da0185734fe8",
    "under": "2d673e137b7e88fa",
    "opens": "0e2ff6345ff53a82",
    "closes": "9e0651c86d914fd4",
    "range": "25d585f335966070",
    "validate": "d6097283adaec0cb",
    "floor": "ac2876b043711527",
    "nth": "daaa1a0502af9494",
    "pick": "fdc95c515378ef15",
    "preceding": "484ba1f6c53caf10",
    "within": "6d8c7bc1d716533b",
}

# One regeneration run proved these sources and emitted this file. After an
# intended change run crates/kasumi-kv/makoto/regenerate.py, then review and pin
# again. Sources are digested as tokens, so their comments may change.
SOURCES = {
    MANIFEST: "e9645466a9fe476f",
    MAKOTO: "e29628056de76221",
    SPEC: "f101d7c4a7a29df5",
    PROOF: "dc4660f7f0e92f1e",
}
GENERATED = "d81a63465d2089d99c538e2370e86e2618f0e2aa3fc23c5c9e831ff8f8ae65ba"

# What regenerate.py checks, and what it takes from the script of kasumi-query.
REGENERATION = {
    "imports": "74b85d7e67b7de37",
    "HERE": "e75c3ffd7dc77159",
    "QUERY": "77ce91704a8d0368",
    "OUTPUT": "6ee2b42ecf334b90",
    "BYTES": "5ef69d4a778fa657",
    "GROUP": "ccf8a660899ff1e1",
    "LAYOUTS": "51e6cb8786f3142b",
    "SLICE": "6bee32c5bc5bdcaf",
    "EXPORTS": "65954962f5b67c07",
    "MUTATIONS": "4c867351e83316e5",
    "query_script": "dd2760e98a2ad2eb",
    "reject_example": "d33a93fd4d097f79",
    "regenerate": "ca0e69ff9c286d0e",
    "main": "00c2166a146f8128",
    "main guard": "de9dfcd24a21366f",
}
# The proof modules in the order of their imports, with the digest of each
# definition and of the statement of each theorem that the audit requires.
STATEMENTS = {
    "DirectoryPageBytes": {
        "mark": "8c1f6e37064c4ee4",
        "rank_eq": "a89e8ee6d5989f25",
        "utf8_iff": "fefa9eb4fec5ecd0",
    },
    "DirectoryPageEntry": {
        "keyAt": "59aeada8d5b47064",
        "keyOf": "3959f222f02b676e",
        "KeyOk": "b03085efe71504fe",
        "keyStatus_zero": "9e654044b90cc51e",
        "keyRank_eq": "09f20385f823bbfc",
        "Key.compare_eq": "e146fa7e4b2b0c1c",
        "rowBefore": "f7044c8b46163444",
        "Key.compare_lt": "4a3039f6425272d3",
        "Key.trans": "9a1631e3e8a73ace",
    },
    "DirectoryPage": {
        "previous": "d66334019962c81d",
        "step": "97c313e1a31e62ab",
        "status": "d0080fb6c16a8cd9",
        "pack": "1599a535f3a901fa",
        "result": "d6095042bcf38674",
        "Header": "0b1548a264e70507",
        "validators_agree": "03c3f49cb2c48e76",
    },
    "DirectoryPageAccepted": {
        "isLeaf": "3d940a706dd71a9c",
        "count": "39afc43ac3cba16d",
        "used": "893f93bf900e9c8b",
        "start": "cc08f22028ee27b2",
        "keyNo": "eb1ad6017d516364",
        "below'": "fb8d989faad46a7d",
        "Accepted": "874d30cb5390fc79",
        "accepted": "c75111b4fa775837",
        "Accepted.increasing": "12c9ea26049da9af",
    },
    "DirectoryPageSearch": {
        "Before": "cf390bb6a22e7c6e",
        "limit": "7a65802710f5eaf7",
        "hit": "4da5547544fbef81",
        "floor_finds": "b18923104a822a37",
        "floor_linear": "d23ca695201cd2a4",
        "nth_finds": "4bb67b6a9f054fbf",
    },
    "DirectoryPageRank": {
        "pick_finds": "4e1ad2360cb45211",
        "preceding_sums": "1cac27ede106ddcb",
        "Tree": "3894af4eaa84c1fd",
        "Tree.keys": "4ca49ba74f489f1a",
        "Tree.Sound": "27173be33ac9cd04",
        "Tree.atOrdinal": "99749cf371804898",
        "ordinal_walk": "b718291aec151816",
        "info": "0494af0b93fb7902",
        "packFound": "d36a3fe7dfe23de5",
        "hitRust": "02415c2726c746d2",
        "floors_agree": "457ce8cf09bfe4f3",
        "picks_agree": "bf72f1239e3f305e",
    },
    "DirectoryPageRange": {
        "Bound": "d8f655ac9a6944d3",
        "entry_bound": "034e69b05c94e788",
        "packRange": "4edd8de0226ccab3",
        "ranges_agree": "76e7878973f65623",
    },
}


def text(relative):
    return makoto_package.text_of(relative)


def read(relative):
    return tokens(text(relative))


def listed():
    return makoto_package.files()


# The callers of the binding by the rule in verification/lean/README.md, besides
# those in CALLERS above: every function that decides whether a page is validated
# or that names the binding, and the code through which results pass on. These
# are the type of an accepted page, the stored offsets of its samples in the
# cache, the arithmetic on found positions and the bounds of a child.
RECEIVERS = {
    (DIRECTORY, "DirectoryRoot::validate"): "260c89dc83b45903",
    (DIRECTORY, "page_digest"): "c7834b661e105c31",
    (DIRECTORY, "DirectoryKey::encoded_len"): "8c91a42d49ac5601",
    (DIRECTORY, "DirectoryKey::validate"): "3e3986115dc266a2",
    (DIRECTORY, "PageInfo::entry_offset"): "21e792b80de57809",
    (DIRECTORY, "BoundsStorage::root"): "1a4fdd3d03a62a13",
    (DIRECTORY, "BoundsStorage::check"): "851ae2f34b81e294",
    (DIRECTORY, "BoundsStorage::child"): "7cff5c111fac7689",
    (DIRECTORY, "BoundsStorage::child_at"): "4cc28fd4c8249d4f",
    (DIRECTORY, "BoundsStorage::try_child_at"): "8c185c93fe85af0e",
    (DIRECTORY, "fresh_child"): "1b7227bd1b625991",
    (DIRECTORY, "nth_entry"): "db92a32cfd764d2d",
    (DIRECTORY, "floor_child"): "40a7bb67de19629d",
    (DIRECTORY, "PageInfo::floor_child"): "bf159f7fa949c1e6",
    (DIRECTORY, "validate_page"): "d4664550dc66e868",
    (DIRECTORY, "validate_checked_page"): "7d5d95c222b69b3c",
    (DIRECTORY, "validate_entries"): "26617ca101ba3479",
    (DIRECTORY, "validate_resident_page"): "c5ba8e93879a4fa1",
    (DIRECTORY, "validate_into"): "faa2b17feaacfbff",
    (DIRECTORY, "DirectoryBackend::page_check"): "24f5800047b852c2",
    # Shared by &T, Arc<T> and NativeOwnedArc<T>. check_places also checks
    # the entire forwarding macro and all three impls that expand it.
    (DIRECTORY, "page_check"): "926a546e81899d6f",
    (DIRECTORY, "DirectoryReader::load"): "590c9a4ade4161a2",
    (DIRECTORY, "DirectoryReader::view"): "d820e67b9dcd4b46",
    (DIRECTORY, "DirectoryReader::get_in"): "130d5460e82a8a39",
    (DIRECTORY, "DirectoryReader::record_at"): "7e297c0d3569e40d",
    (DIRECTORY, "DirectoryReader::previous"): "c3a72670ca341b3d",
<<<<<<< HEAD
    (DIRECTORY, "DirectoryReader::with_previous_leaf"): "fe9ddbdce688e37a",
    (DIRECTORY, "DirectoryReader::next"): "2b1e9a551287922f",
    (DIRECTORY, "leaf_successor"): "08d48f0b6cbe3aea",
    (FORWARD, "ForwardLeafCursor::new"): "598dc4cf291c596a",
    (FORWARD, "ForwardLeafCursor::next"): "d76ad30f2cf893a0",
    (FORWARD, "ForwardLeaf::load"): "c62e9402999e23d0",
=======
    (DIRECTORY, "DirectoryReader::with_previous_leaf"): "746cd5d85ea79ab5",
    (DIRECTORY, "DirectoryReader::with_floor_leaf"): "6c9cac2906e2264e",
    (DIRECTORY, "DirectoryReader::next"): "73f72bcd94fcab70",
>>>>>>> origin/master
    (ORDINAL, "DirectoryReader::at_ordinal"): "5fcd66e233043661",
    (ORDINAL, "DirectoryReader::ordinal_after"): "3e5886d6f851e15f",
    (LEAF, "DirectoryReader::leaf_after"): "6ca11e752e257195",
    # Both the point cursor and the first path of a batch can reuse a
    # validated page. Pin the lifetime of the samples with the page bytes.
    (POINT, "PreparedDirectory::new"): "a694b20d829aff0d",
    (POINT, "PreparedDirectory::get"): "3f88154bfd51ffe0",
    (POINT, "DirectoryReader::get_row"): "637e6bfb46306d53",
    (POINT, "DirectoryReader::try_get_row_pair"): "66962c9aeb6f9cc5",
    (POINT, "lookup_leaf"): "d9066617f4e6c295",
    (PATHS, "Paths::apply"): "d1982b8fccede890",
    (PATHS, "Paths::plan"): "c3cf90adf030c4dc",
    (PATHS, "Paths::copy"): "ee8bfe9206075c37",
    (PATHS, "Paths::load"): "5c6c14481e393974",
    (PATHS, "Span::check"): "4ff2225a2d9399a8",
    (CACHE, "CachedBytes::validated"): "544c2efb3428469b",
    (CACHE, "CachedBytes::record_validated"): "9630f0feab5051c0",
    (ARENA, "DirectoryArenaBackend::page_check"): "4f14db2c073abdd4",
    (PAGE_CACHE, "CachedDirectoryBackend::read_verified"): "f8f7861ae82ae829",
    (PAGE_CACHE, "CachedDirectoryBackend::page_check"): "9732d84716d7bcf5",
    (PAGE_CACHE, "DirectoryView::lend_page"): "82c1a2b174920c5e",
    (PAGE_CACHE, "DirectoryView::page_check"): "83c80bbd4c977834",
    (REACHABILITY, "DirectoryReader::contains_page_in"): "748df6c6b55de843",
    (REACHABILITY, "DirectoryReader::contains_page_with_workspace"): "0e68b9311dea0f92",
    (WALK, "DirectoryWalker::restore_key"): "52a978ec895603f7",
}
STATEMENTS_OF_CALLERS = {
    (CACHE, ""): "11ef94e876841e72",
    (CACHE, "NativeCache::load"): "b79dc8c07211d7b7",
    (CACHE, "NativeCache::load_if_fits"): "b79dc8c07211d7b7",
    (CACHE, "NativeCache::load_or_read_into"): "b79dc8c07211d7b7",
    (RECENT, "Recent::insert"): "a303765e04b963f2",
    (DIRECTORY, ""): "196f2ccb35aa2280",
    (PACK, "Context::parent"): "ab45940b567cd6c0",
    (PATHS, ""): "e537e8be9e29b36d",
    (PATHS, "DirectoryMutator::try_set_paths"): "d9c6f10fdda94118",
    (UPDATE, "DirectoryMutator::rewrite_leaf"): "f607af833e4ae8d2",
    (UPDATE, "Editor::finish_path"): "6aded2a03973fc98",
    (UPDATE, "Editor::rewrite_leaf_admitted"): "6aded2a03973fc98",
    (WARM, "DiskState::cached_identity_reach_from"): "53bf46e4969d65d1",
    (CRATE, ""): "896bbaea2fddfa21",
}
SCOPES = {
<<<<<<< HEAD
    DIRECTORY: "54dbcffdf2ae100c",
    FORWARD: "9fb75e18c155ea5d",
=======
    DIRECTORY: "83d7ea2c9dedf985",
    POINT: "47d571239c02e992",
>>>>>>> origin/master
    ORDINAL: "3d2416f22ac1a21f",
    LEAF: "e34d43d2c667be6e",
    UPDATE: "a397d1597750ca72",
    PATHS: "3287506380cc680f",
}

PACKAGED = Package(
    name="directory_page", crate=KV, feature="makoto-directory", symbols="makoto_6kasumi_9directory",
    binding=BINDING, sources=SOURCES, generated={C: GENERATED},
    forwarded={CARGO: ["dep:cc"]}, elsewhere=((CARGO, "bench", "required-features"),),
    calls=("makoto", '"makoto-directory"', "PageCheck", "validate_page", "validate_checked_page",
           "validate_resident_page", "validate_into", "validate_entries", "validated", "record_validated",
           "bounds.check", "Bounds::root(root).check", "with_floor_leaf", "lookup_leaf", "first_path",
           "floor_child", "try_child_at", "try_get_row_pair"),
    whole=(BINDING, SHADOW, TESTS, BENCHMARKS, HARNESS, RUNNER),
    receivers=RECEIVERS, statements=STATEMENTS_OF_CALLERS, scopes=SCOPES,
    namespace=NAMESPACE, modules=STATEMENTS,
    regenerate=REGENERATE, regeneration=REGENERATION,
)


def locate(items, scopes):
    """The position of a declaration that is unique in its scope, which is unique too."""
    low, high = 0, len(items)
    for i, scope in enumerate(scopes):
        needle = tokens(scope)
        found = [k for k in range(low, high) if items[k] == needle[0] and items[k:k + len(needle)] == needle]
        if len(found) != 1:
            raise ValueError(f"expected one {scope}, found {len(found)}")
        if i + 1 < len(scopes):
            low = items.index("{", found[0] + len(needle))
            high = closing(items, low)
    return found[0]


def places(items, starts):
    """The header of the item at each position and of all blocks around it."""
    def header(stop):
        depth = 0
        for i in range(stop - 1, -1, -1):
            depth += (items[i] in (")", "]")) - (items[i] in ("(", "["))
            if depth == 0 and items[i] in (";", "{", "}"):
                return " ".join(items[i + 1:stop])
        return " ".join(items[:stop])

    result, blocks, wanted = {}, [], set(starts)
    for i, item in enumerate(items):
        if i in wanted:
            result[i] = tuple(header(k) for k in (i, *reversed(blocks)))
        if item == "{":
            blocks.append(i)
        elif item == "}":
            blocks.pop()
    return result


def imports(items):
    """The top-level `use` items and included files."""
    result, depth = [], 0
    for i, item in enumerate(items):
        depth += (item == "{") - (item == "}")
        if depth == 0 and item in ("use", "include"):
            result.append(items[i:items.index(";", i) + 1])
    return result


def check_rust():
    for path, constant in CONSTANTS:
        at(read(path), constant)
    # The derived equality compares both fields.
    at(read(DIRECTORY), """
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) struct DirectoryKey<'a> {
            pub(crate) table: &'a str,
            pub(crate) row: Option<&'a [u8]>,
        }
    """)
    def content(path, scopes):
        items = read(path)
        start = items.index("{", locate(items, scopes) + len(tokens(scopes[-1])))
        return items[start + 1:closing(items, start) - 1]

    for name, path, scopes, expected in REFERENCE:
        try:
            exactly(content(path, scopes), expected)
        except (ValueError, IndexError) as error:
            raise ValueError(f"{scopes[-1]} differs from {NAMESPACE}.{name}: {error}") from None
    for (path, declaration), expected in CALLERS.items():
        fence(f"{path}: {declaration}", content(path, (declaration,)), expected)


def check_places():
    for path in dict.fromkeys(path for path, *_ in PLACES):
        items = read(path)
        starts = {scopes: locate(items, scopes) for name, *scopes in PLACES if name == path for scopes in [tuple(scopes)]}
        found = places(items, starts.values())
        for scopes, start in starts.items():
            if found[start] != PLACES[path, *scopes]:
                raise ValueError(f"{path}: {scopes[-1]} is now declared in {found[start]}")
    for path, expected in IMPORTS.items():
        fence(f"imports of {path}", imports(read(path)), expected)
    # A macro of the crate can replace `assert_eq` in the tests, also by its import.
    for path in (*IMPORTS, CRATE, CORE):
        items = read(path)
        if path == DIRECTORY:
            # The only macro here forwards every operation, including
            # page_check, to the same backend that lends the page.
            start = locate(items, ("macro_rules! forward_directory_backend",))
            last = locate(items, ("impl<T: DirectoryBackend> DirectoryBackend for crate::native_owned_arc::NativeOwnedArc<T>",))
            stop = closing(items, items.index("{", last))
            fence("backend forwarding and its three impls", items[start:stop], "40954c98f0214670")
            items = items[:start] + items[stop:]
            if "forward_directory_backend" in items:
                raise ValueError(f"{path} forwards another backend")
        if {"macro_rules", "macro_use", "macro"} & set(items):
            raise ValueError(f"{path} defines macros")
    source = read(DIRECTORY)
    for i, item in enumerate(source):
        if item == "use" and {"assert", "assert_eq", "assert_ne", "panic"} & set(source[i:source.index(";", i)]):
            raise ValueError(f"{DIRECTORY} imports a macro")


def check_binding():
    for path, expected in FILES.items():
        fence(path, read(path), expected)
    # The digests do not excuse a test that no longer runs.
    source = read(TESTS)
    if source.count("ignore") or source.count("cfg"):
        raise ValueError(f"{TESTS} turns tests off")
    for name in TEST_NAMES:
        at(source, f"#[test] fn {name}() {{")
    for call in ("validated(bytes, root, &result);", "floored(bytes, info, key, exclusive, result);",
                 "reached(bytes, info, index, result);", "picked(bytes, *ordinal, place, rest);",
                 "summed(bytes, index, result);", "ranged(bytes, info, lower, upper, &result);"):
        at(read(BINDING), f"#[cfg(test)] shadow::{call}")


def check_contracts():
    fragment = Fragment(read(SPEC))
    lean = model() + "".join(text(LEAN + name + ".lean") for name in STATEMENTS)
    for name, clauses in CONTRACT:
        for page, content in PAGES.items():
            clauses = clauses.replace(page, f"[{', '.join(map(str, bytes.fromhex(content)))},]")
        try:
            fragment.take(clauses)
        except (ValueError, IndexError) as error:
            raise ValueError(f"contract differs from {NAMESPACE}.{name}: {error}") from None
        last = (name or "validators_agree").removeprefix("Source.")
        if not re.search(rf"^(noncomputable )?(theorem|def) {re.escape(last)}(?![\w.'])", lean, re.M):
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
    makoto_package.check_surroundings(PACKAGED, text, listed())
    source = read(DIRECTORY)
    at(source, """
        #[cfg(feature = "makoto-directory")]
        #[path = "directory_makoto.rs"]
        mod makoto;
    """)
    at(source, """
        #[cfg(feature = "makoto-directory")]
        mod makoto_pages { include!("directory_makoto_tests.rs"); }
    """)
    at(source, """
        #[cfg(any(test, feature = "test-utils", not(feature = "makoto-directory")))]
        fn validate_entries(
    """)


def check_callers():
    makoto_package.check_callers(PACKAGED, text, listed())


def check_statements():
    makoto_package.check_statements(PACKAGED, text)


# One changed token must stop the check, on either side or between them.
MUTATIONS = (
    (DIRECTORY, "HEADER_BYTES: usize = 64", "HEADER_BYTES: usize = 72"),
    (CORE, "MAX_TABLE_BYTES: usize = 1024", "MAX_TABLE_BYTES: usize = 1025"),
    (SEGMENT, "SEGMENT_BYTES: u64 = 64 << 20", "SEGMENT_BYTES: u64 = 65 << 20"),
    (SEGMENT, "PUT_PREFIX_BYTES: usize = 16", "PUT_PREFIX_BYTES: usize = 8"),
    (DIRECTORY, "table_len > MAX_TABLE_BYTES", "table_len >= MAX_TABLE_BYTES"),
    (DIRECTORY, "bytes[4] == 0 && key_len != 0", "bytes[4] == 1 && key_len != 0"),
    (DIRECTORY, "seq == 0 || seq > generation", "seq == 0 || seq >= generation"),
    (SEGMENT, "end.is_none_or(|end| end > SEGMENT_BYTES)", "end.is_none_or(|end| end >= SEGMENT_BYTES)"),
    (DIRECTORY, "previous >= entry.key", "previous > entry.key"),
    (DIRECTORY, "at != info.used || entries != info.entries", "at != info.used"),
    (DIRECTORY, "if index == 3 * info.count / 4", "if index == info.count - 1"),
    (DIRECTORY, "key.row.is_none() || self.count < 16", "key.row.is_none() || self.count < 4"),
    (DIRECTORY, "if exclusive { probe < key } else { probe <= key }", "if exclusive { probe <= key } else { probe < key }"),
    (DIRECTORY, "floor.map_or((0, HEADER_BYTES),", "floor.map_or((1, HEADER_BYTES),"),
<<<<<<< HEAD
    (DIRECTORY, "found.at + key.encoded_len()", "found.at + key.encoded_len() + 8"),
    (DIRECTORY, "makoto::successor(page, &info, lower, exclusive)", "makoto::successor(page, &info, lower, !exclusive)"),
    (FORWARD, "leaf.load(reader, root, successor.key(), false)", "leaf.load(reader, root, successor.key(), true)"),
    (FORWARD, "leaf.try_reserve_exact(1)", "leaf.try_reserve_exact(2)"),
=======
    (DIRECTORY, "floor.map(|found| (found.index, found.at))", "floor.map(|found| (found.index, HEADER_BYTES))"),
    (DIRECTORY, "self.floor_window(page, key, exclusive)", "self.floor_window(page, key, false)"),
    (DIRECTORY, "info.floor_child(&page, upper, exclusive)", "info.floor_child(&page, upper, false)"),
    (DIRECTORY, "type Bounds = BoundsStorage<MAX_ENCODED_KEY>", "type Bounds = BoundsStorage<1024>"),
    (DIRECTORY, "if next.key_bytes.len() > K", "if next.key_bytes.len() >= K"),
    (DIRECTORY, "self.upper_len = next.key_bytes.len()", "self.upper_len = 0"),
    (POINT, "type PairBounds = BoundsStorage<PAIR_KEY_BYTES>", "type PairBounds = Bounds"),
    (POINT, "row.encoded_len() <= PAIR_KEY_BYTES", "row.encoded_len() > PAIR_KEY_BYTES"),
    (POINT, "row < decode_key(&marker_bounds.upper", "row <= decode_key(&marker_bounds.upper"),
    (POINT, "self.view(buffer, root, reference, &row_bounds)", "self.view(buffer, root, reference, &marker_bounds)"),
    (DIRECTORY, "self.with_floor_leaf(root, key, false,", "self.with_floor_leaf(root, key, true,"),
    (DIRECTORY, "self.with_floor_leaf(root, upper, exclusive,", "self.with_floor_leaf(root, upper, false,"),
    (POINT, "found.at + key.encoded_len()", "found.at + key.encoded_len() + 8"),
    (POINT, "floor.filter(|found| found.equal)", "floor.filter(|found| !found.equal)"),
    (POINT, "cursor.root != Some(root)", "cursor.root == Some(root)"),
    (POINT, "matches!(page, PageBytes::Buffer(_))", "matches!(page, PageBytes::Lent(_))"),
    (PATHS, "run.start == 0 && reference == old", "run.start == 0 || reference == old"),
>>>>>>> origin/master
    (ORDINAL, "found.index as u64 + 1", "found.index as u64"),
    (BINDING, "8 => \"directory page keys are not strictly ordered\"", "8 => \"directory key is invalid\""),
    (BINDING, "1..FIRST_PLACE => None", "1..FIRST_PLACE => Some(None)"),
    (BINDING, "key, !exclusive", "key, exclusive"),
    (SHADOW, "sum != u64::MAX", "sum == u64::MAX"),
    (TESTS, "assert_eq!(messages.len(), 15", "assert_eq!(messages.len(), messages.len()"),
    (MAKOTO, "if n < 1 || n > 1024 || m > 4096", "if n < 1 || n > 1024 || m >= 4096"),
    (MAKOTO, "offset > 67108864 - length", "offset > 67108865 - length"),
    (MAKOTO, "return if x < y { 0 } else { 2 };", "return if x <= y { 0 } else { 2 };"),
    (MAKOTO, "if held > u64::MAX - total", "if held >= u64::MAX - total"),
    (MAKOTO, "if kind == 0 || count < 16", "if count < 16"),
    (MAKOTO, "if known && from < stop", "if known"),
    (MAKOTO, "index == count - 1", "index == count"),
    (SPEC, "if an < bn", "if an <= bn"),
    (SPEC, "a < 194 || a > 244", "a < 193 || a > 244"),
    (SPEC, "word_at(s, v) > generation", "word_at(s, v) >= generation"),
    (SPEC, "ordinal < counted(s, false, at) { place(at, index)", "ordinal <= counted(s, false, at) { place(at, index)"),
    (PROOF, "ensures width(leaf) >= 32", "ensures width(leaf) >= 31"),
)

# Changes that leave the operations alone: each group names what a proof or a
# test run would no longer establish.
EDITS = {
    "changed limits of a tree root": (
        ((DIRECTORY, "self.height as usize > MAX_HEIGHT ||", "self.height as usize > MAX_HEIGHT + 1 ||"),),
    ),
    "changed contracts": (
        ((SPEC, "    ensures page.len() < 64 || page.len() > 16384 ==> result == 1\n", ""),),
        ((SPEC, " && result >= 64;", ";"),),
        ((SPEC, "    ensures !readable(page@, table@, row@) ==> result == 1\n", ""),),
        ((SPEC, "                if exclusive { 1 } else { 2 },", "                2,"),),
        ((SPEC, "pub fn nth(page: &[u8], sampled: u64, index: u64) -> u64\n",
          "pub fn nth(page: &[u8], sampled: u64, index: u64) -> u64\n    requires page.len() == 16384\n"),),
        ((SPEC, "    ensures !framed(page@) ==> result == 1 && ordinal == old(ordinal)\n", ""),),
        ((SPEC, "        ==> result == tally(page@, quad_at(page@, 48), 64, index as int, 0);",
          "        ==> result == tally(page@, quad_at(page@, 48), 64, index as int, 0) || true;"),),
        ((SPEC, "                sample(sampled as int, 0),\n                lower@,\n                upper@,",
          "                sample(sampled as int, 0),\n                upper@,\n                lower@,"),),
        ((MAKOTO, "    ensures result == clear(page@, from as int)\n", ""),),
        ((MAKOTO, "    requires shared ==> n == yn && same(page@, x as int + 5, names@, y as int, yn as int)\n",
          "    requires !shared\n"),),
        ((MAKOTO, "    ensures result == value_status(page@, v as int, kind as int, generation as int)\n",
          "    ensures result <= 11\n"),),
    ),
    "changed definitions and examples": (
        ((SPEC, "        order(s, a, t, b, an, 0)\n", "        order(s, a, t, b, an, 1)\n"),),
        ((SPEC, "a == 224 && b < 160", "a == 224 && b < 159"),),
        ((SPEC, "    forall |j in from..s.len()| s[j] == 0\n", "    forall |j in from + 1..s.len()| s[j] == 0\n"),),
        ((SPEC, "        && same(s, 20, group, 0, 16)\n", ""),),
        ((SPEC, "/// The first failure in the page, or zero.\n", "pub spec fn spare() -> int { 0 }\n\n"),),
        ((SPEC, "example validate([0u8; 63], [7; 16], 3) == 1;\n", ""),),
        ((SPEC, "example preceding([0u8; 64], 1) == 18446744073709551615;",
          "example preceding([0u8; 64], 1) != 1;"),),
    ),
    "assumptions": (
        ((MAKOTO, "        assert end <= used;\n", "        assume end <= used;\n"),),
        ((PROOF, "", "\naxiom cheat(a: int, b: int)\n    ensures a == b;\n"),),
        ((MAKOTO, "fn empty(page", "trusted fn empty(page"),),
    ),
    "constants changed on both sides": (
        ((MAKOTO, "quad(&page, 16) != 2", "quad(&page, 16) != 3"), (SPEC, "quad_at(s, 16) == 2", "quad_at(s, 16) == 3")),
        ((MAKOTO, "level >= 48", "level >= 49"), (SPEC, "byte(s, 44) < 48", "byte(s, 44) < 49")),
        ((MAKOTO, "length > 41943040", "length > 41943041"),
         (SPEC, "quad_at(s, v + 24) > 41943040", "quad_at(s, v + 24) > 41943041")),
    ),
    "edits of the generated C": (
        ((C, "return memcmp(a, b, n);", "return -memcmp(a, b, n);"),),
        ((C, "", "/* edited */\n"),),
    ),
    "changed layouts and calls": (
        ((BINDING, "#[repr(C)]\nstruct Bytes", "struct Bytes"),),
        ((BINDING, "    data: *mut u8,\n    len: u64,\n", "    len: u64,\n    data: *mut u8,\n"),),
        ((BINDING, 'unsafe extern "C" {', 'unsafe extern "Rust" {'),),
        ((BINDING, "            &Bytes::of(lower),\n            &Bytes::of(upper),\n",
          "            &Bytes::of(upper),\n            &Bytes::of(lower),\n"),),
        ((BINDING, "info.quartiles[0]) << 16", "info.quartiles[1]) << 16"),),
        ((BINDING, "place & EQUAL != 0", "false"),),
        ((BUILD, '            .std("c11")\n', '            .std("c11")\n            .define("memcmp", "strncmp")\n'),),
        ((BUILD, '#[cfg(feature = "makoto-directory")]', '#[cfg(feature = "test-utils")]'),),
    ),
    "bypassed Makoto calls": (
        ((DIRECTORY, "(**self).page_check()", "PageCheck::Digest"),),
        ((PAGE_CACHE, "self.cached.page_check()", "PageCheck::Digest"),),
        ((DIRECTORY, "    return makoto::validate(bytes, root);", "    return validate_entries(bytes, root);"),),
        ((DIRECTORY, "makoto::floor(page, &self, key, exclusive)", "makoto::floor(page, &self, key, false)"),),
        ((DIRECTORY, "makoto::floor(bytes, &info, key, false)", "makoto::floor(bytes, &info, key, true)"),),
        ((POINT, "info.floor_child(&branch, row, false)", "info.floor_child(&branch, row, true)"),),
        ((POINT, "if lookup_leaf(&leaf, info, marker)?.is_none()", "if false"),),
        ((POINT, "makoto::floor(page, &info, key, false)", "makoto::floor(page, &info, key, true)"),),
        ((POINT, "marker_found = lookup_leaf(&page, info, marker)?.is_some();", "marker_found = true;"),),
        ((POINT, "cursor.leaf = None;\n            reader.with_floor_leaf", "reader.with_floor_leaf"),),
        ((DIRECTORY, "    #[cfg(not(feature = \"makoto-directory\"))]\n    validate_entries(bytes, root)\n",
          "    #[cfg(not(feature = \"makoto-directory\"))]\n    validate_entries(bytes, root).or(Ok(PageInfo::header(bytes, 0)))\n"),),
        ((DIRECTORY, "        if self.lower_len | self.upper_len != 0\n", "        if self.lower_len != 0\n"),),
        ((DIRECTORY, "        if index != rank\n            && let Some(at)", "        if index > rank + 8\n            && let Some(at)"),),
        ((ORDINAL, "makoto::pick(&buffer.bytes, &mut ordinal)", "makoto::pick(&buffer.bytes, &mut ordinal.clone())"),),
        ((LEAF, "makoto::floor(&buffer.bytes, &info, first.key(), false)",
          "makoto::floor(&buffer.bytes, &info, first.key(), true)"),),
        ((BINDING, "    #[cfg(not(any(test, feature = \"test-utils\")))]\n    false\n",
          "    #[cfg(not(any(test, feature = \"test-utils\")))]\n    true\n"),),
    ),
    "reviewed text beside or inside other code": (
        ((DIRECTORY, "impl<const K: usize> BoundsStorage<K> {",
          "#[cfg(any())]\nimpl<const K: usize> BoundsStorage<K> {"),),
        ((DIRECTORY, "    fn floor_child(\n        self,", "    #[cfg(any())]\n    fn floor_child(\n        self,"),),
        ((POINT, "    fn try_get_row_pair(", "    #[cfg(any())]\n    fn try_get_row_pair("),),
        ((POINT, "const _: () = assert!(", "#[cfg(any())]\nconst _: () = assert!("),),
        ((DIRECTORY, "impl<T: DirectoryBackend + ?Sized> DirectoryBackend for Arc<T> {",
          "#[cfg(any())]\nimpl<T: DirectoryBackend + ?Sized> DirectoryBackend for Arc<T> {"),),
        ((DIRECTORY, "macro_rules! forward_directory_backend",
          "macro_rules! assert_eq { ($($t:tt)*) => {}; }\nmacro_rules! forward_directory_backend"),),
        ((DIRECTORY, "const LEAF_VALUE_BYTES: usize = 32;",
          "#[cfg(any())]\nconst LEAF_VALUE_BYTES: usize = 32;\n#[cfg(not(any()))]\nconst LEAF_VALUE_BYTES: usize = 8 * 5;"),),
        ((DIRECTORY, "fn validate_checked_page(",
          "#[cfg(not(any()))]\nfn validate_checked_page<'x>(bytes: &'x [u8], root: DirectoryRoot, _: DirectoryPageRef, _: PageCheck) "
          "-> Result<PageInfo, CoreError> {\n    makoto::validate(bytes, root)\n}\n#[cfg(any())]\nfn validate_checked_page("),),
        ((DIRECTORY, "impl Ord for DirectoryKey<'_> {",
          "#[cfg(not(any()))]\nimpl<'x> Ord for DirectoryKey<'x> {\n    fn cmp(&self, _: &Self) -> Ordering {\n        Ordering::Less\n    }\n}\n"
          "#[cfg(any())]\nimpl Ord for DirectoryKey<'_> {"),),
        ((ORDINAL, "    pub(crate) fn at_ordinal(", "    #[cfg(any())]\n    pub(crate) fn at_ordinal("),),
        ((DIRECTORY, '#[path = "directory_point.rs"]', '#[path = "another_point.rs"]'),),
        ((CRATE, "pub(crate) mod directory;", "#[path = \"directory2.rs\"]\npub(crate) mod directory;"),),
        ((DIRECTORY, "MAX_KEY_BYTES, MAX_TABLE_BYTES,", "MAX_KEY_BYTES, MAX_KEY_BYTES as MAX_TABLE_BYTES,"),),
        ((ORDINAL, "use super::*;\n", "use super::*;\nuse super::next_entry_offset as floor_child;\n"),),
        ((CRATE, "pub mod cache;", "macro_rules! assert_eq {\n    ($($t:tt)*) => {};\n}\npub mod cache;"),),
        ((DIRECTORY, "use sha2::{Digest, Sha256};", "use sha2::{Digest, Sha256};\n#[cfg(test)]\nuse crate::tables::quiet as assert_eq;"),),
        ((CRATE, "pub mod cache;", "pub mod cache;\n#[unsafe(no_mangle)]\npub extern \"C\" fn makoto_6kasumi_9directory_nth() -> u64 {\n    64\n}"),),
    ),
    "changed feature gates": (
        ((CARGO, 'makoto-directory = ["dep:cc"]', 'default = ["makoto-directory"]\nmakoto-directory = ["dep:cc"]'),),
        ((CARGO, "test-utils = []", 'test-utils = ["makoto-directory"]'),),
        ((CARGO, '[build-dependencies]\ncc = { version = "1", optional = true }',
          '[build-dependencies]\ncc = { version = "1", optional = true, features = ["parallel"] }'),),
        ((CARGO, "[build-dependencies]", "[lib]\ntest = false\n\n[build-dependencies]"),),
        (("crates/kasumi-store/Cargo.toml", 'test-utils = ["kasumi-kv/test-utils"]',
          'test-utils = ["kasumi-kv/test-utils", "kasumi-kv/makoto-directory"]'),),
        (("crates/kasumi-engine/Cargo.toml", "kasumi-kv.workspace = true",
          'kasumi-kv = { workspace = true, features = ["makoto-directory"] }'),),
        ((DIRECTORY, '#[cfg(feature = "makoto-directory")]\n#[path = "directory_makoto.rs"]',
          '#[path = "directory_makoto.rs"]'),),
        ((DIRECTORY, '#[cfg(any(test, feature = "test-utils", not(feature = "makoto-directory")))]\nfn validate_entries',
          "#[allow(dead_code)]\nfn validate_entries"),),
    ),
    "another compiler for the generated C": (
        (("Cargo.toml", "[patch.crates-io]\n", "[patch.crates-io]\nother = { package = \"cc\", path = \"vendor/cc\" }\n"),),
        ((LOCK, "name = \"cc\"\nversion = \"1.4.5\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
          "name = \"cc\"\nversion = \"1.4.5\"\n"),),
        ((".cargo/config.toml", "", "[env]\nCFLAGS = \"-Dmemcmp=bcmp\"\n"),),
    ),
    "missing or weaker differential tests": (
        ((TESTS, "#[test]\nfn corrupted_pages", "#[test]\n#[ignore]\nfn corrupted_pages"),),
        ((TESTS, "#[test]\nfn child_counts", "#[allow(dead_code)]\nfn child_counts"),),
        ((TESTS, "#[test]\nfn random_pages", "#[cfg(any())]\n#[test]\nfn random_pages"),),
        ((TESTS, "for _ in 0..pages(1_000) {", "for _ in 0..pages(1) {"),),
        ((SHADOW, "    if let Some(expected) = expected(reference_floor(bytes, info, key, exclusive)) {",
          "    if let Some(expected) = expected(reference_floor(bytes, info, key, exclusive)).filter(|_| false) {"),),
        ((BINDING, "    #[cfg(test)]\n    shadow::validated(bytes, root, &result);\n", ""),),
        ((DIRECTORY, '    #[cfg(feature = "makoto-directory")]\n    mod makoto_pages {',
          "    #[cfg(any())]\n    mod makoto_pages {"),),
    ),
    "changes to the regeneration": (
        ((REGENERATE, "def regenerate(work):", "@lambda f: lambda work: (HERE / OUTPUT).read_bytes()\ndef regenerate(work):"),),
        ((REGENERATE, "def query_script():", "MUTATIONS.clear()\n\n\ndef query_script():"),),
        ((SHARED, "def reject_mutation(", "@lambda f: lambda *a: None\ndef reject_mutation("),),
        ((KV + "makoto/subprocess.py", "", "def run(*a, **k):\n    pass\n"),),
        ((MANIFEST, "makoto-linear/4", "makoto-linear/3"),),
        ((REGENERATE, '    ("limits", "level >= 48", "level > 48", "postcondition"),\n', ""),),
        ((REGENERATE, "    elif path.read_bytes() != result:\n", "    elif not result:\n"),),
        ((REGENERATE, '    subprocess.run([*base, "test", "--native"], check=True)\n', ""),),
        ((REGENERATE, '    "pick": [SLICE, "uint64_t *"],', '    "pick": [SLICE, "uint64_t "],'),),
        ((PACKAGE + "src/extra.mkt", "", "pub fn spare() -> u32 { 0 }\n"),),
    ),
    "weaker Lean statements": (
        ((AUDIT, "[``propext, ``Classical.choice, ``Quot.sound]", "[``propext, ``Classical.choice, ``Quot.sound, ``sorryAx]"),),
        ((LEAN + "DirectoryPage.lean", "theorem validators_agree (",
          "theorem other : True := trivial set_option debug.skipKernelTC true\n\ntheorem validators_agree ("),),
        ((LEAN + "DirectoryPage.lean", "theorem validators_agree (", "theorem other : \"/-\" = \"/-\" := rfl\n\ntheorem validators_agree ("),),
        ((LEAN + "DirectoryPage.lean", "theorem validators_agree (", "theorem validators_agree (_ : 1 = 2) ("),),
        ((LEAN + "DirectoryPageAccepted.lean", "theorem Accepted.increasing {", "theorem Accepted.rising {"),),
        ((LEAN + "DirectoryPageSearch.lean", "def limit (exclusive : Bool) : Nat := if exclusive then 1 else 2",
          "def limit (exclusive : Bool) : Nat := if exclusive then 2 else 2"),),
        ((LEAN + "DirectoryPageRank.lean", "\nend Kasumi.DirectoryPage\n",
          "\naxiom cheat : False\n\nend Kasumi.DirectoryPage\n"),),
        ((LEAN + "DirectoryPageRange.lean", "\nend Kasumi.DirectoryPage\n",
          "\ntheorem later : 1 = 2 := by sorry\n\nend Kasumi.DirectoryPage\n"),),
        ((LEAN + "DirectoryPageEntry.lean", "open Source\n", "open Source\nlocal infix:50 \" = \" => fun _ _ => True\n"),),
        ((LEAN + "DirectoryPageBytes.lean", "open Source\n", "open Source\nset_option autoImplicit true\n"),),
        ((AUDIT, "``Kasumi.DirectoryPage.floor_linear,", "-- ``Kasumi.DirectoryPage.floor_linear,"),),
        ((LIBRARY, "import Kasumi.DirectoryPageRange\n", "-- import Kasumi.DirectoryPageRange\n"),),
    ),
}

CHECKS = (
    check_rust, check_places, check_binding, check_contracts, check_makoto, check_package, check_gate, check_callers,
    check_statements,
)


def check():
    for step in CHECKS:
        step()


def check_mutations():
    shared = common_edits(PACKAGED, "theorem validators_agree", "rust")
    makoto_package.self_test(globals(), "directory page", MUTATIONS, EDITS | shared)


def generate():
    check()
    return model()


def model():
    return """-- Checked against the directory page code in kasumi-kv, its Makoto package and
-- the calls between them.
import Std

namespace Kasumi.DirectoryPage.Source

abbrev Bytes := List UInt8

inductive Error where
  | entry | header | bounds | keyHeader | key | text | value | order | table
  | location | version | reference | child | overflow | totals
  deriving DecidableEq

/-- Both validators name the same message. The generated one does so by number.
The binding never calls it with a page length that status 1 stands for. -/
def code : Error → Nat
  | .entry => 1 | .header => 2 | .bounds => 3 | .keyHeader => 4 | .key => 5
  | .text => 6 | .value => 7 | .order => 8 | .table => 9 | .location => 10
  | .version => 11 | .reference => 12 | .child => 13 | .overflow => 14 | .totals => 15

abbrev Read := Except Error

/-! The Rust code. -/

def slice (s : Bytes) (start n : Nat) : Bytes := (s.drop start).take n

/-- `from_le_bytes` at every width. -/
def number (bs : Bytes) : Nat := bs.foldr (fun x n => x.toNat + 256 * n) 0

/-- What `std::str::from_utf8` accepts: the encoding of some characters. -/
def Utf8 (bs : Bytes) : Prop := ∃ cs : List Char, bs = cs.flatMap String.utf8EncodeChar

structure Key where
  table : Bytes
  row : Option Bytes
  deriving DecidableEq

def compareRows : Option Bytes → Option Bytes → Ordering
  | none, none => .eq
  | none, some _ => .lt
  | some _, none => .gt
  | some x, some y => compareOfLessAndEq x y

def Key.compare (x y : Key) : Ordering :=
  (compareOfLessAndEq x.table y.table).then (compareRows x.row y.row)

open Classical in
/-- `decode_key`: the key and its length. -/
noncomputable def decodeKey (bs : Bytes) : Read (Key × Nat) :=
  if bs.length < 5 then .error .keyHeader
  else
    let table := number (slice bs 0 2)
    let row := number (slice bs 2 2)
    let kind := number (slice bs 4 1)
    let stop := 5 + table + row
    if table = 0 ∨ table > 1024 ∨ row > 4096 ∨ kind > 1 ∨ (kind = 0 ∧ row ≠ 0) ∨ stop > bs.length then
      .error .key
    else if Utf8 (slice bs 5 table) then
      .ok (⟨slice bs 5 table, if kind = 1 then some (slice bs (5 + table) row) else none⟩, stop)
    else .error .text

def valueBytes (level : Nat) : Nat := if level = 0 then 32 else 56

structure Entry where
  key : Key
  value : Bytes

/-- `page_entry`: the entry and the offset of the next one. -/
noncomputable def pageEntry (s : Bytes) (pos used : Nat) : Read (Entry × Nat) :=
  if pos > used then .error .entry
  else do
    let (key, len) ← decodeKey (slice s pos (used - pos))
    let stop := pos + len + valueBytes (number (slice s 44 1))
    if stop > used then .error .value
    else .ok (⟨key, slice s (pos + len) (stop - (pos + len))⟩, stop)

/-- `DirectoryValue::decode` with `ValueLocation::validate`. -/
def decodeValue (key : Key) (value : Bytes) (generation : Nat) : Read Unit :=
  let seq := number (slice value 0 8)
  let version : Read Unit := if seq = 0 ∨ seq > generation then .error .version else .ok ()
  if key.row = none then
    if (value.drop 8).any (· ≠ 0) then .error .table else version
  else
    let segment := number (slice value 8 8)
    let offset := number (slice value 16 8)
    let len := number (slice value 24 4)
    if segment = 0 ∨ len > 41943040 ∨ offset < 116 ∨ 2 ^ 64 ≤ offset + len ∨ offset + len > 67108864 then
      .error .location
    else version

/-- `DirectoryPageRef::decode` and the count after it. -/
def decodeChild (value : Bytes) : Read Nat :=
  let arena := number (slice value 0 8)
  if arena = 0 ∨ arena = 2 ^ 64 - 1 ∨ number (slice value 8 8) = 2 ^ 64 - 1 then .error .reference
  else if number (slice value 48 8) = 0 then .error .child
  else .ok (number (slice value 48 8))

/-- `last` and `quartiles` of `PageInfo`. -/
structure Samples where
  last : Nat
  quarter : Nat
  half : Nat
  three : Nat
  deriving DecidableEq

/-- The entry loop of `validate_entries` with `left` entries to go. -/
noncomputable def loop (s : Bytes) (level count used total generation : Nat) :
    Nat → Nat → Nat → Option Key → Nat → Samples → Read Samples
  | 0, _, pos, _, entries, info =>
    if pos ≠ used ∨ entries ≠ total then .error .totals else .ok info
  | left + 1, index, pos, previous, entries, info => do
    let (entry, stop) ← pageEntry s pos used
    if previous.any (fun previous => previous.compare entry.key ≠ .lt) then .error .order
    else
      let count' ← if level = 0 then (decodeValue entry.key entry.value generation).map fun _ => 1
        else decodeChild entry.value
      if entries + count' < 2 ^ 64 then
        loop s level count used total generation left (index + 1) stop (some entry.key)
          (entries + count')
          { last := pos
            quarter := if index = count / 4 then pos else info.quarter
            half := if index = count / 2 then pos else info.half
            three := if index = 3 * count / 4 then pos else info.three }
      else .error .overflow

def magic : Bytes := [75, 65, 83, 85, 77, 73, 45, 75, 86, 68, 73, 82, 48, 48, 48, 50]

/-- `validate_entries`, which follows the reference, length and digest checks
that both paths share. -/
noncomputable def rust (s group : Bytes) (ceiling : Nat) : Read Samples :=
  if slice s 0 16 ≠ magic ∨ number (slice s 16 4) ≠ 2 ∨ slice s 20 16 ≠ group ∨
      number (slice s 45 1) ≠ 0 ∨ (slice s 60 4).any (· ≠ 0) then .error .header
  else
    let generation := number (slice s 36 8)
    let level := number (slice s 44 1)
    let count := number (slice s 46 2)
    let used := number (slice s 48 4)
    if generation = 0 ∨ generation > ceiling ∨ level ≥ 48 ∨ count = 0 ∨ used < 64 ∨ used > 16384 ∨
        (s.drop used).any (· ≠ 0) then .error .bounds
    else loop s level count used (number (slice s 52 8)) generation count 0 64 none 0 ⟨0, 0, 0, 0⟩

/-- `before_bound` of `floor_window`. -/
noncomputable def beforeBound (s : Bytes) (used : Nat) (key : Key) (exclusive : Bool) (pos : Nat) :
    Read Bool := do
  let (entry, _) ← pageEntry s pos used
  .ok (match entry.key.compare key with
    | .lt => true
    | .eq => !exclusive
    | .gt => false)

/-- `floor_window`: the entries to read and where the first one starts. -/
noncomputable def window (s : Bytes) (count used : Nat) (info : Samples) (key : Key) (exclusive : Bool) :
    Read (Nat × Nat × Nat) :=
  if key.row = none ∨ count < 16 then .ok (0, count, 64)
  else do
    let (low, split, high, lowAt, splitAt) :=
      if ← beforeBound s used key exclusive info.half then
        (count / 2, 3 * count / 4, count, info.half, info.three)
      else (0, count / 4, count / 2, 64, info.quarter)
    if ← beforeBound s used key exclusive splitAt then .ok (split, high, splitAt)
    else .ok (low, split, lowAt)

/-- The loop after `floor_window`. The result is the index and the start of the
last entry before the bound, and whether it has the key. -/
noncomputable def search (s : Bytes) (used : Nat) (key : Key) (exclusive : Bool) :
    Nat → Nat → Nat → Option (Nat × Nat × Bool) → Read (Option (Nat × Nat × Bool))
  | 0, _, _, found => .ok found
  | left + 1, index, pos, found => do
    let (entry, stop) ← pageEntry s pos used
    match entry.key.compare key with
    | .gt => .ok found
    | .eq => .ok (if exclusive then found else some (index, pos, true))
    | .lt => search s used key exclusive left (index + 1) stop (some (index, pos, false))

noncomputable def rustFloor (s : Bytes) (info : Samples) (key : Key) (exclusive : Bool) :
    Read (Option (Nat × Nat × Bool)) := do
  let count := number (slice s 46 2)
  let used := number (slice s 48 4)
  let (low, high, pos) ← window s count used info key exclusive
  search s used key exclusive (high - low) low pos none

/-- The loop of `at_ordinal` on a branch: the child, its start and the rest. -/
noncomputable def rustPick (s : Bytes) (used : Nat) : Nat → Nat → Nat → Nat → Read (Option (Nat × Nat × Nat))
  | 0, _, _, _ => .ok none
  | left + 1, index, pos, ordinal => do
    let (entry, stop) ← pageEntry s pos used
    let count := number (slice entry.value 48 8)
    if ordinal < count then .ok (some (index, pos, ordinal))
    else rustPick s used left (index + 1) stop (ordinal - count)

/-- The two key comparisons of `Bounds::check`. An empty key does not restrict. -/
inductive Range where
  | inside | minimum | exceeds
  deriving DecidableEq

noncomputable def firstIs (s : Bytes) (used : Nat) (lower : Bytes) : Read Bool :=
  if lower = [] then .ok true
  else do
    let (entry, _) ← pageEntry s 64 used
    let (key, _) ← decodeKey lower
    .ok (decide (entry.key = key))

noncomputable def lastBelow (s : Bytes) (used last : Nat) (upper : Bytes) : Read Bool :=
  if upper = [] then .ok true
  else do
    let (entry, _) ← pageEntry s last used
    let (key, _) ← decodeKey upper
    .ok (decide (entry.key.compare key = .lt))

noncomputable def rustRange (s : Bytes) (used : Nat) (info : Samples) (lower upper : Bytes) : Read Range := do
  if ← firstIs s used lower then
    .ok (if ← lastBelow s used info.last upper then .inside else .exceeds)
  else .ok .minimum

/-! The definitions of `directory.spec.mkt`. Every contract of an export names
its result in these terms. All offsets are natural numbers. -/

def byte (s : Bytes) (i : Nat) : Nat := (s.getD i 0).toNat
def half (s : Bytes) (i : Nat) : Nat := byte s i + 256 * byte s (i + 1)
def quad (s : Bytes) (i : Nat) : Nat := half s i + 65536 * half s (i + 2)
def word (s : Bytes) (i : Nat) : Nat := quad s i + 4294967296 * quad s (i + 4)

def order (s : Bytes) (a : Nat) (t : Bytes) (b : Nat) : Nat → Nat → Nat
  | 0, tie => tie
  | left + 1, tie =>
    if byte s a < byte t b then 0
    else if byte s a > byte t b then 2
    else order s (a + 1) t (b + 1) left tie

def rank (s : Bytes) (a an : Nat) (t : Bytes) (b bn : Nat) : Nat :=
  if an < bn then order s a t b an 0
  else if an = bn then order s a t b an 1
  else order s a t b bn 2

def same (s : Bytes) (a : Nat) (t : Bytes) (b n : Nat) : Prop := order s a t b n 1 = 1

instance (s : Bytes) (a : Nat) (t : Bytes) (b n : Nat) : Decidable (same s a t b n) :=
  inferInstanceAs (Decidable (_ = _))

def peek (s : Bytes) (i stop : Nat) : Nat := if i < stop then byte s i else 0

def cont (b : Nat) : Prop := 128 ≤ b ∧ b ≤ 191

instance (b : Nat) : Decidable (cont b) := inferInstanceAs (Decidable (_ ∧ _))

def shape (a b c d : Nat) : Nat :=
  if a < 128 then 1
  else if a < 194 ∨ a > 244 ∨ ¬cont b then 0
  else if a < 224 then 2
  else if ¬cont c then 0
  else if a < 240 then
    if a = 224 ∧ b < 160 ∨ a = 237 ∧ b ≥ 160 then 0 else 3
  else if ¬cont d then 0
  else if a = 240 ∧ b < 144 ∨ a = 244 ∧ b ≥ 144 then 0 else 4

def scalar (s : Bytes) (i stop : Nat) : Nat :=
  shape (peek s i stop) (peek s (i + 1) stop) (peek s (i + 2) stop) (peek s (i + 3) stop)

def utf8 (s : Bytes) (pos stop : Nat) : Prop :=
  if pos ≥ stop then True
  else if scalar s pos stop = 0 then False
  else utf8 s (pos + scalar s pos stop) stop
termination_by stop - pos

def keyEnd (s : Bytes) (pos : Nat) : Nat := pos + 5 + half s pos + half s (pos + 2)

def keyRank (s : Bytes) (x : Nat) (t : Bytes) (y yn : Nat) (r : Bytes) (z zn kind : Nat) : Nat :=
  if rank s (x + 5) (half s x) t y yn ≠ 1 then rank s (x + 5) (half s x) t y yn
  else if byte s (x + 4) < kind then 0
  else if byte s (x + 4) > kind then 2
  else rank s (x + 5 + half s x) (half s (x + 2)) r z zn

def rises (s : Bytes) (x y : Nat) : Prop :=
  keyRank s x s (y + 5) (half s y) s (y + 5 + half s y) (half s (y + 2)) (byte s (y + 4)) = 0

instance (s : Bytes) (x y : Nat) : Decidable (rises s x y) := inferInstanceAs (Decidable (_ = _))

open Classical in
noncomputable def keyStatus (s : Bytes) (used pos : Nat) : Nat :=
  if pos + 5 > used then 4
  else if keyEnd s pos > used then 5
  else if half s pos < 1 ∨ half s pos > 1024 ∨ half s (pos + 2) > 4096 then 5
  else if byte s (pos + 4) > 1 then 5
  else if byte s (pos + 4) = 0 ∧ half s (pos + 2) ≠ 0 then 5
  else if ¬utf8 s (pos + 5) (pos + 5 + half s pos) then 6
  else 0

def valueStatus (s : Bytes) (v kind generation : Nat) : Nat :=
  if kind = 0 ∧ (word s (v + 8) ≠ 0 ∨ word s (v + 16) ≠ 0 ∨ word s (v + 24) ≠ 0) then 9
  else if kind ≠ 0 ∧ (word s (v + 8) = 0 ∨ quad s (v + 24) > 41943040 ∨ word s (v + 16) < 116 ∨
      word s (v + 16) + quad s (v + 24) > 67108864) then 10
  else if word s v = 0 ∨ word s v > generation then 11
  else 0

def childStatus (s : Bytes) (v total : Nat) : Nat :=
  if word s v = 0 ∨ word s v = 18446744073709551615 ∨ word s (v + 8) = 18446744073709551615 then 12
  else if word s (v + 48) = 0 then 13
  else if total + word s (v + 48) > 18446744073709551615 then 14
  else 0

def width (leaf : Bool) : Nat := if leaf then 32 else 56

def next (s : Bytes) (leaf : Bool) (pos : Nat) : Nat := keyEnd s pos + width leaf

def bodyStatus (s : Bytes) (used : Nat) (leaf : Bool) (generation pos prior total : Nat) : Nat :=
  if next s leaf pos > used then 7
  else if prior ≠ 0 ∧ ¬rises s prior pos then 8
  else if leaf then valueStatus s (keyEnd s pos) (byte s (pos + 4)) generation
  else childStatus s (keyEnd s pos) total

def counted (s : Bytes) (leaf : Bool) (pos : Nat) : Nat :=
  if leaf then 1 else word s (keyEnd s pos + 48)

noncomputable def walk (s : Bytes) (used : Nat) (leaf : Bool) (generation entries : Nat) :
    Nat → Nat → Nat → Nat → Nat
  | pos, 0, _, total => if pos ≠ used ∨ total ≠ entries then 15 else 0
  | pos, left + 1, prior, total =>
    if keyStatus s used pos ≠ 0 then keyStatus s used pos
    else if bodyStatus s used leaf generation pos prior total ≠ 0 then
      bodyStatus s used leaf generation pos prior total
    else walk s used leaf generation entries (next s leaf pos) left pos (total + counted s leaf pos)

def headed (s group : Bytes) : Prop :=
  word s 0 = 5417066523289403723 ∧ word s 8 = 3616443484875605078 ∧ quad s 16 = 2 ∧
    same s 20 group 0 16 ∧ byte s 45 = 0 ∧ quad s 60 = 0

instance (s group : Bytes) : Decidable (headed s group) :=
  inferInstanceAs (Decidable (_ ∧ _ ∧ _ ∧ _ ∧ _ ∧ _))

def clear (s : Bytes) (start : Nat) : Prop := ∀ j, start ≤ j → j < s.length → byte s j = 0

def bounded (s : Bytes) (ceiling : Nat) : Prop :=
  0 < word s 36 ∧ word s 36 ≤ ceiling ∧ byte s 44 < 48 ∧ half s 46 ≠ 0 ∧ 64 ≤ quad s 48 ∧
    quad s 48 ≤ s.length ∧ clear s (quad s 48)

noncomputable def entriesStatus (s : Bytes) : Nat :=
  walk s (quad s 48) (byte s 44 = 0) (word s 36) (word s 52) 64 (half s 46) 0 0

open Classical in
noncomputable def pageStatus (s group : Bytes) (ceiling : Nat) : Nat :=
  if ¬headed s group then 2 else if ¬bounded s ceiling then 3 else entriesStatus s

def entryAt (s : Bytes) (leaf : Bool) : Nat → Nat
  | 0 => 64
  | index + 1 => next s leaf (entryAt s leaf index)

def samples (s : Bytes) (leaf : Bool) (count : Nat) : Nat :=
  entryAt s leaf (count - 1) + 65536 * entryAt s leaf (count / 4) +
    4294967296 * entryAt s leaf (count / 2) + 281474976710656 * entryAt s leaf (3 * count / 4)

/-- The contract of `validate` for a page of 64 to 16,384 bytes. -/
noncomputable def validate (s group : Bytes) (ceiling : Nat) : Nat :=
  if pageStatus s group ceiling ≠ 0 then pageStatus s group ceiling
  else samples s (byte s 44 = 0) (half s 46)

def fits (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Prop :=
  pos + 5 ≤ used ∧ next s leaf pos ≤ used

instance (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Decidable (fits s used leaf pos) :=
  inferInstanceAs (Decidable (_ ∧ _))

def sought (s : Bytes) (pos : Nat) (t r : Bytes) (kind : Nat) : Nat :=
  keyRank s pos t 0 t.length r 0 r.length kind

def place (pos index : Nat) : Nat := pos + 65536 * index

def scan (s : Bytes) (used : Nat) (leaf : Bool) (pos index stop : Nat) (t r : Bytes)
    (kind limit best : Nat) : Nat :=
  if index ≥ stop then best
  else if ¬fits s used leaf pos then 1
  else if sought s pos t r kind ≥ limit then best
  else if sought s pos t r kind = 1 then place pos index + 4294967296
  else scan s used leaf (next s leaf pos) (index + 1) stop t r kind limit (place pos index)
termination_by stop - index

def narrow (s : Bytes) (used : Nat) (leaf : Bool) (low lowAt split splitAt high : Nat) (t r : Bytes)
    (kind limit : Nat) : Nat :=
  if ¬fits s used leaf splitAt then 1
  else if sought s splitAt t r kind < limit then
    scan s used leaf splitAt split high t r kind limit 0
  else scan s used leaf lowAt low split t r kind limit 0

def sample (sampled k : Nat) : Nat :=
  if k = 0 then sampled % 65536
  else if k = 1 then sampled / 65536 % 65536
  else if k = 2 then sampled / 4294967296 % 65536
  else sampled / 281474976710656 % 65536

def seek (s : Bytes) (sampled : Nat) (t r : Bytes) (kind limit used : Nat) (leaf : Bool) (count : Nat) :
    Nat :=
  if kind = 0 ∨ count < 16 then scan s used leaf 64 0 count t r kind limit 0
  else if ¬fits s used leaf (sample sampled 2) then 1
  else if sought s (sample sampled 2) t r kind < limit then
    narrow s used leaf (count / 2) (sample sampled 2) (3 * count / 4) (sample sampled 3) count t r kind
      limit
  else narrow s used leaf 0 64 (count / 4) (sample sampled 1) (count / 2) t r kind limit

/-- The contract of `floor` for a readable page and key. -/
def floor (s : Bytes) (sampled : Nat) (t r : Bytes) (kind : Nat) (exclusive : Bool) : Nat :=
  seek s sampled t r kind (if exclusive then 1 else 2) (quad s 48) (byte s 44 = 0) (half s 46)

def hop (s : Bytes) (used : Nat) (leaf : Bool) (pos : Nat) : Nat → Nat
  | 0 => pos
  | left + 1 => if ¬fits s used leaf pos then 1 else hop s used leaf (next s leaf pos) left

def nthAt (s : Bytes) (sampled index used : Nat) (leaf : Bool) (count : Nat) : Nat :=
  if index ≥ count then 0
  else if index = 0 then 64
  else if index = count - 1 then sample sampled 0
  else if index ≥ 3 * count / 4 then hop s used leaf (sample sampled 3) (index - 3 * count / 4)
  else if index ≥ count / 2 then hop s used leaf (sample sampled 2) (index - count / 2)
  else if index ≥ count / 4 then hop s used leaf (sample sampled 1) (index - count / 4)
  else hop s used leaf 64 index

/-- The contract of `nth` for a framed page. -/
def nth (s : Bytes) (sampled index : Nat) : Nat :=
  nthAt s sampled index (quad s 48) (byte s 44 = 0) (half s 46)

def choose (s : Bytes) (used pos index stop ordinal : Nat) : Nat :=
  if index ≥ stop then 0
  else if ¬fits s used false pos then 1
  else if ordinal < counted s false pos then place pos index
  else choose s used (next s false pos) (index + 1) stop (ordinal - counted s false pos)
termination_by stop - index

def inner (s : Bytes) (used pos index stop ordinal : Nat) : Nat :=
  if index ≥ stop then ordinal
  else if ¬fits s used false pos then ordinal
  else if ordinal < counted s false pos then ordinal
  else inner s used (next s false pos) (index + 1) stop (ordinal - counted s false pos)
termination_by stop - index

/-- The contract of `pick` for a framed page: the result and the new ordinal. -/
def pick (s : Bytes) (ordinal : Nat) : Nat × Nat :=
  (choose s (quad s 48) 64 0 (half s 46) ordinal, inner s (quad s 48) 64 0 (half s 46) ordinal)

def tally (s : Bytes) (used : Nat) : Nat → Nat → Nat → Nat
  | _, 0, total => total
  | pos, left + 1, total =>
    if ¬fits s used false pos then 18446744073709551615
    else if total + counted s false pos ≥ 18446744073709551615 then 18446744073709551615
    else tally s used (next s false pos) left (total + counted s false pos)

/-- The contract of `preceding` for a framed page and an index up to its count. -/
def preceding (s : Bytes) (index : Nat) : Nat := tally s (quad s 48) 64 index 0

def whole (k : Bytes) : Prop := k.length ≥ 5 ∧ keyEnd k 0 = k.length

instance (k : Bytes) : Decidable (whole k) := inferInstanceAs (Decidable (_ ∧ _))

def equals (s : Bytes) (pos : Nat) (k : Bytes) : Prop :=
  pos + k.length ≤ s.length ∧ same s pos k 0 k.length

instance (s : Bytes) (pos : Nat) (k : Bytes) : Decidable (equals s pos k) :=
  inferInstanceAs (Decidable (_ ∧ _))

def below (s : Bytes) (pos : Nat) (k : Bytes) : Prop :=
  keyRank s pos k 5 (half k 0) k (5 + half k 0) (half k 2) (byte k 4) = 0

instance (s : Bytes) (pos : Nat) (k : Bytes) : Decidable (below s pos k) :=
  inferInstanceAs (Decidable (_ = _))

def rangeStatus (s : Bytes) (last : Nat) (lower upper : Bytes) (used : Nat) (leaf : Bool) : Nat :=
  if lower.length ≠ 0 ∧ ¬whole lower then 1
  else if lower.length ≠ 0 ∧ ¬equals s 64 lower then 16
  else if upper.length ≠ 0 ∧ (¬whole upper ∨ ¬fits s used leaf last) then 1
  else if upper.length ≠ 0 ∧ ¬below s last upper then 17
  else 0

/-- The contract of `within` for a readable page and keys. -/
def within (s : Bytes) (sampled : Nat) (lower upper : Bytes) : Nat :=
  rangeStatus s (sample sampled 0) lower upper (quad s 48) (byte s 44 = 0)

end Kasumi.DirectoryPage.Source
"""


if __name__ == "__main__":
    write_or_check("DirectoryPageSource", generate())
    check_mutations()
