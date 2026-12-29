//! Independent differential driver of the ordered page decoder (2026-12-23).
//!
//! Every input goes through `Page::decode`, the function that the store calls.
//! Build the crate's tests twice, with and without `makoto-pages`. The build
//! without the feature runs the Rust decoder, the other the generated one. Each
//! writes the digest of its results for every 4,096 inputs, and the two files
//! must be equal. With PAGE_DIFF_STREAM the build without the feature also
//! writes each input with the Rust result, for
//! `page_differential_independent.c`, which runs the generated C alone under
//! sanitizers. The pages are encoded here from the format, not by the store.
//!
//! This file is not part of the crate. In a copy of the repository, place it in
//! crates/kasumi-store/src/ordered_pages/, add
//! `#[cfg(test)] mod page_differential_independent;` to ordered_pages.rs, build
//! `cargo test --release -p kasumi-store --lib --no-run` with and without
//! `--features makoto-pages`, and run both executables with the filter
//! `page_differential` and PAGE_DIFF_OUT set. PAGE_DIFF_STREAM can name a pipe,
//! PAGE_DIFF_SEED and PAGE_DIFF_PAGES choose the random pages, and
//! PAGE_DIFF_DUMP=group:chunk prints the inputs of one digest.
use super::*;
use std::{collections::BTreeMap, fs::File, io::BufWriter, io::Write};

const TREE: [u8; 16] = [0, 255, 1, 254, 2, 128, 127, 3, 9, 8, 7, 6, 5, 4, 3, 200];
const MAX: usize = 32768;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
}

/// What the parent's reference claims, and the tree the reader asks for.
#[derive(Clone, Copy)]
struct Claim {
    tree: [u8; 16],
    level: u8,
    count: u64,
    bytes: u64,
}

#[derive(Clone)]
enum Value {
    Inline(Vec<u8>),
    /// A length field that need not match the bytes that follow it.
    Raw(u32, Vec<u8>),
    Overflow(u64),
    Child(u64, u64),
    Tag(u8, Vec<u8>),
}
#[derive(Clone)]
struct Entry {
    key: Vec<u8>,
    value: Value,
}
fn entry(key: impl Into<Vec<u8>>, value: Value) -> Entry {
    let key = key.into();
    Entry { key, value }
}

#[derive(Clone)]
struct Built {
    bytes: Vec<u8>,
    claim: Claim,
    /// Offsets of the bytes that decide the structure.
    fields: Vec<usize>,
}

fn build_counted(level: u8, count: u16, entries: &[Entry]) -> Built {
    let mut bytes = b"KOP1".to_vec();
    bytes.extend(TREE);
    bytes.push(level);
    bytes.extend(count.to_be_bytes());
    let mut fields: Vec<_> = (0..23).collect();
    let mut claim = Claim {
        tree: TREE,
        level,
        count: 0,
        bytes: 0,
    };
    for Entry { key, value } in entries {
        let start = bytes.len();
        bytes.extend((key.len() as u16).to_be_bytes());
        bytes.extend(key);
        fields.extend(start..start + 2 + key.len().min(12));
        let at = bytes.len();
        if key.len() > 12 {
            fields.extend(at - 4..at);
        }
        let mut add = |count: u64, total: u64| {
            claim.count = claim.count.wrapping_add(count);
            claim.bytes = claim.bytes.wrapping_add(total);
        };
        match value {
            Value::Inline(value) => {
                bytes.push(0);
                bytes.extend((value.len() as u32).to_be_bytes());
                bytes.extend(value);
                fields.extend(at..at + 5);
                add(1, (key.len() + value.len()) as u64);
            }
            Value::Raw(len, value) => {
                bytes.push(0);
                bytes.extend(len.to_be_bytes());
                bytes.extend(value);
                fields.extend(at..at + 5);
                add(1, key.len() as u64 + u64::from(*len));
            }
            Value::Overflow(len) => {
                bytes.push(1);
                bytes.extend([0xA5; 16]);
                bytes.extend(len.to_be_bytes());
                bytes.extend([0x5A; 32]);
                fields.extend((at..at + 2).chain(at + 17..at + 25));
                add(1, (key.len() as u64).wrapping_add(*len));
            }
            Value::Child(count, total) => {
                bytes.extend([0x11; 16]);
                bytes.extend([0x22; 32]);
                bytes.extend(count.to_be_bytes());
                bytes.extend(total.to_be_bytes());
                fields.extend(at + 48..at + 64);
                add(*count, *total);
            }
            Value::Tag(tag, rest) => {
                bytes.push(*tag);
                bytes.extend(rest);
                fields.push(at);
                add(1, key.len() as u64);
            }
        }
    }
    Built {
        bytes,
        claim,
        fields,
    }
}
fn build(level: u8, entries: &[Entry]) -> Built {
    build_counted(level, entries.len() as u16, entries)
}

fn status(message: &str) -> u32 {
    match message {
        "ordered page exceeds its bound" => 200,
        "truncated ordered page" => 201,
        "unsupported ordered page format" => 202,
        "ordered page tree differs" => 203,
        "ordered page level differs" => 204,
        "ordered page entry count is out of bounds" => 205,
        "ordered page key exceeds bound" => 206,
        "ordered page keys are not strictly increasing" => 207,
        "inline value exceeds bound" => 208,
        "overflow value length is out of bounds" => 209,
        "invalid ordered value tag" => 210,
        "ordered child subtree is empty" => 211,
        "page count overflow" => 212,
        "page bytes overflow" => 213,
        "ordered page has trailing bytes" => 214,
        "ordered page aggregates differ from its reference" => 215,
        "ordered page hash differs from its reference" => 300,
        other => panic!("unexpected error {other}"),
    }
}

struct Sink {
    digests: BufWriter<File>,
    stream: Option<BufWriter<File>>,
    group: String,
    base: Vec<u8>,
    cases: u64,
    total: u64,
    hash: u64,
    seen: BTreeMap<(String, u32), u64>,
    dump: Option<(String, u64)>,
}

impl Sink {
    fn open() -> Option<Self> {
        let path = std::env::var_os("PAGE_DIFF_OUT")?;
        Some(Self {
            digests: BufWriter::new(File::create(path).unwrap()),
            stream: std::env::var_os("PAGE_DIFF_STREAM")
                .map(|path| BufWriter::with_capacity(1 << 20, File::create(path).unwrap())),
            group: String::new(),
            base: Vec::new(),
            cases: 0,
            total: 0,
            hash: 0,
            seen: BTreeMap::new(),
            dump: std::env::var("PAGE_DIFF_DUMP").ok().map(|chunk| {
                let (group, index) = chunk.rsplit_once(':').unwrap();
                (group.to_owned(), index.parse().unwrap())
            }),
        })
    }
    fn mix(&mut self, x: u64) {
        self.hash = (self.hash.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn chunk(&mut self) {
        writeln!(
            self.digests,
            "{} {} {:016x}",
            self.group,
            (self.cases - 1) / 4096,
            self.hash
        )
        .unwrap();
    }
    fn group(&mut self, name: &str) {
        if !self.cases.is_multiple_of(4096) {
            self.chunk();
        }
        if !self.group.is_empty() {
            writeln!(self.digests, "{} cases {}", self.group, self.cases).unwrap();
        }
        self.total += self.cases;
        (self.group, self.cases, self.hash) = (name.to_owned(), 0, 0);
    }
    /// Decode as the store does, under a reference with the hash of `bytes`.
    fn judge(&mut self, bytes: &[u8], claim: &Claim, sha256: Option<[u8; 32]>) -> (u32, Vec<u32>) {
        let expected = PageRef {
            id: PageId([1; 16]),
            sha256: sha256.unwrap_or_else(|| Sha256::digest(bytes).into()),
            level: claim.level,
            count: claim.count,
            bytes: claim.bytes,
        };
        let (status, offsets) = match Page::decode(bytes, &claim.tree, &expected) {
            Ok(page) => {
                assert_eq!(&*page.bytes, bytes);
                assert_eq!(
                    (page.level, page.count, page.logical),
                    (claim.level, claim.count, claim.bytes)
                );
                assert!(!page.offsets.is_empty());
                (0, page.offsets.into_vec())
            }
            Err(error) => {
                assert_eq!(error.chain().count(), 1);
                (status(&error.to_string()), Vec::new())
            }
        };
        self.mix(u64::from(status) << 32 | offsets.len() as u64);
        for offset in &offsets {
            self.mix(u64::from(*offset));
        }
        if let Some((group, chunk)) = &self.dump
            && *group == self.group
            && *chunk == self.cases / 4096
        {
            eprintln!(
                "{group} case {} status {status} offsets {offsets:?} level {} count {} bytes {} tree {} page {}",
                self.cases,
                claim.level,
                claim.count,
                claim.bytes,
                hex::encode(claim.tree),
                hex::encode(bytes)
            );
        }
        *self.seen.entry((self.group.clone(), status)).or_default() += 1;
        self.cases += 1;
        if self.cases.is_multiple_of(4096) {
            self.chunk();
        }
        (status, offsets)
    }
    fn record(&mut self, op: &[u8], claim: &Claim, result: (u32, Vec<u32>)) -> u32 {
        if let Some(out) = &mut self.stream {
            out.write_all(op).unwrap();
            out.write_all(&claim.tree).unwrap();
            out.write_all(&[claim.level]).unwrap();
            out.write_all(&claim.count.to_le_bytes()).unwrap();
            out.write_all(&claim.bytes.to_le_bytes()).unwrap();
            out.write_all(&result.0.to_le_bytes()).unwrap();
            out.write_all(&(result.1.len() as u32).to_le_bytes())
                .unwrap();
            for offset in &result.1 {
                out.write_all(&offset.to_le_bytes()).unwrap();
            }
        }
        result.0
    }
    /// A whole page. Later `patch` and `cut` calls refer to it.
    fn full(&mut self, bytes: &[u8], claim: &Claim) -> u32 {
        let result = self.judge(bytes, claim, None);
        self.base.clear();
        self.base.extend_from_slice(bytes);
        let mut op = Vec::new();
        if self.stream.is_some() {
            op.push(b'F');
            op.extend((bytes.len() as u32).to_le_bytes());
            op.extend_from_slice(bytes);
        }
        self.record(&op, claim, result)
    }
    /// The base page with one byte changed.
    fn patch(&mut self, at: usize, value: u8, claim: &Claim) -> u32 {
        let mut base = std::mem::take(&mut self.base);
        let original = std::mem::replace(&mut base[at], value);
        let result = self.judge(&base, claim, None);
        base[at] = original;
        self.base = base;
        let mut op = vec![b'P'];
        op.extend((at as u32).to_le_bytes());
        op.push(value);
        self.record(&op, claim, result)
    }
    /// The first `len` bytes of the base page.
    fn cut(&mut self, len: usize, claim: &Claim) -> u32 {
        let base = std::mem::take(&mut self.base);
        let result = self.judge(&base[..len], claim, None);
        self.base = base;
        let mut op = vec![b'T'];
        op.extend((len as u32).to_le_bytes());
        self.record(&op, claim, result)
    }
    fn finish(mut self) {
        self.group("");
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for ((group, status), n) in &self.seen {
            groups
                .entry(group.clone())
                .or_default()
                .push(format!("{status}:{n}"));
        }
        for (group, seen) in groups {
            writeln!(self.digests, "SEEN {group} {}", seen.join(" ")).unwrap();
        }
        writeln!(self.digests, "TOTAL {}", self.total).unwrap();
        self.digests.flush().unwrap();
        if let Some(mut stream) = self.stream {
            stream.write_all(b"E").unwrap();
            stream.flush().unwrap();
        }
    }
}

/// Strictly increasing keys of a random style. Some styles share long prefixes,
/// some differ only by length, some use bytes on both sides of 0x80.
fn keys(rng: &mut Rng, count: usize, room: usize) -> Vec<Vec<u8>> {
    let style = rng.below(6);
    let prefix: Vec<u8> = (0..[0, 3, 12, 40, 200, 1000][rng.below(6)])
        .map(|_| rng.next() as u8)
        .collect();
    let mut set = std::collections::BTreeSet::new();
    let mut spent = 0;
    for i in 0..count * 3 {
        let mut key = if rng.chance(12) { Vec::new() } else { prefix.clone() };
        match style {
            0 => key.extend(format!("{:05}", rng.below(99_999)).as_bytes()),
            1 => key.extend((0..rng.below(20)).map(|_| [0, 0x7f, 0x80, 0xff][rng.below(4)])),
            2 => key.extend(vec![rng.below(2) as u8 * 255; rng.below(150)]),
            3 => key.extend((0..rng.below(24)).map(|_| rng.next() as u8)),
            4 => key.extend((i as u64).to_be_bytes()),
            _ => {
                key.extend((0..rng.below(40)).map(|j| j as u8));
                if let Some(last) = key.last_mut() {
                    *last = rng.next() as u8;
                }
            }
        }
        key.truncate(1024);
        if spent + key.len() + 80 > room {
            break;
        }
        spent += key.len() + 66;
        set.insert(key);
        if set.len() == count {
            break;
        }
    }
    if set.is_empty() {
        set.insert(b"only".to_vec());
    }
    set.into_iter().collect()
}

fn structured(rng: &mut Rng) -> (u8, Vec<Entry>) {
    let level = if rng.chance(2) { 0 } else { 1 + rng.below(15) as u8 };
    let count = match rng.below(8) {
        0 => 1,
        1 => 2,
        2 => 127,
        3 => 128,
        4 => 1 + rng.below(6),
        _ => 1 + rng.below(128),
    };
    let mut room = MAX - 23;
    let keys = keys(rng, count, room);
    room -= keys.iter().map(|key| key.len() + 66).sum::<usize>().min(room);
    let entries = keys
        .into_iter()
        .map(|key| {
            let value = if level > 0 {
                let n = match rng.below(12) {
                    0 => 1 << 40,
                    _ => 1 + rng.below(5_000) as u64,
                };
                Value::Child(n, rng.below(1 << 30) as u64)
            } else if rng.chance(6) {
                Value::Overflow(2049 + rng.below(33_554_432 - 2048) as u64)
            } else {
                let len = match rng.below(9) {
                    0 => 0,
                    1 => 2048,
                    2 => rng.below(2049),
                    _ => rng.below(120),
                };
                let len = len.min(room);
                room -= len;
                Value::Inline((0..len).map(|i| i as u8).collect())
            };
            entry(key, value)
        })
        .collect();
    (level, entries)
}

/// Random pages of every level and shape, each also with a wrong claim and
/// with several faults at once.
fn random(sink: &mut Sink, seed: u64, pages: usize) {
    let mut rng = Rng(seed);
    let mut accepted = 0;
    for _ in 0..pages {
        let (level, mut entries) = structured(&mut rng);
        let built = build(level, &entries);
        assert!(built.bytes.len() <= MAX, "{}", built.bytes.len());
        accepted += u64::from(sink.full(&built.bytes, &built.claim) == 0);
        for _ in 0..2 {
            let mut claim = built.claim;
            match rng.below(9) {
                0 => claim.count = claim.count.wrapping_add(1),
                1 => claim.count = claim.count.wrapping_sub(1),
                2 => claim.bytes ^= 1 << rng.below(64),
                3 => claim.count ^= 1 << rng.below(64),
                4 => std::mem::swap(&mut claim.count, &mut claim.bytes),
                5 => claim.level = rng.next() as u8,
                6 => claim.tree[rng.below(16)] ^= 1 << rng.below(8),
                7 => claim.bytes = claim.bytes.wrapping_sub(1),
                _ => claim.level = claim.level.wrapping_add(1),
            }
            sink.cut(built.bytes.len(), &claim);
        }
        // Faults between entries: swapped, repeated and truncated keys.
        if entries.len() > 1 {
            let at = rng.below(entries.len() - 1);
            match rng.below(4) {
                0 => entries.swap(at, at + 1),
                1 => entries[at + 1].key = entries[at].key.clone(),
                2 => {
                    let mut key = entries[at + 1].key.clone();
                    key.push(0);
                    key.truncate(1024);
                    entries[at].key = key;
                }
                _ => {
                    let mut key = entries[at].key.clone();
                    key.pop();
                    entries[at + 1].key = key;
                }
            }
            let other = build(level, &entries);
            if other.bytes.len() <= MAX {
                sink.full(&other.bytes, &other.claim);
            }
        }
        // Several damaged bytes, most of them in fields, then a new length.
        for _ in 0..6 {
            let mut bytes = built.bytes.clone();
            for _ in 0..1 + rng.below(4) {
                let at = if rng.chance(5) {
                    rng.below(bytes.len())
                } else if rng.chance(8) {
                    rng.below(23)
                } else {
                    built.fields[rng.below(built.fields.len())]
                };
                bytes[at] = match rng.below(5) {
                    0 => 0,
                    1 => 1,
                    2 => 255,
                    3 => bytes[at] ^ (1 << rng.below(8)),
                    _ => rng.next() as u8,
                };
            }
            match rng.below(6) {
                0 => bytes.truncate(rng.below(bytes.len() + 1)),
                1 => bytes.resize((bytes.len() + 1 + rng.below(90)).min(MAX), 0),
                2 => bytes.extend_from_slice(&built.bytes[23..built.bytes.len().min(600)]),
                _ => {}
            }
            sink.full(&bytes, &built.claim);
        }
    }
    assert!(accepted == pages as u64, "{accepted} of {pages}");
}

/// Pages that together hold every kind of field, at and near its bounds.
fn representatives() -> Vec<(&'static str, Built)> {
    let k = |n: usize, last: u8| {
        let mut key = vec![0x61; n];
        if let Some(byte) = key.last_mut() {
            *byte = last;
        }
        key
    };
    let inline = |n: usize| Value::Inline(vec![0; n]);
    let mut pages = vec![
        ("one_empty", build(0, &[entry(vec![], inline(0))])),
        (
            "leaf_small",
            build(
                0,
                &[
                    entry(k(1, 0x7f), inline(3)),
                    entry(k(1, 0x80), Value::Overflow(2049)),
                    entry(vec![0x81; 8], inline(0)),
                    entry(vec![0xff; 9], Value::Overflow(33_554_432)),
                    entry(vec![0xff; 10], inline(20)),
                ],
            ),
        ),
        (
            "branch_small",
            build(
                1,
                &[
                    entry(vec![], Value::Child(1, 0)),
                    entry(k(3, 1), Value::Child(u64::MAX - 7, 5)),
                    entry(k(3, 2), Value::Child(3, u64::MAX - 9)),
                    entry(k(20, 2), Value::Child(3, 4)),
                ],
            ),
        ),
        (
            "branch_top",
            build(15, &[entry(k(17, 1), Value::Child(1, 1))]),
        ),
        (
            "leaf_long_keys",
            build(
                0,
                &[
                    entry(k(1023, 1), inline(0)),
                    entry(k(1024, 1), inline(1)),
                    entry(k(1024, 2), Value::Overflow(4000)),
                ],
            ),
        ),
        (
            "leaf128",
            build(
                0,
                &(0..128u32)
                    .map(|i| {
                        let mut key = vec![7; 20];
                        key.extend((i * 0x0101).to_be_bytes());
                        entry(key, if i % 9 == 4 { Value::Overflow(5000) } else { inline(8) })
                    })
                    .collect::<Vec<_>>(),
            ),
        ),
        (
            "branch128",
            build(
                2,
                &(0..128u32)
                    .map(|i| entry(i.to_be_bytes(), Value::Child(1 + u64::from(i), 9)))
                    .collect::<Vec<_>>(),
            ),
        ),
    ];
    // Exactly the largest page.
    let mut entries: Vec<_> = (0..15u8).map(|i| entry(vec![i], inline(2048))).collect();
    let used = build(0, &entries).bytes.len();
    entries.push(entry(vec![200], inline(MAX - used - 8)));
    pages.push(("leaf_max", build(0, &entries)));
    let mut entries: Vec<_> = (0..29u8)
        .map(|i| {
            let mut key = vec![i];
            key.extend(vec![0x80; 1023]);
            entry(key, Value::Child(1, 1))
        })
        .collect();
    let used = build(1, &entries).bytes.len();
    let rest = MAX - used;
    let half = rest / 2;
    entries.push(entry(vec![100; half - 66], Value::Child(1, 1)));
    entries.push(entry(vec![101; rest - half - 66], Value::Child(1, 1)));
    pages.push(("branch_max", build(1, &entries)));
    for (name, page) in &pages {
        if name.ends_with("_max") {
            assert_eq!(page.bytes.len(), MAX);
        }
    }
    pages
}

fn single_bytes(sink: &mut Sink) {
    for (name, page) in representatives() {
        sink.group(&format!("byte_{name}"));
        assert_eq!(sink.full(&page.bytes, &page.claim), 0, "{name}");
        let every = page.bytes.len() < 700;
        for at in 0..page.bytes.len() {
            let original = page.bytes[at];
            if every || page.fields.binary_search(&at).is_ok() {
                for value in 0..=255 {
                    if value != original {
                        sink.patch(at, value, &page.claim);
                    }
                }
            } else {
                for value in [original ^ 1, original ^ 0x80, !original] {
                    sink.patch(at, value, &page.claim);
                }
            }
        }
    }
}

fn truncations(sink: &mut Sink) {
    for (name, page) in representatives() {
        sink.group(&format!("cut_{name}"));
        sink.full(&page.bytes, &page.claim);
        for len in 0..page.bytes.len() {
            sink.cut(len, &page.claim);
        }
        for extra in 1..=80 {
            let mut bytes = page.bytes.clone();
            bytes.resize(page.bytes.len() + extra, 0);
            let status = sink.full(&bytes, &page.claim);
            assert_eq!(status, if bytes.len() > MAX { 200 } else { 214 });
        }
    }
}

fn bounds(sink: &mut Sink) {
    let inline = |n: usize| Value::Inline(vec![3; n]);
    let claim = Claim {
        tree: TREE,
        level: 0,
        count: 0,
        bytes: 0,
    };
    sink.group("header");
    sink.full(&[], &claim);
    for level in [0u8, 1, 15] {
        for count in [0u16, 1, 2, 127, 128, 129, 130, 255, 256, 257, 384, 0x8000, 65535] {
            for present in [0usize, 1, 2, 127, 128, 129] {
                let entries: Vec<_> = (0..present as u16)
                    .map(|i| {
                        let value = if level == 0 { inline(1) } else { Value::Child(1, 1) };
                        entry(i.to_be_bytes(), value)
                    })
                    .collect();
                let page = build_counted(level, count, &entries);
                for (n, total) in [(page.claim.count, page.claim.bytes), (0, 0), (u64::from(count), 3 * u64::from(count))] {
                    sink.full(&page.bytes, &Claim { count: n, bytes: total, ..page.claim });
                }
            }
        }
    }
    // Every level in the page against every expected level.
    for (level, value) in [(0u8, inline(4)), (1, Value::Child(9, 4))] {
        let page = build(level, &[entry(*b"k", value)]);
        for written in 0..=255u8 {
            let mut bytes = page.bytes.clone();
            bytes[20] = written;
            for expected in 0..=255 {
                let claim = Claim { level: expected, ..page.claim };
                if expected == 0 {
                    sink.full(&bytes, &claim);
                } else {
                    sink.cut(bytes.len(), &claim);
                }
            }
        }
        // Every byte of the tree, and every byte of the format mark.
        for at in 0..20 {
            for value in 0..=255 {
                let mut bytes = page.bytes.clone();
                bytes[at] = value;
                sink.full(&bytes, &page.claim);
                if at >= 4 {
                    let mut tree = TREE;
                    tree[at - 4] = value;
                    sink.full(&page.bytes, &Claim { tree, ..page.claim });
                }
            }
        }
    }

    sink.group("key_bounds");
    for level in [0u8, 3] {
        let value = |n| if level == 0 { inline(n) } else { Value::Child(1, 0) };
        for len in [0usize, 1, 2, 255, 256, 1022, 1023, 1024, 1025, 1026, 2047, 2048, 4096, 32000] {
            for first in [true, false] {
                let mut entries = vec![entry(vec![0xEE; len], value(0))];
                if !first {
                    entries.insert(0, entry(vec![], value(2)));
                }
                let page = build(level, &entries);
                sink.full(&page.bytes, &page.claim);
                // The key stops short, by up to three bytes and at its length.
                for less in 1..=70.min(page.bytes.len()) {
                    sink.cut(page.bytes.len() - less, &page.claim);
                }
            }
        }
        // A key length far beyond the page, at each distance from its end.
        for len in [0u16, 1, 1023, 1024, 1025, 0x7fff, 0x8000, 0xfffe, 0xffff] {
            for rest in 0..70usize {
                let mut page = build_counted(level, 1, &[]);
                page.bytes.extend(len.to_be_bytes());
                page.bytes.extend(vec![0; rest]);
                sink.full(&page.bytes, &page.claim);
            }
        }
    }

    sink.group("value_bounds");
    // Inline lengths around the bound and those whose 32-bit end would wrap.
    for prefix in [0usize, 1, 40] {
        for present in [0usize, 1, 5, 2047, 2048, 2049, 2050] {
            let near = (23 + 2 + prefix + 5) as u32;
            let mut lens = vec![0, 1, present as u32, 2047, 2048, 2049, 65535, 65536, 65536 + present as u32];
            lens.extend([1 << 16, 1 << 24, 1 << 31, u32::MAX, (1 << 31) + present as u32]);
            lens.extend((0..80).map(|d| u32::MAX - d));
            lens.extend((0..8).map(|d| 0u32.wrapping_sub(near).wrapping_add(d)));
            lens.extend((0..8).map(|d| 0u32.wrapping_sub(near).wrapping_add(present as u32).wrapping_sub(d)));
            for len in lens {
                let page = build(0, &[entry(vec![5; prefix], Value::Raw(len, vec![0; present]))]);
                sink.full(&page.bytes, &page.claim);
                let actual = Claim { bytes: (prefix + present) as u64, ..page.claim };
                sink.cut(page.bytes.len(), &actual);
                let two = [
                    entry(vec![5; prefix], Value::Raw(len, vec![0; present])),
                    entry(vec![6; prefix + 1], inline(3)),
                ];
                let page = build(0, &two);
                sink.full(&page.bytes, &page.claim);
            }
        }
    }
    let lengths = [
        0u64, 1, 2047, 2048, 2049, 2050, 33_554_431, 33_554_432, 33_554_433, 1 << 32, (1 << 32) + 2049,
        (1 << 32) + 33_554_432, 1 << 33, 1 << 63, (1 << 63) + 4096, u64::MAX, u64::MAX - 4096, 4096 << 8, 4096 << 32,
    ];
    for len in lengths {
        for prefix in [0usize, 33] {
            let page = build(0, &[entry(vec![5; prefix], Value::Overflow(len))]);
            sink.full(&page.bytes, &page.claim);
            for less in 1..=60 {
                sink.cut(page.bytes.len() - less, &page.claim);
            }
            sink.cut(page.bytes.len(), &Claim { bytes: page.claim.bytes & 0xffff_ffff, ..page.claim });
        }
    }
    for tag in 0..=255u8 {
        for rest in [0usize, 3, 4, 5, 55, 56, 57] {
            let page = build(0, &[entry(*b"t", Value::Tag(tag, vec![0; rest]))]);
            sink.full(&page.bytes, &page.claim);
        }
    }
    // The largest total a leaf can reach.
    let page = build(0, &(0..128u8).map(|i| entry(vec![i], Value::Overflow(33_554_432))).collect::<Vec<_>>());
    assert_eq!(sink.full(&page.bytes, &page.claim), 0);
    sink.cut(page.bytes.len(), &Claim { bytes: page.claim.bytes & 0xffff_ffff, ..page.claim });

    sink.group("page_bounds");
    for (level, name) in [(0u8, "leaf_max"), (1, "branch_max")] {
        let (_, page) = representatives().into_iter().find(|(n, _)| *n == name).unwrap();
        assert_eq!(page.claim.level, level);
        for len in [MAX - 2, MAX - 1, MAX, MAX + 1, MAX + 2, 40_000, 65_535, 65_536, 65_536 + 23, 70_000, 98_304] {
            let mut bytes = page.bytes.clone();
            bytes.resize(len, 0);
            sink.full(&bytes, &page.claim);
        }
        // Damaged and too long. The size is judged first.
        let mut bytes = page.bytes.clone();
        bytes[0] = 0;
        bytes.push(0);
        assert_eq!(sink.full(&bytes, &page.claim), 200);
    }
    // A last value that ends one byte beside the largest page.
    for less in 0..12 {
        let mut entries: Vec<_> = (0..15u8).map(|i| entry(vec![i], inline(2048))).collect();
        let used = build(0, &entries).bytes.len();
        entries.push(entry(vec![200], inline(MAX + 4 - less - used - 8)));
        let page = build(0, &entries);
        sink.full(&page.bytes, &page.claim);
        let mut short = page.bytes.clone();
        short.truncate(MAX);
        sink.full(&short, &page.claim);
        short.resize(MAX, 0);
        sink.full(&short, &page.claim);
    }

    sink.group("totals");
    let max = u64::MAX;
    let picks = [0, 1, 2, 3, 1 << 31, 1 << 32, (1 << 32) - 1, 1 << 63, (1 << 63) - 1, max - 2, max - 1, max];
    for a in picks {
        for b in picks {
            for c in picks {
                for d in picks {
                    let page = build(1, &[entry(*b"a", Value::Child(a, b)), entry(*b"b", Value::Child(c, d))]);
                    sink.full(&page.bytes, &page.claim);
                }
            }
        }
    }
    for (a, b, c) in [(max, 0, 1), (max - 1, 1, 1), (1 << 63, 1 << 63, 1), (5, 0, max), (1, max, 0)] {
        for (x, y, z) in [(max, 0, 1), (0, 0, 0), (max - 1, 1, 0), (max - 1, 1, 1), (1 << 63, 0, 1 << 63)] {
            let children = [(b"a", a, x), (b"b", b, y), (b"c", c, z)];
            let page = build(4, &children.map(|(key, n, m)| entry(*key, Value::Child(n, m))));
            sink.full(&page.bytes, &page.claim);
            for delta in [1, max, 1 << 32, 1 << 63] {
                sink.cut(page.bytes.len(), &Claim { count: page.claim.count.wrapping_add(delta), ..page.claim });
                sink.cut(page.bytes.len(), &Claim { bytes: page.claim.bytes.wrapping_add(delta), ..page.claim });
            }
        }
    }
}

/// Key order: every pair of short strings over bytes that separate signed from
/// unsigned order, then every length and first difference around word sizes.
fn order(sink: &mut Sink) {
    sink.group("order_short");
    let mut words: Vec<Vec<u8>> = vec![vec![]];
    let mut from = 0;
    for _ in 0..4 {
        let to = words.len();
        for i in from..to {
            for byte in [0, 0x7f, 0x80, 0xff] {
                let mut word = words[i].clone();
                word.push(byte);
                words.push(word);
            }
        }
        from = to;
    }
    for a in &words {
        for b in &words {
            let page = build(0, &[entry(a.clone(), Value::Inline(vec![])), entry(b.clone(), Value::Inline(vec![]))]);
            let status = sink.full(&page.bytes, &page.claim);
            assert_eq!(status, if a < b { 0 } else { 207 });
        }
    }
    sink.group("order_long");
    let lens: Vec<usize> = (0..=72).chain([95, 96, 97, 127, 128, 129, 255, 256, 257]).collect();
    let mut rng = Rng(0x0bde);
    for &a in &lens {
        for &b in &lens {
            let shared: Vec<u8> = (0..a.max(b)).map(|_| rng.next() as u8).collect();
            for at in 0..=a.min(b) {
                let (x, mut y) = (shared[..a].to_vec(), shared[..b].to_vec());
                if at < b {
                    y[at] ^= 1 << rng.below(8);
                    // What follows the first difference must not matter.
                    y[at + 1..].iter_mut().for_each(|byte| *byte = rng.next() as u8);
                }
                // Neighbors of the shorter key must not be read as part of it.
                let level = (at % 2) as u8;
                let value = |fill| match level {
                    0 => Value::Inline(vec![fill; 3]),
                    _ => Value::Child(1, 1),
                };
                let page = build(level, &[entry(x.clone(), value(0xff)), entry(y.clone(), value(0))]);
                let status = sink.full(&page.bytes, &page.claim);
                assert_eq!(status, if x < y { 0 } else { 207 });
            }
        }
    }
    for at in 0..1024 {
        for (a, b) in [(1024, 1024), (1023, 1024), (1024, 1023)] {
            let x = vec![0x80; a];
            let mut y = vec![0x80; b];
            if at < b {
                y[at] = if at % 2 == 0 { 0x7f } else { 0x81 };
            }
            let page = build(0, &[entry(x, Value::Inline(vec![])), entry(y, Value::Inline(vec![]))]);
            sink.full(&page.bytes, &page.claim);
        }
    }
}

/// Two faults in one page, at every pair of entries of a short page. The first
/// one in the order of the Rust decoder decides.
fn precedence(sink: &mut Sink) {
    sink.group("precedence");
    let leaf: [&dyn Fn(&mut Entry); 8] = [
        &|e| e.key = vec![1; 1025],
        &|e| e.key = vec![],
        &|e| e.value = Value::Raw(2049, vec![0; 2049]),
        &|e| e.value = Value::Raw(40_000, vec![]),
        &|e| e.value = Value::Raw(2048, vec![]),
        &|e| e.value = Value::Overflow(2048),
        &|e| e.value = Value::Overflow(33_554_433),
        &|e| e.value = Value::Tag(2, vec![]),
    ];
    let branch: [&dyn Fn(&mut Entry); 7] = [
        &|e| e.key = vec![1; 1025],
        &|e| e.key = vec![],
        &|e| e.value = Value::Child(0, 0),
        &|e| e.value = Value::Child(0, u64::MAX),
        &|e| e.value = Value::Child(u64::MAX, 0),
        &|e| e.value = Value::Child(1, u64::MAX),
        &|e| e.value = Value::Child(u64::MAX, u64::MAX),
    ];
    for level in [0u8, 1] {
        let faults: &[&dyn Fn(&mut Entry)] = if level == 0 { &leaf } else { &branch };
        for i in 0..5 {
            for j in 0..5 {
                for first in faults {
                    for second in faults {
                        let mut entries: Vec<_> = (0..5u8)
                            .map(|n| {
                                let value = if level == 0 { Value::Inline(vec![n; 4]) } else { Value::Child(2, 7) };
                                entry(vec![b'a' + n; 10], value)
                            })
                            .collect();
                        first(&mut entries[i]);
                        second(&mut entries[j]);
                        let page = build(level, &entries);
                        sink.full(&page.bytes, &page.claim);
                        sink.cut(page.bytes.len(), &Claim { count: 77, ..page.claim });
                        sink.cut(page.bytes.len() - 1, &page.claim);
                        let mut long = page.bytes.clone();
                        long.push(0);
                        sink.full(&long, &page.claim);
                        long[22] = 129;
                        sink.full(&long, &page.claim);
                        long[20] ^= 1;
                        sink.full(&long, &page.claim);
                        long[4] ^= 1;
                        sink.full(&long, &page.claim);
                        long[3] ^= 1;
                        sink.full(&long, &page.claim);
                    }
                }
            }
        }
    }
}

/// The checks before the structure. They are Rust in both builds.
fn hashes(sink: &mut Sink) {
    sink.group("hash");
    let page = build(0, &[entry(*b"k", Value::Inline(vec![1; 9]))]);
    for bit in 0..256 {
        let mut sha256: [u8; 32] = Sha256::digest(&page.bytes).into();
        sha256[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(sink.judge(&page.bytes, &page.claim, Some(sha256)).0, 300);
    }
    let long = vec![0; MAX + 1];
    assert_eq!(sink.judge(&long, &page.claim, Some([0; 32])).0, 200);
}

#[test]
fn page_differential() {
    let Some(mut sink) = Sink::open() else { return };
    let number = |name: &str, default| {
        std::env::var(name).map_or(default, |value| value.parse().unwrap())
    };
    hashes(&mut sink);
    bounds(&mut sink);
    order(&mut sink);
    precedence(&mut sink);
    truncations(&mut sink);
    single_bytes(&mut sink);
    let seed = number("PAGE_DIFF_SEED", 1);
    for part in 0..4 {
        sink.group(&format!("random{part}"));
        random(
            &mut sink,
            (seed as u64) << 8 | part,
            number("PAGE_DIFF_PAGES", 25_000),
        );
    }
    sink.finish();
}
