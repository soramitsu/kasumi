//! Paired benchmarks of `makoto/directory` for `benches/directory.rs`. This is
//! not a test module: unit tests count decoded entries on the Rust side only.
use super::*;
use crate::cache::{CacheConfig, NativeCache};
use crate::cache_admission::{CacheMemoryLease, CacheMemoryQuote, CacheMemoryReservation};
use crate::core::{AdmissionError, OwnerFailed};
use crate::page_cache::CachedDirectoryBackend;
use crate::paired_bench::{compare, compare_inputs};
use std::sync::Mutex;
use std::sync::atomic::Ordering as Atomic;

const GROUP: [u8; 16] = [37; 16];
const GENERATION: u64 = 1000;
/// Probes per operation, spread over all pages of a shape.
const PROBES: usize = 30 << 10;
const PAGES: usize = 64;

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
}

fn makoto_side() -> [bool; 2] {
    [false, true]
}

fn use_reference(rust: bool) {
    makoto::REFERENCE.store(rust, Atomic::Relaxed);
}

struct Memory;

impl CacheMemoryReservation for Memory {
    fn try_grow(&mut self, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn retain_charge(&mut self, _: u64) {}
}

/// An owner that admits everything, so the reads dominate.
struct Owner;

impl StorageAdmission for Owner {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn reserve_workspace(
        &self,
        _: u64,
    ) -> Result<Box<dyn crate::core::ResidentLease>, AdmissionError> {
        Ok(Box::new(()))
    }
    fn quote_cache_memory(&self, bytes: u64) -> Result<CacheMemoryQuote, AdmissionError> {
        CacheMemoryQuote::new(bytes, 64).ok_or(AdmissionError::CapacityDenied)
    }
    fn reserve_cache_memory(
        self: Arc<Self>,
        bytes: u64,
    ) -> Result<CacheMemoryLease, AdmissionError> {
        Ok(CacheMemoryLease::new(
            self.quote_cache_memory(bytes)?,
            Memory,
        ))
    }
    fn reserve_growth(&self, _: u64, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn settle_growth(&self, _: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }
    fn owner_failed(&self) {}
}

type Key = (String, Option<Vec<u8>>);

fn borrowed(key: &Key) -> DirectoryKey<'_> {
    DirectoryKey {
        table: &key.0,
        row: key.1.as_deref(),
    }
}

/// The keys of a table, in order, as a store with this kind of row key has them.
#[derive(Clone, Copy)]
enum Keys {
    /// Sequence numbers: 8 bytes, most of them shared between neighbors.
    Counter,
    /// Random identifiers of 16 bytes.
    Identifier,
    /// A 24-byte tenant prefix that all rows share and 16 random bytes.
    Prefixed,
    /// Between 40 and 80 random letters.
    Text,
    /// Short tables of about twelve entries, with names outside ASCII.
    Tables,
}

fn keys(kind: Keys, count: usize, random: &mut Random) -> Vec<Key> {
    let mut keys = std::collections::BTreeSet::new();
    if !matches!(kind, Keys::Tables) {
        keys.insert(("orders".to_owned(), None));
    }
    let mut counter = random.next() >> 20;
    while keys.len() < count {
        let mut table = "orders".to_owned();
        let row = match kind {
            Keys::Counter => {
                counter += 1 + random.next() % 3;
                counter.to_be_bytes().to_vec()
            }
            Keys::Identifier => [random.next().to_be_bytes(), random.next().to_be_bytes()].concat(),
            Keys::Prefixed => {
                let mut row = b"tenant-0000000000000042/".to_vec();
                row.extend(random.next().to_be_bytes());
                row.extend(random.next().to_be_bytes());
                row
            }
            Keys::Text => (0..40 + random.below(41))
                .map(|_| b'a' + random.below(26) as u8)
                .collect(),
            Keys::Tables => {
                table = format!("tabelle-{}-ü", random.below(count.div_ceil(12)));
                if !keys.contains(&(table.clone(), None)) {
                    keys.insert((table, None));
                    continue;
                }
                random.next().to_be_bytes()[..5].to_vec()
            }
        };
        keys.insert((table, Some(row)));
    }
    keys.into_iter().collect()
}

fn row_value(random: &mut Random) -> DirectoryValue {
    DirectoryValue::Row {
        batch_seq: 1 + random.next() % GENERATION,
        value: ValueLocation {
            segment_id: 1 + random.next() % 1000,
            offset: 116 + random.next() % 60_000_000,
            len: random.below(4000) as u32,
            crc: random.next() as u32,
        },
    }
}

/// One page from the front of `keys`, at most `fill` bytes long. Each child of a
/// branch comes with its reference and its entry count.
fn page(
    keys: &[Key],
    children: Option<(u8, &[(DirectoryPageRef, u64)])>,
    fill: usize,
    random: &mut Random,
) -> (Vec<u8>, usize, u64) {
    let level = children.map_or(0, |(level, _)| level);
    let width = value_bytes(level);
    let mut bytes = vec![0; DIRECTORY_PAGE_BYTES];
    let (mut at, mut count, mut entries) = (HEADER_BYTES, 0, 0);
    for key in keys {
        let len = borrowed(key).encoded_len();
        if at + len + width > fill {
            break;
        }
        borrowed(key).encode(&mut bytes[at..at + len]);
        let value = &mut bytes[at + len..at + len + width];
        if let Some((_, children)) = children {
            let (reference, below) = children[count];
            reference.encode(&mut value[..PAGE_REF_BYTES]);
            value[PAGE_REF_BYTES..].copy_from_slice(&below.to_le_bytes());
            entries += below;
        } else {
            match key.1 {
                None => DirectoryValue::Table { birth_seq: 1 }.encode(value),
                Some(_) => row_value(random).encode(value),
            }
            entries += 1;
        }
        at += len + width;
        count += 1;
    }
    assert!(count > 0, "a page holds an entry");
    bytes[..16].copy_from_slice(&MAGIC);
    bytes[16..20].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    bytes[20..36].copy_from_slice(&GROUP);
    bytes[36..44].copy_from_slice(&GENERATION.to_le_bytes());
    bytes[44] = level;
    bytes[46..48].copy_from_slice(&(count as u16).to_le_bytes());
    bytes[48..52].copy_from_slice(&(at as u32).to_le_bytes());
    bytes[52..60].copy_from_slice(&entries.to_le_bytes());
    (bytes, count, entries)
}

fn root(page: Option<DirectoryPageRef>, height: u8, entries: u64) -> DirectoryRoot {
    DirectoryRoot {
        group_id: GROUP,
        generation: GENERATION,
        page,
        height,
        entries,
    }
}

struct Page {
    bytes: Vec<u8>,
    info: PageInfo,
    root: DirectoryRoot,
    keys: Vec<Key>,
}

fn random_pages(kind: Keys, branch: bool, fill: usize, random: &mut Random) -> Vec<Page> {
    (0..PAGES)
        .map(|_| {
            let mut keys = keys(kind, 450, random);
            keys.drain(..random.below(100));
            let children: Vec<_> = keys
                .iter()
                .map(|_| {
                    let reference = DirectoryPageRef {
                        arena_id: 1 + random.next() % 100,
                        page_index: random.next() % 100_000,
                        sha256: std::array::from_fn(|_| random.next() as u8),
                    };
                    (reference, 100 + random.next() % 200)
                })
                .collect();
            let (bytes, count, entries) =
                page(&keys, branch.then_some((1, &children[..])), fill, random);
            keys.truncate(count);
            let root = root(None, 1 + u8::from(branch), entries);
            let Ok(info) = makoto::validate(&bytes, root) else {
                panic!("a benchmark page is invalid");
            };
            Page {
                bytes,
                info,
                root,
                keys,
            }
        })
        .collect()
}

/// A key of the page, or one that lies between its keys.
fn probe(keys: &[Key], hit: bool, random: &mut Random) -> Key {
    let (table, mut row) = keys[random.below(keys.len())].clone();
    match &mut row {
        None => row = Some(vec![0]),
        Some(row) if !hit => {
            let last = row.len() - 1;
            row[last] = row[last].wrapping_add(1);
            row.push(random.next() as u8);
        }
        Some(_) => {}
    }
    (table, row)
}

/// The loop of `DirectoryReader::get_in` and `with_previous_leaf`.
fn rust_floor(
    bytes: &[u8],
    info: &PageInfo,
    key: DirectoryKey<'_>,
) -> Result<Option<(usize, usize, bool)>, CoreError> {
    let mut selected = None;
    let (indices, mut at) = info.floor_window(bytes, key, false)?;
    for index in indices {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        match entry.key.cmp(&key) {
            Ordering::Greater => break,
            Ordering::Equal => return Ok(Some((index, at, true))),
            Ordering::Less => selected = Some((index, at, false)),
        }
        at = end;
    }
    Ok(selected)
}

fn encoded(key: &Key) -> Vec<u8> {
    let mut bytes = vec![0; borrowed(key).encoded_len()];
    borrowed(key).encode(&mut bytes);
    bytes
}

fn operations(only: &str) {
    use Keys::*;
    let shapes = [
        ("leaf-counter", Counter, false, DIRECTORY_PAGE_BYTES),
        ("leaf-identifier", Identifier, false, DIRECTORY_PAGE_BYTES),
        ("leaf-prefixed", Prefixed, false, DIRECTORY_PAGE_BYTES),
        ("leaf-text", Text, false, DIRECTORY_PAGE_BYTES),
        ("leaf-tables", Tables, false, DIRECTORY_PAGE_BYTES),
        ("leaf-half", Counter, false, DIRECTORY_PAGE_BYTES / 2),
        ("leaf-few", Counter, false, HEADER_BYTES + 400),
        ("branch-counter", Counter, true, DIRECTORY_PAGE_BYTES),
        ("branch-prefixed", Prefixed, true, DIRECTORY_PAGE_BYTES),
        ("branch-text", Text, true, DIRECTORY_PAGE_BYTES),
        ("branch-few", Text, true, HEADER_BYTES + 700),
    ];
    for (seed, (shape, kind, branch, fill)) in shapes.into_iter().enumerate() {
        let mut random = Random(0x6b61_7375 + seed as u64);
        let pages = random_pages(kind, branch, fill, &mut random);
        let wanted = |name: &str| only.is_empty() || name.contains(only);
        let count = pages.iter().map(|page| page.keys.len()).sum::<usize>() / PAGES;
        println!("SHAPE {shape} pages={PAGES} mean_entries={count}");
        // Scale the work, so that batches of all shapes take similar times. The
        // zero tail keeps the validation of a page with few entries long.
        let scale = (400 / (count + 1) + 1).min(8);
        let name = format!("validate/{shape}");
        if wanted(&name) {
            compare(
                &name,
                &pages,
                [1, 3 * scale],
                |page| makoto::validate(&page.bytes, page.root).is_ok_and(|info| info == page.info),
                |page| validate_entries(&page.bytes, page.root).is_ok_and(|info| info == page.info),
            );
        }
        let picks: Vec<usize> = (0..PROBES).map(|_| random.below(PAGES)).collect();
        for (label, hit) in [("hit", true), ("miss", false)] {
            let name = format!("search-{label}/{shape}");
            if !wanted(&name) {
                continue;
            }
            let cases: Vec<_> = picks
                .iter()
                .map(|&i| (&pages[i], probe(&pages[i].keys, hit, &mut random)))
                .collect();
            compare(
                &name,
                &cases,
                [15, 1],
                |(page, key)| {
                    makoto::floor(&page.bytes, &page.info, borrowed(key), false)
                        .unwrap()
                        .map(|found| (found.index, found.at, found.equal))
                },
                |(page, key)| rust_floor(&page.bytes, &page.info, borrowed(key)).unwrap(),
            );
        }
        let name = format!("range/{shape}");
        if wanted(&name) {
            let cases: Vec<_> = pages
                .iter()
                .map(|page| {
                    let mut upper = page.keys.last().unwrap().clone();
                    upper.1.get_or_insert_default().push(1);
                    let (lower, upper) = (encoded(&page.keys[0]), encoded(&upper));
                    let mut bounds = Bounds::root(page.root);
                    bounds.lower_len = lower.len();
                    bounds.lower[..lower.len()].copy_from_slice(&lower);
                    bounds.upper_len = upper.len();
                    bounds.upper[..upper.len()].copy_from_slice(&upper);
                    (page, bounds)
                })
                .collect();
            compare_inputs(
                &name,
                &cases,
                [1, 1024],
                makoto_side(),
                |&rust, (page, bounds)| {
                    use_reference(rust);
                    bounds.check(&page.bytes, page.info).is_ok()
                },
            );
            use_reference(false);
        }
        let ranks: Vec<_> = picks
            .iter()
            .map(|&i| (&pages[i], random.below(pages[i].keys.len())))
            .collect();
        let name = format!("nth/{shape}");
        if wanted(&name) {
            compare_inputs(
                &name,
                &ranks,
                [5, 1],
                makoto_side(),
                |&rust, (page, index)| {
                    use_reference(rust);
                    page.info.entry_offset(&page.bytes, *index).unwrap()
                },
            );
            use_reference(false);
        }
        if !branch {
            continue;
        }
        let name = format!("child/{shape}");
        if wanted(&name) {
            let cases: Vec<_> = picks
                .iter()
                .map(|&i| (&pages[i], probe(&pages[i].keys, false, &mut random)))
                .collect();
            let bounds = std::cell::RefCell::new(Bounds::root(pages[0].root));
            compare_inputs(
                &name,
                &cases,
                [15, 1],
                makoto_side(),
                |&rust, (page, key)| {
                    use_reference(rust);
                    let found = if rust {
                        rust_floor(&page.bytes, &page.info, borrowed(key))
                            .unwrap()
                            .map(|(index, at, _)| (index, at))
                    } else {
                        makoto::floor(&page.bytes, &page.info, borrowed(key), false)
                            .unwrap()
                            .map(|found| (found.index, found.at))
                    };
                    found.map(|(index, at)| {
                        let mut bounds = bounds.borrow_mut();
                        bounds
                            .child_at(&page.bytes, page.info, index, at)
                            .unwrap()
                            .page_index
                    })
                },
            );
            use_reference(false);
        }
        let ordinals: Vec<_> = picks
            .iter()
            .map(|&i| (&pages[i], random.next() % pages[i].info.entries))
            .collect();
        let name = format!("rank/{shape}");
        if wanted(&name) {
            compare(
                &name,
                &ordinals,
                [15, 1],
                |(page, ordinal)| {
                    let mut rest = *ordinal;
                    let (index, at) = makoto::pick(&page.bytes, &mut rest).unwrap();
                    (index, at, rest)
                },
                |(page, ordinal)| rust_pick(&page.bytes, page.info, *ordinal).unwrap(),
            );
        }
        let name = format!("sum/{shape}");
        if wanted(&name) {
            compare(
                &name,
                &ranks,
                [15, 1],
                |(page, index)| makoto::preceding(&page.bytes, *index).unwrap(),
                |(page, index)| rust_sum(&page.bytes, page.info, *index).unwrap(),
            );
        }
    }
}

/// The loop of `DirectoryReader::at_ordinal`.
fn rust_pick(
    bytes: &[u8],
    info: PageInfo,
    mut ordinal: u64,
) -> Result<(usize, usize, u64), CoreError> {
    let mut at = HEADER_BYTES;
    for index in 0..info.count {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        let count = le_u64(&entry.value[PAGE_REF_BYTES..]);
        if ordinal < count {
            return Ok((index, at, ordinal));
        }
        ordinal -= count;
        at = end;
    }
    Err(CoreError::new(crate::CoreErrorCause::Corrupt(
        "directory ordinal exceeds authenticated child counts",
    )))
}

/// The sum that `DirectoryReader::ordinal_after` adds up during its search.
fn rust_sum(bytes: &[u8], info: PageInfo, index: usize) -> Result<u64, CoreError> {
    let (mut at, mut sum) = (HEADER_BYTES, 0u64);
    for _ in 0..index {
        let (entry, end) = page_entry(bytes, at, info.used)?;
        sum = sum
            .checked_add(le_u64(&entry.value[PAGE_REF_BYTES..]))
            .ok_or(CoreError::new(crate::CoreErrorCause::Corrupt(
                "directory ordinal overflows",
            )))?;
        at = end;
    }
    Ok(sum)
}

/// Pages in memory. Reads copy a page, as reads from a file do.
#[derive(Default)]
struct Arena(Mutex<Vec<Vec<u8>>>);

impl DirectoryBackend for Arena {
    fn read_page(&self, reference: DirectoryPageRef, out: &mut [u8]) -> Result<(), CoreError> {
        out.copy_from_slice(&self.0.lock().unwrap()[reference.page_index as usize]);
        Ok(())
    }
    fn append_page(&self, bytes: &[u8]) -> Result<DirectoryPageRef, CoreError> {
        let mut pages = self.0.lock().unwrap();
        pages.push(bytes.to_vec());
        Ok(DirectoryPageRef {
            arena_id: 1,
            page_index: pages.len() as u64 - 1,
            sha256: page_digest(bytes),
        })
    }
    fn sync_pages(&self) -> Result<(), CoreError> {
        Ok(())
    }
}

/// Builds a directory whose pages are 70 percent full, as after random inserts.
fn build(arena: &Arena, keys: &[Key], random: &mut Random) -> DirectoryRoot {
    let fill = DIRECTORY_PAGE_BYTES * 7 / 10;
    let mut level = 0;
    let mut nodes: Vec<(Key, DirectoryPageRef, u64)> = Vec::new();
    let mut names = keys.to_vec();
    loop {
        let children: Vec<_> = nodes.iter().map(|node| (node.1, node.2)).collect();
        let mut above = Vec::new();
        let mut from = 0;
        while from < names.len() {
            let children = (level > 0).then(|| (level, &children[from..]));
            let (bytes, count, entries) = page(&names[from..], children, fill, random);
            let reference = arena.append_page(&bytes).unwrap();
            above.push((names[from].clone(), reference, entries));
            from += count;
        }
        level += 1;
        if let [(_, reference, entries)] = above[..] {
            return root(Some(reference), level, entries);
        }
        names = above.iter().map(|node| node.0.clone()).collect();
        nodes = above;
    }
}

fn reads(only: &str) {
    use Keys::*;
    let sizes = [
        ("counter-200k", Counter, 200_000),
        ("prefixed-200k", Prefixed, 200_000),
        ("text-50k", Text, 50_000),
        ("counter-2k", Counter, 2_000),
    ];
    for (seed, (shape, kind, count)) in sizes.into_iter().enumerate() {
        let mut random = Random(0x7265_6164 + seed as u64);
        let keys = keys(kind, count, &mut random);
        let arena = Arena::default();
        let root = build(&arena, &keys, &mut random);
        root.validate().unwrap();
        let owner: Arc<dyn StorageAdmission> = Arc::new(Owner);
        let cache = NativeCache::new(
            CacheConfig {
                byte_limit: 1 << 30,
            },
            owner.clone(),
        );
        let cached = CachedDirectoryBackend::with_shared_cache(
            &arena,
            owner.clone(),
            GROUP,
            Arc::new(Mutex::new(cache)),
        );
        let warm = DirectoryReader::new(&cached, owner.clone());
        let cold = DirectoryReader::new(&arena, owner.clone());
        println!(
            "TREE {shape} entries={} height={} pages={}",
            root.entries,
            root.height,
            arena.0.lock().unwrap().len()
        );
        let workspace = std::cell::RefCell::new(DirectoryReadWorkspace::new(&owner).ok().unwrap());
        let rows = PROBES / 2;
        let mut probes =
            |hit| -> Vec<Key> { (0..rows).map(|_| probe(&keys, hit, &mut random)).collect() };
        let (hits, misses) = (probes(true), probes(false));
        let get = |reader: &DirectoryReader<'_>, key: &Key| {
            reader
                .get_with_workspace(root, borrowed(key), &mut workspace.borrow_mut())
                .unwrap()
        };
        let value = |record: Option<DirectoryRecord>| record.map(|record| record.value);
        let run =
            |name: &str, cases: &[Key], parts, read: &dyn Fn(&Key) -> Option<DirectoryValue>| {
                let name = format!("{name}/{shape}");
                if only.is_empty() || name.contains(only) {
                    compare_inputs(&name, cases, [parts, 1], makoto_side(), |&rust, key| {
                        use_reference(rust);
                        read(key)
                    });
                    use_reference(false);
                }
            };
        run("get-hit", &hits, 15, &|key| get(&warm, key));
        run("get-miss", &misses, 15, &|key| get(&warm, key));
        run("get-uncached", &hits[..480], 5, &|key| get(&cold, key));
        run("next", &misses, 15, &|key| {
            value(warm.next(root, borrowed(key), true).unwrap())
        });
        run("previous", &misses, 15, &|key| {
            value(warm.previous(root, borrowed(key), true).unwrap())
        });
        run("descend-100", &misses[..480], 3, &|key| {
            let mut cursor = ReverseLeafCursor::new(&owner).ok().unwrap();
            let mut last = None;
            for _ in 0..100 {
                match cursor.next(&warm, root, borrowed(key), true).unwrap() {
                    Some((_, value)) => last = Some(value),
                    None => break,
                }
            }
            last
        });
        run("ascend-leaf", &misses[..960], 5, &|key| {
            let leaf = warm.leaf_after(root, borrowed(key), true).unwrap()?;
            leaf.records().last().map(|(_, value)| value)
        });
        let ordinals: Vec<u64> = (0..rows).map(|_| random.next() % root.entries).collect();
        let name = format!("at-ordinal/{shape}");
        if only.is_empty() || name.contains(only) {
            compare_inputs(
                &name,
                &ordinals,
                [15, 1],
                makoto_side(),
                |&rust, &ordinal| {
                    use_reference(rust);
                    value(warm.at_ordinal(root, ordinal).unwrap())
                },
            );
        }
        let name = format!("ordinal-after/{shape}");
        if only.is_empty() || name.contains(only) {
            compare_inputs(&name, &misses, [15, 1], makoto_side(), |&rust, key| {
                use_reference(rust);
                warm.ordinal_after(root, borrowed(key)).unwrap()
            });
        }
        use_reference(false);
    }
}

/// `operations` or `reads`, then an optional part of a case name.
pub fn run(group: &str, only: &str) {
    match group {
        "operations" => operations(only),
        "reads" => reads(only),
        _ => panic!("the group is `operations` or `reads`"),
    }
}
