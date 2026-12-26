// Differential tests of `makoto/directory`. Each call of the binding compares
// its result with the Rust reference (see `directory_makoto_shadow.rs`). The
// reader tests also run whole operations with and without the binding.
use super::*;
use crate::directory::makoto::{self, shadow};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// Runs of the randomized tests. `KASUMI_MAKOTO_PAGES` sets a longer campaign.
fn pages(default: usize) -> usize {
    std::env::var("KASUMI_MAKOTO_PAGES").map_or(default, |n| n.parse().unwrap())
}

type Key = (String, Option<Vec<u8>>);

fn borrowed(key: &Key) -> DirectoryKey<'_> {
    DirectoryKey {
        table: &key.0,
        row: key.1.as_deref(),
    }
}

const NAMES: [&str; 8] = ["t", "täble", "表", "🦀crab", "orders", "orders2", "\u{7ff}\u{800}", "z"];

fn random_table(random: &mut Random) -> String {
    let mut name = NAMES[random.below(NAMES.len())].to_owned();
    match random.below(12) {
        0 => name.push_str(&"a".repeat(random.below(200))),
        1 => {
            while name.len() + 4 <= MAX_TABLE_BYTES {
                name.push('𐍈');
            }
            while name.len() < MAX_TABLE_BYTES {
                name.push('b');
            }
        }
        2 => name.push(char::from_u32(0x80 + random.below(0xd000) as u32).unwrap()),
        _ => {}
    }
    name
}

fn random_row(random: &mut Random, width: usize, prefix: &[u8]) -> Vec<u8> {
    let mut row = prefix.to_vec();
    let len = if random.one_in(300) {
        MAX_KEY_BYTES - prefix.len()
    } else {
        random.below(width + 1)
    };
    // Few distinct bytes give equal prefixes and rows that extend others.
    let alphabet = [0, 1, 127, 128, 255, random.next() as u8];
    row.extend((0..len).map(|_| alphabet[random.below(6)]));
    row.truncate(MAX_KEY_BYTES);
    row
}

struct Sample {
    bytes: Vec<u8>,
    root: DirectoryRoot,
    keys: Vec<Key>,
    at: Vec<usize>,
}

fn encode(keys: &[Key], level: u8, generation: u64, random: &mut Random) -> Sample {
    let mut bytes = vec![0; DIRECTORY_PAGE_BYTES];
    let mut at = HEADER_BYTES;
    let mut kept = Vec::new();
    let mut offsets = Vec::new();
    let mut entries = 0u64;
    let width = value_bytes(level);
    for key in keys {
        let encoded = borrowed(key).encoded_len();
        if at + encoded + width > DIRECTORY_PAGE_BYTES {
            break;
        }
        borrowed(key).encode(&mut bytes[at..at + encoded]);
        let value = &mut bytes[at + encoded..at + encoded + width];
        if level == 0 {
            let seq = 1 + random.next() % generation;
            let value_of = if key.1.is_none() {
                DirectoryValue::Table { birth_seq: seq }
            } else {
                let len = random.below(1000) as u32;
                DirectoryValue::Row {
                    batch_seq: seq,
                    value: ValueLocation {
                        segment_id: 1 + random.next() % (u64::MAX - 1),
                        offset: 116 + random.next() % 60_000_000,
                        len,
                        crc: random.next() as u32,
                    },
                }
            };
            value_of.encode(value);
            entries += 1;
        } else {
            DirectoryPageRef {
                arena_id: 1 + random.next() % (u64::MAX - 1),
                page_index: random.next() % u64::MAX,
                sha256: std::array::from_fn(|_| random.next() as u8),
            }
            .encode(&mut value[..PAGE_REF_BYTES]);
            let count = if random.one_in(40) {
                1 + random.next() % (u64::MAX >> 10)
            } else {
                1 + random.next() % 400
            };
            value[PAGE_REF_BYTES..].copy_from_slice(&count.to_le_bytes());
            entries = entries.checked_add(count).unwrap();
        }
        kept.push(key.clone());
        offsets.push(at);
        at += encoded + width;
    }
    bytes[..16].copy_from_slice(&MAGIC);
    bytes[16..20].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    bytes[20..36].copy_from_slice(&GROUP);
    bytes[36..44].copy_from_slice(&generation.to_le_bytes());
    bytes[44] = level;
    bytes[46..48].copy_from_slice(&(kept.len() as u16).to_le_bytes());
    bytes[48..52].copy_from_slice(&(at as u32).to_le_bytes());
    bytes[52..60].copy_from_slice(&entries.to_le_bytes());
    Sample {
        root: DirectoryRoot {
            group_id: GROUP,
            generation: generation + random.next() % 3,
            page: None,
            height: level + 1,
            entries,
        },
        bytes,
        keys: kept,
        at: offsets,
    }
}

fn random_page(random: &mut Random) -> Sample {
    let level = [0, 0, 1, 1 + random.below(MAX_HEIGHT - 1) as u8][random.below(4)];
    let target = [1, 2, 15, 16, 17, 40, 500][random.below(7)];
    let width = [2, 8, 16, 40][random.below(4)];
    let tables: Vec<_> = (0..1 + random.below(3)).map(|_| random_table(random)).collect();
    let shared = random_row(random, 12, b"");
    let mut keys = std::collections::BTreeSet::new();
    for _ in 0..target {
        let table = tables[random.below(tables.len())].clone();
        let row = (!random.one_in(20)).then(|| {
            let prefix = if random.one_in(2) { &shared[..] } else { b"" };
            random_row(random, width, prefix)
        });
        keys.insert((table, row));
    }
    let mut keys: Vec<_> = keys.into_iter().collect();
    if random.one_in(4) {
        // A page of a larger directory can start in the middle of a table.
        keys.drain(..random.below(keys.len()));
    }
    let generation = 1 + random.next() % 1_000_000;
    encode(&keys, level, generation, random)
}

/// Keys around the entries of the page.
fn probes(sample: &Sample, random: &mut Random) -> Vec<Key> {
    let mut probes = Vec::new();
    for _ in 0..12 {
        let mut key = sample.keys[random.below(sample.keys.len())].clone();
        match random.below(7) {
            0 => {}
            1 => {
                if let Some(row) = &mut key.1 {
                    row.pop();
                }
            }
            2 => {
                if let Some(row) = &mut key.1
                    && row.len() < MAX_KEY_BYTES
                {
                    row.push(0);
                }
            }
            3 => {
                if let Some(row) = &mut key.1
                    && !row.is_empty()
                {
                    let i = random.below(row.len());
                    row[i] = random.next() as u8;
                }
            }
            4 => key.1 = None,
            5 => key.1 = Some(Vec::new()),
            _ => key = (random_table(random), Some(random_row(random, 8, b""))),
        }
        probes.push(key);
    }
    probes
}

fn encoded(key: &Key) -> Vec<u8> {
    let mut bytes = vec![0; borrowed(key).encoded_len()];
    borrowed(key).encode(&mut bytes);
    bytes
}

/// Calls every search of the binding. The shadow compares each result.
fn search(sample: &Sample, info: &PageInfo, random: &mut Random) {
    let bytes = &sample.bytes[..];
    let probes = probes(sample, random);
    for key in &probes {
        for exclusive in [false, true] {
            makoto::floor(bytes, info, borrowed(key), exclusive);
            makoto::successor(bytes, info, borrowed(key), exclusive);
        }
    }
    for pair in probes.chunks(2) {
        let first = encoded(&sample.keys[0]);
        let (lower, upper) = (encoded(&pair[0]), encoded(&pair[1]));
        makoto::within(bytes, info, &lower, &upper);
        makoto::within(bytes, info, &first, &upper);
        makoto::within(bytes, info, &first, &[]);
        makoto::within(bytes, info, &[], &lower);
    }
    for _ in 0..8 {
        makoto::nth(bytes, info, random.below(sample.keys.len() + 2));
    }
    if info.level != 0 {
        for _ in 0..8 {
            let mut ordinal = match random.below(4) {
                0 => random.next(),
                _ => random.next() % info.entries.saturating_add(1).max(1),
            };
            makoto::pick(bytes, &mut ordinal);
            makoto::preceding(bytes, random.below(sample.keys.len() + 2));
        }
    }
}

/// Changes that the validator must name, by the position in the page.
fn corrupt(sample: &mut Sample, random: &mut Random) {
    let bytes = &mut sample.bytes;
    let entry = random.below(sample.at.len());
    let at = sample.at[entry];
    let encoded = borrowed(&sample.keys[entry]).encoded_len();
    let value = at + encoded;
    // An earlier change may have left any number here.
    let used = (le_u32(&bytes[48..52]) as usize).clamp(HEADER_BYTES, DIRECTORY_PAGE_BYTES);
    let word = [0, 1, u64::MAX, u64::MAX - 1, random.next()][random.below(5)].to_le_bytes();
    match random.below(20) {
        0 => bytes[random.below(HEADER_BYTES)] ^= 1 << random.below(8),
        1 => bytes[random.below(DIRECTORY_PAGE_BYTES)] ^= 1 << random.below(8),
        2 => bytes[36..44].copy_from_slice(&word),
        3 => bytes[44] = [47, 48, 1, 0][random.below(4)],
        4 => bytes[46..48].copy_from_slice(&(random.below(500) as u16).to_le_bytes()),
        5 => {
            // A cut anywhere, with and without the bytes after it.
            let cut = random.below(used + 40);
            bytes[48..52].copy_from_slice(&(cut as u32).to_le_bytes());
            if random.one_in(2) && cut < used {
                bytes[cut..].fill(0);
            }
        }
        6 => bytes[48..52].copy_from_slice(&(random.next() as u32).to_le_bytes()),
        7 => bytes[52..60].copy_from_slice(&word),
        8 => bytes[at..at + 2].copy_from_slice(&(random.below(1100) as u16).to_le_bytes()),
        9 => bytes[at + 2..at + 4].copy_from_slice(&(random.below(4200) as u16).to_le_bytes()),
        10 => bytes[at + 4] = random.below(3) as u8,
        11 | 12 => {
            let table = at + 5 + random.below(sample.keys[entry].0.len());
            bytes[table] = [0x80, 0xbf, 0xc1, 0xe0, 0xed, 0xf0, 0xf4, 0xff][random.below(8)];
        }
        13 => bytes[at + 5 + random.below(encoded - 5)] = random.next() as u8,
        14 => bytes[value..value + 8].copy_from_slice(&word),
        15 => {
            let field = value + 8 * random.below(value_bytes(sample.root.height - 1) / 8);
            bytes[field..field + 8].copy_from_slice(&word);
        }
        16 => {
            let len = [41_943_040u32, 41_943_041, 67_108_748][random.below(3)];
            let offset = [115u64, 116, 25_165_824, 25_165_825, 67_108_864, 67_108_865];
            if sample.root.height == 1 {
                bytes[value + 16..value + 24]
                    .copy_from_slice(&offset[random.below(6)].to_le_bytes());
                bytes[value + 24..value + 28].copy_from_slice(&len.to_le_bytes());
            }
        }
        17 if entry > 0 => {
            // Repeat the key before this one, or swap in a smaller one.
            let before = sample.at[entry - 1];
            let len = borrowed(&sample.keys[entry - 1]).encoded_len();
            if len == encoded {
                bytes.copy_within(before..before + len, at);
            }
        }
        18 => {
            if used < DIRECTORY_PAGE_BYTES {
                let tail = used + random.below(DIRECTORY_PAGE_BYTES - used);
                bytes[tail] = 1;
            }
        }
        _ => {
            let from = random.below(used);
            for _ in 0..1 + random.below(8) {
                let i = (from + random.below(64)).min(DIRECTORY_PAGE_BYTES - 1);
                bytes[i] = random.next() as u8;
            }
        }
    }
}

#[test]
fn random_pages_validate_and_search_like_the_reference() {
    shadow::CALLS.set([0; 6]);
    let mut random = Random(0x6b64_6972);
    let mut widest = 0;
    let mut fullest = 0;
    for _ in 0..pages(2_000) {
        let sample = random_page(&mut random);
        let info = makoto::validate(&sample.bytes, sample.root).unwrap_or_else(|error| {
            panic!("a generated page is invalid: {error}");
        });
        widest = widest.max(info.count);
        fullest = fullest.max(info.used);
        search(&sample, &info, &mut random);
    }
    assert!(widest > 300 && fullest > DIRECTORY_PAGE_BYTES - 200);
    println!("compared calls {:?}", shadow::CALLS.get());
}

#[test]
fn corrupted_pages_fail_like_the_reference() {
    shadow::CALLS.set([0; 6]);
    let mut random = Random(0x6261_6470);
    let mut messages = std::collections::BTreeMap::new();
    for _ in 0..pages(2_000) {
        let original = random_page(&mut random);
        for _ in 0..16 {
            let mut sample = Sample {
                bytes: original.bytes.clone(),
                root: original.root,
                keys: original.keys.clone(),
                at: original.at.clone(),
            };
            corrupt(&mut sample, &mut random);
            if random.one_in(4) {
                corrupt(&mut sample, &mut random);
            }
            if random.one_in(20) {
                sample.root.generation = random.next() % 4;
            }
            if random.one_in(40) {
                sample.root.group_id[random.below(16)] ^= 1;
            }
            let message = match makoto::validate(&sample.bytes, sample.root) {
                Ok(_) => "accepted".to_owned(),
                Err(error) => error.to_string(),
            };
            *messages.entry(message).or_insert(0u64) += 1;
        }
    }
    println!("outcomes {messages:#?}");
    // Every message that follows the digest check, and accepted pages.
    assert_eq!(messages.len(), 15, "{messages:#?}");
}

/// Searches that never see such a page in production must still stay in the
/// slices that they receive and answer like the reference where it answers.
#[test]
fn searches_on_damaged_pages_stay_in_bounds() {
    shadow::DAMAGED.set(true);
    let mut random = Random(0x6f6f_6273);
    for _ in 0..pages(1_000) {
        let mut sample = random_page(&mut random);
        let info = makoto::validate(&sample.bytes, sample.root).unwrap();
        for _ in 0..3 {
            corrupt(&mut sample, &mut random);
        }
        let mut info = PageInfo {
            quartiles: info.quartiles,
            last: info.last,
            ..PageInfo::header(&sample.bytes, 0)
        };
        if random.one_in(4) {
            info.quartiles[random.below(3)] = random.next() as u16;
            info.last = random.next() as u16;
        }
        if random.one_in(4) {
            // The page can also be shorter than its header says.
            let len = HEADER_BYTES + random.below(DIRECTORY_PAGE_BYTES - HEADER_BYTES);
            sample.bytes.truncate(len);
            sample.bytes.shrink_to_fit();
        }
        search(&sample, &info, &mut random);
    }
    shadow::DAMAGED.set(false);
}

#[test]
fn slices_of_other_lengths_fail_like_the_reference() {
    let mut random = Random(0x6c65_6e73);
    for _ in 0..pages(200) {
        let sample = random_page(&mut random);
        let mut bytes = sample.bytes;
        let used = le_u32(&bytes[48..52]) as usize;
        let len = match random.below(6) {
            0 => random.below(HEADER_BYTES + 1),
            1 => used,
            2 => DIRECTORY_PAGE_BYTES - 1,
            3 => DIRECTORY_PAGE_BYTES + 1 + random.below(64),
            4 => DIRECTORY_PAGE_BYTES,
            _ => random.below(DIRECTORY_PAGE_BYTES),
        };
        bytes.resize(len, 0);
        bytes.shrink_to_fit();
        let reference = DirectoryPageRef {
            arena_id: 1,
            page_index: 0,
            sha256: page_digest(&bytes),
        };
        both(|| Ok(validate_page(&bytes, sample.root, reference)?.count));
        // The caller compares the length first. The function also answers
        // without it, from the slice alone.
        let result = makoto::validate_slice(&bytes, sample.root);
        assert_eq!(result.is_ok(), (used..=DIRECTORY_PAGE_BYTES).contains(&len), "{len} of {used}");
    }
}

#[test]
fn child_counts_overflow_like_the_reference() {
    let mut random = Random(9);
    let keys: Vec<Key> = (0..5u8).map(|i| ("t".into(), Some(vec![i]))).collect();
    for (counts, message) in [
        ([1, 1, u64::MAX - 4, 1, 1], None),
        ([1, 1, u64::MAX - 3, 1, 1], Some("directory entry count overflows")),
        ([1, u64::MAX, 1, 1, 1], Some("directory entry count overflows")),
        ([1, 1, 1, 0, u64::MAX], Some("directory child is empty")),
    ] {
        let mut sample = encode(&keys, 1, 3, &mut random);
        for (at, count) in sample.at.iter().zip(counts) {
            sample.bytes[at + 7 + PAGE_REF_BYTES..][..8].copy_from_slice(&count.to_le_bytes());
        }
        let total = counts.iter().fold(0u64, |sum, &n| sum.wrapping_add(n));
        sample.bytes[52..60].copy_from_slice(&total.to_le_bytes());
        match (makoto::validate(&sample.bytes, sample.root), message) {
            (Ok(info), None) => {
                assert_eq!(info.entries, u64::MAX);
                for index in 0..=5 {
                    makoto::preceding(&sample.bytes, index);
                }
                for mut ordinal in [0, 1, 2, u64::MAX - 3, u64::MAX - 2, u64::MAX - 1, u64::MAX] {
                    makoto::pick(&sample.bytes, &mut ordinal);
                }
            }
            (Err(error), Some(message)) => assert!(error.to_string().ends_with(message)),
            (result, _) => panic!("{:?}", result.err()),
        }
    }
}

/// Runs `operation` with the binding and with the reference.
fn both<T: PartialEq + std::fmt::Debug>(operation: impl Fn() -> Result<T, CoreError>) {
    let makoto = operation().map_err(|error| error.to_string());
    shadow::REFERENCE.set(true);
    let rust = operation().map_err(|error| error.to_string());
    shadow::REFERENCE.set(false);
    assert_eq!(makoto, rust);
}

fn owned(record: Option<DirectoryRecord>) -> Option<(Vec<u8>, DirectoryValue)> {
    record.map(|record| (encoded_key(record.key()), record.value))
}

fn encoded_key(key: DirectoryKey<'_>) -> Vec<u8> {
    let mut bytes = vec![0; key.encoded_len()];
    key.encode(&mut bytes);
    bytes
}

fn compare_reader(reader: &DirectoryReader<'_>, root: DirectoryRoot, key: DirectoryKey<'_>, rank: u64) {
    both(|| reader.get(root, key));
    for exclusive in [false, true] {
        both(|| Ok(owned(reader.previous(root, key, exclusive)?)));
        both(|| Ok(owned(reader.next(root, key, exclusive)?)));
        both(|| {
            Ok(reader
                .leaf_after(root, key, exclusive)?
                .map(|leaf| (leaf.reference(), leaf.first_index(), leaf.len())))
        });
    }
    both(|| Ok(owned(reader.at_ordinal(root, rank)?)));
    both(|| reader.ordinal_after(root, key));
}

#[test]
fn reader_operations_match_the_reference_on_intact_and_corrupted_trees() {
    let mut random = Random(0x7472_6565);
    let mut failed = 0;
    for round in 0..pages(24).min(400) {
        let backend = MemoryPages::default();
        let admission = Admission::new(4 << 20);
        let mut keys = std::collections::BTreeSet::new();
        let tables: Vec<_> = (0..3).map(|_| random_table(&mut random)).collect();
        for table in &tables {
            keys.insert((table.clone(), None));
        }
        let width = [3, 12, 60][random.below(3)];
        for _ in 0..[20, 700, 3_000][round % 3] {
            let table = tables[random.below(3)].clone();
            keys.insert((table, Some(random_row(&mut random, width, b""))));
        }
        let keys: Vec<Key> = keys.into_iter().collect();
        let mut builder = DirectoryBuilder::new(&backend, admission.clone(), GROUP, 7).unwrap();
        for (id, key) in keys.iter().enumerate() {
            let entry = match key.1 {
                None => DirectoryValue::Table { birth_seq: 1 },
                Some(_) => value(1 + id as u64 % 7, id as u64),
            };
            builder.push(borrowed(key), entry).unwrap();
        }
        let mut root = builder.finish().unwrap();
        for corrupted in [false, true] {
            if corrupted {
                // Reseal one page, so its parent keeps an authentic but wrong
                // child, or leave a digest that no longer matches.
                let mut pages = backend.pages.lock().unwrap();
                let index = random.below(pages.len());
                let at = random.below(DIRECTORY_PAGE_BYTES);
                pages[index][at] ^= 1 << random.below(8);
                if random.one_in(2) {
                    let digest = page_digest(&pages[index]);
                    if let Some(page) = &mut root.page
                        && page.page_index == index as u64
                    {
                        page.sha256 = digest;
                    }
                }
            }
            let reader = DirectoryReader::new(&backend, admission.clone());
            for _ in 0..40 {
                let mut key = keys[random.below(keys.len())].clone();
                if random.one_in(2)
                    && let Some(row) = &mut key.1
                {
                    row.truncate(random.below(row.len() + 1));
                }
                let rank = random.next() % (root.entries + 2);
                compare_reader(&reader, root, borrowed(&key), rank);
                failed += u64::from(reader.get(root, borrowed(&key)).is_err());
            }
        }
    }
    println!("failed reads {failed}");
    assert!(failed > 0);
}
