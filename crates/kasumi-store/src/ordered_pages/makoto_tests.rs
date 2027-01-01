//! The generated decoder accepts and refuses exactly what the Rust decoder
//! does, with the same offsets and the same first error.
use super::*;
use crate::paired_bench::with_rust;
use std::collections::BTreeSet;

pub(super) const TREE: [u8; 16] = *b"makoto page tree";

fn reference(bytes: &[u8], level: u8, count: u64, total: u64) -> PageRef {
    PageRef {
        id: PageId([5; 16]),
        sha256: Sha256::digest(bytes).into(),
        level,
        count,
        bytes: total,
    }
}

/// A page of encoded entries and the reference its parent would hold.
pub(super) fn page(level: u8, entries: &[Vec<u8>]) -> (Vec<u8>, PageRef) {
    let slices: Vec<_> = entries.iter().map(Vec::as_slice).collect();
    let bytes = encode_page(&TREE, level, &slices);
    let (mut count, mut total) = (0u64, 0u64);
    for entry in entries {
        let (entries, logical) = entry_aggregates(level, entry);
        count = count.wrapping_add(entries);
        total = total.wrapping_add(logical);
    }
    let expected = reference(&bytes, level, count, total);
    (bytes, expected)
}

pub(super) fn inline(key: &[u8], len: usize) -> Vec<u8> {
    let value: Vec<_> = (0..len).map(|i| (i * 31 + key.len()) as u8).collect();
    encode_inline_entry(key, &value).unwrap()
}
pub(super) fn overflow(key: &[u8], len: u64) -> Vec<u8> {
    let (id, sha256) = ([9; 16], [7; 32]);
    encode_overflow_entry(key, &OverflowRef { id, len, sha256 }).unwrap()
}
pub(super) fn child(key: &[u8], count: u64, bytes: u64) -> Vec<u8> {
    let child = PageRef {
        id: PageId([3; 16]),
        sha256: [4; 32],
        level: 0,
        count,
        bytes,
    };
    encode_child_entry(key, &child).unwrap()
}

type Decoded = std::result::Result<Vec<u32>, String>;

fn text<T>(result: Result<T>) -> std::result::Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

/// Compare the structural decoders. The hash check does not apply here.
fn offsets(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Decoded {
    let rust = text(Page::offsets(bytes, tree, expected));
    let makoto = text(makoto::parse(bytes, tree, expected));
    assert_eq!(makoto, rust, "{expected:?} {bytes:02x?}");
    rust
}

/// Also compare the complete decoders under a reference with this page's hash.
fn decode(bytes: &[u8], tree: &[u8; 16], expected: &PageRef) -> Decoded {
    let expected = PageRef {
        sha256: Sha256::digest(bytes).into(),
        ..*expected
    };
    let run = |rust| {
        let page = with_rust(rust, || Page::decode(bytes, tree, &expected));
        text(page).map(|page| {
            assert_eq!(&*page.bytes, bytes);
            (page.offsets, page.level, page.count, page.logical)
        })
    };
    let (rust, makoto) = (run(true), run(false));
    assert_eq!(makoto, rust, "{expected:?} {bytes:02x?}");
    if bytes.len() <= MAX_PAGE_BYTES {
        let direct = offsets(bytes, tree, &expected);
        assert_eq!(direct, rust.map(|page| page.0.into_vec()));
        direct
    } else {
        Err(rust.unwrap_err())
    }
}

fn error(bytes: &[u8], expected: &PageRef) -> String {
    decode(bytes, &TREE, expected).unwrap_err()
}

/// Leaves and branches at the bounds of the entry count, key and value.
fn valid_pages() -> Vec<(Vec<u8>, PageRef)> {
    let mut pages = Vec::new();
    let numbered = |i: usize| format!("entry{i:05}").into_bytes();
    for entries in [1, 2, 127, MAX_PAGE_ENTRIES] {
        for level in [0, 1, 7, MAX_HEIGHT as u8 - 1] {
            pages.push(page(
                level,
                &(0..entries)
                    .map(|i| match (level, i % 5) {
                        (0, 4) => overflow(&numbered(i), 4_000 + i as u64),
                        (0, _) => inline(&numbered(i), i % 90),
                        _ => child(&numbered(i), 1 + i as u64, i as u64),
                    })
                    .collect::<Vec<_>>(),
            ));
        }
    }
    let long = |last: u8| {
        let mut key = vec![b'k'; MAX_KEY_BYTES];
        key[MAX_KEY_BYTES - 1] = last;
        key
    };
    let max = MAX_VALUE_BYTES as u64;
    pages.push(page(0, &[inline(b"", 0)]));
    pages.push(page(0, &[inline(b"", MAX_INLINE_VALUE), inline(b"\0", 0)]));
    pages.push(page(
        0,
        &[
            overflow(b"", MAX_INLINE_VALUE as u64 + 1),
            overflow(b"a", max),
        ],
    ));
    pages.push(page(
        0,
        &[
            inline(&long(1)[1..], 3),
            inline(&long(1), 3),
            overflow(&long(2), max),
        ],
    ));
    pages.push(page(
        1,
        &[
            child(b"", 1, 0),
            child(&long(1), 1, 0),
            child(&long(255), 2, 9),
        ],
    ));
    pages.push(page(
        1,
        &[child(b"", u64::MAX - 1, u64::MAX), child(b"a", 1, 0)],
    ));
    // Exactly the largest page, ending in a value and in a child.
    let mut entries: Vec<_> = (0..15)
        .map(|i| inline(&numbered(i), MAX_INLINE_VALUE))
        .collect();
    let rest = MAX_PAGE_BYTES - page(0, &entries).0.len();
    entries.push(inline(b"z", rest - 8));
    pages.push(page(0, &entries));
    let mut entries: Vec<_> = (0..30)
        .map(|i| {
            let mut key = vec![b'k'; MAX_KEY_BYTES - i];
            key[0] = i as u8;
            child(&key, 2, 3)
        })
        .collect();
    let rest = MAX_PAGE_BYTES - page(3, &entries).0.len();
    entries.push(child(&vec![b'z'; rest - 2 - CHILD_BYTES], 1, 1));
    pages.push(page(3, &entries));
    pages
}

#[test]
fn valid_pages_decode_to_the_same_offsets() {
    let pages = valid_pages();
    let largest = pages
        .iter()
        .filter(|(bytes, _)| bytes.len() == MAX_PAGE_BYTES);
    assert_eq!(largest.count(), 2);
    for (bytes, expected) in &pages {
        let offsets = decode(bytes, &TREE, expected).unwrap();
        assert_eq!(offsets[0] as usize, HEADER_BYTES);
        assert_eq!(
            offsets.len(),
            usize::from(u16::from_be_bytes([bytes[21], bytes[22]]))
        );
    }
}

#[test]
fn wrong_references_and_headers_are_refused_alike() {
    for (bytes, expected) in &valid_pages() {
        let differ = "ordered page aggregates differ from its reference";
        for (count, total) in [
            (expected.count.wrapping_add(1), expected.bytes),
            (expected.count.wrapping_sub(1), expected.bytes),
            (expected.count, expected.bytes.wrapping_add(1)),
            (expected.count, expected.bytes.wrapping_sub(1)),
            (expected.bytes.wrapping_add(1), expected.count),
            (0, 0),
        ] {
            let other = PageRef {
                count,
                bytes: total,
                ..*expected
            };
            assert_eq!(error(bytes, &other), differ);
        }
        for i in 0..16 {
            let mut tree = TREE;
            tree[i] ^= 1;
            let refused = decode(bytes, &tree, expected).unwrap_err();
            assert_eq!(refused, "ordered page tree differs");
        }
        for level in [expected.level ^ 1, 16, 17, 255] {
            let other = PageRef { level, ..*expected };
            assert_eq!(error(bytes, &other), "ordered page level differs");
            let mut relabeled = bytes.clone();
            relabeled[20] = level;
            let result = decode(&relabeled, &TREE, &other);
            if usize::from(level) >= MAX_HEIGHT {
                assert_eq!(result.unwrap_err(), "ordered page level differs");
            }
        }
        for magic in [*b"KOP0", *b"KOP2", *b"kOP1", [0; 4]] {
            let mut other = bytes.clone();
            other[..4].copy_from_slice(&magic);
            assert_eq!(error(&other, expected), "unsupported ordered page format");
        }
        for count in [0u16, 129, 256, u16::MAX] {
            let mut other = bytes.clone();
            other[21..23].copy_from_slice(&count.to_be_bytes());
            assert_eq!(
                error(&other, expected),
                "ordered page entry count is out of bounds"
            );
        }
        for extra in [1, 2, 64] {
            let mut other = bytes.clone();
            other.resize(bytes.len() + extra, 0);
            let message = if other.len() > MAX_PAGE_BYTES {
                "ordered page exceeds its bound"
            } else {
                "ordered page has trailing bytes"
            };
            assert_eq!(error(&other, expected), message);
        }
    }
    // The generated header repeats the size bound that decode checks first.
    let (bytes, expected) = page(0, &[inline(b"a", 1)]);
    let mut long = bytes;
    long.resize(MAX_PAGE_BYTES + 1, 0);
    let refused = text(makoto::parse(&long, &TREE, &expected)).unwrap_err();
    assert_eq!(refused, "ordered page exceeds its bound");
}

#[test]
fn every_truncation_is_refused_alike() {
    for (bytes, expected) in &valid_pages() {
        for len in 0..bytes.len() {
            let result = if bytes.len() < 1 << 10 {
                decode(&bytes[..len], &TREE, expected)
            } else {
                offsets(&bytes[..len], &TREE, expected)
            };
            assert_eq!(result.unwrap_err(), "truncated ordered page");
        }
    }
}

#[test]
fn single_byte_changes_are_judged_alike() {
    let mut seen = BTreeSet::new();
    for (bytes, expected) in &valid_pages() {
        let mut changed = bytes.clone();
        for i in 0..bytes.len() {
            let original = bytes[i];
            let small = bytes.len() < 1 << 10;
            let near = [
                original ^ 1,
                original.wrapping_add(1),
                original ^ 0x80,
                0,
                0xff,
            ];
            for value in near.into_iter().take(if small { 5 } else { 2 }) {
                changed[i] = value;
                if let Err(message) = offsets(&changed, &TREE, expected) {
                    seen.insert(message);
                }
            }
            changed[i] = original;
        }
        assert_eq!(&changed, bytes);
    }
    for (bytes, expected) in valid_pages().iter().filter(|(bytes, _)| bytes.len() < 300) {
        for i in 0..bytes.len() {
            for value in 0..=255 {
                let mut changed = bytes.clone();
                changed[i] = value;
                if let Err(message) = decode(&changed, &TREE, expected) {
                    seen.insert(message);
                }
            }
        }
    }
    // Together these pages reach every structural error of the Rust decoder.
    let expected = [
        "invalid ordered value tag",
        "inline value exceeds bound",
        "ordered child subtree is empty",
        "ordered page aggregates differ from its reference",
        "ordered page entry count is out of bounds",
        "ordered page has trailing bytes",
        "ordered page key exceeds bound",
        "ordered page keys are not strictly increasing",
        "ordered page level differs",
        "ordered page tree differs",
        "overflow value length is out of bounds",
        "page bytes overflow",
        "page count overflow",
        "truncated ordered page",
        "unsupported ordered page format",
    ];
    assert_eq!(seen, expected.map(String::from).into());
}

/// Several errors in one page. Both decoders must report the first.
#[test]
fn random_damage_is_judged_alike() {
    let mut state = 0x5eed_u64;
    let mut below = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    let pages = valid_pages();
    let mut accepted = 0;
    for _ in 0..200_000 {
        let (bytes, expected) = &pages[below(pages.len())];
        let mut bytes = bytes.clone();
        let mut expected = *expected;
        for _ in 0..below(4) {
            // Prefer the header and the first entries, which decide more.
            let bound = if below(2) == 0 {
                120.min(bytes.len())
            } else {
                bytes.len()
            };
            let at = below(bound);
            bytes[at] = match below(4) {
                0 => 0,
                1 => 0xff,
                2 => bytes[at] ^ (1 << below(8)),
                _ => below(256) as u8,
            };
        }
        match below(8) {
            0 => bytes.truncate(below(bytes.len() + 1)),
            1 => bytes.resize(
                (bytes.len() + below(70)).min(MAX_PAGE_BYTES),
                below(3) as u8,
            ),
            2 => expected.level = below(18) as u8,
            3 => expected.count = expected.count.wrapping_add(below(3) as u64),
            4 => expected.bytes = expected.bytes.wrapping_sub(below(3) as u64),
            _ => {}
        }
        accepted += usize::from(offsets(&bytes, &TREE, &expected).is_ok());
    }
    assert!((10_000..190_000).contains(&accepted), "{accepted} accepted");
}

#[test]
fn lengths_and_tags_are_bounded_alike() {
    let key = b"key";
    let field = HEADER_BYTES + 2 + key.len();
    let (inlined, expected) = page(0, &[inline(key, MAX_INLINE_VALUE)]);
    for tag in 0..=255 {
        let mut other = inlined.clone();
        other[field] = tag;
        let result = decode(&other, &TREE, &expected);
        match tag {
            0 => drop(result.unwrap()),
            1 => assert_eq!(
                result.unwrap_err(),
                "overflow value length is out of bounds"
            ),
            _ => assert_eq!(result.unwrap_err(), "invalid ordered value tag"),
        }
    }
    for len in [0, 1, 2047, 2049, 4096, 1 << 16, 1 << 24, 1 << 31, u32::MAX] {
        let mut other = inlined.clone();
        other[field + 1..field + 5].copy_from_slice(&len.to_be_bytes());
        let message = if len > MAX_INLINE_VALUE as u32 {
            "inline value exceeds bound"
        } else {
            "ordered page has trailing bytes"
        };
        assert_eq!(error(&other, &expected), message);
    }
    let max = MAX_VALUE_BYTES as u64;
    for len in [
        0,
        1,
        2048,
        2049,
        2050,
        max - 1,
        max,
        max + 1,
        1 << 32,
        (1 << 32) + 4000,
        1 << 63,
        u64::MAX,
    ] {
        // The parent's byte total wraps here as it does in a release build:
        // `entry_aggregates` adds without a check and would stop a debug build.
        let entry = overflow(key, len);
        let bytes = encode_page(&TREE, 0, &[entry.as_slice()]);
        let expected = reference(&bytes, 0, 1, (key.len() as u64).wrapping_add(len));
        let result = decode(&bytes, &TREE, &expected);
        if (2049..=max).contains(&len) {
            result.unwrap();
        } else {
            assert_eq!(
                result.unwrap_err(),
                "overflow value length is out of bounds"
            );
        }
        // The length is judged only once the hash after it is present.
        assert_eq!(
            error(&bytes[..bytes.len() - 1], &expected),
            "truncated ordered page"
        );
    }
    for len in [1025u16, 1026, 4096, u16::MAX] {
        let (mut bytes, expected) = page(0, &[inline(key, 0)]);
        bytes[HEADER_BYTES..HEADER_BYTES + 2].copy_from_slice(&len.to_be_bytes());
        assert_eq!(error(&bytes, &expected), "ordered page key exceeds bound");
    }
    let (bytes, expected) = page(
        0,
        &(0..129u16)
            .map(|i| inline(&i.to_be_bytes(), 0))
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        error(&bytes, &expected),
        "ordered page entry count is out of bounds"
    );
}

#[test]
fn branch_totals_are_bounded_alike() {
    let run = |children: &[(u64, u64)]| {
        let entries: Vec<_> = (0u8..)
            .zip(children)
            .map(|(i, (count, bytes))| child(&[i], *count, *bytes))
            .collect();
        let (bytes, expected) = page(2, &entries);
        decode(&bytes, &TREE, &expected).map(|offsets| offsets.len())
    };
    let max = u64::MAX;
    assert_eq!(run(&[(max, max)]), Ok(1));
    assert_eq!(run(&[(max - 2, max - 1), (1, 0), (1, 1)]), Ok(3));
    assert_eq!(run(&[(1, max), (1, 0), (max - 2, 0)]), Ok(3));
    for (children, message) in [
        (&[(0, 0)][..], "ordered child subtree is empty"),
        (&[(max, max), (0, 1)], "ordered child subtree is empty"),
        (&[(max, 0), (1, 0)], "page count overflow"),
        (&[(max, max), (1, 1)], "page count overflow"),
        (&[(1, max), (1, 1)], "page bytes overflow"),
        (&[(1, 1), (1, max), (0, 0)], "page bytes overflow"),
        (&[(1 << 63, 0), (1 << 63, 0)], "page count overflow"),
        (&[(1, 1 << 63), (1, 1 << 63)], "page bytes overflow"),
    ] {
        assert_eq!(run(children).unwrap_err(), message, "{children:?}");
    }
}

/// The generated comparison hands the bytes that both keys have to `memcmp`.
/// Cover every length around its word and block steps and every first unequal
/// byte.
#[test]
fn keys_are_ordered_as_byte_strings() {
    let check = |a: &[u8], b: &[u8]| {
        for (x, y) in [(a, b), (b, a)] {
            let (bytes, expected) = page(0, &[inline(x, 0), inline(y, 0)]);
            let result = offsets(&bytes, &TREE, &expected);
            if x < y {
                assert_eq!(result.unwrap().len(), 2);
            } else {
                let message = "ordered page keys are not strictly increasing";
                assert_eq!(result.unwrap_err(), message);
            }
        }
    };
    let base: Vec<u8> = (0..MAX_KEY_BYTES).map(|i| (i * 89 + 128) as u8).collect();
    let lengths: Vec<usize> = (0..=34)
        .chain([40, 63, 64, 65, 96, 97, 103, 104, 105, 160, 161, 200])
        .collect();
    for &a in &lengths {
        for &b in &lengths {
            check(&base[..a], &base[..b]);
            for at in 0..a.min(b) {
                // The signed order of the changed byte is the reverse.
                let mut other = base[..b].to_vec();
                other[at] ^= 0x80;
                check(&base[..a], &other);
                if at + 1 < b {
                    // A later byte that disagrees must not decide.
                    other[at + 1] = if other[at] < base[at] { 0xff } else { 0 };
                    check(&base[..a], &other);
                }
            }
        }
    }
    for at in 0..MAX_KEY_BYTES {
        let mut other = base.clone();
        other[at] ^= 1;
        check(&base, &other);
    }
    check(&base, &base[..MAX_KEY_BYTES - 1]);
}
